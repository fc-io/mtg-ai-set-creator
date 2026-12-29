//! The three kinds: what the sidebar is headed, that Limited has no
//! command of a set's or a deck's, and that it touches no files.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext};

use super::super::Workspace;
use super::WorkspaceKind;
use crate::agent::AgentAction;
use crate::agent::stub::StubBackend;
use crate::commands::{COMMANDS, Command, MenuBar, MenuState, Place, Scope};

const CARD: &str = "name = \"Bear\"\ntype_line = \"Creature\"\n";

/// A workspace of `kind` in a window, drawn: on a set with one card, on a
/// new library, or (Limited) on a folder that looks like that set.
fn open<'a>(
    kind: WorkspaceKind,
    dir: &Path,
    cx: &'a mut TestAppContext,
) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        crate::workspace::bind_keys(cx);
    });
    let root = card::platform::canonical_or_same(dir);
    std::fs::write(root.join("set.toml"), "name = \"Test\"\ncode = \"TST\"\n").unwrap();
    std::fs::create_dir(root.join("card")).unwrap();
    std::fs::write(root.join("card/bear.toml"), CARD).unwrap();
    let backend = Arc::new(StubBackend);
    let mut workspace = None;
    let window = cx.add_window(|window, cx| {
        let view = cx.new(|cx| {
            let mut this = match kind {
                WorkspaceKind::Set => Workspace::new(root, backend, window, cx),
                WorkspaceKind::Constructed => {
                    let library = card::play::Library::open(&root.join("play")).unwrap();
                    Workspace::constructed(library, backend, window, cx)
                }
                WorkspaceKind::Limited => {
                    let mut this = Workspace::build(root, backend, kind, None, window, cx);
                    this.lock.opened_library();
                    this
                }
            };
            // No file watcher: its thread would wake the test's scheduler.
            this._watcher = None;
            this._watch_task = None;
            this
        });
        workspace = Some(view.clone());
        gpui_kit::base::Root::new(view, window, cx)
    });
    let cx = VisualTestContext::from_window(window.into(), cx).into_mut();
    cx.update(|window, _| window.activate_window());
    draw(cx);
    (workspace.unwrap(), cx)
}

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

/// The state of a window of `kind` with everything open that a command
/// could ask for.
fn state(kind: WorkspaceKind) -> MenuState {
    let on = |of| (kind == of).then_some(false);
    let scope = Scope { card: true, deck: true, deck_preview: true, collection: true, ..Scope::default() };
    MenuState {
        constructed: on(WorkspaceKind::Constructed),
        limited: on(WorkspaceKind::Limited),
        scope,
        updates: true,
        ..MenuState::default()
    }
}

fn check_header(kind: WorkspaceKind, cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (view, cx) = open(kind, dir.path(), cx);
    assert_eq!(view.read_with(cx, |this, _| this.kind()), kind);
    let heading = cx.debug_bounds("tree-heading").expect("the sidebar has its header");
    for of in WorkspaceKind::ALL {
        let selector: &'static str = Box::leak(format!("tree-title-{}", of.title()).into_boxed_str());
        let title = cx.debug_bounds(selector);
        assert_eq!(title.is_some(), of == kind, "{selector} in {kind:?}");
        assert!(title.is_none_or(|title| heading.contains(&title.center())));
    }
    assert!(cx.debug_bounds("tree-search").unwrap().top() >= heading.bottom(), "above the search field");
}

#[test]
fn each_kind_is_headed_with_its_name() {
    let titles = WorkspaceKind::ALL.map(WorkspaceKind::title);
    assert_eq!(titles, ["Set Creator", "Constructed", "Limited"]);
}

#[gpui_kit::test]
fn a_set_editors_sidebar_is_headed_set_creator(cx: &mut TestAppContext) {
    check_header(WorkspaceKind::Set, cx);
}

#[gpui_kit::test]
fn constructeds_sidebar_is_headed_constructed(cx: &mut TestAppContext) {
    check_header(WorkspaceKind::Constructed, cx);
}

#[gpui_kit::test]
fn limiteds_sidebar_is_headed_limited(cx: &mut TestAppContext) {
    check_header(WorkspaceKind::Limited, cx);
}

