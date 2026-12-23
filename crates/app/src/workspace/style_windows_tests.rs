//! Two windows on two sets: each window's style menus (a card's "Style ▾"
//! and set.toml's art style picker) list its own set's art styles, also
//! after the other set's styles change.

use std::path::Path;

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, VisualTestContext};

use super::Workspace;
use super::set_views_tests::{open_on, set_folder};
use crate::card_tab::{ArtStyleChoices, CardTab};
use crate::set_toml_view::SetTomlView;

/// A set whose `art styles/` holds one style, `id` named `name`.
fn set_with_style(id: &str, name: &str) -> tempfile::TempDir {
    let dir = set_folder("name = \"T\"\ncode = \"TST\"\n", &[("alpha", "name = \"Alpha\"\n")]);
    write_style(dir.path(), id, name);
    dir
}

fn write_style(root: &Path, id: &str, name: &str) {
    let styles = card::folders::art_styles_dir(root);
    std::fs::create_dir_all(&styles).unwrap();
    std::fs::write(styles.join(format!("{id}.toml")), format!("name = \"{name}\"\nprompt = \"{name}\"\n")).unwrap();
}

fn ids(choices: &ArtStyleChoices) -> Vec<String> {
    choices.styles.iter().map(|(id, _)| id.to_string()).collect()
}

/// Opens `alpha`'s tab and set.toml's Preview in `workspace`'s window.
fn open_views(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> (Entity<CardTab>, Entity<SetTomlView>) {
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    workspace.update_in(cx, |this, window, cx| this.open_path(root.join("card/alpha.toml"), window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    let card = workspace.read_with(cx, |this, _| this.active_card_tab().cloned()).expect("alpha's tab");
    workspace.update_in(cx, |this, window, cx| this.open_path(root.join("set.toml"), window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    let tab = workspace.read_with(cx, |this, _| this.active_card_tab().cloned()).expect("set.toml's tab");
    let set = tab.read_with(cx, |tab, _| tab.set_view_for_test()).expect("its Preview drew");
    (card, set)
}

#[gpui_kit::test]
fn each_window_lists_its_own_sets_art_styles(cx: &mut gpui_kit::TestAppContext) {
    let sea = set_with_style("sea-ink", "Sea Ink");
    let desert = set_with_style("desert-glow", "Desert Glow");
    let (sea_ws, cx) = open_on(sea.path(), cx);
    let (sea_card, sea_set) = open_views(&sea_ws, cx);
    // The second window opens on the other set, in the same app.
    let (desert_ws, cx) = open_on(desert.path(), cx);
    let (desert_card, desert_set) = open_views(&desert_ws, cx);

    let listed = |cx: &mut VisualTestContext, card: &Entity<CardTab>, set: &Entity<SetTomlView>| {
        let card = card.read_with(cx, |tab, cx| ids(&tab.art_style_choices(cx)));
        let set = set.read_with(cx, |view, _| ids(&view.art_style_choices()));
        (card, set)
    };
    let sea_ink = (vec!["sea-ink".to_string()], vec!["sea-ink".to_string()]);
    assert_eq!(listed(cx, &sea_card, &sea_set), sea_ink, "the first window, after the second opened");
    let desert_glow = vec!["desert-glow".to_string()];
    assert_eq!(listed(cx, &desert_card, &desert_set), (desert_glow.clone(), desert_glow));

    // A new style in the second set reaches only the second window.
    write_style(desert.path(), "dune", "Dune");
    desert_ws.update(cx, |this, cx| this.refresh_art_style_choices(cx));
    // (The second window is this context's: it draws again.)
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    assert_eq!(listed(cx, &sea_card, &sea_set), sea_ink, "the first window, after the second's styles changed");
    let both = vec!["desert-glow".to_string(), "dune".to_string()];
    assert_eq!(listed(cx, &desert_card, &desert_set), (both.clone(), both));
}
