//! The file tree of a set with more cards than fit: rows below the fold
//! are scrolled to by the keys, by revealing the active tab and by the
//! mouse wheel, and a change to the files keeps the rows in place.

use std::path::PathBuf;

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Bounds, Entity, Modifiers, Pixels, ScrollDelta, ScrollWheelEvent, TestAppContext, VisualTestContext};
use gpui_kit::{point, px};

use super::Workspace;
use super::tests::{card, workspace};

/// More rows than the test window shows (24 points each).
const CARDS: usize = 120;

fn name(ix: usize) -> String {
    format!("c{ix:03}")
}

fn tree(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext, tempfile::TempDir) {
    let names: Vec<String> = (0..CARDS).map(name).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let (workspace, cx, dir) = workspace(&names, cx);
    workspace.update(cx, |this, cx| this.toggle_expanded(dir.path().join("card"), cx));
    cx.update(|_, cx| super::bind_keys(cx));
    cx.update(|window, _| window.activate_window());
    draw(cx);
    // The overview the workspace opens with is revealed at the tree's
    // end: start from the top.
    scroll_tree(24. * 1000., cx);
    (workspace, cx, dir)
}

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
}

fn row(file: &str, cx: &mut VisualTestContext) -> Option<Bounds<Pixels>> {
    cx.debug_bounds(Box::leak(format!("tree-row {file}").into_boxed_str()))
}

/// Whether `file`'s row is drawn inside the window.
fn in_view(file: &str, cx: &mut VisualTestContext) -> bool {
    let height = cx.update(|window, _| window.viewport_size().height);
    row(file, cx).is_some_and(|bounds| bounds.top() >= px(0.) && bounds.bottom() <= height)
}

/// The first card row wholly in the window, top down, and where it is.
fn top_row(cx: &mut VisualTestContext) -> Option<(String, Pixels)> {
    let height = cx.update(|window, _| window.viewport_size().height);
    (0..CARDS).map(|ix| format!("{}.toml", name(ix))).find_map(|file| {
        let bounds = row(&file, cx)?;
        (bounds.top() >= px(0.) && bounds.bottom() <= height).then_some((file, bounds.top()))
    })
}

