use super::{DraftEvent, DraftView, Workspace, draft_view, draft_window};
use crate::draft_view::TAB_FILE;
use crate::workspace::session::Session;
use crate::workspace::set_views_tests::{open_on, set_folder};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AnyWindowHandle, Entity, Focusable as _, TestAppContext, VisualTestContext, px, size};

fn open(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> (AnyWindowHandle, Entity<DraftView>) {
    workspace.update_in(cx, |this, window, cx| {
        this.open_drafts(window, cx);
        let root = this.root(cx);
        (draft_window(&root, cx).unwrap(), draft_view(&root, cx).unwrap())
    })
}

#[gpui_kit::test]
fn every_entry_point_reuses_the_focused_window_and_leaves_the_editor_alone(cx: &mut TestAppContext) {
    let dir = set_folder("name = \"Test\"\n", &[]);
    let (workspace, cx) = open_on(dir.path(), cx);
    cx.update(|_, cx| crate::workspace::bind_keys(cx));
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let path = root.join(TAB_FILE);
    workspace.update_in(cx, |this, window, cx| {
        this.open_overview(window, cx);
        this.open_path(path.clone(), window, cx);
    });
    let (handle, view) = open(&workspace, cx);
    workspace.update_in(cx, |this, window, cx| {
        this.open_in_new_tab(path.clone(), window, cx);
        this.open_path_in_split(path.clone(), window, cx);
        this.simulate_draft(&root.join("print runs/test.toml"), window, cx);
        this.simulate_draft(&root.join("boosters/test.toml"), window, cx);
        assert_eq!(this.panes.len(), 1);
        assert_eq!(this.all_items().count(), 1);
        assert_eq!(this.active_path(cx), Some(root.join(crate::set_overview::TAB_FILE)));
        assert_eq!(cx.windows().len(), 2);
        assert_eq!(draft_view(&root, cx).unwrap(), view);
        assert_eq!(draft_window(dir.path(), cx), Some(handle));
    });
    assert!(!path.exists());
    let mut sim = VisualTestContext::from_window(handle, cx);
    let restored_size = size(px(1200.), px(750.));
    sim.simulate_resize(restored_size);
    cx.run_until_parked();
    sim.update(|window, cx| {
        window.render_frame(cx);
        assert!(view.read(cx).focus_handle(cx).is_focused(window));
    });
    let fullscreen_key = if cfg!(target_os = "macos") { "ctrl-cmd-f" } else { "f11" };
    sim.simulate_keystrokes(fullscreen_key);
    assert!(sim.update(|window, _| window.is_fullscreen()));
    let weak = view.downgrade();
    drop(view);
    sim.simulate_keystrokes("secondary-w");
    cx.run_until_parked();
    assert!(cx.update(|_, cx| draft_window(&root, cx)).is_none());
    assert!(weak.upgrade().is_none(), "the closed window must release its bot job");
    assert!(root.join(".mtg/draft-window.toml").is_file());
    let (next, _) = open(&workspace, cx);
    assert_ne!(next, handle);
    assert!(!next.update(cx, |_, window, _| window.is_fullscreen()).unwrap());
    assert_eq!(next.update(cx, |_, window, _| window.viewport_size()).unwrap(), restored_size);
}

#[gpui_kit::test]
fn the_editor_watcher_updates_the_separate_view_and_window_title(cx: &mut TestAppContext) {
    let dir = set_folder("name = \"Test\"\n", &[]);
    let (workspace, cx) = open_on(dir.path(), cx);
    let (handle, view) = open(&workspace, cx);
    let notified = std::rc::Rc::new(std::cell::Cell::new(false));
    let _observe = cx.update(|_, cx| {
        let notified = notified.clone();
        cx.observe(&view, move |_, _| notified.set(true))
    });
    workspace.update_in(cx, |this, window, cx| {
        let path = this.root(cx).join("set.toml");
        std::fs::write(&path, "name = \"Renamed\"\n").unwrap();
        this.files_changed([path].into(), window, cx);
    });
    cx.run_until_parked();
    assert!(notified.get());
    let mut sim = VisualTestContext::from_window(handle, cx);
    assert_eq!(sim.window_title().as_deref(), Some("Draft Simulator — Renamed"));
}

#[gpui_kit::test]
fn legacy_draft_tabs_migrate_to_one_window_not_empty_panes(cx: &mut TestAppContext) {
    let dir = set_folder("name = \"Test\"\n", &[]);
    let state = dir.path().join(".mtg");
    std::fs::create_dir(&state).unwrap();
    std::fs::write(state.join("session.toml"), format!("tabs = [\"{TAB_FILE}\", \"{TAB_FILE}\"]\n")).unwrap();
    let (workspace, cx) = open_on(dir.path(), cx);
    workspace.read_with(cx, |this, cx| {
        assert_eq!(this.all_items().count(), 0);
        assert_eq!(this.panes.len(), 1);
        assert!(draft_window(&this.root(cx), cx).is_some());
        assert_eq!(cx.windows().len(), 2);
    });
    assert!(Session::load(dir.path()).panes.is_empty());
}

#[gpui_kit::test]
fn draft_events_open_a_card_and_record_a_save_without_the_watcher(cx: &mut TestAppContext) {
    let dir = set_folder("name = \"Test\"\n", &[("alpha", "name = \"Alpha\"\n")]);
    let (workspace, cx) = open_on(dir.path(), cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let (_, view) = open(&workspace, cx);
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

#[gpui_kit::test]
fn events_follow_the_set_not_the_editor_that_first_opened_it(cx: &mut TestAppContext) {
    let a = set_folder("name = \"A\"\n", &[("alpha", "name = \"Alpha\"\n")]);
    let b = set_folder("name = \"B\"\n", &[]);
    let (first, cx) = open_on(a.path(), cx);
    let root = first.read_with(cx, |this, cx| this.root(cx));
    let (handle, view) = open(&first, cx);
    let mut same_app = TestAppContext::clone(cx);
    let (second, other) = open_on(a.path(), &mut same_app);
    assert_eq!(open(&second, other).0, handle);
    first.update_in(cx, |this, window, cx| {
        this.open_project(b.path().to_path_buf(), window, cx);
        this._watcher = None;
        this._watch_task = None;
    });
    let (other_handle, _) = open(&first, cx);
    assert_ne!(other_handle, handle);
    let card = root.join("card/alpha.toml");
    view.update(cx, |_, cx| cx.emit(DraftEvent::Open(card.clone())));
    cx.run_until_parked();
    assert_eq!(first.read_with(cx, |this, cx| this.active_path(cx)), None);
    assert_eq!(second.read_with(cx, |this, cx| this.active_path(cx)), Some(card));
    other.update(|window, _| window.remove_window());
    cx.run_until_parked();
    assert!(cx.update(|_, cx| draft_window(&root, cx)).is_none());
    assert_eq!(cx.update(|_, cx| draft_window(b.path(), cx)), Some(other_handle));
}

#[gpui_kit::test]
fn switching_the_last_editor_closes_the_old_simulator(cx: &mut TestAppContext) {
    let a = set_folder("name = \"A\"\n", &[]);
    let b = set_folder("name = \"B\"\n", &[]);
    let (workspace, cx) = open_on(a.path(), cx);
    let (_, view) = open(&workspace, cx);
    workspace.update_in(cx, |this, window, cx| {
        this.switch_to(b.path().to_path_buf(), window, cx);
        this._watcher = None;
        this._watch_task = None;
    });
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 1);
    assert!(cx.update(|_, cx| draft_window(a.path(), cx)).is_none());
    view.update(cx, |_, cx| cx.emit(DraftEvent::Open(a.path().join("card/alpha.toml"))));
    cx.run_until_parked();
    assert_eq!(workspace.read_with(cx, |this, cx| this.active_path(cx)), None);
}
