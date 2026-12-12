//! Go to File in a headless workspace: what finds what, ranking, opening
//! and closing, past the tree's filter.

use std::path::PathBuf;

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::super::Workspace;
use super::super::tests::{card, workspace};
use crate::palette::Palette;

/// A set with two cards and a few other files: Giant of Hesterslid in
/// Swedish too, a lore page with a title and other names, a keyword.
fn set(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext, tempfile::TempDir) {
    let (workspace, cx, dir) = workspace(&["giant", "bolt"], cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    std::fs::write(
        card(&workspace, "giant", cx),
        "name = \"Giant of Hesterslid\"\ntype_line = \"Creature — Giant\"\nmana_cost = \"{3}{R}\"\n\n\
         [lang.sv]\nname = \"Jätten i Hesterslid\"\n",
    )
    .unwrap();
    std::fs::write(card(&workspace, "bolt", cx), "name = \"Lightning Bolt\"\ntype_line = \"Instant\"\n").unwrap();
    std::fs::create_dir_all(root.join("lore/creature types")).unwrap();
    std::fs::write(root.join("lore/creature types/dragons.md"), "# Dragons of the Spire\n\nAlso known as: Wyrms\n")
        .unwrap();
    std::fs::create_dir_all(root.join("keywords")).unwrap();
    std::fs::write(root.join("keywords/skyward.toml"), "name = \"Skyward\"\n").unwrap();
    // Its art, and art whose letters are scattered through by "jatten".
    std::fs::create_dir_all(root.join("card art")).unwrap();
    for art in ["giant_of_hesterslid.png", "jade_battlement.png", "bushi_tenderfoot.jpg"] {
        std::fs::write(root.join("card art").join(art), "").unwrap();
    }
    // A file named after a card: the name beats a path that matches.
    std::fs::create_dir_all(root.join("notes/bolt")).unwrap();
    std::fs::write(root.join("notes/bolt/ideas.md"), "Lightning ideas\n").unwrap();
    workspace.update(cx, |this, cx| this.refresh_entries_from(cx));
    (workspace, cx, dir)
}

fn open_finder(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Entity<Palette> {
    workspace.update_in(cx, |this, window, cx| this.toggle_go_to_file(window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    workspace.read_with(cx, |this, _| this.palette.as_ref().expect("the finder").view.clone())
}

/// The rows' labels after typing `query`.
fn find(palette: &Entity<Palette>, query: &str, cx: &mut VisualTestContext) -> Vec<String> {
    let input = palette.read_with(cx, |palette, _| palette.query().clone());
    input.update_in(cx, |input, window, cx| input.set_value("", window, cx));
    cx.simulate_input(query);
    cx.run_until_parked();
    palette.read_with(cx, |palette, _| palette.shown())
}

fn active_file(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<PathBuf> {
    workspace.read_with(cx, |this, cx| this.active_item().map(|tab| tab.path(cx).to_path_buf()))
}

#[gpui_kit::test]
fn finds_a_card_the_filter_hides_and_opens_it(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = set(cx);
    cx.update(|_, cx| super::super::bind_keys(cx));
    // Instants only: the giant is hidden from the tree.
    workspace.update(cx, |this, cx| {
        this.filters.update(cx, |state, cx| state.change(|f| f.types = vec!["Instant".into()], cx))
    });
    cx.run_until_parked();
    let giant = card(&workspace, "giant", cx);
    let hidden = workspace.read_with(cx, |this, cx| this.search.hidden_cards(this.filters.read(cx).filter()));
    assert!(hidden.contains(&giant), "the filter hides the giant");

    let palette = open_finder(&workspace, cx);
    assert_eq!(find(&palette, "giant of", cx)[0], "Giant of Hesterslid");
    cx.simulate_keystrokes("enter");
    assert_eq!(active_file(&workspace, cx), Some(giant));
    assert!(workspace.read_with(cx, |this, _| this.palette.is_none()));
    // The filter stays.
    let types = workspace.read_with(cx, |this, cx| this.filters.read(cx).filter().types.clone());
    assert_eq!(types, ["Instant"]);
}

#[gpui_kit::test]
fn english_swedish_and_markdown_names_find_their_files(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = set(cx);
    let palette = open_finder(&workspace, cx);
    assert_eq!(find(&palette, "Giant of Hesterslid", cx)[0], "Giant of Hesterslid");
    assert_eq!(find(&palette, "Jätten i Hesterslid", cx)[0], "Giant of Hesterslid");
    // Diacritics and case fold.
    assert_eq!(find(&palette, "JATTEN i hest", cx)[0], "Giant of Hesterslid");
    assert_eq!(find(&palette, "dragons of the spire", cx)[0], "Dragons of the Spire");
    assert_eq!(find(&palette, "wyrms", cx)[0], "Dragons of the Spire");
    assert_eq!(find(&palette, "lore/creature types/dragons.md", cx)[0], "Dragons of the Spire");
    assert_eq!(find(&palette, "skyward", cx)[0], "Skyward");
}

#[gpui_kit::test]
fn a_name_finds_its_card_and_art_not_scattered_letters(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = set(cx);
    let palette = open_finder(&workspace, cx);
    assert_eq!(find(&palette, "jatten", cx), ["Giant of Hesterslid", "giant_of_hesterslid.png"]);
    assert_eq!(find(&palette, "gohe", cx)[..2], ["Giant of Hesterslid", "giant_of_hesterslid.png"]);
    assert_eq!(find(&palette, "lcd", cx), ["Dragons of the Spire"]);
}

#[gpui_kit::test]
fn a_name_match_ranks_above_a_path_match(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = set(cx);
    let palette = open_finder(&workspace, cx);
    // "bolt" is the card's file name and a folder in ideas.md's path.
    let rows = find(&palette, "bolt", cx);
    let card = rows.iter().position(|row| row == "Lightning Bolt").unwrap();
    let ideas = rows.iter().position(|row| row == "ideas.md").unwrap();
    assert!(card < ideas, "{rows:?}");
}

#[gpui_kit::test]
fn escape_closes_and_recent_files_come_first(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = set(cx);
    cx.update(|_, cx| super::super::bind_keys(cx));
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let keyword = root.join("keywords/skyward.toml");
    workspace.update_in(cx, |this, window, cx| this.open_path(keyword.clone(), window, cx));
    cx.run_until_parked();
    let palette = open_finder(&workspace, cx);
    assert_eq!(find(&palette, "", cx)[0], "Skyward");
    cx.simulate_keystrokes("escape");
    assert!(workspace.read_with(cx, |this, _| this.palette.is_none()));
    // ⌘P opens it, and again closes it.
    cx.simulate_keystrokes("secondary-p");
    assert!(workspace.read_with(cx, |this, _| this.palette.is_some()));
    cx.simulate_keystrokes("secondary-p");
    assert!(workspace.read_with(cx, |this, _| this.palette.is_none()));
}
