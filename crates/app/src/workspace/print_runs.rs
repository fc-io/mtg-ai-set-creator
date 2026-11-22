//! Print runs and printing (`docs/print-runs.md`): Print… (`⌘P`) writes
//! the active run's PDF, `export/print/<code>-<run>-<paper>.pdf`, with the
//! `print` crate and opens it in Preview (with several runs and none
//! active it asks which; with none, New Print Run…); New Print Run…
//! writes and generates a run; `⌘⇧R` opens the last-used run. Renaming
//! or deleting a card in the app rewrites every run that names it.

use std::path::PathBuf;

use card::print_run::{self, Kind};
use gpui_kit::*;

use super::palette::PaletteKind;
use super::*;
use crate::card_tab::CardPick;
use crate::palette::{Palette, PaletteItem};

actions!(workspace, [Print, NewPrintRun, OpenPrintRun]);

/// A kind's line in New Print Run…: what it makes.
fn kind_detail(kind: Kind) -> &'static str {
    match kind {
        Kind::PlayBooster => "24 boosters (8 players × 3) of 14: R/M, 3 U, 7 C, land, 2 wildcards",
        Kind::DraftBooster => "24 boosters of 15: R/M, 3 U, 10 C, land (2009–2023)",
        Kind::ClassicBooster => "24 boosters of 15: R, 3 U, 11 C (1993–2008)",
        Kind::Sealed => "8 players × 6 Play Boosters",
        Kind::Playset => "4 of every card",
        Kind::Pool => "1 R/M, 2 U, 6 C of each, in print sheets: a cube",
        Kind::Proxies => "a list of cards, or N of every card",
    }
}

impl Workspace {
    /// The set's run files, by name.
    fn run_paths(&self, cx: &App) -> Vec<PathBuf> {
        let root = self.root(cx);
        print_run::runs(&root).into_iter().map(|stem| print_run::path(&root, &stem)).collect()
    }

    /// The active tab's run file, if it is a Print Run tab.
    fn active_run(&self, cx: &App) -> Option<PathBuf> {
        self.active_card_tab().map(|tab| tab.read(cx)).filter(|tab| tab.is_run()).map(|tab| tab.path().to_path_buf())
    }

    /// Print…: the active run; else the only one; else asks which (or,
    /// with none, makes one).
    pub(super) fn print(&mut self, _: &Print, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = self.active_run(cx) {
            self.print_run(path, window, cx);
            return;
        }
        let runs = self.run_paths(cx);
        match runs.len() {
            0 => self.new_print_run(window, cx),
            1 => self.print_run(runs[0].clone(), window, cx),
            _ => {
                let items = runs
                    .iter()
                    .map(|path| {
                        let text = std::fs::read_to_string(path).unwrap_or_default();
                        let run = print_run::Run::parse(&text).map(|(run, _)| run).ok();
                        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                        PaletteItem {
                            label: run
                                .as_ref()
                                .map(|r| r.recipe.name.clone())
                                .filter(|n| !n.is_empty())
                                .unwrap_or(stem.clone()),
                            detail: run.as_ref().map(print::describe).unwrap_or_default(),
                            keys: format!("print/{stem}.toml"),
                            boost: i32::from(self.last_run.as_ref() == Some(path)) * 100,
                            ..Default::default()
                        }
                    })
                    .collect();
                let view = cx.new(|cx| Palette::new("Print which run?", "No run matches", items, window, cx));
                self.show_palette(view, PaletteKind::Runs(runs), window, cx);
            }
        }
    }

