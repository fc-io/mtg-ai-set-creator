//! The right-click menu of an art version in a card's sidebar, with real
//! right-clicks: Open, Show in Finder and Move to Archive…; and the order
//! of the section's menus and buttons.

use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, Modifiers, SharedString, TestAppContext, VisualTestContext, point, px, size};

use super::tests::{card, workspace};
use super::{TabItem, Workspace};

const OPEN: usize = 0;
const REVEAL: usize = 1;
const ARCHIVE: usize = 3;

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
}

/// A set whose card alpha has art versions 1 to 3, `lines` in its TOML,
/// open with its sidebar.
fn alpha<'a>(
    lines: &str,
    cx: &'a mut TestAppContext,
) -> (Entity<Workspace>, PathBuf, &'a mut VisualTestContext, tempfile::TempDir) {
    let (workspace, cx, dir) = workspace(&["alpha"], cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    std::fs::create_dir_all(root.join("card art")).unwrap();
    for file in ["alpha.png", "alpha-2.png", "alpha-3.png"] {
        image::RgbaImage::new(4, 3).save(root.join("card art").join(file)).unwrap();
    }
    let path = card(&workspace, "alpha", cx);
    std::fs::write(&path, format!("name = \"alpha\"\ntype_line = \"Creature\"\n{lines}")).unwrap();
    cx.simulate_resize(size(px(1400.), px(2400.)));
    workspace.update_in(cx, |this, window, cx| this.open_path(path.clone(), window, cx));
    draw(cx);
    (workspace, root, cx, dir)
}

fn tile(file: &str) -> SharedString {
    format!("art-version-card art/{file}").into()
}

fn there(id: impl Into<gpui_kit::ElementId>, cx: &mut VisualTestContext) -> bool {
    let id = id.into();
    cx.update(|window, _| window.try_find(id).is_some())
}

fn right_click(file: &str, cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.right_click(tile(file), cx));
    draw(cx);
    assert!(there("popup-menu", cx));
}

fn choose(file: &str, item: usize, cx: &mut VisualTestContext) {
    right_click(file, cx);
    cx.update(|window, cx| window.within("popup-menu").click(item, cx));
    draw(cx);
}

fn click(id: &'static str, cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.click(id, cx));
    draw(cx);
}

/// alpha's version shown and those printed, from its file.
fn shown_and_printed(root: &std::path::Path) -> (Option<u32>, Vec<u32>) {
    let card = card::Card::from_toml(&std::fs::read_to_string(root.join("card/alpha.toml")).unwrap()).unwrap();
    let versions = card::art_versions::card_versions(root, &card);
    (card::art_versions::primary_number(&card, &versions), card::art_versions::printed_numbers(&card, &versions))
}

#[gpui_kit::test]
fn open_shows_the_image_in_a_tab(cx: &mut TestAppContext) {
    let (workspace, root, cx, _dir) = alpha("", cx);
    let before = std::fs::read_to_string(root.join("card/alpha.toml")).unwrap();
    choose("alpha-2.png", OPEN, cx);
    let active = workspace.read_with(cx, |this, _| this.active_item().cloned());
    assert!(matches!(active, Some(TabItem::Image(path)) if path == root.join("card art/alpha-2.png")));
    // The right-click didn't make it the version shown.
    assert_eq!(std::fs::read_to_string(root.join("card/alpha.toml")).unwrap(), before);
}

#[gpui_kit::test]
fn show_in_finder_reveals_the_file(cx: &mut TestAppContext) {
    let (_workspace, root, cx, _dir) = alpha("", cx);
    choose("alpha-3.png", REVEAL, cx);
    let revealed = cx.update(|_, cx| std::mem::take(&mut cx.default_global::<crate::reveal::Revealed>().0));
    assert_eq!(revealed, [root.join("card art/alpha-3.png")]);
}

