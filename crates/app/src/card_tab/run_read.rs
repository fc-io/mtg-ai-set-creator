//! Reading a print run or booster tab's file against its set
//! ([`super::run_state::RunState::read`]) off the main thread. Reads
//! every card file and its art, so it runs in the background, one read at
//! a time; the tab keeps showing the last state until it's done. Asks
//! while one runs are coalesced: when it ends, one more read starts with
//! the latest text asked for, and a read's result is shown only if
//! nothing was asked after it ([`RunReads`]).

/// The tab's reads of its file: which is running, which waits, and
/// whether the state shown is of the latest text asked for. Each ask
/// gets the next number.
#[derive(Debug, Default)]
pub(super) struct RunReads {
    /// The latest read asked for.
    latest: u64,
    /// The read whose state is shown (0: none yet).
    shown: u64,
    /// Whether a read is running: at most one is.
    running: bool,
    /// The latest text asked for while a read was running, read after it.
    queued: Option<String>,
}

impl RunReads {
    /// Asks for `text` to be read: the read to start now (its number and
    /// text), or `None` while one is running, after which the latest text
    /// asked for is read.
    pub fn ask(&mut self, text: String) -> Option<(u64, String)> {
        self.latest += 1;
        if self.running {
            self.queued = Some(text);
            return None;
        }
        self.running = true;
        Some((self.latest, text))
    }

    /// Drops what was asked so far: a read running is still let finish,
    /// but its result isn't shown (the text no longer parses, or it is read
    /// on the spot). The number of a read made on the spot.
    pub fn cancel(&mut self) -> u64 {
        self.latest += 1;
        self.queued = None;
        self.latest
    }

    /// Read `id` has finished: whether its result is the latest asked for
    /// (to be shown), and the read to start next, if one was asked for
    /// meanwhile.
    pub fn done(&mut self, id: u64) -> (bool, Option<(u64, String)>) {
        self.running = false;
        let current = id == self.latest;
        let next = self.queued.take().map(|text| {
            self.running = true;
            (self.latest, text)
        });
        (current, next)
    }

    /// The state of read `id` is shown.
    pub fn show(&mut self, id: u64) {
        self.shown = id;
    }

    /// Whether the state shown is of the latest text asked for.
    pub fn fresh(&self) -> bool {
        self.shown == self.latest
    }

    /// Whether a read is running or waiting.
    pub fn pending(&self) -> bool {
        self.running || self.queued.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::RunReads;

    #[test]
    fn asks_while_a_read_runs_make_one_more_read_of_the_latest_text() {
        let mut reads = RunReads::default();
        assert!(!reads.pending() && reads.fresh());
        let (first, text) = reads.ask("a".into()).unwrap();
        assert_eq!(text, "a");
        assert!(reads.pending() && !reads.fresh());
        // Three edits while it runs: none starts a read.
        assert_eq!(reads.ask("b".into()), None);
        assert_eq!(reads.ask("c".into()), None);
        assert_eq!(reads.ask("d".into()), None);
        // The first is out of date: not shown; the latest text is read next.
        let (current, next) = reads.done(first);
        assert!(!current);
        let (second, text) = next.unwrap();
        assert_eq!(text, "d");
        assert!(reads.pending());
        let (current, next) = reads.done(second);
        assert!(current && next.is_none());
        reads.show(second);
        assert!(reads.fresh() && !reads.pending());
        // A read with nothing asked meanwhile is shown at once.
        let (third, _) = reads.ask("e".into()).unwrap();
        assert_eq!(reads.done(third), (true, None));
    }

    #[test]
    fn a_cancelled_read_is_not_shown() {
        let mut reads = RunReads::default();
        let (first, _) = reads.ask("a".into()).unwrap();
        assert_eq!(reads.ask("b".into()), None);
        // The text stopped parsing, or was read on the spot.
        let here = reads.cancel();
        reads.show(here);
        assert!(reads.fresh());
        // The running read finishes: not shown, and nothing waits.
        assert_eq!(reads.done(first), (false, None));
        assert!(reads.fresh() && !reads.pending());
        // Asking again after a cancel reads again.
        let (next, text) = reads.ask("c".into()).unwrap();
        assert_eq!(text, "c");
        assert!(!reads.fresh());
        assert_eq!(reads.done(next), (true, None));
    }
}

#[cfg(test)]
mod tab_tests {
    use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext};

    use super::super::CardTab;

