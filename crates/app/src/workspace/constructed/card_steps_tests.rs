//! A deck's undo beside the rest of Constructed: tabs closed and opened
//! again, its TOML's own undo, the agent's and the sidebar's changes, and
//! the Undo of a deck moved to another collection.
use card::decks::{DeckFile, Part};
use card::play::{How, Library};
use gpui_kit::{Entity, Focusable as _, TestAppContext, VisualTestContext};

use super::super::Workspace;
use super::tests::{at, draw, library, overview, preview, settle, window};
use crate::card_tab::CardView;

/// Alpha's collection with Burn (4 bolts, 4 cards with only a name), and an
/// empty one of both sets.
fn burn() -> (tempfile::TempDir, Library) {
    let (dir, library) = library();
    library.new_collection(&["ALP".into()], None).unwrap();
    library.new_collection(&["ALP".into(), "BET".into()], Some("Both")).unwrap();
    let main = vec!["4 ALP:bolt".into(), "4 \"Lightning Bolt\"".into()];
    library.new_deck_from_in("ALP", "", "Burn", &DeckFile { main, ..Default::default() }).unwrap();
    (dir, library)
}

fn bolts(view: &Entity<Workspace>, key: &str, cx: &mut VisualTestContext) -> [u32; 2] {
    let deck = preview(view, key, cx);
    let text = deck.read_with(cx, |deck, _| deck.text().unwrap());
    let deck = DeckFile::parse(&text).unwrap();
    [Part::Main, Part::Sideboard].map(|part| deck.count_of(part, "ALP:bolt"))
}

fn move_one(view: &Entity<Workspace>, key: &str, cx: &mut VisualTestContext) {
    let from = at(cx, "deck-area main".to_owned());
    // Onto the tab first, so that the keys are the deck's.
    let deck = preview(view, key, cx);
    cx.update(|window, cx| deck.focus_handle(cx).focus(window, cx));
    let _ = from;
    deck.update(cx, |deck, cx| {
        deck.edit(cx, |deck, cards| {
            let bolt = card::decks::Slot::Card("ALP:bolt".into());
            deck.drop_copy(Some(Part::Main), (&bolt, 0), Part::Sideboard, None, cards)
        })
        .unwrap();
    });
    settle(cx);
}

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    settle(cx);
}

fn show(view: &Entity<Workspace>, key: &str, cx: &mut VisualTestContext) {
    view.update_in(cx, |this, window, cx| this.open_deck(key, window, cx));
    settle(cx);
}

#[gpui_kit::test]
fn the_steps_are_there_in_another_tab_and_after_a_move(cx: &mut TestAppContext) {
    let (_dir, library) = burn();
    let (view, cx) = window(cx, &library);
    show(&view, "ALP/Burn", cx);
    move_one(&view, "ALP/Burn", cx);
    move_one(&view, "ALP/Burn", cx);
    assert_eq!(bolts(&view, "ALP/Burn", cx), [2, 2]);
    // Another tab, and its own closed and opened again.
    view.update_in(cx, |this, window, cx| this.open_format_cards("ALP", window, cx));
    settle(cx);
    let path = view.read_with(cx, |this, _| this.deck_file("ALP/Burn").unwrap());
    view.update_in(cx, |this, window, cx| this.close_path(&path, window, cx));
    settle(cx);
    assert!(view.read_with(cx, |this, _| this.open_deck_view("ALP/Burn").is_none()));
    show(&view, "ALP/Burn", cx);
    press(cx, "secondary-z");
    assert_eq!(bolts(&view, "ALP/Burn", cx), [3, 1]);
    // Moved to another collection: its steps go along, and each undo is its
    // own. The deck's keys take no move back.
    view.update_in(cx, |this, window, cx| this.transfer("ALP/Burn", false, "Both/", How::Move, window, cx));
    settle(cx);
    assert!(library.deck("Both/Burn").is_ok() && view.read_with(cx, |this, _| this.can_undo_transfer()));
    press(cx, "secondary-z");
    assert_eq!(bolts(&view, "Both/Burn", cx), [4, 0]);
    press(cx, "secondary-z");
    assert!(library.deck("Both/Burn").is_ok(), "no step left: the move stays");
    press(cx, "secondary-shift-z");
    assert_eq!(bolts(&view, "Both/Burn", cx), [3, 1]);
    // Undo Move: the deck goes back with its cards as they are now.
    view.update_in(cx, |this, window, cx| this.undo_transfer(window, cx));
    settle(cx);
    assert!(library.deck("Both/Burn").is_err());
    assert_eq!(library.deck("ALP/Burn").unwrap().count_of(Part::Main, "ALP:bolt"), 3);
    assert!(library.deck("ALP/Burn").unwrap().main.contains(&"4 \"Lightning Bolt\"".to_owned()));
    let deck = preview(&view, "ALP/Burn", cx);
    cx.update(|window, cx| deck.focus_handle(cx).focus(window, cx));
    press(cx, "secondary-shift-z");
    assert_eq!(bolts(&view, "ALP/Burn", cx), [2, 2], "and the deck's steps go on");
    assert!(!view.read_with(cx, |this, _| this.can_undo_transfer()), "the move isn't undone twice");
}