    /// Says what the run at `path` will print, and on "Create PDF" draws
    /// the cards in the background, writes the PDF and opens it.
    pub(super) fn print_run(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.write_all(cx);
        self.last_run = Some(path.clone());
        let root = self.root(cx);
        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let plan = match print::plan(&root, &stem, None) {
            Ok(plan) => plan,
            Err(err) => {
                self.notice = Some(format!("Can't print: {err:#}").into());
                cx.notify();
                return;
            }
        };
        if plan.total() == 0 {
            self.notice = Some(format!("Nothing to print in {}: Generate it first", plan.title).into());
            cx.notify();
            return;
        }
        let out = plan.default_out();
        let shown = out.strip_prefix(&root).unwrap_or(&out).display().to_string();
        let detail =
            format!("{}\n\nWrites {shown} and opens it in Preview; print it at 100% (actual size).", plan.summary());
        let answer = window.prompt(
            PromptLevel::Info,
            &format!("Print {}?", plan.title),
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
            let written = cx.background_spawn(async move { print::write_pdf(&plan, &out) }).await;
            let notice: SharedString = match written {
                Ok(written) => {
                    open_in_default_app(&written.path);
                    format!("Wrote {shown}: {} pages, {:.1} MB", written.pages, written.bytes as f64 / 1_000_000.)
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

    /// New Print Run…: picks a kind (Play Booster first), then writes,
    /// generates and opens the run.
    pub(super) fn new_print_run(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let kinds = Kind::ALL.to_vec();
        let items = kinds
            .iter()
            .map(|&kind| PaletteItem {
                label: kind.label().to_string(),
                detail: kind_detail(kind).to_string(),
                ..Default::default()
            })
            .collect();
        let view = cx.new(|cx| Palette::new("New print run: which kind?", "No kind matches", items, window, cx));
        self.show_palette(view, PaletteKind::NewRun(kinds), window, cx);
    }

    /// Writes `print/<kind>.toml` (a free name) for `kind`, generates it
    /// and opens its tab.
    pub(super) fn create_run(&mut self, kind: Kind, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let stem = print_run::free_stem(&root, kind.label());
        let path = print_run::path(&root, &stem);
        let text = print_run::edit::new_run_text(
            kind.label(),
            kind,
            print_run::sheets::fresh_seed(),
            print_run::DEFAULT_BOOSTERS,
            &Default::default(),
        );
        let written = std::fs::create_dir_all(print_run::dir(&root))
            .map_err(anyhow::Error::from)
            .and_then(|_| card::project::atomic_write(&path, &text).map_err(anyhow::Error::from))
            .and_then(|_| print_run::generate::generate_file(&root, &path));
        match written {
            Ok(notes) => {
                self.notice = Some(
                    match notes.first() {
                        Some(note) => format!("Made print/{stem}.toml: {note}"),
                        None => format!("Made print/{stem}.toml: change it in the header, then Print…"),
                    }
                    .into(),
                );
                self.expanded.insert(print_run::dir(&root));
                self.refresh_entries_from(cx);
                self.last_run = Some(path.clone());
                self.open_path(path, window, cx);
            }
            Err(err) => self.notice = Some(format!("Couldn't make a print run: {err:#}").into()),
        }
        cx.notify();
    }

    /// `⌘⇧R`: the last-used run, else the first, else New Print Run….
    pub(super) fn open_print_run(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let runs = self.run_paths(cx);
        let last = self.last_run.clone().filter(|path| runs.contains(path));
        match last.or_else(|| runs.first().cloned()) {
            Some(path) => {
                self.last_run = Some(path.clone());
                self.open_path(path, window, cx);
            }
            None => self.new_print_run(window, cx),
        }
    }

    /// The card picker for a Print Run tab: Replace with… (the copy's
    /// rarity first) or Add a card….
    pub(super) fn pick_card_for(
        &mut self,
        tab: &Entity<CardTab>,
        pick: CardPick,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root = self.root(cx);
        let cards = print_run::generate::set_cards(&root);
        let rarity = match pick {
            CardPick::Replace(at) => {
                let text = tab.read(cx).text(cx);
                let line = print_run::Run::parse(&text)
                    .ok()
                    .and_then(|(run, _)| Some(run.generated?.groups.get(at.group)?.cards.get(at.line)?.card.clone()));
                line.and_then(|name| cards.iter().find(|c| c.name == name)).map(|c| c.card.rarity())
            }
            CardPick::Add(_) => None,
        };
        let items = cards
            .iter()
            .map(|c| PaletteItem {
                label: c.card.name.clone(),
                detail: c.card.type_line.clone().unwrap_or_default(),
                keys: card::filter::rarity_key(c.card.rarity()).to_string(),
                extra: c.name.clone(),
                boost: if Some(c.card.rarity()) == rarity { 50 } else { 0 },
            })
            .collect();
        let names = cards.into_iter().map(|c| c.name).collect();
        let placeholder = match pick {
            CardPick::Replace(_) => "Replace with…",
            CardPick::Add(_) => "Add which card?",
        };
        let view = cx.new(|cx| Palette::new(placeholder, "No card matches", items, window, cx));
        self.show_palette(view, PaletteKind::Cards(tab.downgrade(), pick, names), window, cx);
    }

    /// Changes every run file's text with `change` (`None`: no change):
    /// through its tab when it is open, else on disk.
    fn edit_runs(&mut self, change: impl Fn(&str) -> Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        for path in self.run_paths(cx) {
            match self.card_tab_for(&path, cx) {
                Some(tab) => {
                    let text = tab.read(cx).text(cx);
                    if let Some(new) = change(&text) {
                        tab.update(cx, |tab, cx| tab.set_text(&new, window, cx));
                    }
                }
                None => {
                    let Ok(text) = std::fs::read_to_string(&path) else { continue };
                    if let Some(new) = change(&text)
                        && let Err(err) = card::project::atomic_write(&path, &new)
                    {
                        self.notice = Some(format!("Couldn't update {}: {err}", path.display()).into());
                    }
                }
            }
        }
    }

    /// After a card file was renamed in the app: every run follows.
    pub(super) fn runs_renamed(&mut self, from: &str, to: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.edit_runs(|text| print_run::edit::rename_card(text, from, to), window, cx);
    }

    /// The runs a card's deletion would change, as the archive's fix-ups
    /// (so restoring the card puts it back).
    pub(super) fn run_fixups(&self, card: &str, cx: &App) -> Vec<card::archive::Fixup> {
        let root = self.root(cx);
        self.run_paths(cx)
            .into_iter()
            .filter_map(|path| {
                let before = self.current_text(&path, cx)?;
                let after = print_run::edit::remove_card(&before, card)?;
                let file = super::archive::relative(&root, &path)?;
                Some(card::archive::Fixup { file, before, after })
            })
            .collect()
    }

    /// After a card file was deleted in the app: it goes from every run.
    pub(super) fn runs_removed(&mut self, card: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.edit_runs(|text| print_run::edit::remove_card(text, card), window, cx);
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
