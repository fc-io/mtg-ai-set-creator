use super::limited::shown;
use super::{Mode, PlayMode, Workspace, play_mode};
use crate::draft_view::{DraftView, EditorTask, TAB_FILE};
use crate::workspace::TabItem;
use crate::workspace::games::LimitedEvent;
use crate::workspace::session::Session;
use crate::workspace::set_views_tests::{open_on, set_folder};
use crate::workspace::switcher;
use card::history::{History, IDLE_DELAY};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AnyWindowHandle, Entity, Focusable as _, TestAppContext, VisualTestContext, px, size};
use std::cell::RefCell;
use std::path::{Path, PathBuf};

mod chats;
mod watching;

thread_local! {
    /// The Play library a test gives Play Mode: none unless it sets one.
    pub(super) static LIBRARY: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// A Play library for this test, gone with the folder returned.
pub(in crate::workspace) fn library() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    LIBRARY.with(|library| *library.borrow_mut() = Some(dir.path().join("play")));
    dir
}

/// Play Mode ▸ Constructed in the editor's menu.
fn open(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> (AnyWindowHandle, Entity<PlayMode>) {
    workspace.update_in(cx, |this, window, cx| {
        this.open_drafts_in(Mode::Constructed, window, cx);
        play_mode(cx).unwrap()
    })
}

/// Play Mode ▸ Limited in the editor's menu; what shows then.
fn limited(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> (AnyWindowHandle, Entity<Workspace>) {
    workspace.update_in(cx, |this, window, cx| this.open_drafts_in(Mode::Limited, window, cx));
    cx.run_until_parked();
    cx.update(|_, cx| shown(cx)).expect("Limited's workspace")
}

fn add(handle: AnyWindowHandle, view: &Entity<Workspace>, root: &Path, cx: &mut VisualTestContext) {
    let added = handle.update(cx, |_, window, cx| view.update(cx, |this, cx| this.add_limited_set(root, window, cx)));
    added.unwrap().unwrap();
    cx.run_until_parked();
}

/// As a tab of Limited does when it wrote `file` of the set at `root`.
fn wrote(view: &Entity<Workspace>, root: &Path, file: &str, cx: &mut VisualTestContext) {
    view.update(cx, |_, cx| cx.emit(LimitedEvent::Changed(root.to_path_buf(), file.into())));
}

fn play_window(cx: &mut VisualTestContext) -> Option<AnyWindowHandle> {
    cx.update(|_, cx| play_mode(cx)).map(|(handle, _)| handle)
}

/// The Draft Lobby or event in Limited's active tab, and its set.
fn active_page(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> (PathBuf, Entity<DraftView>) {
    view.read_with(cx, |this, cx| match this.active_item() {
        Some(TabItem::Limited(page)) => {
            let page = page.read(cx);
            (page.root().to_path_buf(), page.view().expect("something to show").clone())
        }
        _ => panic!("no page of Limited's"),
    })
}

/// Lets the commit timers run out, twice: Play Mode's, then an editor's.
fn settle(cx: &mut VisualTestContext) {
    for _ in 0..2 {
        cx.run_until_parked();
        cx.executor().advance_clock(IDLE_DELAY);
        cx.run_until_parked();
    }
}

/// Lets one commit timer run out.
fn tick(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.executor().advance_clock(IDLE_DELAY);
    cx.run_until_parked();
}

fn commits(root: &Path, file: &str) -> usize {
    History::open(root).unwrap().file_log(file, 0, 10).unwrap().len()
}

fn write_draft(root: &Path, file: &str) {
    std::fs::create_dir_all(root.join("drafts")).unwrap();
    std::fs::write(root.join(file), "{}\n").unwrap();
}

#[gpui_kit::test]
fn every_entry_point_reuses_the_one_window_and_leaves_the_editor_alone(cx: &mut TestAppContext) {
    let dir = set_folder("name = \"Test\"\n", &[]);
    let (workspace, cx) = open_on(dir.path(), cx);
    cx.update(|_, cx| crate::workspace::bind_keys(cx));
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let path = root.join(TAB_FILE);
    workspace.update_in(cx, |this, window, cx| {
        this.open_overview(window, cx);
        this.open_path(path.clone(), window, cx);
    });
    let (handle, view) = limited(&workspace, cx);
    workspace.update_in(cx, |this, window, cx| {
        this.open_in_new_tab(path.clone(), window, cx);
        this.open_path_in_split(path.clone(), window, cx);
        this.simulate_draft(&root.join("print runs/test.toml"), window, cx);
        this.simulate_draft(&root.join("boosters/test.toml"), window, cx);
    });
    cx.run_until_parked();
    workspace.read_with(cx, |this, cx| {
        assert_eq!(this.panes.len(), 1);
        assert_eq!(this.all_items().count(), 1);
        assert_eq!(this.active_path(cx), Some(root.join(crate::set_overview::TAB_FILE)));
        assert_eq!(cx.windows().len(), 2);
        assert_eq!(shown(cx), Some((handle, view.clone())));
    });
    // The set's one lobby, whichever way it was asked for.
    assert_eq!(view.read_with(cx, |this, _| this.all_items().count()), 1);
    assert_eq!(active_page(&view, cx).0, root);
    assert!(!path.exists());
    let mut sim = VisualTestContext::from_window(handle, cx);
    assert_eq!(sim.window_title().as_deref(), Some("Play Mode"));
    let restored_size = size(px(1200.), px(750.));
    sim.simulate_resize(restored_size);
    cx.run_until_parked();
    sim.update(|window, cx| {
        window.render_frame(cx);
        assert!(view.read(cx).focus_handle(cx).contains_focused(window, cx));
    });
    let fullscreen_key = if cfg!(target_os = "macos") { "ctrl-cmd-f" } else { "f11" };
    sim.simulate_keystrokes(fullscreen_key);
    assert!(sim.update(|window, _| window.is_fullscreen()));
    sim.simulate_keystrokes(fullscreen_key);
    let weak = view.downgrade();
    drop(view);
    // The tab command still closes just a tab. The shortcut instead
    // closes Play Mode, even with the lobby open.
    sim.dispatch_action(crate::workspace::CloseActiveTab);
    cx.run_until_parked();
    assert_eq!(play_window(cx), Some(handle));
    assert_eq!(weak.read_with(cx, |this, _| this.all_items().count()).unwrap(), 0);
    limited(&workspace, cx);
    assert_eq!(weak.read_with(cx, |this, _| this.all_items().count()).unwrap(), 1);
    sim.simulate_keystrokes("secondary-w");
    cx.run_until_parked();
    assert!(play_window(cx).is_none());
    assert!(weak.upgrade().is_none(), "the closed window must release its bots' jobs");
    // Its place is the app's, not the set's.
    assert!(!root.join(".mtg/draft-window.toml").exists());
    let (next, _) = open(&workspace, cx);
    assert_ne!(next, handle);
    assert!(!next.update(cx, |_, window, _| window.is_fullscreen()).unwrap());
    assert_eq!(next.update(cx, |_, window, _| window.viewport_size()).unwrap(), restored_size);
    let mut constructed = VisualTestContext::from_window(next, cx);
    constructed.update(|window, cx| window.render_frame(cx));
    constructed.simulate_keystrokes("secondary-w");
    cx.run_until_parked();
    assert!(play_window(cx).is_none());
    workspace.read_with(cx, |editor, cx| {
        assert_eq!(cx.windows().len(), 1);
        assert_eq!(editor.active_path(cx), Some(root.join(crate::set_overview::TAB_FILE)));
    });
}

#[gpui_kit::test]
fn play_mode_opens_with_no_set_then_takes_an_editors(cx: &mut TestAppContext) {
    let _library = library();
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        super::open_play_mode_in(Mode::Limited, cx);
    });
    cx.run_until_parked();
    let (handle, view) = cx.update(|cx| shown(cx)).expect("Limited with no editor at all");
    view.read_with(cx, |view, _| assert!(view.limited_roots().is_empty() && view.all_items().next().is_none()));
    let dir = set_folder("name = \"Test\"\n", &[]);
    let (workspace, cx) = open_on(dir.path(), cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    assert_eq!(limited(&workspace, cx), (handle, view.clone()));
    assert_eq!(view.read_with(cx, |view, _| view.limited_roots()), std::slice::from_ref(&root));
    // Added in the library, and the one to open first next time.
    let play = cx.update(|_, cx| play_mode(cx)).unwrap().1;
    let sets = play.read_with(cx, |play, _| play.library().unwrap().sets().0);
    assert_eq!(sets.limited().map(|set| set.path.clone()), Some(root.clone()));
    assert_eq!(sets.in_limited().map(|set| set.path.clone()).collect::<Vec<_>>(), [root]);
}

#[gpui_kit::test]
fn one_window_serves_two_editors_and_outlives_them(cx: &mut TestAppContext) {
    let a = set_folder("name = \"A\"\n", &[("alpha", "name = \"Alpha\"\n")]);
    let b = set_folder("name = \"B\"\n", &[]);
    let (first, cx) = open_on(a.path(), cx);
    let root = first.read_with(cx, |this, cx| this.root(cx));
    let (handle, view) = limited(&first, cx);
    let play = cx.update(|_, cx| play_mode(cx)).unwrap();
    let mut same_app = TestAppContext::clone(cx);
    let (second, other) = open_on(b.path(), &mut same_app);
    assert_eq!(open(&second, other), play);
    // B's editor asked for Constructed (none without a library): Limited has
    // A's lobby still.
    assert_eq!(active_page(&view, cx).0, root);
    // B's window closes and A's editor switches to B: Play Mode stays.
    other.update(|window, _| window.remove_window());
    cx.run_until_parked();
    first.update_in(cx, |this, window, cx| {
        this.switch_to(b.path().to_path_buf(), window, cx);
        this._watcher = None;
        this._watch_task = None;
    });
    cx.run_until_parked();
    assert_eq!(cx.update(|_, cx| shown(cx)), Some((handle, view.clone())));
    // Edit Card with no editor on A: A opens in an editor, then the card.
    let card = root.join("card/alpha.toml");
    view.update(cx, |_, cx| cx.emit(LimitedEvent::Open(card.clone())));
    cx.run_until_parked();
    let editor = cx.update(|_, cx| switcher::editor_for(&root, None, cx)).expect("an editor on A");
    assert_ne!(editor.1, first);
    assert_eq!(editor.1.read_with(cx, |this, cx| this.active_path(cx)), Some(card));
}

#[gpui_kit::test]
fn a_save_reaches_the_editors_history_and_opens_a_card_there(cx: &mut TestAppContext) {
    let dir = set_folder("name = \"Test\"\n", &[("alpha", "name = \"Alpha\"\n")]);
    let (workspace, cx) = open_on(dir.path(), cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let (_, view) = limited(&workspace, cx);
    let file = "drafts/test.json";
    write_draft(&root, file);
    wrote(&view, &root, file, cx);
    cx.run_until_parked();
    cx.executor().advance_clock(IDLE_DELAY);
    cx.run_until_parked();
    workspace.read_with(cx, |this, _| {
        let history = this.history.as_ref().unwrap().lock().unwrap();
        assert_eq!(history.file_log(file, 0, 1).unwrap().len(), 1);
    });
    let card = root.join("card/alpha.toml");
    view.update(cx, |_, cx| cx.emit(LimitedEvent::Open(card.clone())));
    cx.run_until_parked();
    assert_eq!(workspace.read_with(cx, |this, cx| this.active_path(cx)), Some(card));
}

#[gpui_kit::test]
fn with_no_editor_play_mode_commits_its_own_files_and_nothing_else(cx: &mut TestAppContext) {
    let editor = set_folder("name = \"Editor\"\n", &[]);
    let alone = set_folder("name = \"Alone\"\n", &[("beta", "name = \"Beta\"\n")]);
    let (workspace, cx) = open_on(editor.path(), cx);
    let (handle, view) = limited(&workspace, cx);
    let root = card::platform::canonical_or_same(alone.path());
    add(handle, &view, &root, cx);
    cx.run_until_parked();
    let file = "drafts/pick.json";
    write_draft(&root, file);
    std::fs::write(root.join("card/beta.toml"), "name = \"Beta, edited\"\n").unwrap();
    wrote(&view, &root, file, cx);
    settle(cx);
    assert_eq!(commits(&root, file), 1);
    let waiting = History::open(&root).unwrap().changed_files().unwrap();
    assert!(waiting.contains(&"card/beta.toml".to_owned()), "someone else's edit stays for the editor: {waiting:?}");
    // Play Mode never takes the set's lock.
    assert!(card::set_lock::holder(&root).is_none());
}

#[gpui_kit::test]
fn a_save_waiting_when_an_editor_opens_the_set_is_committed_once_by_it(cx: &mut TestAppContext) {
    let first = set_folder("name = \"First\"\n", &[]);
    let later = set_folder("name = \"Later\"\n", &[]);
    let (workspace, cx) = open_on(first.path(), cx);
    let (handle, view) = limited(&workspace, cx);
    let root = card::platform::canonical_or_same(later.path());
    add(handle, &view, &root, cx);
    let file = "drafts/waiting.json";
    write_draft(&root, file);
    wrote(&view, &root, file, cx);
    cx.run_until_parked();
    // Before Play Mode commits it, an editor opens the set.
    let mut same_app = TestAppContext::clone(cx);
    let (opened, _) = open_on(&root, &mut same_app);
    settle(cx);
    opened.read_with(cx, |this, _| {
        let history = this.history.as_ref().unwrap().lock().unwrap();
        assert_eq!(history.file_log(file, 0, 10).unwrap().len(), 1);
        assert!(history.changed_files().unwrap().is_empty());
    });
}

#[gpui_kit::test]
fn an_editor_closing_commits_what_play_mode_left_with_it(cx: &mut TestAppContext) {
    let dir = set_folder("name = \"Test\"\n", &[]);
    let other = set_folder("name = \"Other\"\n", &[]);
    let (workspace, cx) = open_on(dir.path(), cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let (handle, view) = limited(&workspace, cx);
    let file = "drafts/last-pick.json";
    write_draft(&root, file);
    wrote(&view, &root, file, cx);
    cx.run_until_parked();
    // Another editor stays, as the app would go on.
    let mut same_app = TestAppContext::clone(cx);
    let mut third = TestAppContext::clone(cx);
    cx.update(|window, _| window.remove_window());
    let (_, still) = open_on(other.path(), &mut same_app);
    still.run_until_parked();
    assert_eq!(commits(&root, file), 1, "committed as the editor closed, not lost with it");
    assert_eq!(play_window(still), Some(handle));

    // Play Mode hands a pick to another editor's timer, then closes, and the
    // editor closes before the timer is due: the editor still commits it.
    let later = set_folder("name = \"Later\"\n", &[]);
    let (editor, editor_cx) = open_on(later.path(), &mut third);
    let later_root = editor.read_with(editor_cx, |this, cx| this.root(cx));
    add(handle, &view, &later_root, still);
    let pick = "drafts/handed-over.json";
    write_draft(&later_root, pick);
    wrote(&view, &later_root, pick, still);
    still.run_until_parked();
    assert_eq!(commits(&later_root, pick), 0, "waiting on the editor's timer");
    still.update(|_, cx| handle.update(cx, |_, window, _| window.remove_window())).unwrap();
    still.run_until_parked();
    assert!(play_window(still).is_none());
    editor_cx.update(|window, _| window.remove_window());
    still.run_until_parked();
    assert_eq!(commits(&later_root, pick), 1, "committed by the editor closing after Play Mode");
}

#[gpui_kit::test]
fn the_library_commits_its_own_changes(cx: &mut TestAppContext) {
    let _library = library();
    let dir = set_folder("name = \"Test\"\n", &[]);
    let (workspace, cx) = open_on(dir.path(), cx);
    let (_, view) = open(&workspace, cx);
    let library = cx.update(|_, cx| view.read(cx).library().cloned()).unwrap();
    let stem = library.new_deck(&library.new_collection(&[], None).unwrap().folder, "Burn").unwrap();
    let mut deck = library.deck(&stem).unwrap();
    deck.basics = card::decks::Basics::from_counts([0, 0, 0, 20, 0]);
    library.save_deck(&stem, &deck).unwrap();
    view.update(cx, |play, cx| play.library_changed(cx));
    settle(cx);
    assert!(library.pending().unwrap().is_empty(), "{:?}", library.pending());
    let history = library.collection_history(card::play::split_key(&stem).unwrap().0).unwrap();
    assert_eq!(history.lock().unwrap().file_log("decks/Burn.toml", 0, 10).unwrap().len(), 2);
}

#[gpui_kit::test]
fn legacy_draft_tabs_migrate_to_one_window_not_empty_panes(cx: &mut TestAppContext) {
    let dir = set_folder("name = \"Test\"\n", &[]);
    let state = dir.path().join(".mtg");
    std::fs::create_dir(&state).unwrap();
    std::fs::write(state.join("session.toml"), format!("tabs = [\"{TAB_FILE}\", \"{TAB_FILE}\"]\n")).unwrap();
    let (workspace, cx) = open_on(dir.path(), cx);
    cx.run_until_parked();
    let root = workspace.read_with(cx, |this, cx| {
        assert_eq!(this.all_items().count(), 0);
        assert_eq!(this.panes.len(), 1);
        assert_eq!(cx.windows().len(), 2);
        this.root(cx)
    });
    let (_, view) = cx.update(|_, cx| shown(cx)).expect("Limited, where drafts are now");
    assert_eq!(active_page(&view, cx).0, root);
    assert!(Session::load(dir.path()).panes.is_empty());
}

#[gpui_kit::test]
fn a_game_action_reaches_the_history_as_a_draft_pick_does(cx: &mut TestAppContext) {
    let dir = set_folder("name = \"Test\"\n", &[("alpha", "name = \"Alpha\"\ntype_line = \"Creature\"\n")]);
    let (workspace, cx) = open_on(dir.path(), cx);
    let (handle, view) = limited(&workspace, cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let games = handle.update(cx, |_, window, cx| {
        view.update(cx, |this, cx| {
            this.open_set_lobby(&root, None, window, cx).unwrap();
            this.game_views().next().unwrap()
        })
    });
    let games = games.unwrap();
    let file = games.update(cx, |g, cx| {
        g.start(cx).unwrap();
        crate::game_view::file(&g.current().unwrap().id)
    });
    cx.run_until_parked();
    cx.executor().advance_clock(IDLE_DELAY);
    cx.run_until_parked();
    workspace.read_with(cx, |this, _| {
        let history = this.history.as_ref().unwrap().lock().unwrap();
        assert_eq!(history.file_log(&file, 0, 1).unwrap().len(), 1);
    });
}

#[gpui_kit::test]
fn a_constructed_game_plays_the_librarys_decks_and_is_committed_there(cx: &mut TestAppContext) {
    let _library = library();
    let creature =
        "name = \"Alpha\"\ntype_line = \"Creature\"\nmana_cost = \"{G}\"\npower = \"1\"\ntoughness = \"1\"\n";
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("alpha", creature)]);
    let (workspace, cx) = open_on(dir.path(), cx);
    let (_, view) = open(&workspace, cx);
    let library = cx.update(|_, cx| view.read(cx).library().cloned()).unwrap();
    // The editor's set was registered.
    assert_eq!(library.sets().0.list().len(), 1);
    let collection = library.new_collection(&["TST".to_owned()], None).unwrap().folder;
    for name in ["Ann", "Bo"] {
        let stem = library.new_deck(&collection, name).unwrap();
        let mut deck = library.deck(&stem).unwrap();
        deck.set_count(card::decks::Part::Main, "TST:alpha", 40);
        deck.basics = card::decks::Basics::from_counts([0, 0, 0, 0, 20]);
        library.save_deck_and_commit(&stem, &deck).unwrap();
    }
    let games = view.update(cx, |view, cx| view.open_constructed_games(cx)).unwrap();
    cx.run_until_parked();
    let game = games.update(cx, |games, cx| {
        games.refresh();
        games.start(cx).unwrap();
        games.current().unwrap().clone()
    });
    let decks: Vec<_> = game.players.iter().map(|p| p.saved_deck.as_ref().unwrap().name.clone()).collect();
    assert_eq!(decks, ["Ann", "Bo"]);
    settle(cx);
    let file = format!("games/{}.json", game.id);
    assert!(!library.history().unwrap().file_log(&file, 0, 10).unwrap().is_empty());
    assert!(library.pending().unwrap().is_empty(), "{:?}", library.pending());
    assert!(!dir.path().join("games").exists(), "nothing written in the set");
}

/// What is in Play Mode's window, to call what the watcher and the window
/// would (tests have no watcher).
fn shell(cx: &mut VisualTestContext) -> Entity<PlayMode> {
    cx.update(|_, cx| play_mode(cx)).expect("Play Mode").1
}

#[gpui_kit::test]
fn with_no_editor_the_watcher_queues_play_modes_files_that_no_event_named(cx: &mut TestAppContext) {
    let editor = set_folder("name = \"Editor\"\n", &[]);
    let alone = set_folder("name = \"Alone\"\n", &[]);
    let (workspace, cx) = open_on(editor.path(), cx);
    let (handle, view) = limited(&workspace, cx);
    let root = card::platform::canonical_or_same(alone.path());
    add(handle, &view, &root, cx);
    // A game saved in the background after Play Mode moved on: only the
    // watcher sees it. Its temporary and hidden neighbors aren't Play Mode's.
    std::fs::create_dir_all(root.join("games")).unwrap();
    let game = "games/saved-later.json";
    std::fs::write(root.join(game), "{}\n").unwrap();
    std::fs::write(root.join("games/.x.partial"), "{").unwrap();
    std::fs::write(root.join("games/.hidden.json"), "{}").unwrap();
    std::fs::write(root.join("notes.txt"), "not Play Mode's").unwrap();
    let paths = ["games/saved-later.json", "games/.x.partial", "games/.hidden.json", "notes.txt"].map(|p| root.join(p));
    let shell = shell(cx);
    shell.update(cx, |this, cx| this.limited_changed(&root, paths.into_iter().collect(), cx));
    settle(cx);
    assert_eq!(commits(&root, game), 1);
    let waiting = History::open(&root).unwrap().changed_files().unwrap();
    assert!(waiting.contains(&"notes.txt".to_owned()), "{waiting:?}");
}

#[gpui_kit::test]
fn a_commit_that_fails_is_tried_again_once(cx: &mut TestAppContext) {
    let editor = set_folder("name = \"Editor\"\n", &[]);
    let alone = set_folder("name = \"Alone\"\n", &[]);
    let (workspace, cx) = open_on(editor.path(), cx);
    let (handle, view) = limited(&workspace, cx);
    let root = card::platform::canonical_or_same(alone.path());
    add(handle, &view, &root, cx);
    History::open(&root).unwrap();
    // Another commit of the set holds its index, as a deal being pinned does.
    let lock = root.join(".mtg/history.git/index.lock");
    std::fs::write(&lock, "").unwrap();
    let file = "drafts/held.json";
    write_draft(&root, file);
    wrote(&view, &root, file, cx);
    tick(cx);
    assert_eq!(commits(&root, file), 0, "the index was held");
    std::fs::remove_file(&lock).unwrap();
    tick(cx);
    assert_eq!(commits(&root, file), 1, "kept and tried again, not forgotten");
    // Only once: a second failure leaves it for the set's next editor.
    let next = "drafts/held-twice.json";
    std::fs::write(&lock, "").unwrap();
    write_draft(&root, next);
    wrote(&view, &root, next, cx);
    tick(cx);
    tick(cx);
    assert_eq!(commits(&root, next), 0);
    std::fs::remove_file(&lock).unwrap();
    tick(cx);
    assert_eq!(commits(&root, next), 0, "tried twice, then left for an editor");
    // Given up, it is forgotten: its next change has its one retry again.
    std::fs::write(&lock, "").unwrap();
    wrote(&view, &root, next, cx);
    tick(cx);
    assert_eq!(commits(&root, next), 0);
    std::fs::remove_file(&lock).unwrap();
    tick(cx);
    assert_eq!(commits(&root, next), 1, "a later change is tried again too");
}

#[gpui_kit::test]
fn coming_to_the_front_registers_only_a_set_an_editor_newly_opened(cx: &mut TestAppContext) {
    let _library = library();
    let a = set_folder("name = \"Alpha\"\ncode = \"ALP\"\n", &[]);
    let b = set_folder("name = \"Beta\"\ncode = \"BET\"\n", &[]);
    let (workspace, cx) = open_on(a.path(), cx);
    let (_, view) = open(&workspace, cx);
    let library = cx.update(|_, cx| view.read(cx).library().cloned()).unwrap();
    assert!(library.sets().0.get("ALP").is_some(), "registered as the window opened");
    // A person takes the editor's set out of Play Mode: coming to the front
    // with the same editors doesn't bring it back (nor reads every set).
    let (mut sets, _) = library.sets();
    sets.forget("ALP").unwrap();
    library.save_sets_and_commit(&sets, "Forget ALP").unwrap();
    let shell = shell(cx);
    shell.update(cx, |this, cx| this.activated(cx));
    assert!(library.sets().0.get("ALP").is_none());
    // The editor switches sets: the new one is registered.
    workspace.update_in(cx, |this, window, cx| {
        this.switch_to(b.path().to_path_buf(), window, cx);
        this._watcher = None;
        this._watch_task = None;
    });
    cx.run_until_parked();
    shell.update(cx, |this, cx| this.activated(cx));
    assert!(library.sets().0.get("BET").is_some());
}

/// Quitting with every editor closed and only Play Mode's window open
/// kills a bot's CLI still at work: the app's own quit hook does
/// (`crate::kill_clis_on_quit`, as `main` sets it), for every window.
#[gpui_kit::test]
#[cfg(unix)]
fn quitting_with_only_play_mode_open_kills_a_bots_cli(cx: &mut TestAppContext) {
    use std::time::{Duration, Instant};
    // Quitting kills every CLI of the test binary's and starts no more: no
    // other test's now, and later tests' again.
    let _quit = crate::cli_process::tests::QuitGuard::new();
    cx.update(crate::kill_clis_on_quit);
    let app = TestAppContext::clone(cx);
    let dir = set_folder("name = \"Test\"\n", &[]);
    let (workspace, cx) = open_on(dir.path(), cx);
    open(&workspace, cx);
    // The editor closes, and with it its own quit hook: Play Mode stays.
    drop(workspace);
    cx.update(|window, _| window.remove_window());
    app.run_until_parked();
    assert!(app.update(|cx| play_mode(cx).is_some() && switcher::open_sets(None, cx).is_empty()));
    // A bot's CLI at work, run as the bots run it. It reads its request to
    // the end first, so its id is written only once it is guarded.
    let bin = tempfile::tempdir().unwrap();
    let (pid, late) = (bin.path().join("pid"), bin.path().join("late"));
    let body = format!("cat > /dev/null\necho $$ > '{}'\nsleep 6\necho late > '{}'", pid.display(), late.display());
    let command = std::process::Command::new(crate::cli_process::tests::fake_cli(bin.path(), "codex", &body));
    let answer = std::thread::spawn(move || {
        futures::executor::block_on(crate::art::process::run_for(command, b"a pick".to_vec(), None))
    });
    let started = Instant::now();
    while !pid.exists() {
        assert!(started.elapsed() < Duration::from_secs(20), "the CLI didn't start");
        std::thread::sleep(Duration::from_millis(20));
    }
    app.quit();
    // Killed, its answer ends at once; else it waits out the CLI's 6 s.
    let answer = answer.join().unwrap();
    assert!(answer.is_err_and(|err| err.to_string().contains("was stopped")), "the CLI ran on after quitting");
    assert!(!late.exists());
}

/// Limited and Constructed (the Play Mode menu, the command palette) open
/// Play Mode in that mode, there being no other page; ⌘⇧D opens nothing.
#[gpui_kit::test]
fn play_mode_opens_in_limited_or_constructed(cx: &mut TestAppContext) {
    use crate::workspace::{OpenPlayConstructed, OpenPlayLimited};
    let _library = library();
    let dir = set_folder("name = \"Test\"\n", &[]);
    let (workspace, cx) = open_on(dir.path(), cx);
    cx.update(|_, cx| crate::workspace::bind_keys(cx));
    let mode = |cx: &mut VisualTestContext| cx.update(|_, cx| Some(play_mode(cx)?.1.read(cx).mode()));
    let dispatch = |action: Box<dyn gpui_kit::Action>, cx: &mut VisualTestContext| {
        workspace.update_in(cx, |this, window, cx| {
            this.focus_handle(cx).focus(window, cx);
            window.dispatch_action(action, cx);
        });
        cx.run_until_parked();
    };
    workspace.update_in(cx, |this, window, cx| this.focus_handle(cx).focus(window, cx));
    cx.simulate_keystrokes("secondary-shift-d");
    cx.run_until_parked();
    assert_eq!(mode(cx), None, "unbound");
    // A new window, then the one that is open.
    for _ in 0..2 {
        dispatch(Box::new(OpenPlayLimited), cx);
        assert_eq!(mode(cx), Some(Mode::Limited));
        dispatch(Box::new(OpenPlayConstructed), cx);
        assert_eq!(mode(cx), Some(Mode::Constructed));
        let (handle, play) = cx.update(|_, cx| play_mode(cx)).unwrap();
        handle.update(cx, |_, window, cx| assert!(play.focus_handle(cx).contains_focused(window, cx))).unwrap();
    }
    // A new window on Constructed makes no Limited until it is asked for.
    let handle = play_window(cx).unwrap();
    handle.update(cx, |_, window, _| window.remove_window()).unwrap();
    cx.run_until_parked();
    assert_eq!(mode(cx), None);
    dispatch(Box::new(OpenPlayConstructed), cx);
    assert_eq!(mode(cx), Some(Mode::Constructed));
    assert!(shell(cx).read_with(cx, |play, _| play.limited.is_none()));

    // In the command palette under their own names, and Play Mode under none.
    let palette =
        |name: &str| crate::commands::COMMANDS.iter().find(|command| command.name == name).map(|c| (c.action)());
    assert!(palette("App: Play Mode").is_none() && palette("Play Mode: Start Screen").is_none());
    assert!(palette("App: Play Mode – Limited").is_some_and(|action| action.partial_eq(&OpenPlayLimited)));
    assert!(palette("App: Play Mode – Constructed").is_some_and(|action| action.partial_eq(&OpenPlayConstructed)));
}

/// The tree's Play Limited is the set's Draft Lobby, as Play Mode ▸ Limited.
#[gpui_kit::test]
fn the_trees_row_opens_the_sets_draft_lobby(cx: &mut TestAppContext) {
    let _library = library();
    let dir = set_folder("name = \"Test\"\n", &[]);
    let (workspace, cx) = open_on(dir.path(), cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    workspace.update_in(cx, |this, window, cx| this.open_path(root.join(TAB_FILE), window, cx));
    cx.run_until_parked();
    let (_, view) = cx.update(|_, cx| shown(cx)).expect("Limited");
    assert_eq!(active_page(&view, cx).0, root);
    assert_eq!(view.read_with(cx, |this, _| this.all_items().count()), 1, "no other set's lobby first");
}

/// Edits Constructed couldn't save when it closed: Play Mode stays in
/// Limited, whose status bar says so until Constructed, by its button there
/// or any other way, has said it itself.
#[gpui_kit::test]
fn edits_kept_by_constructed_are_told_in_limited(cx: &mut TestAppContext) {
    let dir = library();
    let library = card::play::Library::open(&dir.path().join("play")).unwrap();
    let folder = library.new_collection(&[], Some("Mixed")).unwrap().folder;
    let stem = library.new_deck(&folder, "Burn").unwrap();
    library.keep_unsaved_deck(&stem, &library.deck(&stem).unwrap()).unwrap();
    let set = set_folder("name = \"Test\"\n", &[]);
    let (workspace, cx) = open_on(set.path(), cx);
    cx.update(|_, cx| crate::workspace::bind_keys(cx));
    let (handle, view) = limited(&workspace, cx);
    let says = |id: &'static str, cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.try_find(id).is_some()
        })
    };
    let mut play = VisualTestContext::from_window(handle, cx);
    let play = &mut play;
    play.simulate_resize(size(px(1500.), px(900.)));
    assert!(says("kept-edits", play));
    // Another word in the status bar doesn't hide it.
    view.update(play, |this, cx| this.say_error(Err(anyhow::anyhow!("Something else")), cx));
    assert!(says("kept-edits", play));
    // Nor does closing the window before it was said.
    assert_eq!(crate::deck_view::startup_notices(&library).len(), 1, "told again next time");
    play.update(|window, cx| window.click("show-kept-edits", cx));
    play.run_until_parked();
    let shell_ = shell(play);
    assert_eq!(shell_.read_with(play, |this, _| this.mode()), Mode::Constructed);
    let constructed = shell_.read_with(play, |this, _| this.constructed_workspace().unwrap().clone());
    let notice = constructed.read_with(play, |this, _| this.notice.clone()).unwrap();
    assert!(notice.contains("couldn't be saved when Play Mode last closed"), "{notice}");
    // Said: neither Limited nor the next Play Mode has it to tell.
    assert!(crate::deck_view::startup_notices(&library).is_empty());
    limited(&workspace, cx);
    let play = &mut VisualTestContext::from_window(handle, cx);
    assert!(!says("kept-edits", play));
}

/// With nowhere to keep decks there is no Constructed: choosing it stays in
/// Limited, which works, and says why.
#[gpui_kit::test]
fn without_a_library_constructed_says_why_in_limited(cx: &mut TestAppContext) {
    let set = set_folder("name = \"Test\"\n", &[]);
    let (workspace, cx) = open_on(set.path(), cx);
    open(&workspace, cx);
    cx.run_until_parked();
    let (handle, view) = cx.update(|_, cx| shown(cx)).expect("Limited in its place");
    let notice = view.read_with(cx, |this, _| this.notice.clone()).unwrap();
    assert!(notice.contains("Constructed isn't available"), "{notice}");
    let play = &mut VisualTestContext::from_window(handle, cx);
    play.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("no-play-library").is_some());
    });
}

