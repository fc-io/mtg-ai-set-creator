//! The pick order (`pickorder.toml`) and printing: opening the Pick Order
//! tab (creating the file with the default order if the set has none),
//! keeping the file current as cards come, go and are renamed, and Print…
//! (`⌘P`), which writes `export/print/<code>-<paper>.pdf` with the `print`
//! crate and opens it in Preview.

use std::collections::HashSet;

use card::pickorder;
use gpui_kit::*;

use super::{TabItem, Workspace};

actions!(workspace, [Print, OpenPickOrder]);

impl Workspace {
    /// Shows the Pick Order tab, writing the default `pickorder.toml`
    /// (every card ×4, by file name) first if there is none.
    pub(super) fn open_pick_order(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let existed = pickorder::path(&root).exists();
        match pickorder::create(&root) {
            Ok(path) => {
                if !existed {
                    self.notice = Some("Created pickorder.toml: every card 4×, by file name".into());
                    self.refresh_entries_from(cx);
                }
                self.open_path(path, window, cx);
            }
            Err(err) => self.notice = Some(format!("Couldn't create pickorder.toml: {err}").into()),
        }
        cx.notify();
    }

    /// Changes `pickorder.toml`'s text with `change` (which returns `None`
    /// for no change): through its tab when it is open, so the tab's
    /// unwritten edits are kept, else on disk. Nothing without the file.
    fn edit_pick_order(
        &mut self,
        change: impl FnOnce(&str) -> Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = pickorder::path(&self.root(cx));
        let tab = self.tabs.iter().find_map(|tab| match tab {
            TabItem::Card(tab) if tab.read(cx).path() == path => Some(tab.clone()),
            _ => None,
        });
        match tab {
            Some(tab) => {
                let text = tab.read(cx).text(cx);
                if let Some(new) = change(&text) {
                    tab.update(cx, |tab, cx| tab.set_text(&new, window, cx));
                }
            }
            None => {
                let Ok(text) = std::fs::read_to_string(&path) else { return };
                if let Some(new) = change(&text)
                    && let Err(err) = card::project::atomic_write(&path, &new)
                {
                    self.notice = Some(format!("Couldn't update pickorder.toml: {err}").into());
                }
            }
        }
    }

    /// Appends cards that appeared since the last look (4× each) to
    /// `pickorder.toml`. Only new files: a card taken out of the list by
    /// hand isn't put back when its file changes.
    pub(super) fn sync_pick_order(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let names = pickorder::card_names(&self.root(cx));
        let new: Vec<String> = names
            .iter()
            .filter(|name| !self.known_cards.contains(*name))
            .cloned()
            .collect();
        self.known_cards = names.into_iter().collect();
        if !new.is_empty() {
            self.edit_pick_order(|text| pickorder::sync(text, &new), window, cx);
        }
    }

    /// The cards there are now, so [`Self::sync_pick_order`] sees only
    /// those that come later.
    pub(super) fn remember_cards(&mut self, cx: &App) {
        self.known_cards = pickorder::card_names(&self.root(cx)).into_iter().collect::<HashSet<_>>();
    }

    /// After a card file was renamed in the app: its item follows.
    pub(super) fn pick_order_renamed(&mut self, from: &str, to: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.known_cards.remove(from);
        self.known_cards.insert(to.to_string());
        self.edit_pick_order(|text| pickorder::rename(text, from, to), window, cx);
    }

    /// After a card file was deleted in the app: its item goes.
    pub(super) fn pick_order_removed(&mut self, card: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.known_cards.remove(card);
        self.edit_pick_order(|text| pickorder::remove(text, card), window, cx);
    }

    /// Print…: says what will be printed, and on "Create PDF" draws the
    /// cards in the background, writes the PDF and opens it in Preview.
    pub(super) fn print(&mut self, _: &Print, window: &mut Window, cx: &mut Context<Self>) {
        self.write_all(cx);
        let root = self.root(cx);
        let plan = match print::plan(&root, None) {
            Ok(plan) => plan,
            Err(err) => {
                self.notice = Some(format!("Can't print: {err:#}").into());
                cx.notify();
                return;
            }
        };
        if plan.total() == 0 {
            self.notice = Some("Nothing to print: every card in the pick order has 0 copies".into());
            cx.notify();
            return;
        }
        let out = print::default_out(&root, &plan.set, &plan.settings);
        let shown = out.strip_prefix(&root).unwrap_or(&out).display().to_string();
        let detail = format!("{}\n\nWrites {shown} and opens it in Preview; print it at 100% (actual size).", plan.summary());
        let answer = window.prompt(
            PromptLevel::Info,
            &format!("Print {}?", self.project.read(cx).display_name()),
            Some(&detail),
            &["Create PDF", "Cancel"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if answer.await.ok() != Some(0) {
                return;
            }
            this.update(cx, |this, cx| {
                this.notice = Some(format!("Drawing {} cards for the PDF…", plan.cards.len()).into());
                cx.notify();
            })
            .ok();
            let written = cx
                .background_spawn(async move { print::write_pdf(&plan, &out) })
                .await;
            let notice: SharedString = match written {
                Ok(written) => {
                    open_in_default_app(&written.path);
                    format!(
                        "Wrote {shown}: {} pages, {:.1} MB",
                        written.pages,
                        written.bytes as f64 / 1_000_000.
                    )
                    .into()
                }
                Err(err) => format!("Print failed: {err:#}").into(),
            };
            this.update(cx, |this, cx| {
                this.notice = Some(notice);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

/// Opens `path` in the app the system picks for it (Preview, for a PDF on
/// macOS), without waiting for it.
fn open_in_default_app(path: &std::path::Path) {
    use std::process::Command;
    #[cfg(target_os = "macos")]
    let mut command = Command::new("open");
    #[cfg(target_os = "windows")]
    let mut command = {
        // `start`'s first quoted argument is the window title.
        let mut command = Command::new("cmd");
        command.args(["/C", "start", ""]);
        command
    };
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let mut command = Command::new("xdg-open");
    command.arg(path).spawn().ok();
}