/// The menu state says which kind a real window is, and only one.
#[gpui_kit::test]
fn a_limited_windows_menus_know_it(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (view, cx) = open(WorkspaceKind::Limited, dir.path(), cx);
    let state = view.read_with(cx, |this, cx| this.menu_state(cx));
    assert_eq!((state.kind(), state.constructed, state.limited), (WorkspaceKind::Limited, None, Some(false)));
}

#[test]
fn limited_has_no_set_or_deck_commands() {
    let limited = state(WorkspaceKind::Limited);
    let menus: Vec<MenuBar> = crate::menus::tree(&limited).into_iter().map(|(menu, _)| menu).collect();
    for menu in [MenuBar::Card, MenuBar::Set, MenuBar::Print, MenuBar::Decks, MenuBar::GitHub] {
        // The Card menu goes by the active tab alone: it has no items here.
        assert!(!menus.contains(&menu), "{menu:?} shows in Limited");
    }
    let has = |command: &&Command| command.applies(&limited) || command.menu_item_state(&limited).is_some();
    let names: BTreeSet<&str> = COMMANDS.iter().filter(has).map(|command| command.name).collect();
    let contexts: BTreeSet<&str> = names.iter().filter_map(|name| Some(name.split_once(':')?.0)).collect();
    let expected = ["Agent", "App", "Edit", "Event", "File", "Help", "Limited", "Pane", "Tab", "View", "Window"];
    assert_eq!(contexts, BTreeSet::from(expected), "{names:?}");
    for command in COMMANDS.iter().filter(has) {
        // Full screen is Play Mode's, so not a set's.
        let own = matches!(command.place, Place::Both | Place::Limited);
        let shared = own || command.name == "View: Enter Full Screen";
        assert!(shared, "{} is another kind's", command.name);
    }
    let files: Vec<_> = names.iter().filter(|name| name.starts_with("File:")).collect();
    assert_eq!(files, [&"File: Go to File…"], "nothing that makes, opens or exports a set");
    // The shell's are there.
    for name in ["View: Command Palette…", "Tab: Close All", "Pane: Split Right", "App: Settings", "App: Quit"] {
        assert!(names.contains(name), "{name}");
    }
}

/// Limited having a command never gives it to, or takes it from, the others.
#[test]
fn a_command_is_in_the_windows_its_place_says() {
    for command in COMMANDS {
        let shows = |kind| command.menu_item_state(&MenuState { github_user: None, ..state(kind) }).is_some();
        match command.place {
            Place::Set => assert!(!shows(WorkspaceKind::Constructed), "{}", command.name),
            Place::Constructed => assert!(!shows(WorkspaceKind::Set), "{}", command.name),
            Place::Limited => {
                assert!(!shows(WorkspaceKind::Set) && !shows(WorkspaceKind::Constructed), "{}", command.name)
            }
            Place::Both => assert_eq!(shows(WorkspaceKind::Set), shows(WorkspaceKind::Constructed), "{}", command.name),
        }
        assert!(command.limited || !shows(WorkspaceKind::Limited), "{}", command.name);
    }
}

/// On a folder that looks like a set, a set's keys, a watched change and an
/// agent's answer do nothing in Limited.
#[gpui_kit::test]
fn limited_never_touches_a_sets_files(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (view, cx) = open(WorkspaceKind::Limited, dir.path(), cx);
    let root = card::platform::canonical_or_same(dir.path());
    let file = root.join("card/bear.toml");
    cx.simulate_keystrokes("secondary-n secondary-shift-n secondary-e secondary-backspace");
    view.update_in(cx, |this, window, cx| {
        this.files_changed([file.clone()].into(), window, cx);
        this.refresh_entries_from(cx);
        this.new_folder(root.join("card"), window, cx);
        this.archive_folder(root.join("card"), window, cx);
        this.open_filters(window, cx);
        this.show_flagged_cards(window, cx);
        assert!(this.entries.is_empty(), "a set's files aren't its rows");
        assert!(this.sync_roots(cx).is_empty(), "nothing to share");
        assert!(this.agent_context_without_cards(cx).active.is_none());
        let update = AgentAction::UpdateCard { path: file.clone(), text: String::new() };
        assert!(this.check_play_actions(&[update]).is_err());
        assert!(this.all_items().next().is_none(), "no tab opened");
    });
    draw(cx);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), CARD);
    let cards: Vec<_> = std::fs::read_dir(root.join("card")).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(cards, ["bear.toml"]);
}
