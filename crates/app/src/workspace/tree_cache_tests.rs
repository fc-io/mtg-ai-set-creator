//! The file tree draws what it would if the whole window were drawn
//! afresh, after every change it shows: files added, changed and flagged
//! outside the app, a folder opened and closed, the search, the card
//! filter, the active tab, the keys, a rename and its error, the focus,
//! the wheel, the zoom and the dock's width. As
//! [`super::view_cache_tests`]: a frame drawn as on screen against one
//! drawn anew, quad for quad.

use gpui_kit::{Modifiers, ScrollDelta, ScrollWheelEvent, TestAppContext, VisualTestContext};
use gpui_kit::{point, px};

use super::tests::{card, workspace};
use super::view_cache_tests::check_frame;
use super::{FocusProjectPanel, Workspace};

fn row_center(file: &str, cx: &mut VisualTestContext) -> gpui_kit::Point<gpui_kit::Pixels> {
    let selector: &'static str = Box::leak(format!("tree-row {file}").into_boxed_str());
    cx.debug_bounds(selector).unwrap_or_else(|| panic!("{file}'s row")).center()
}

#[gpui_kit::test]
fn the_tree_follows_its_files_folders_and_flags(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha", "beta", "gamma"], cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    check_frame("the set opened", cx);
    assert!(cx.debug_bounds("tree-row alpha.toml").is_none(), "card/ starts closed");
    assert_eq!(workspace.read_with(cx, |this, _| this.card_count()), 3);
    let center = row_center("card", cx);
    cx.simulate_click(center, Modifiers::default());
    let before = check_frame("card/ opened", cx);
    assert!(cx.debug_bounds("tree-row alpha.toml").is_some());

    let delta = root.join("card/delta.toml");
    std::fs::write(&delta, "name = \"delta\"\ntype_line = \"Creature\"\n").unwrap();
    workspace.update_in(cx, |this, window, cx| this.files_changed([delta].into(), window, cx));
    let added = check_frame("a card added outside the app", cx);
    assert_ne!(before, added, "the new card shows");

    let alpha = card(&workspace, "alpha", cx);
    std::fs::write(&alpha, "name = \"alpha\"\ntype_line = \"Creature\"\nflag = \"Too strong?\"\n").unwrap();
    workspace.update_in(cx, |this, window, cx| this.files_changed([alpha].into(), window, cx));
    let flagged = check_frame("a card flagged outside the app", cx);
    assert_ne!(added, flagged, "its flag shows");

    // A card that doesn't parse: Issues' count under set.toml.
    let beta = card(&workspace, "beta", cx);
    std::fs::write(&beta, "name = \n").unwrap();
    workspace.update_in(cx, |this, window, cx| this.files_changed([beta].into(), window, cx));
    check_frame("a card broken outside the app", cx);

    std::fs::create_dir(root.join("card/old")).unwrap();
    workspace.update_in(cx, |this, window, cx| this.files_changed([root.join("card/old")].into(), window, cx));
    let folder = check_frame("a folder made outside the app", cx);

    let center = row_center("card", cx);
    cx.simulate_click(center, Modifiers::default());
    let closed = check_frame("card/ closed", cx);
    assert_ne!(folder, closed, "card/ closes");
    cx.simulate_click(center, Modifiers::default());
    check_frame("card/ open again", cx);
}