    /// A print run listing `cards`, generated, in a set with cards a, b, c.
    fn run_text(root: &std::path::Path, cards: &str) -> String {
        let recipe = format!("kind = \"print-run\"\n[sheet]\norder = \"list\"\ncards = [{cards}]\n");
        card::print_run::generate::generate_text(root, &recipe).unwrap().0
    }

    fn run_tab(cx: &mut TestAppContext) -> (Entity<CardTab>, &mut VisualTestContext, tempfile::TempDir) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::init(cx);
        });
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        std::fs::write(root.join("set.toml"), "name = \"Test\"\ncode = \"TST\"\n").unwrap();
        std::fs::create_dir_all(root.join("card")).unwrap();
        std::fs::create_dir_all(root.join("print runs")).unwrap();
        for name in ["a", "b", "c"] {
            let card = format!("name = \"Card {name}\"\ntype_line = \"Instant\"\nrarity = \"common\"\n");
            std::fs::write(root.join(format!("card/{name}.toml")), card).unwrap();
        }
        let path = root.join("print runs/sheet.toml");
        std::fs::write(&path, run_text(&root, "\"a\", \"b\", \"c\"")).unwrap();
        let mut tab = None;
        let window = cx.add_window(|window, cx| {
            let project = cx.new(|_| crate::project::Project::open(root));
            let view = cx.new(|cx| CardTab::open(path, project, window, cx));
            tab = Some(view.clone());
            gpui_kit::base::Root::new(view, window, cx)
        });
        let cx = VisualTestContext::from_window(window.into(), cx).into_mut();
        (tab.unwrap(), cx, dir)
    }

    /// The cards the tab's state prints, in order.
    fn printed(tab: &Entity<CardTab>, cx: &mut VisualTestContext) -> Vec<String> {
        tab.read_with(cx, |tab, _| {
            let plan = &tab.run.as_ref().unwrap().plan;
            plan.copies.iter().map(|copy| plan.cards[copy.card].name.clone()).collect()
        })
    }

    #[gpui_kit::test]
    fn the_run_is_read_in_the_background_and_the_latest_text_wins(cx: &mut TestAppContext) {
        let (tab, cx, dir) = run_tab(cx);
        // Not read yet: the tab says it's working on it.
        assert!(tab.read_with(cx, |tab, _| tab.run.is_none()));
        assert!(tab.read_with(cx, |tab, _| tab.run_missing_note()).starts_with("Working out"));
        cx.run_until_parked();
        assert_eq!(printed(&tab, cx), ["a", "b", "c"]);
        assert!(tab.read_with(cx, |tab, _| tab.run_fresh()));

        // Two edits at once: the last state stays until the read of the
        // latest text is back.
        let (ba, cab) = (run_text(dir.path(), "\"b\", \"a\""), run_text(dir.path(), "\"c\", \"a\", \"b\""));
        tab.update_in(cx, |tab, window, cx| {
            tab.set_text(&ba, window, cx);
            tab.set_text(&cab, window, cx);
        });
        assert_eq!(printed(&tab, cx), ["a", "b", "c"]);
        assert!(!tab.read_with(cx, |tab, _| tab.run_fresh()));
        cx.run_until_parked();
        assert_eq!(printed(&tab, cx), ["c", "a", "b"]);
        assert!(tab.read_with(cx, |tab, _| tab.run_fresh() && !tab.run_reads.pending()));

        // An edit by copy right after another goes by the text as it is
        // now: copy 2 of `b`, `a` is the a on its second line, where in
        // `3 a` it was the second a on the first.
        let three_a = card::print_run::edit::edit_generated(&ba, |g| {
            g.groups[0].cards = vec![card::print_run::CopyLine::new("a").times(3)];
        })
        .unwrap();
        tab.update_in(cx, |tab, window, cx| tab.set_text(&three_a, window, cx));
        cx.run_until_parked();
        assert_eq!(printed(&tab, cx), ["a", "a", "a"]);
        tab.update_in(cx, |tab, window, cx| {
            tab.set_text(&ba, window, cx);
            tab.remove_copy(1, window, cx);
        });
        cx.run_until_parked();
        assert_eq!(printed(&tab, cx), ["b"]);
        // A text that isn't TOML says so at once and keeps the state.
        tab.update_in(cx, |tab, window, cx| tab.set_text("kind = ", window, cx));
        assert!(tab.read_with(cx, |tab, _| tab.parse_error().is_some()));
        cx.run_until_parked();
        assert_eq!(printed(&tab, cx), ["b"]);
    }
}
