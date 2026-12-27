//! GitHub ▸ Force Sync… (`docs/github.md`, "Force Sync"): the last resort
//! for a waiting conflict. A confirmation over the window says whose
//! changes win and why ([`confirm_text`], from `sync::force::plan`), with
//! Use <theirs>, Use Mine and Cancel; the choice settles every waiting
//! file with that side's version (`sync::force::apply`) and syncs, as
//! Finish and Sync does.

use std::path::{Path, PathBuf};

use gpui_kit::prelude::FluentBuilder as _;
use sync::conflict::MergeState;
use sync::engine;
use sync::force::{self, Plan};
use sync::git::Repo;
use sync::merge::Side;

use super::*;
use crate::theme;

/// The files the confirmation names before "and N more".
const LISTED: usize = 8;

/// Force Sync's confirmation, open.
pub(super) struct ForceConfirm {
    /// The set or collection it settles.
    pub(super) root: PathBuf,
    pub(super) plan: Plan,
    /// Applying it.
    pub(super) running: bool,
    pub(super) error: Option<String>,
}

fn changes(n: usize) -> String {
    format!("{n} change{}", if n == 1 { "" } else { "s" })
}

/// What the confirmation says: who wins with the counts, which files take
/// whose version, and that the rest stays. "Force Sync: Anna's changes win
/// (14 changes vs your 3). In the 2 files you both changed, your versions
/// are replaced by Anna's: card/serra_angel.toml, card art/x.png.
/// Everything else from both of you is kept."
pub(super) fn confirm_text(plan: &Plan) -> String {
    let them = &plan.their_name;
    let (mine, theirs) = (plan.mine.total(), plan.theirs.total());
    let why = match plan.suggested {
        Side::Theirs if mine == theirs => {
            format!("{them}'s changes win ({} each: a tie goes to the shared copy)", changes(mine))
        }
        Side::Theirs => format!("{them}'s changes win ({} vs your {mine})", changes(theirs)),
        Side::Mine => format!("your changes win ({} vs {them}'s {theirs})", changes(mine)),
    };
    let (loser, winner) = match plan.suggested {
        Side::Theirs => ("your".to_string(), format!("{them}'s")),
        Side::Mine => (format!("{them}'s"), "yours".to_string()),
    };
    let mut listed = plan.files[..plan.files.len().min(LISTED)].join(", ");
    if plan.files.len() > LISTED {
        listed.push_str(&format!(" and {} more", plan.files.len() - LISTED));
    }
    let files = match plan.files.len() {
        1 => format!("In the file you both changed, {listed}, {loser} version is replaced by {winner}."),
        n => format!("In the {n} files you both changed, {loser} versions are replaced by {winner}: {listed}."),
    };
    format!("Force Sync: {why}. {files} Everything else from both of you is kept.")
}

impl Workspace {
    /// Force Sync…: its confirmation, if a conflict waits (else why not).
    pub(super) fn open_force_sync(&mut self, root: &Path, cx: &mut Context<Self>) {
        self.palette = None;
        let state = card::history::is_shared(root).then(|| MergeState::load(root)).flatten();
        let Some(state) = state.filter(|state| !state.files.is_empty()) else {
            self.notice = Some("Force Sync settles a waiting conflict, and none is waiting".into());
            cx.notify();
            return;
        };
        match force::plan(&Repo::new(root), &state) {
            Ok(plan) => {
                self.sync.force = Some(ForceConfirm { root: root.to_path_buf(), plan, running: false, error: None })
            }
            Err(err) => self.notice = Some(format!("Couldn't count the changes: {err:#}").into()),
        }
        cx.notify();
    }