#[gpui_kit::test]
fn the_tree_follows_the_search_the_filter_the_tab_and_the_keys(cx: &mut TestAppContext) {
    let names: Vec<String> = (0..60).map(|ix| format!("c{ix:02}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let (workspace, cx, _dir) = workspace(&names, cx);
    cx.update(|_, cx| super::bind_keys(cx));
    cx.update(|window, _| window.activate_window());
    let before = check_frame("the tree opened", cx);

    let filter = workspace.read_with(cx, |this, _| this.filter.clone());
    filter.update_in(cx, |state, window, cx| state.set_value("c1", window, cx));
    let searched = check_frame("searching", cx);
    assert_ne!(before, searched, "the search shows");
    filter.update_in(cx, |state, window, cx| state.set_value("", window, cx));
    check_frame("the search cleared", cx);

    workspace.update(cx, |this, cx| this.filters.update(cx, |state, cx| state.change(|f| f.colors = "R".into(), cx)));
    let red = check_frame("the card filter on", cx);
    assert_ne!(before, red, "the card filter shows");
    workspace.update(cx, |this, cx| this.filters.update(cx, |state, cx| state.change(|f| f.colors.clear(), cx)));
    let unfiltered = check_frame("the card filter off", cx);

    let c03 = card(&workspace, "c03", cx);
    workspace.update_in(cx, |this, window, cx| this.open_path(c03, window, cx));
    let opened = check_frame("a card's tab opened", cx);
    assert_ne!(unfiltered, opened, "its row is selected");

    workspace.update_in(cx, |this, window, cx| this.focus_project_panel(&FocusProjectPanel, window, cx));
    let focused = check_frame("the tree has the keys", cx);
    cx.simulate_keystrokes("down down");
    let moved = check_frame("the keys moved the selection", cx);
    assert_ne!(focused, moved, "the keys' row moves");

    let c05 = card(&workspace, "c05", cx);
    workspace.update_in(cx, |this, window, cx| this.start_rename(c05, window, cx));
    let renaming = check_frame("renaming a card", cx);
    assert_ne!(moved, renaming, "the rename field shows");
    cx.simulate_input("c01");
    let taken = check_frame("a name that's taken", cx);
    assert_ne!(renaming, taken, "why it can't be used shows");
    cx.simulate_keystrokes("escape");
    check_frame("the rename dropped", cx);

    // The keys go to the composer: the tree's outline dims.
    let agent = workspace.read_with(cx, |this, _| this.agent.clone());
    agent.update_in(cx, |agent, window, cx| agent.focus(window, cx));
    check_frame("the keys in the composer", cx);

    cx.simulate_event(ScrollWheelEvent {
        position: point(px(100.), px(400.)),
        delta: ScrollDelta::Pixels(point(px(0.), px(-300.))),
        modifiers: Modifiers::default(),
        ..Default::default()
    });
    let scrolled = check_frame("the tree scrolled", cx);
    assert_ne!(before, scrolled, "the wheel shows");

    cx.update(|_, cx| crate::zoom::set(125, cx));
    let zoomed = check_frame("at 125%", cx);
    assert_ne!(scrolled, zoomed, "the zoom shows");
    cx.update(|_, cx| crate::zoom::set(100, cx));
    check_frame("at 100%", cx);

    workspace.update(cx, |this, cx| {
        this.widths.left += 60.;
        cx.notify();
    });
    let wider = check_frame("a wider tree", cx);
    assert_ne!(scrolled, wider, "the width shows");
    workspace.update(cx, |this, cx| {
        this.left_open = false;
        cx.notify();
    });
    check_frame("the tree closed", cx);
    workspace.update(cx, |this, cx| {
        this.left_open = true;
        cx.notify();
    });
    check_frame("the tree open again", cx);
}

/// The set's name and code (`set.toml`, read again) are its row's and the
/// title bar's; a set switched to is a new tree.
#[gpui_kit::test]
fn the_tree_follows_the_set(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha", "beta"], cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    check_frame("the tree opened", cx);
    std::fs::write(root.join("set.toml"), "name = \"Other\"\ncode = \"OTH\"\n").unwrap();
    workspace.update_in(cx, |this, window, cx| this.files_changed([root.join("set.toml")].into(), window, cx));
    check_frame("set.toml changed", cx);

    let other = tempfile::tempdir_in(card::platform::canonical_or_same(&std::env::temp_dir())).unwrap();
    std::fs::write(other.path().join("set.toml"), "name = \"Second\"\ncode = \"SEC\"\n").unwrap();
    std::fs::create_dir(other.path().join("card")).unwrap();
    for name in ["one", "two", "three"] {
        std::fs::write(other.path().join(format!("card/{name}.toml")), format!("name = \"{name}\"\n")).unwrap();
    }
    let second = other.path().to_path_buf();
    workspace.update_in(cx, |this, window, cx| {
        this.open_project(second, window, cx);
        // No file watcher: its thread would wake the test's scheduler.
        this._watcher = None;
        this._watch_task = None;
    });
    let switched = check_frame("another set opened", cx);
    let alpha = workspace.read_with(cx, |this, cx| this.root(cx));
    assert_ne!(alpha, root, "the set switched");
    assert!(!switched.is_empty());
}

/// What the tree's rows cost a frame they aren't in: none drawn again for
/// keys in the agent's composer.
#[gpui_kit::test]
fn keys_in_the_composer_leave_the_tree_drawn(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha", "beta", "gamma"], cx);
    cx.update(|window, _| window.activate_window());
    let agent = workspace.read_with(cx, |this, _| this.agent.clone());
    agent.update_in(cx, |agent, window, cx| agent.focus(window, cx));
    check_frame("the composer has the keys", cx);
    let drawn = |cx: &mut VisualTestContext| workspace.read_with(cx, |this: &Workspace, _| this.tree_rows_drawn.get());
    // The first key may draw it once (the workspace hears of the
    // composer's first change); the keys after it must not.
    cx.simulate_input("x");
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let before = drawn(cx);
    for key in ["a", "b", "c"] {
        cx.simulate_input(key);
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    assert_eq!(drawn(cx), before, "tree rows drawn again for keys in the composer");
    // And drawn again when the tree changes.
    let filter = workspace.read_with(cx, |this, _| this.filter.clone());
    filter.update_in(cx, |state, window, cx| state.set_value("al", window, cx));
    check_frame("searching", cx);
    assert!(drawn(cx) > before, "the tree wasn't drawn for the search");
}