/// Help ▸ Keyboard Shortcuts opens one page at the section of the window it
/// is chosen in: the editor's, Play Mode's modes and its games.
#[gpui_kit::test]
fn keyboard_shortcuts_open_at_the_windows_own_section(cx: &mut TestAppContext) {
    use super::open_play_mode_in;
    use crate::shortcuts::Part;
    use crate::workspace::{OpenConstructedGames, OpenShortcuts};
    let _library = library();
    let dir = set_folder("name = \"Test\"\n", &[]);
    let (workspace, cx) = open_on(dir.path(), cx);
    workspace.update_in(cx, |this, window, cx| {
        this.focus_handle(cx).focus(window, cx);
        window.dispatch_action(Box::new(OpenShortcuts), cx);
    });
    cx.run_until_parked();
    let at = |cx: &mut VisualTestContext| cx.update(|_, cx| crate::shortcuts::shown_at(cx));
    assert_eq!(at(cx), Some(Part::SetCreation));
    let windows = cx.cx.windows().len();
    let (_, view) = limited(&workspace, cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    for (mode, games, part) in [
        (Mode::Limited, false, Part::Limited),
        (Mode::Constructed, false, Part::Constructed),
        (Mode::Constructed, true, Part::Gameplay),
        (Mode::Limited, true, Part::Gameplay),
    ] {
        cx.update(|_, cx| open_play_mode_in(mode, cx));
        cx.run_until_parked();
        let handle = cx.update(|_, cx| play_mode(cx)).unwrap().0;
        let mut play = VisualTestContext::from_window(handle, &cx.cx);
        match (mode, games) {
            (_, false) => {}
            (Mode::Limited, true) => {
                view.update_in(&mut play, |view, window, cx| view.open_set_lobby(&root, None, window, cx)).unwrap()
            }
            (Mode::Constructed, true) => play.dispatch_action(OpenConstructedGames),
        }
        play.run_until_parked();
        play.dispatch_action(OpenShortcuts);
        play.run_until_parked();
        assert_eq!(at(cx), Some(part), "{mode:?}, games: {games}");
    }
    assert_eq!(cx.cx.windows().len(), windows + 1, "Play Mode's window, and still one page");
}

/// Play Mode ▸ Limited from a set's editor is that set's Draft Lobby, the
/// set added if it wasn't, also when Limited was on another or Constructed
/// showed. A draft open stays open in its own tab.
#[gpui_kit::test]
fn limited_from_an_editor_opens_that_sets_lobby(cx: &mut TestAppContext) {
    let _library = library();
    let (dir, other) = (set_folder("name = \"Test\"\n", &[]), set_folder("name = \"Other\"\n", &[]));
    let (workspace, cx) = open_on(dir.path(), cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let other = card::platform::canonical_or_same(other.path());
    let (handle, view) = limited(&workspace, cx);
    add(handle, &view, &other, cx);
    for mode in [Mode::Limited, Mode::Constructed] {
        cx.update(|_, cx| super::open_play_mode_in(mode, cx));
        cx.run_until_parked();
        view.update_in(cx, |_, _, _| {});
        assert_eq!(active_page(&view, cx).0, if mode == Mode::Limited { other.clone() } else { root.clone() });
        assert_eq!(limited(&workspace, cx), (handle, view.clone()));
        assert_eq!(active_page(&view, cx).0, root, "{mode:?}");
        assert_eq!(view.read_with(cx, |view, _| view.all_items().count()), 2, "each set's one lobby");
        let mut play = VisualTestContext::from_window(handle, cx);
        for _ in 0..2 {
            play.run_until_parked();
            play.update(|window, cx| window.render_frame(cx));
        }
        assert!(play.update(|window, _| window.try_find("start-blocked").is_some()), "{mode:?}: the lobby");
    }
}

/// Play Mode's buttons for what stops a draft, all the way: the editor
/// that has the set, what it makes there, and the draft that starts.
#[gpui_kit::test]
fn a_blocked_draft_is_put_right_in_the_editor_and_starts(cx: &mut TestAppContext) {
    use card::print_run::{self, Folder, Kind};
    let cards: Vec<(String, String)> = [("rare", 3), ("uncommon", 5), ("common", 12)]
        .iter()
        .flat_map(|(rarity, n)| {
            (0..*n).map(move |i| (format!("{rarity}{i}"), format!("name = \"{rarity} {i}\"\nrarity = \"{rarity}\"\n")))
        })
        .collect();
    let cards: Vec<(&str, &str)> = cards.iter().map(|(name, text)| (name.as_str(), text.as_str())).collect();
    let dir = set_folder("name = \"Test\"\n", &cards);
    let (workspace, cx) = open_on(dir.path(), cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let (handle, limiteds) = limited(&workspace, cx);
    let view = active_page(&limiteds, cx).1;
    let mut play = VisualTestContext::from_window(handle, cx);
    play.simulate_resize(size(px(1400.), px(1000.)));
    let click = |play: &mut VisualTestContext, id: gpui_kit::ElementId| {
        play.run_until_parked();
        play.update(|window, cx| window.render_frame(cx));
        play.update(|window, cx| window.click(id, cx));
        play.run_until_parked();
        play.update(|window, cx| window.render_frame(cx));
    };
    let shown = |play: &mut VisualTestContext, id: &'static str| {
        play.update(|window, cx| {
            window.render_frame(cx);
            window.try_find(id).is_some()
        })
    };
    click(&mut play, ("format", 0usize).into());
    assert!(shown(&mut play, "start-blocked") && !shown(&mut play, "start"));

    // New Boosters…: the editor asks which, and makes the print runs too.
    click(&mut play, ("fix", 0usize).into());
    workspace.update_in(cx, |this, window, cx| {
        assert!(this.palette.is_some(), "which type?");
        this.palette = None;
        this.create_boosters(Kind::DraftBooster, window, cx);
    });
    let file = print_run::path(&root, Folder::Boosters, "draft-booster");
    assert!(file.is_file());
    let changed = |file: &Path, cx: &mut VisualTestContext| {
        // As Play Mode's watcher of the set does.
        shell(cx).update(cx, |this, cx| this.limited_changed(&root, [file.to_path_buf()].into(), cx));
    };
    changed(&file, cx);
    assert!(shown(&mut play, "start"), "boosters made: it starts");

    // The print runs shrink: Size the Print Runs prints enough again.
    let run = print_run::runs(&root).into_iter().find(|stem| stem.contains("uncommon")).unwrap();
    let path = print_run::run_path(&root, &run);
    let text = std::fs::read_to_string(&path).unwrap();
    let text = print_run::edit::set_value(&text, &["sheet", "total"], print_run::edit::int(20)).unwrap();
    std::fs::write(&path, text).unwrap();
    changed(&path, cx);
    assert!(view.read_with(cx, |v, _| v.why_not())[0].contains("is out of date"));
    print_run::generate::generate_file(&root, &path).unwrap();
    changed(&print_run::run_path(&root, &run), cx);
    assert!(shown(&mut play, "start-blocked"));
    click(&mut play, ("fix", 0usize).into());
    let sized = workspace.read_with(cx, |this, cx| this.active_path(cx));
    assert_eq!(sized, Some(file.clone()), "{:?}", view.read_with(cx, |v, _| v.why_not()));
    changed(&file, cx);
    assert!(shown(&mut play, "start"), "sized: it starts, not {:?}", view.read_with(cx, |v, _| v.why_not()));
    click(&mut play, "start".into());
    assert_eq!(std::fs::read_dir(root.join("drafts")).unwrap().count(), 1);

    // The buttons that need no set, and the set's page.
    let ask = |task: EditorTask, cx: &mut VisualTestContext| {
        limiteds.update(cx, |_, cx| cx.emit(LimitedEvent::Editor(root.clone(), task)));
        cx.run_until_parked();
    };
    ask(EditorTask::SetPage, cx);
    let overview = root.join(crate::set_overview::TAB_FILE);
    assert_eq!(workspace.read_with(cx, |this, cx| this.active_path(cx)), Some(overview));
    // A file that doesn't read, at the line that is wrong.
    let text = std::fs::read_to_string(&file).unwrap().replace("[booster]", "[booster");
    let line = text.lines().position(|line| line == "[booster").unwrap() + 1;
    std::fs::write(&file, text).unwrap();
    changed(&file, cx);
    workspace.update_in(cx, |this, window, cx| this.files_changed([file.clone()].into(), window, cx));
    limited(&workspace, cx);
    let view = active_page(&limiteds, cx).1;
    click(&mut play, ("format", 0usize).into());
    let why = view.read_with(cx, |v, _| v.why_not());
    assert_eq!(
        why,
        [format!("The booster file draft-booster can't be read: line {line}: “[booster” has no closing “]”.")]
    );
    click(&mut play, ("fix", 0usize).into());
    workspace.read_with(cx, |this, cx| {
        assert_eq!(this.active_path(cx), Some(file.clone()));
        assert_eq!(this.card_tab_for(&file, cx).unwrap().read(cx).cursor_line(cx), line);
    });
    ask(EditorTask::OpenSet, cx);
    ask(EditorTask::OpenSet, cx);
    assert!(workspace.read_with(cx, |this, _| this.switcher.is_some()), "opened, never toggled shut");
}

/// Limited ▾ in the title bar leads to Constructed; back in Limited, its tabs
/// are as they were.
#[gpui_kit::test]
fn the_title_bar_switches_modes_and_limited_keeps_its_tabs(cx: &mut TestAppContext) {
    use crate::workspace::kind::WorkspaceKind;
    use gpui_kit::Modifiers;
    let _library = library();
    let dir = set_folder("name = \"Test\"\n", &[]);
    let (workspace, cx) = open_on(dir.path(), cx);
    let (handle, view) = limited(&workspace, cx);
    cx.update(|_, cx| crate::workspace::bind_keys(cx));
    assert_eq!(view.read_with(cx, |this, _| this.kind()), WorkspaceKind::Limited);
    // Limited ▾ ▸ Constructed, with the mouse; and back, with its tabs.
    let mut play = VisualTestContext::from_window(handle, cx);
    let draw = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    };
    play.simulate_resize(size(px(1400.), px(900.)));
    draw(&mut play);
    play.update(|window, cx| window.click("titlebar-switch-set", cx));
    draw(&mut play);
    let menu = play.debug_bounds("play-menu").expect("its menu");
    let last = gpui_kit::point(menu.center().x, menu.bottom() - px(18.));
    play.simulate_click(last, Modifiers::default());
    draw(&mut play);
    assert!(play.update(|_, cx| shown(cx)).is_none());
    assert_eq!(shell(&mut play).read_with(&play, |this, _| this.mode()), Mode::Constructed);
    assert_eq!(limited(&workspace, cx), (handle, view), "the same, not another");
}

/// What a set's tab writes is committed in that set, and in no other: here
/// two sets, neither open in an editor. The list of sets is the library's.
#[gpui_kit::test]
fn limiteds_sets_are_committed_each_on_its_own(cx: &mut TestAppContext) {
    let library = library();
    let editor = set_folder("name = \"Editor\"\n", &[]);
    let sets = [set_folder("name = \"One\"\n", &[]), set_folder("name = \"Two\"\n", &[])];
    let (workspace, cx) = open_on(editor.path(), cx);
    let (handle, view) = limited(&workspace, cx);
    let roots = sets.each_ref().map(|set| card::platform::canonical_or_same(set.path()));
    for root in &roots {
        handle
            .update(cx, |_, window, cx| {
                view.update(cx, |this, cx| this.add_limited_set(root, window, cx)).unwrap();
            })
            .unwrap();
    }
    let file = "drafts/pick.json";
    for root in &roots {
        write_draft(root, file);
        view.update(cx, |_, cx| cx.emit(LimitedEvent::Changed(root.clone(), file.into())));
    }
    settle(cx);
    assert_eq!(roots.each_ref().map(|root| commits(root, file)), [1, 1]);
    let library = card::play::Library::open(&library.path().join("play")).unwrap();
    assert_eq!(library.sets().0.in_limited().count(), 3, "the editor's too");
    assert!(library.pending().unwrap().is_empty(), "{:?}", library.pending());
}

#[gpui_kit::test]
fn new_game_says_why_seat_one_is_a_copy_made_of_the_edits_just_now(cx: &mut TestAppContext) {
    let _library = library();
    let set = crate::draft_view::sample_copy(&[]);
    let (workspace, cx) = open_on(set.path(), cx);
    let (handle, play) = open(&workspace, cx);
    let cx = &mut VisualTestContext::from_window(handle, cx);
    let draw = |cx: &mut VisualTestContext| cx.update(|window, cx| window.render_frame(cx));
    let (constructed, lib) = play.read_with(cx, |play, _| {
        (play.constructed_workspace().expect("Constructed").clone(), play.library().unwrap().clone())
    });
    let format = lib.new_collection(&["SMP".to_owned()], None).unwrap().folder;
    let other_deck = lib.new_deck(&format, "Other").unwrap();
    let burn = lib.new_deck(&format, "Burn").unwrap();
    play.update(cx, |play, cx| play.show_constructed(cx));
    constructed.update_in(cx, |c, window, cx| {
        c.library_edited(cx);
        c.open_deck(&burn, window, cx);
    });
    let builder = constructed.read_with(cx, |c, _| c.open_deck_view(&burn).unwrap());
    cx.run_until_parked();
    draw(cx);
    // Another app saves Burn; then Play This Deck, with an edit not yet
    // saved: the edit becomes a deck of its own, and that is played.
    let elsewhere = card::play::Library::open(lib.root()).unwrap();
    let mut saved = elsewhere.deck("SMP/Burn").unwrap();
    saved.main = vec!["4 SMP:avalanche_riders".into()];
    elsewhere.save_deck("SMP/Burn", &saved).unwrap();
    builder.update(cx, |b, cx| {
        b.add_card("SMP:bonesplitter", card::decks::Part::Main, cx).unwrap();
        b.play(cx).unwrap();
    });
    cx.run_until_parked();
    let games = constructed.read_with(cx, |c, _| c.game_views().next()).expect("its Game Lobby");
    let (says, seat) = games.read_with(cx, |g, _| {
        let (says, seat) = g.new_game_says();
        (says.to_owned(), seat.map(str::to_owned))
    });
    assert_eq!(seat.as_deref(), Some("SMP/Burn (your version)"));
    assert!(says.contains("your edits are now the deck \"Burn (your version)\""), "New Game says: {says}");
    assert!(says.contains("seat 1"), "{says}");
    // New Game has been drawn with it (the window draws as each update
    // ends): back in the builder, the next deck opens without it.
    draw(cx);
    builder.update(cx, |b, cx| b.open_deck(&other_deck, cx).unwrap());
    assert_eq!(builder.read_with(cx, |b, _| b.notice.clone()), None);
}
