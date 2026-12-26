//! The print run and booster tabs: a card tab on a file in `print runs/`
//! or `boosters/` (`docs/print-runs.md`). Its views are List
//! ([`super::run_list`]), Preview ([`super::run_preview`]), TOML and
//! History; both List and Preview have the header ([`super::run_header`]:
//! the cog button, Generate, Print…, the warnings strip), and the cog
//! opens the configuration page ([`super::run_config_view`]). The file
//! as last parsed is a [`RunState`], read in the background
//! ([`super::run_read`]);
//! every change edits the tab's text (recipe edits keep comments) and so
//! saves itself as typing does.

use std::path::Path;

use card::art_match::ArtFolders;
use card::print_run::hand::{self, CopyRef};
use card::print_run::{self, Generated, Run, Warning};
use gpui_kit::*;

use super::{CardCommand, CardTab};

/// The file as last parsed, with what the PDF would print.
pub(super) struct RunState {
    pub run: Run,
    pub warnings: Vec<Warning>,
    /// The set's print runs: stem and name (for the booster tab's slots).
    pub runs: Vec<(String, String)>,
    /// A print run's: the booster files that use it, stem and name.
    pub used_by: Vec<(String, String)>,
    /// What Print… prints now ([`print::plan_text`]): its cards, copies in
    /// order with their art, and places.
    pub plan: print::Plan,
    /// The set's cards that read, by file name.
    pub names: Vec<String>,
}

impl RunState {
    /// `text`, the run file at `path`, read against its set: every card
    /// file and the art folder once (tens of milliseconds for a few
    /// hundred cards), so the tab does it in the background.
    pub fn read(path: &Path, text: &str) -> Result<RunState, String> {
        let root = print_run::root_of(path);
        let stem = print_run::stem_of(path);
        let (run, problems) = Run::parse(text)?;
        let art = ArtFolders::new(&root);
        let cards = print_run::generate::set_cards_in(&art);
        let read = print::runs_of(&root, &run, &cards);
        let warnings = print_run::check(&run, &problems, &cards, &read);
        let plan = print::plan_text_with(&art, &cards, path, text, None).map_err(|err| format!("{err:#}"))?;
        let boosters = run.recipe.kind.boosters();
        let runs = if boosters {
            print_run::runs(&root)
                .into_iter()
                .map(|stem| {
                    let text = std::fs::read_to_string(print_run::run_path(&root, &stem)).unwrap_or_default();
                    let title = Run::parse(&text).map(|(r, _)| r.title(&stem)).unwrap_or(stem.clone());
                    (stem, title)
                })
                .collect()
        } else {
            Vec::new()
        };
        let used_by = if boosters { Vec::new() } else { print_run::content::used_by(&root, &stem) };
        Ok(RunState { run, warnings, runs, used_by, plan, names: cards.into_iter().map(|c| c.name).collect() })
    }

    pub fn duplex(&self) -> bool {
        self.plan.duplex()
    }

    pub fn places(&self) -> Vec<print::places::Place> {
        self.plan.places()
    }

    pub fn totals(&self) -> print::places::Totals {
        print::places::Totals::of(&self.places(), self.duplex())
    }

    /// Where copy `copy` (an index into the plan's copies) is in the file.
    pub fn copy_ref(&self, copy: usize) -> Option<CopyRef> {
        let (group, line, copy) = self.plan.copies.get(copy)?.line;
        Some(CopyRef { group, line, copy })
    }

    /// Where a copy dropped on group `group`'s heading would go, to mark
    /// it: after its last card, or before its first extra when it has
    /// only extras (a copy and whether after it); `None` when it's empty.
    pub fn end_marker(&self, group: usize) -> Option<(usize, bool)> {
        let copies = self.plan.copies.iter().enumerate().filter(|(_, c)| c.group == group);
        let last = copies.clone().rfind(|(_, c)| c.extra.is_none()).map(|(ix, _)| (ix, true));
        last.or_else(|| copies.clone().next().map(|(ix, _)| (ix, false)))
    }

    /// The art versions (front, back) each copy of a line prints, by number.
    pub fn line_arts(&self, group: usize, line: usize) -> Vec<(Option<u32>, Option<u32>)> {
        let number = |card: usize, side: usize, art: &Option<String>| {
            let versions = self.plan.cards[card].versions.get(side)?;
            versions.iter().find(|v| Some(&v.path) == art.as_ref()).map(|v| v.number)
        };
        // Each copy's place in the line, and its front's and back's numbers.
        type Placed = (usize, (Option<u32>, Option<u32>));
        let mut arts: Vec<Placed> = self
            .plan
            .copies
            .iter()
            .filter(|c| c.line.0 == group && c.line.1 == line)
            .map(|c| {
                let front = c.arts.first().and_then(|art| number(c.card, 0, art));
                let back = c.arts.get(1).and_then(|art| number(c.card, 1, art));
                (c.line.2, (front, back))
            })
            .collect();
        arts.sort_by_key(|(k, _)| *k);
        arts.into_iter().map(|(_, arts)| arts).collect()
    }
}

