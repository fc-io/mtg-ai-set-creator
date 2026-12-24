//! The set's Drafts tab ([`crate::draft_view`]). One tab across panes so
//! two independent simulations can't overwrite the same saved draft.

use std::path::Path;

use card::print_run::{self, Folder};
use gpui_kit::*;

use super::{TabItem, Workspace};
use crate::draft_view::{DraftEvent, DraftView, TAB_FILE};

impl Workspace {
    pub(super) fn open_drafts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_path(self.root(cx).join(TAB_FILE), window, cx);
    }

    /// Simulate Draft in a print run or booster file. Setup reads the
    /// files on disk, including edits to the runs a booster file uses.
    pub(super) fn simulate_draft(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = print_run::folder_of(path) else { return };
        self.write_all(cx);
        self.open_drafts(window, cx);
        if let Some(TabItem::Drafts(view)) = self.active_item() {
            view.update(cx, |view, cx| view.setup(print_run::stem_of(path), folder == Folder::Boosters, cx));
        }
    }

    /// Split and background opens fall back to showing the existing tab.
    pub(super) fn new_drafts(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<TabItem> {
        if self.all_items().any(|item| matches!(item, TabItem::Drafts(_))) {
            return None;
        }
        let root = self.root(cx);
        let view = cx.new(|cx| DraftView::new(root, cx));
        self._subscriptions.push(cx.subscribe_in(
            &view,
            window,
            |this, _, event: &DraftEvent, window, cx| match event {
                DraftEvent::Open(path) => this.open_path(path.clone(), window, cx),
                DraftEvent::Changed(file) => {
                    // Coalesce picks like other autosaves; this also schedules GitHub sync.
                    let root = this.root(cx);
                    this.schedule_history_commit(&[root.join(file)], &root, cx);
                }
            },
        ));
        Some(TabItem::Drafts(view))
    }
}

#[cfg(test)]
mod tests {
    use super::{DraftEvent, TAB_FILE, TabItem};
    use crate::workspace::pane_group::SplitDirection;
    use crate::workspace::set_views_tests::{open_on, set_folder};

    #[gpui_kit::test]
    fn drafts_has_one_writer_across_opens_splits_and_session_restore(cx: &mut gpui_kit::TestAppContext) {
        let dir = set_folder("name = \"Test\"\n", &[]);
        let (workspace, cx) = open_on(dir.path(), cx);
        let root = workspace.read_with(cx, |this, cx| this.root(cx));
        let path = root.join(TAB_FILE);
        workspace.update_in(cx, |this, window, cx| {
            this.open_path(path.clone(), window, cx);
            this.open_in_new_tab(path.clone(), window, cx);
            this.open_path_in_split(path.clone(), window, cx);
            this.split(SplitDirection::Right, window, cx);
            this.open_drafts(window, cx);
            assert_eq!(this.active_path(cx).as_ref(), Some(&path));
            assert_eq!(this.all_items().filter(|tab| matches!(tab, TabItem::Drafts(_))).count(), 1);
        });
        assert!(!path.exists());
        let (again, cx) = open_on(&root, cx);
        assert_eq!(again.read_with(cx, |this, cx| this.active_path(cx)), Some(path));
    }

    #[gpui_kit::test]
    fn draft_events_open_a_card_and_record_a_save_without_the_watcher(cx: &mut gpui_kit::TestAppContext) {
        let dir = set_folder("name = \"Test\"\n", &[("alpha", "name = \"Alpha\"\n")]);
        let (workspace, cx) = open_on(dir.path(), cx);
        let root = workspace.read_with(cx, |this, cx| this.root(cx));
        let view = workspace.update_in(cx, |this, window, cx| {
            this.open_drafts(window, cx);
            let Some(TabItem::Drafts(view)) = this.active_item() else { panic!("expected Drafts") };
            view.clone()
        });
        let file = "drafts/test.json";
        std::fs::create_dir_all(root.join("drafts")).unwrap();
        std::fs::write(root.join(file), "{}\n").unwrap();
        view.update(cx, |_, cx| cx.emit(DraftEvent::Changed(file.into())));
        cx.run_until_parked();
        cx.executor().advance_clock(card::history::IDLE_DELAY);
        cx.run_until_parked();
        workspace.read_with(cx, |this, _| {
            let history = this.history.as_ref().unwrap().lock().unwrap();
            assert_eq!(history.file_log(file, 0, 1).unwrap().len(), 1);
        });
        let card = root.join("card/alpha.toml");
        view.update(cx, |_, cx| cx.emit(DraftEvent::Open(card.clone())));
        cx.run_until_parked();
        assert_eq!(workspace.read_with(cx, |this, cx| this.active_path(cx)), Some(card));
    }
}