#[gpui_kit::test]
fn move_to_archive_asks_then_moves_the_shown_version_and_restore_brings_it_back(cx: &mut TestAppContext) {
    let (workspace, root, cx, _dir) = alpha("art = \"card art/alpha-2.png\"\nprinted_art = [2, 3]\n", cx);
    let art = root.join("card art/alpha-2.png");
    let before = std::fs::read_to_string(root.join("card/alpha.toml")).unwrap();
    assert_eq!(shown_and_printed(&root), (Some(2), vec![2, 3]));
    choose("alpha-2.png", ARCHIVE, cx);
    assert!(art.is_file(), "it asks first");
    click("cancel-delete", cx);
    assert!(art.is_file() && !there("confirm-delete", cx));
    choose("alpha-2.png", ARCHIVE, cx);
    click("confirm-delete", cx);
    assert!(!art.exists() && !there(tile("alpha-2.png"), cx));
    assert_eq!(shown_and_printed(&root), (Some(3), vec![3]));
    let entries = card::archive::Archive::new(&root).list();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].original, "card art/alpha-2.png");
    // Restored from the archive: shown and printed again.
    let id = entries[0].id.clone();
    workspace.update_in(cx, |this, window, cx| this.restore_archived(&id, false, window, cx));
    draw(cx);
    assert!(art.is_file() && there(tile("alpha-2.png"), cx));
    assert_eq!(std::fs::read_to_string(root.join("card/alpha.toml")).unwrap(), before);
}

#[gpui_kit::test]
fn archiving_every_version_leaves_the_card_without_art(cx: &mut TestAppContext) {
    let (_workspace, root, cx, _dir) = alpha("art = \"card art/alpha-3.png\"\n", cx);
    // One not shown: the card keeps showing v3.
    for (file, shown) in [("alpha.png", Some(3)), ("alpha-3.png", Some(2)), ("alpha-2.png", None)] {
        choose(file, ARCHIVE, cx);
        click("confirm-delete", cx);
        assert_eq!(shown_and_printed(&root).0, shown, "after {file}");
    }
    assert!(!std::fs::read_to_string(root.join("card/alpha.toml")).unwrap().contains("art ="));
}

#[gpui_kit::test]
fn the_menu_takes_the_keys(cx: &mut TestAppContext) {
    let (workspace, root, cx, _dir) = alpha("", cx);
    right_click("alpha.png", cx);
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert!(!there("popup-menu", cx));
    right_click("alpha.png", cx);
    cx.simulate_keystrokes("down enter");
    draw(cx);
    let active = workspace.read_with(cx, |this, _| this.active_item().cloned());
    assert!(matches!(active, Some(TabItem::Image(path)) if path == root.join("card art/alpha.png")));
}

/// Whether `id` lies in the window.
fn in_view(id: &'static str, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, _| {
        let bounds = window.find(id).bounds();
        bounds.top() >= px(0.) && bounds.bottom() <= window.viewport_size().height
    })
}

#[gpui_kit::test]
fn the_question_scrolls_into_view(cx: &mut TestAppContext) {
    let (_workspace, _root, cx, _dir) = alpha("", cx);
    // As tall as the first tile shows, not what is under the tiles.
    let tile = cx.update(|window, _| window.find(tile("alpha.png")).bounds());
    cx.simulate_resize(size(px(1400.), tile.bottom()));
    draw(cx);
    choose("alpha.png", ARCHIVE, cx);
    draw(cx);
    assert!(in_view("confirm-delete", cx) && in_view("cancel-delete", cx));
}

#[gpui_kit::test]
fn no_tooltip_lies_over_the_menu(cx: &mut TestAppContext) {
    let (_workspace, _root, cx, _dir) = alpha("", cx);
    let at = cx.update(|window, _| window.find(tile("alpha.png")).bounds()).center();
    let wait_there = |by: f32, cx: &mut VisualTestContext| {
        cx.simulate_mouse_move(at + point(px(by), px(0.)), None, Modifiers::default());
        cx.executor().advance_clock(Duration::from_millis(700));
        draw(cx);
        cx.debug_bounds("deck-tip").is_some()
    };
    assert!(wait_there(0., cx), "the file's name");
    right_click("alpha.png", cx);
    assert!(!wait_there(-1., cx));
}