/// What the card picker is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardPick {
    /// Put the chosen card in this copy's place.
    Replace(CopyRef),
    /// Add the chosen card to this group.
    Add(usize),
}

impl CardTab {
    /// Whether the tab is on a print run or booster file.
    pub fn is_run(&self) -> bool {
        print_run::is_print_file(&self.path)
    }

    /// The set the file belongs to.
    pub(super) fn run_root(&self) -> std::path::PathBuf {
        print_run::root_of(&self.path)
    }

    /// Reads the run again from `text` and the card files, in the
    /// background ([`super::run_read`]): the tab shows the last state
    /// until then. A text that isn't TOML says so at once and keeps the
    /// last state.
    pub(super) fn parse_run(&mut self, text: &str, cx: &mut Context<Self>) {
        if let Err(err) = Run::parse(text) {
            self.run_reads.cancel();
            self.parse_error = Some(err);
            return;
        }
        if let Some(read) = self.run_reads.ask(text.to_string()) {
            self.start_run_read(read, cx);
        }
    }

    fn start_run_read(&mut self, (id, text): (u64, String), cx: &mut Context<Self>) {
        let path = self.path.clone();
        let task = cx.background_spawn(async move { RunState::read(&path, &text) });
        cx.spawn(async move |this, cx| {
            let state = task.await;
            this.update(cx, |this, cx| this.run_read_done(id, state, cx)).ok();
        })
        .detach();
    }

    /// Takes in read `id` if nothing was asked since, and starts the next.
    fn run_read_done(&mut self, id: u64, state: Result<RunState, String>, cx: &mut Context<Self>) {
        let (current, next) = self.run_reads.done(id);
        if current {
            self.take_run(id, state);
            cx.notify();
        }
        if let Some(next) = next {
            self.start_run_read(next, cx);
        }
    }

    fn take_run(&mut self, id: u64, state: Result<RunState, String>) {
        match state {
            Ok(state) => {
                self.run = Some(state);
                self.parse_error = None;
                self.run_reads.show(id);
            }
            Err(err) => self.parse_error = Some(err),
        }
    }

    /// The run as the text is now, for an edit that goes by its copies or
    /// numbers: read on the spot if the state shown is of an older text
    /// (an edit right after another, its read not back yet).
    pub(super) fn current_run(&mut self, cx: &mut Context<Self>) -> Option<&RunState> {
        if !self.run_reads.fresh() {
            let id = self.run_reads.cancel();
            let text = self.shown_text(cx);
            let state = RunState::read(&self.path, &text);
            self.take_run(id, state);
        }
        self.run.as_ref()
    }

    /// Whether the state shown is of the tab's text: no read is waiting.
    pub(super) fn run_fresh(&self) -> bool {
        self.run_reads.fresh()
    }