#[gpui_kit::test]
fn the_sidebars_keys_and_the_tomls_are_not_the_decks(cx: &mut TestAppContext) {
    let (_dir, library) = burn();
    let (view, cx) = window(cx, &library);
    show(&view, "ALP/Burn", cx);
    move_one(&view, "ALP/Burn", cx);
    // The keys in the sidebar: nothing of the deck changes.
    view.update_in(cx, |this, window, cx| this.tree_focus.focus(window, cx));
    press(cx, "secondary-z");
    assert_eq!(bolts(&view, "ALP/Burn", cx), [3, 1]);
    // Typed in its TOML: the editor's undo is the text's, and the preview's
    // steps are over.
    let tab = view.read_with(cx, |this, _| this.active_card_tab().unwrap().clone());
    let set_view = |view: CardView, cx: &mut VisualTestContext| {
        tab.update_in(cx, |tab, window, cx| tab.set_view(view, window, cx));
        settle(cx);
    };
    set_view(CardView::Toml, cx);
    let text = preview(&view, "ALP/Burn", cx).read_with(cx, |deck, _| deck.text().unwrap());
    let typed = text.replace("3 ALP:bolt", "2 ALP:bolt");
    tab.update(cx, |tab, cx| tab.deck_typed(&typed, cx));
    settle(cx);
    assert_eq!(bolts(&view, "ALP/Burn", cx), [2, 1]);
    set_view(CardView::Preview, cx);
    let deck = preview(&view, "ALP/Burn", cx);
    cx.update(|window, cx| deck.focus_handle(cx).focus(window, cx));
    press(cx, "secondary-z");
    assert_eq!(bolts(&view, "ALP/Burn", cx), [2, 1]);
}

#[gpui_kit::test]
fn a_card_dropped_on_a_closed_deck_is_a_step_of_it(cx: &mut TestAppContext) {
    let (_dir, library) = burn();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| this.open_format_cards("ALP", window, cx));
    settle(cx);
    let _ = overview(&view, "ALP", cx);
    let (from, to) = (at(cx, "format-card ALP:bolt".to_owned()), at(cx, "deck-row ALP/Burn".to_owned()));
    super::tests::drag(cx, from, to);
    settle(cx);
    assert_eq!(library.deck("ALP/Burn").unwrap().count_of(Part::Main, "ALP:bolt"), 5);
    show(&view, "ALP/Burn", cx);
    draw(cx);
    press(cx, "secondary-z");
    assert_eq!(bolts(&view, "ALP/Burn", cx), [4, 0]);
}
