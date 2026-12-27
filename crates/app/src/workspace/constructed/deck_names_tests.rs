//! A deck named as a file is ("test.toml"), typed everywhere a deck gets a
//! name: its file has one ending.
use card::decks::DeckFile;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::super::Workspace;
use super::import_tests::{click as press_button, paste};
use super::tests::{at, click, draw, library, rows, settle, window};

fn type_name(name: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input(name);
    cx.simulate_keystrokes("enter");
    settle(cx);
}

fn rename(view: &Entity<Workspace>, file: &str, name: &str, cx: &mut VisualTestContext) {
    let row = view.read_with(cx, |this, _| this.library().unwrap().collections_dir().join(file));
    view.update_in(cx, |this, window, cx| this.start_rename(row, window, cx));
    draw(cx);
    at(cx, "tree-rename-field".to_owned());
    type_name(name, cx);
}

fn decks(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<String> {
    let rows = rows(view, cx).into_iter();
    rows.filter_map(|row| row.strip_prefix("ALP/decks/").map(str::to_owned)).collect()
}

#[gpui_kit::test]
fn a_typed_ending_is_dropped_wherever_a_deck_is_named(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    library.new_collection(&["ALP".into()], None).unwrap();
    let (view, cx) = window(cx, &library);
    // New Deck….
    click(cx, "decks-plus ALP".to_owned());
    cx.update(|window, cx| window.within("popup-menu").click(0usize, cx));
    draw(cx);
    type_name("test.toml", cx);
    assert_eq!(decks(&view, cx), ["test.toml"]);
    assert_eq!(library.deck("ALP/test").unwrap().name, "test");
    // Renamed in its row; to its own name with the ending, it stays.
    rename(&view, "ALP/decks/test.toml", "Red.TOML", cx);
    assert_eq!(decks(&view, cx), ["Red.toml"]);
    rename(&view, "ALP/decks/Red.toml", "Red.toml", cx);
    assert_eq!(decks(&view, cx), ["Red.toml"]);
    // Duplicate….
    view.update_in(cx, |this, window, cx| this.ask_duplicate_deck("ALP/Red".into(), window, cx));
    draw(cx);
    type_name("Copy.toml", cx);
    assert_eq!(decks(&view, cx), ["Copy.toml", "Red.toml"]);
    // A pasted list's name.
    paste(&view, "ALP", "// Pasted.toml\n\n4 Bolt", cx);
    press_button(cx, "import-create");
    assert_eq!(decks(&view, cx), ["Copy.toml", "Pasted.toml", "Red.toml"]);
    // The agent's, in a new deck and a new name.
    let ask = |message: &str, cx: &mut VisualTestContext| {
        view.update_in(cx, |this, window, cx| this.agent.update(cx, |agent, cx| agent.ask(message, window, cx)));
        settle(cx);
    };
    ask("create a deck named Agent.toml with 60 Mountain", cx);
    assert_eq!(decks(&view, cx), ["Agent.toml", "Copy.toml", "Pasted.toml", "Red.toml"]);
    ask("rename it to Zed.toml", cx);
    assert_eq!(decks(&view, cx), ["Copy.toml", "Pasted.toml", "Red.toml", "Zed.toml"]);
}

/// His deck from before keeps its file until he renames it, in its row.
#[gpui_kit::test]
fn a_deck_with_a_doubled_ending_is_renamed_by_hand(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    library.new_collection(&["ALP".into()], None).unwrap();
    library.save_deck("ALP/test.toml", &DeckFile::named("test.toml")).unwrap();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| this.open_deck("ALP/test.toml", window, cx));
    settle(cx);
    assert_eq!(decks(&view, cx), ["test.toml.toml"], "left as it is");
    rename(&view, "ALP/decks/test.toml.toml", "test", cx);
    assert_eq!(decks(&view, cx), ["test.toml"]);
    assert_eq!(super::tests::active(&view, cx), "ALP/decks/test.toml", "its tab follows");
    assert_eq!(library.deck("ALP/test").unwrap().name, "test");
}