/// Each of `ids` is drawn wholly above the next.
fn assert_in_order(ids: &[&'static str], cx: &mut VisualTestContext) {
    let bounds: Vec<_> = ids.iter().map(|&id| cx.update(|window, _| window.find(id).bounds())).collect();
    for (ix, pair) in bounds.windows(2).enumerate() {
        assert!(pair[0].bottom() <= pair[1].top(), "{} is above {}: {pair:?}", ids[ix], ids[ix + 1]);
    }
}

#[gpui_kit::test]
fn the_tiles_precede_the_style_and_model_menus_and_generation(cx: &mut TestAppContext) {
    let (_workspace, _root, cx, _dir) = alpha("", cx);
    assert_in_order(&["card-art-style", "generate-art-1", "generate-with-reference"], cx);
    let style = cx.update(|window, _| window.find("card-art-style").bounds());
    let first = cx.update(|window, _| window.find(tile("alpha.png")).bounds());
    assert!(first.bottom() <= style.top());
    assert!(!there("add-art-version", cx));
    let [style, provider, model, action] = ["card-art-style", "card-art-provider", "card-art-model", "generate-art-1"]
        .map(|id| cx.update(|window, _| window.find(id).bounds()));
    for field in [style, provider, model] {
        assert_eq!(field.size.height, px(28.));
        assert_eq!(field.left(), action.left() + px(4.));
    }
    for (above, below) in [(style, provider), (provider, model), (model, action)] {
        assert_eq!(below.top() - above.bottom(), px(8.));
    }
}

#[gpui_kit::test]
fn the_style_menu_is_above_generate_art_on_both_faces(cx: &mut TestAppContext) {
    let faces = "layout = 'transform'\nart_prompt = ['A knight', 'The gate']\n\n[[faces]]\nname = 'Omega'\ntype_line = 'Creature'\nart_prompt = ['A wolf', 'The moon']\n";
    let (workspace, _root, cx, _dir) = alpha(faces, cx);
    for face in [0, 1] {
        cx.update(|window, cx| window.click(("sidebar-face", face), cx));
        draw(cx);
        let on = workspace.read_with(cx, |this, cx| this.active_card_tab().unwrap().read(cx).sidebar_face());
        assert_eq!(on, face);
        assert_in_order(&["card-art-style", "card-art-prompt", "generate-art-1", "generate-with-reference"], cx);
    }
}

#[gpui_kit::test]
fn card_art_menus_offer_only_connected_providers_and_their_models(cx: &mut TestAppContext) {
    use crate::art::symbol_model::Provider;
    use crate::card_tab::{ArtBackendName, ArtProviders};
    let (_workspace, _root, cx, _dir) = alpha("", cx);
    cx.update(|_, cx| {
        cx.set_global(ArtProviders(vec![Provider::OpenAi, Provider::Fal]));
        cx.set_global(ArtBackendName("OpenAI test".into()));
        cx.refresh_windows();
    });
    draw(cx);
    click("card-art-provider", cx);
    assert!(cx.debug_bounds("card-art-provider-openai").is_some());
    assert!(cx.debug_bounds("card-art-provider-fal").is_some());
    assert!(cx.debug_bounds("card-art-provider-codex").is_none());
    cx.simulate_keystrokes("escape");
    draw(cx);
    click("card-art-model", cx);
    assert!(cx.debug_bounds("card-art-model-gpt-image-2.6-sunburst").is_some());
    assert!(cx.debug_bounds("card-art-model-gpt-image-2.6-flare").is_some());
    let at = cx.debug_bounds("card-art-custom").unwrap().center();
    cx.simulate_click(at, Modifiers::default());
    draw(cx);
    assert!(there("art-model-use", cx));
    click("art-model-cancel", cx);
    assert!(there("card-art-model", cx));
}
