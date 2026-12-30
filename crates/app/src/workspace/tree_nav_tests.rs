//! The file tree from the mouse and keys in a headless window, as Zed's
//! project panel: arrows after a click, and renaming a row in place.

use std::path::PathBuf;

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, Focusable as _, Modifiers, TestAppContext, VisualTestContext};

use super::Workspace;
use super::tests::{card, workspace};

/// A set with alpha, beta and gamma (`card/` open), the app's keys bound
/// and the tree drawn.
fn tree(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext, tempfile::TempDir) {
    let (workspace, cx, dir) = workspace(&["alpha", "beta", "gamma"], cx);
    cx.update(|_, cx| super::bind_keys(cx));
    // Focus events (the field losing the keys) need an active window.
    cx.update(|window, _| window.activate_window());
    draw(cx);
    click("tree-row card", cx);
    (workspace, cx, dir)
}

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
}

fn click(selector: &'static str, cx: &mut VisualTestContext) {
    let bounds = cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} isn't drawn"));
    cx.simulate_click(bounds.center(), Modifiers::default());
    draw(cx);
}

fn keys(keys: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(keys);
    draw(cx);
}

fn selected(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<String> {
    workspace
        .read_with(cx, |this, _| this.tree_selected.as_ref().map(|path| super::render::file_name(path).to_string()))
}

/// The tabs of the active pane by file name, and the active one's.
fn tabs(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> (Vec<String>, String) {
    workspace.read_with(cx, |this, cx| {
        let name = |item: &super::TabItem| super::render::file_name(item.path(cx)).to_string();
        let pane = this.pane();
        (pane.items().map(name).collect(), pane.active_item().map(name).unwrap_or_default())
    })
}

fn tree_has_keys(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| workspace.read(cx).tree_focus.contains_focused(window, cx))
}

fn renaming(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<(String, Option<String>)> {
    workspace.read_with(cx, |this, cx| {
        let rename = this.renaming.as_ref()?;
        Some((rename.input.read(cx).value().to_string(), rename.error.as_ref().map(|error| error.to_string())))
    })
}

fn exists(workspace: &Entity<Workspace>, name: &str, cx: &mut VisualTestContext) -> bool {
    card(workspace, name, cx).exists()
}

#[gpui_kit::test]
fn arrows_after_a_click_walk_the_rows_and_preview_each_file(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = tree(cx);
    click("tree-row alpha.toml", cx);
    assert_eq!(selected(&workspace, cx).as_deref(), Some("alpha.toml"));
    assert_eq!(tabs(&workspace, cx).1, "alpha.toml", "a click opens the file");
    assert!(tree_has_keys(&workspace, cx), "and leaves the keys in the tree");

    keys("down", cx);
    assert_eq!(selected(&workspace, cx).as_deref(), Some("beta.toml"));
    assert_eq!(tabs(&workspace, cx).1, "beta.toml", "the arrows open the file as a click does");
    assert!(tree_has_keys(&workspace, cx));
    keys("down", cx);
    assert_eq!(selected(&workspace, cx).as_deref(), Some("gamma.toml"));
    let (names, active) = tabs(&workspace, cx);
    assert_eq!(active, "gamma.toml");
    assert!(!names.contains(&"beta.toml".to_string()), "gamma's preview took beta's place: {names:?}");
    assert!(names.contains(&"alpha.toml".to_string()), "the clicked tab stays: {names:?}");
    let closed = workspace.read_with(cx, |this, _| this.closed_tabs.len());
    assert_eq!(closed, 0, "a preview replaced isn't a closed tab to reopen");
    keys("up up", cx);
    assert_eq!(selected(&workspace, cx).as_deref(), Some("alpha.toml"));
    assert_eq!(tabs(&workspace, cx).1, "alpha.toml", "a file already open just shows");
    assert!(tree_has_keys(&workspace, cx));

    // Space keeps the preview; leaving the tree keeps it too.
    keys("down space down", cx);
    let (names, _) = tabs(&workspace, cx);
    assert!(names.contains(&"beta.toml".to_string()) && names.contains(&"gamma.toml".to_string()), "{names:?}");
    keys("escape", cx);
    assert!(!tree_has_keys(&workspace, cx), "Esc gives the keys to the tab");
    workspace.read_with(cx, |this, _| assert_eq!(this.tree_preview, None));
}

#[gpui_kit::test]
fn left_and_right_close_open_and_move_between_folder_and_rows(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = tree(cx);
    click("tree-row alpha.toml", cx);
    let card_dir = workspace.read_with(cx, |this, cx| this.root(cx).join("card"));
    let open = |workspace: &Entity<Workspace>, cx: &mut VisualTestContext| {
        workspace.read_with(cx, |this, _| this.expanded.contains(&card_dir))
    };
    keys("left", cx);
    assert_eq!(selected(&workspace, cx).as_deref(), Some("card"), "← goes to the folder");
    keys("left", cx);
    assert!(!open(&workspace, cx), "← closes it");
    keys("down", cx);
    assert_ne!(selected(&workspace, cx).as_deref(), Some("alpha.toml"), "↓ skips the closed folder's rows");
    keys("up right", cx);
    assert!(open(&workspace, cx), "→ opens it");
    keys("right", cx);
    assert_eq!(selected(&workspace, cx).as_deref(), Some("alpha.toml"), "→ goes into it");
    keys("end", cx);
    let last = selected(&workspace, cx);
    keys("home", cx);
    assert_eq!(selected(&workspace, cx).as_deref(), Some("card"));
    assert_ne!(last.as_deref(), Some("card"));
    assert!(tree_has_keys(&workspace, cx));
}

#[gpui_kit::test]
fn clicking_in_the_rename_field_keeps_it_open_and_enter_renames(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = tree(cx);
    click("tree-row beta.toml", cx);
    keys("enter", cx);
    assert_eq!(renaming(&workspace, cx), Some(("beta".into(), None)), "Enter renames, the stem in the field");
    let all = workspace.read_with(cx, |this, cx| this.renaming.as_ref().unwrap().input.read(cx).selected_range());
    assert_eq!(all, 0..4, "the name is selected");

    click("tree-rename-field", cx);
    assert!(renaming(&workspace, cx).is_some(), "a click in the field keeps it open");
    assert_eq!(selected(&workspace, cx).as_deref(), Some("beta.toml"), "and the row selected");
    let field_has_keys = cx.update(|window, cx| {
        let this = workspace.read(cx);
        this.renaming.as_ref().unwrap().input.read(cx).focus_handle(cx).is_focused(window)
    });
    assert!(field_has_keys, "the field keeps the keys");

    // Select all again and type a new name; Space types a space.
    workspace.update_in(cx, |this, window, cx| {
        this.renaming.as_ref().unwrap().input.update(cx, |input, cx| input.select_all(window, cx))
    });
    keys("d e l space t a", cx);
    assert_eq!(renaming(&workspace, cx).map(|(value, _)| value).as_deref(), Some("del ta"));
    keys("enter", cx);
    assert_eq!(renaming(&workspace, cx), None);
    assert!(exists(&workspace, "del_ta", cx) && !exists(&workspace, "beta", cx));
    assert_eq!(selected(&workspace, cx).as_deref(), Some("del_ta.toml"), "the renamed row stays selected");
    assert!(tree_has_keys(&workspace, cx), "the keys go back to the tree");
    keys("down", cx);
    assert_eq!(selected(&workspace, cx).as_deref(), Some("gamma.toml"));
}

#[gpui_kit::test]
fn escape_cancels_and_a_taken_name_keeps_the_field_open(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = tree(cx);
    click("tree-row beta.toml", cx);
    keys("f2 x", cx);
    assert_eq!(renaming(&workspace, cx).map(|(value, _)| value).as_deref(), Some("x"), "F2 renames too");
    keys("escape", cx);
    assert_eq!(renaming(&workspace, cx), None);
    assert!(exists(&workspace, "beta", cx) && !exists(&workspace, "x", cx));
    assert_eq!(selected(&workspace, cx).as_deref(), Some("beta.toml"));
    assert!(tree_has_keys(&workspace, cx), "Esc in the field goes back to the tree, not the tab");

    keys("enter a l p h a", cx);
    let error = Some("alpha.toml already exists".to_string());
    assert_eq!(renaming(&workspace, cx), Some(("alpha".into(), error.clone())), "said as it's typed");
    keys("enter", cx);
    assert_eq!(renaming(&workspace, cx), Some(("alpha".into(), error)), "Enter keeps it open");
    assert!(exists(&workspace, "beta", cx));
}

#[gpui_kit::test]
fn a_click_elsewhere_renames(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = tree(cx);
    let beta: PathBuf = card(&workspace, "beta", cx);
    workspace.update_in(cx, |this, window, cx| this.start_rename(beta, window, cx));
    draw(cx);
    keys("z", cx);
    // A row above beta's: the rows below shift as the name sorts anew.
    click("tree-row alpha.toml", cx);
    assert_eq!(renaming(&workspace, cx), None);
    assert!(exists(&workspace, "z", cx) && !exists(&workspace, "beta", cx), "the field losing the keys renames");
    assert_eq!(selected(&workspace, cx).as_deref(), Some("alpha.toml"), "and the click selects its row");
    assert!(tree_has_keys(&workspace, cx));
}