    /// Settles every waiting file with `side`'s version, then syncs.
    pub(super) fn run_force_sync(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.sync.force.as_ref().map(|confirm| confirm.root.clone()) else { return };
        let (Some(history), Some(state)) = (self.history_of(&root), MergeState::load(&root)) else {
            self.sync.force = None;
            cx.notify();
            return;
        };
        let Some(confirm) = self.sync.force.as_mut() else { return };
        if confirm.running {
            return;
        }
        confirm.running = true;
        self.write_all(cx);
        let token = crate::github::account::token();
        let (at, busy) = (root.clone(), card::play::Busy::new(&root));
        let task = cx.background_spawn(async move {
            let _busy = busy;
            let repo = Repo::new(&root);
            force::apply(&repo, &history, &state, side)?;
            let auth = token.map(sync::git::Auth::new);
            Ok::<_, anyhow::Error>(engine::sync(&repo, &history, auth.as_ref()))
        });
        self.sync_of_mut(&at).running = true;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |this, window, cx| {
                this.sync_of_mut(&at).running = false;
                match result {
                    Ok(outcome) => {
                        this.sync.force = None;
                        this.sync_of_mut(&at).banner = false;
                        this.sync_finished(&at, outcome, cx);
                        this.close_resolve_if_settled(window, cx);
                    }
                    Err(err) => {
                        if let Some(confirm) = this.sync.force.as_mut() {
                            (confirm.running, confirm.error) = (false, Some(format!("{err:#}")));
                        }
                    }
                }
                this.reload_resolve(cx);
                this.sync_history(cx);
                this.load_timeline(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Closes each Resolve changes tab nothing waits for any more.
    fn close_resolve_if_settled(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths: Vec<_> = self
            .all_items()
            .filter_map(|item| match item {
                TabItem::Resolve(view) if MergeState::load(view.read(cx).root()).is_none() => {
                    Some(view.read(cx).path().to_path_buf())
                }
                _ => None,
            })
            .collect();
        for path in paths {
            self.close_path(&path, window, cx);
        }
    }

    fn cancel_force_sync(&mut self, cx: &mut Context<Self>) {
        if self.sync.force.as_ref().is_some_and(|confirm| !confirm.running) {
            self.sync.force = None;
            cx.notify();
        }
    }

    pub(super) fn render_force_confirm(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let confirm = self.sync.force.as_ref()?;
        let plan = &confirm.plan;
        let colors = theme::colors(cx);
        let button = |id: &'static str, label: String, primary: bool| {
            div()
                .id(id)
                .px_3()
                .py_1()
                .rounded(px(4.))
                .border_1()
                .border_color(if primary { colors.border_focused } else { colors.border })
                .bg(if primary { colors.ghost_element_selected } else { colors.element_background })
                .text_color(if confirm.running { colors.text_muted } else { colors.text })
                .hover(|el| el.bg(colors.ghost_element_hover))
                .cursor_pointer()
                .child(label)
        };
        let muted = |text: String| div().text_color(colors.text_muted).child(text);
        let use_side = |id: &'static str, side: Side, label: String| {
            button(id, label, plan.suggested == side)
                .on_click(cx.listener(move |this, _, window, cx| this.run_force_sync(side, window, cx)))
        };
        let body = div()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .child(div().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child("Force Sync"))
            .child(div().child(confirm_text(plan)))
            .child(muted(match self.is_constructed() {
                false => "Nothing is lost: the versions replaced stay in History (Set ▸ History…), and can be brought \
                          back from there."
                    .into(),
                true => "Nothing is lost: the versions replaced stay in each file's History, and can be brought back \
                         from there."
                    .into(),
            }))
            .when(confirm.running, |el| el.child(muted("Syncing…".into())))
            .children(confirm.error.clone().map(|error| div().text_color(colors.text_accent).child(error)));
        let buttons = div()
            .flex()
            .flex_row()
            .justify_end()
            .gap_2()
            .px_4()
            .py_3()
            .border_t_1()
            .border_color(colors.border_variant)
            .child(
                button("force-cancel", "Cancel".into(), false)
                    .on_click(cx.listener(|this, _, _, cx| this.cancel_force_sync(cx))),
            )
            .child(use_side("force-use-mine", Side::Mine, "Use Mine".into()))
            .child(use_side("force-use-theirs", Side::Theirs, format!("Use {}'s", plan.their_name)));
        Some(
            div()
                .id("force-confirm-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .pt(px(80.))
                .bg(hsla(0., 0., 0., 0.35))
                .occlude()
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.cancel_force_sync(cx)))
                .child(
                    div()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .w(px(520.))
                        .flex()
                        .flex_col()
                        .bg(colors.panel_background)
                        .border_1()
                        .border_color(colors.border)
                        .rounded(px(8.))
                        .shadow_lg()
                        .text_size(theme::TEXT_UI_SIZE)
                        .text_color(colors.text)
                        .child(body)
                        .child(buttons),
                ),
        )
    }
}

#[cfg(test)]
#[path = "force_sync_tests.rs"]
mod tests;