    /// What the List, Preview and configuration page say before the run
    /// was ever read.
    pub(super) fn run_missing_note(&self) -> &'static str {
        if self.run_reads.pending() {
            "Working out what this file prints…"
        } else {
            "This run's TOML doesn't parse yet; switch to TOML in the toolbar to fix it."
        }
    }

    /// Changes the whole text at once (one save, one undo step).
    pub(super) fn change_text(
        &mut self,
        change: impl FnOnce(&str) -> Result<String, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = self.shown_text(cx);
        match change(&text) {
            Ok(new) if new != text => self.set_text(&new, window, cx),
            Ok(_) => cx.notify(),
            Err(err) => {
                self.parse_error = Some(err);
                cx.notify();
            }
        }
    }

    /// Generate / Regenerate: the generated print made afresh from the
    /// recipe; asks first when that discards hand edits.
    pub(super) fn generate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.generate_then(false, window, cx);
    }

    /// Generate; `close`: then leave the configuration page for the print.
    pub(super) fn generate_then(&mut self, close: bool, window: &mut Window, cx: &mut Context<Self>) {
        let edited = self.current_run(cx).and_then(|s| s.run.generated.as_ref()).is_some_and(|g| g.edited);
        if !edited {
            self.generate_now(close, window, cx);
            return;
        }
        let answer = window.prompt(
            PromptLevel::Warning,
            "Regenerate and discard your edits?",
            Some("The generated print was changed by hand (cards replaced, moved or removed). Regenerating makes it afresh from the recipe (and, for boosters, the print runs as they are now) and loses those changes; the file's history keeps the old version."),
            &["Regenerate", "Cancel"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if answer.await.ok() == Some(0) {
                this.update_in(cx, |this, window, cx| this.generate_now(close, window, cx)).ok();
            }
        })
        .detach();
    }

    /// Size runs for `n`: says what it changes (the runs, and the boosters
    /// collated afresh, hand edits lost), then asks the workspace to do it.
    pub(super) fn ask_size_runs(&mut self, n: u32, window: &mut Window, cx: &mut Context<Self>) {
        let edited = self.current_run(cx).and_then(|s| s.run.generated.as_ref()).is_some_and(|g| g.edited);
        let detail = format!(
            "Makes or changes this file's print runs so they fill exactly {n} boosters, with real sheet ratios \
             (a rare sheet's rares twice as often as its mythics; commons A and B alike), adds runs for slots \
             that have none, then collates the boosters from them.{}",
            if edited {
                "\n\nThe boosters were changed by hand: collating them afresh loses those changes."
            } else {
                ""
            }
        );
        let answer = window.prompt(
            PromptLevel::Info,
            &format!("Size the print runs for {n} boosters?"),
            Some(&detail),
            &["Size Runs", "Cancel"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if answer.await.ok() == Some(0) {
                this.update(cx, |_, cx| cx.emit(CardCommand::SizeRuns(n))).ok();
            }
        })
        .detach();
    }

    fn generate_now(&mut self, close: bool, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.run_root();
        let mut notes = Vec::new();
        self.change_text(
            |text| {
                let (text, n) = print_run::generate::generate_text(&root, text)?;
                notes = n;
                Ok(text)
            },
            window,
            cx,
        );
        self.run_notes = notes;
        if close && self.parse_error.is_none() {
            self.close_config(window, cx);
        }
        cx.notify();
    }

    /// Changes the generated print by hand (marking it edited).
    pub(super) fn edit_generated(
        &mut self,
        change: impl FnOnce(&mut Generated),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change_text(|text| print_run::edit::edit_generated(text, change), window, cx);
    }

    /// Changes copy `copy` (an index into the plan's copies), split out of
    /// its line first: `change` gets the single line.
    pub(super) fn edit_copy(
        &mut self,
        copy: usize,
        change: impl FnOnce(&mut print_run::CopyLine),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = self.current_run(cx) else { return };
        let Some(at) = state.copy_ref(copy) else { return };
        let arts = state.line_arts(at.group, at.line);
        self.edit_generated(
            |g| {
                if let Some(line) = hand::single(g, at, &arts) {
                    change(&mut g.groups[at.group].cards[line]);
                }
            },
            window,
            cx,
        );
    }

    pub(super) fn remove_copy(&mut self, copy: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = self.current_run(cx).and_then(|s| s.copy_ref(copy)) else { return };
        self.edit_generated(|g| hand::remove(g, at), window, cx);
    }

    /// Moves copy `from` before (or `after`) copy `to`, between groups too.
    pub(super) fn move_copy(
        &mut self,
        from: usize,
        to: usize,
        after: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = self.current_run(cx) else { return };
        let (Some(from), Some(to)) = (state.copy_ref(from), state.copy_ref(to)) else { return };
        let (from_arts, to_arts) = (state.line_arts(from.group, from.line), state.line_arts(to.group, to.line));
        self.edit_generated(|g| _ = hand::move_copy(g, from, &from_arts, to, &to_arts, after), window, cx);
    }

    /// Moves copy `from` to the end of group `group`, before its extras.
    pub(super) fn move_copy_to_end(&mut self, from: usize, group: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.current_run(cx) else { return };
        let Some(from) = state.copy_ref(from) else { return };
        let arts = state.line_arts(from.group, from.line);
        self.edit_generated(|g| _ = hand::move_copy_to_end(g, from, &arts, group), window, cx);
    }

    /// The card picker's choice: replace a copy, or add one to a group.
    pub fn pick_card(&mut self, pick: CardPick, card: &str, window: &mut Window, cx: &mut Context<Self>) {
        match pick {
            CardPick::Replace(at) => {
                let Some(state) = self.current_run(cx) else { return };
                let arts = state.line_arts(at.group, at.line);
                let card = card.to_string();
                self.edit_generated(
                    |g| {
                        if let Some(line) = hand::single(g, at, &arts) {
                            let line = &mut g.groups[at.group].cards[line];
                            line.card = card;
                            line.art = None;
                            line.back_art = None;
                        }
                    },
                    window,
                    cx,
                );
            }
            CardPick::Add(group) => self.edit_generated(|g| hand::add(g, group, card), window, cx),
        }
    }

    /// Asks the workspace for a card to replace copy `copy` with.
    pub(super) fn ask_replacement(&mut self, copy: usize, cx: &mut Context<Self>) {
        if let Some(at) = self.current_run(cx).and_then(|s| s.copy_ref(copy)) {
            cx.emit(CardCommand::PickCard(CardPick::Replace(at)));
        }
    }

    /// Takes cards with no file out of the generated print.
    pub(super) fn remove_missing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.current_run(cx) else { return };
        let names = state.names.clone();
        self.edit_generated(
            |g| {
                for group in &mut g.groups {
                    group.cards.retain(|line| names.contains(&line.card));
                }
            },
            window,
            cx,
        );
    }
}