fn selected(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<String> {
    workspace
        .read_with(cx, |this, _| this.tree_selected.as_ref().map(|path| super::render::file_name(path).to_string()))
}

fn active_tab(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<PathBuf> {
    workspace.read_with(cx, |this, cx| this.active_item().map(|item| item.path(cx).to_path_buf()))
}

/// Turns the wheel over the tree (the window's left 240 points).
fn scroll_tree(by: f32, cx: &mut VisualTestContext) {
    cx.simulate_event(ScrollWheelEvent {
        position: point(px(100.), px(500.)),
        delta: ScrollDelta::Pixels(point(px(0.), px(by))),
        ..Default::default()
    });
    draw(cx);
}

#[gpui_kit::test]
fn end_and_home_scroll_the_selected_row_into_view(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = tree(cx);
    let first = format!("{}.toml", name(0));
    let last = format!("{}.toml", name(CARDS - 1));
    assert!(in_view(&first, cx), "the first card shows");
    assert!(!in_view(&last, cx), "the last doesn't fit");

    let bounds = row(&first, cx).unwrap();
    // A row is as wide as the tree (240 points), whatever its name.
    assert!(bounds.size.width > px(220.), "{bounds:?}");
    cx.simulate_click(bounds.center(), Modifiers::default());
    draw(cx);
    cx.simulate_keystrokes("end");
    draw(cx);
    // The last rows are the set's pages under set.toml, after the cards.
    assert_eq!(selected(&workspace, cx).as_deref(), Some(".set-overview"));
    // Drawn once more: a scroll asked for while drawing shows next frame.
    draw(cx);
    assert!(in_view(&last, cx), "End scrolls to the end");
    assert!(!in_view(&first, cx));

    // The row scrolled to is where the mouse finds it.
    let bounds = row(&last, cx).unwrap();
    cx.simulate_click(bounds.center(), Modifiers::default());
    draw(cx);
    assert_eq!(active_tab(&workspace, cx), Some(card(&workspace, &name(CARDS - 1), cx)));

    cx.simulate_keystrokes("home");
    draw(cx);
    draw(cx);
    assert_eq!(selected(&workspace, cx).as_deref(), Some("card"));
    assert!(in_view("card", cx) && in_view(&first, cx), "Home scrolls back to the top");
}

#[gpui_kit::test]
fn opening_a_card_below_the_fold_scrolls_to_its_row(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = tree(cx);
    let file = format!("{}.toml", name(CARDS - 10));
    assert!(!in_view(&file, cx));
    let path = card(&workspace, &name(CARDS - 10), cx);
    workspace.update_in(cx, |this, window, cx| this.open_path(path, window, cx));
    draw(cx);
    draw(cx);
    assert_eq!(selected(&workspace, cx), Some(file.clone()), "Auto Reveal selects its row");
    assert!(in_view(&file, cx), "and scrolls to it");
}

#[gpui_kit::test]
fn the_wheel_scrolls_the_tree_and_a_new_file_keeps_the_rows_in_place(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = tree(cx);
    let (top, _) = top_row(cx).unwrap();
    assert_eq!(top, format!("{}.toml", name(0)));
    scroll_tree(-24. * 30., cx);
    let (top, y) = top_row(cx).unwrap();
    let ix: usize = top.trim_start_matches('c').trim_end_matches(".toml").parse().unwrap();
    assert!((25..=35).contains(&ix), "about 30 rows down: {top}");
    assert!(in_view(&top, cx));

    // A card added after the rows in view: they stay where they were.
    let added = workspace.read_with(cx, |this, cx| this.root(cx).join("card/zz_new.toml"));
    std::fs::write(&added, "name = \"Zz New\"\ntype_line = \"Creature\"\n").unwrap();
    workspace.update_in(cx, |this, window, cx| this.files_changed([added].into(), window, cx));
    draw(cx);
    draw(cx);
    assert!(row("zz_new.toml", cx).is_none() || !in_view("zz_new.toml", cx), "the new row is far below");
    assert_eq!(top_row(cx), Some((top.clone(), y)), "the rows didn't move");

    // Scrolled back up past the top, the first rows show again.
    scroll_tree(24. * 200., cx);
    assert_eq!(top_row(cx).map(|(file, _)| file), Some(format!("{}.toml", name(0))));
}

#[gpui_kit::test]
fn renaming_a_row_below_the_fold_shows_its_field_and_error(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = tree(cx);
    let file = format!("{}.toml", name(CARDS - 2));
    let path = card(&workspace, &name(CARDS - 2), cx);
    workspace.update_in(cx, |this, window, cx| this.open_path(path.clone(), window, cx));
    draw(cx);
    draw(cx);
    assert!(in_view(&file, cx));
    let before = row(&file, cx).unwrap();

    workspace.update_in(cx, |this, window, cx| this.start_rename(path, window, cx));
    draw(cx);
    cx.simulate_keystrokes("c 0 0 0");
    draw(cx);
    draw(cx);
    let error = workspace.read_with(cx, |this, _| this.renaming.as_ref().and_then(|r| r.error.clone()));
    assert_eq!(error.as_deref(), Some("c000.toml already exists"));
    let field = cx.debug_bounds("tree-rename-field").expect("the rename field is drawn");
    let height = cx.update(|window, _| window.viewport_size().height);
    assert!(field.top() >= px(0.) && field.bottom() <= height, "in view: {field:?}");
    // The error under the field makes its row taller.
    let after = row(&file, cx).unwrap();
    assert!(after.size.height > before.size.height, "{before:?} → {after:?}");
}

/// A guard on the tree's cost: rows far from the view aren't laid out at
/// all (with every row drawn, a frame of a 400-card tree took 18 ms
/// against 2.4 ms).
#[gpui_kit::test]
fn only_the_rows_in_view_are_drawn(cx: &mut TestAppContext) {
    let (_workspace, cx, _dir) = tree(cx);
    assert!(in_view(&format!("{}.toml", name(0)), cx));
    let drawn = (0..CARDS).filter(|ix| row(&format!("{}.toml", name(*ix)), cx).is_some()).count();
    assert!(drawn < CARDS / 2, "{drawn} of {CARDS} rows drawn");
}
