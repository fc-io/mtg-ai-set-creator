//! The agent sorting a deck's sections, in a window: Fredrik's sentence
//! answered by the stub does what the Sort dropdown does, in the open deck
//! at once, as a step of the deck's own undo, and Undo under the answer
//! puts the arrangement back.
use std::fs;

use card::decks::{DeckFile, Part, Sort, Spread};
use card::play::{Library, deck_rel};
use gpui_kit::{Entity, Focusable as _, TestAppContext, VisualTestContext};

use super::super::Workspace;
use super::tests::{click, library, preview, settle, window};
use crate::deck_sections::test_row::{pick_layout, pick_sort};

pub(super) const KEY: &str = "SWE/test.toml";
const SENTENCE: &str = "sort cards in @collections/SWE/decks/test.toml.toml main deck area by mana cost";

/// The collection SWE with the deck test.toml, as his is called: bears
/// and bolts in one column, lands before them.
pub(super) fn arranged() -> (tempfile::TempDir, Library) {
    let (dir, library) = library();
    library.new_collection(&["ALP".into(), "BET".into()], Some("SWE")).unwrap();
    let text = r#"name = "test.toml"
main = ["2 ALP:bear", "4 ALP:bolt"]
sideboard = ["1 BET:owl"]

[basics]
mountain = 3

[layout.main]
sort = "custom"
columns = [[{ basic = "Mountain" }], [], ["ALP:bear", "ALP:bolt"]]
"#;
    library.save_deck(KEY, &DeckFile::parse(text).unwrap()).unwrap();
    library.commit(None).unwrap();
    (dir, library)
}

pub(super) fn ask(view: &Entity<Workspace>, message: &str, cx: &mut VisualTestContext) {
    view.update_in(cx, |this, window, cx| this.agent.update(cx, |agent, cx| agent.ask(message, window, cx)));
    settle(cx);
}

pub(super) fn shown(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> DeckFile {
    preview(view, KEY, cx).read_with(cx, |deck, _| deck.open.as_ref().unwrap().deck.clone())
}

pub(super) fn press(view: &Entity<Workspace>, keys: &str, cx: &mut VisualTestContext) {
    let deck = preview(view, KEY, cx);
    cx.update(|window, cx| deck.focus_handle(cx).focus(window, cx));
    cx.simulate_keystrokes(keys);
    settle(cx);
}

pub(super) fn save(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(std::time::Duration::from_secs(1));
    settle(cx);
}

/// ↶ Undo this reply, clicked under the last answer that has it.
pub(super) fn click_undo(cx: &mut VisualTestContext) {
    let shown = |ix: &usize| cx.debug_bounds(Box::leak(format!("agent-undo {ix}").into_boxed_str())).is_some();
    let ix = (0..40).rev().find(shown).expect("an answer to undo");
    click(cx, format!("agent-undo {ix}"));
    settle(cx);
}

#[gpui_kit::test]
fn his_sentence_sorts_the_main_deck_from_columns_and_from_free(cx: &mut TestAppContext) {
    let (_dir, library) = arranged();
    let file = library.root().join(deck_rel(KEY));
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| {
        this.right_open = true;
        this.open_deck(KEY, window, cx)
    });
    settle(cx);
    for from in [Spread::Columns, Spread::Free] {
        if from == Spread::Free {
            pick_layout(cx, "main", 1);
            save(cx);
        }
        let before = shown(&view, cx);
        assert_eq!((before.layout.main.sort, before.layout.main.spread), (Sort::Custom, from));
        // What the dropdown makes of it, by mouse, taken back by the keys.
        pick_sort(cx, "main", 0);
        let by_hand = shown(&view, cx);
        assert_eq!((by_hand.layout.main.sort, by_hand.layout.main.spread), (Sort::Cost, from));
        press(&view, "secondary-z", cx);
        save(cx);
        assert!(shown(&view, cx).cards() == before.cards());
        let bytes = fs::read_to_string(&file).unwrap();

        ask(&view, SENTENCE, cx);
        assert!(shown(&view, cx).cards() == by_hand.cards(), "from {from:?}, as the dropdown's");
        assert_eq!(library.deck(KEY).unwrap().to_toml(), shown(&view, cx).to_toml());
        let text = view.read_with(cx, |this, cx| this.agent.read(cx).chat_text());
        assert!(text.contains("Main Deck sort: Custom → Mana value"), "{text}");
        // One step of the deck's own, back and forth.
        press(&view, "secondary-z", cx);
        assert!(shown(&view, cx).cards() == before.cards(), "undone by the keys, from {from:?}");
        press(&view, "secondary-shift-z", cx);
        assert!(shown(&view, cx).cards() == by_hand.cards());
        save(cx);
        // Undo under the answer: the arrangement too, to the byte, and that
        // step is gone from the deck's, not the ones before it.
        click_undo(cx);
        assert_eq!(fs::read_to_string(&file).unwrap(), bytes);
        assert!(shown(&view, cx).cards() == before.cards());
        press(&view, "secondary-shift-z", cx);
        assert!(shown(&view, cx).cards() == by_hand.cards(), "redone by the keys");
        press(&view, "secondary-z", cx);
        save(cx);
        assert!(shown(&view, cx).cards() == before.cards());
    }
    // The step before the agent's: the pick of Free.
    press(&view, "secondary-z", cx);
    let main = shown(&view, cx).layout.main;
    assert_eq!((main.sort, main.spread), (Sort::Custom, Spread::Columns));
}

#[gpui_kit::test]
fn a_sort_there_already_is_said_and_a_change_of_cards_ends_the_steps(cx: &mut TestAppContext) {
    let (_dir, library) = arranged();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| this.open_deck(KEY, window, cx));
    settle(cx);
    ask(&view, "sortera efter färg", cx);
    assert_eq!(shown(&view, cx).layout.main.sort, Sort::Color);
    let commits = crate::deck_view::tests::all_commits(&library).len();
    ask(&view, "sort by color", cx);
    let text = view.read_with(cx, |this, cx| this.agent.read(cx).chat_text());
    assert!(text.contains("The Main Deck of test.toml is already sorted by color."), "{text}");
    assert_eq!(crate::deck_view::tests::all_commits(&library).len(), commits, "nothing written");
    // Cards of the agent's aren't the deck's to undo, as before.
    ask(&view, "add 1 Bear; sort by mana", cx);
    let now = shown(&view, cx);
    assert_eq!((now.count_of(Part::Main, "ALP:bear"), now.layout.main.sort), (3, Sort::Cost));
    press(&view, "secondary-z", cx);
    assert_eq!(shown(&view, cx), now);
}

/// A deck in no tab is sorted too, and has the step once it is opened.
#[gpui_kit::test]
fn a_closed_deck_is_sorted_and_undone_once_open(cx: &mut TestAppContext) {
    let (_dir, library) = arranged();
    let (view, cx) = window(cx, &library);
    let before = library.deck(KEY).unwrap();
    ask(&view, SENTENCE, cx);
    assert_eq!(library.deck(KEY).unwrap().layout.main.sort, Sort::Cost);
    view.update_in(cx, |this, window, cx| this.open_deck(KEY, window, cx));
    settle(cx);
    press(&view, "secondary-z", cx);
    assert!(shown(&view, cx).cards() == before.cards());
}

/// In a window so narrow that the columns wrap, Free and Columns take the
/// cards up where they show, as the dropdown's do.
#[gpui_kit::test]
fn free_and_columns_start_from_what_the_window_shows(cx: &mut TestAppContext) {
    let (_dir, library) = arranged();
    let mut deck = library.deck(KEY).unwrap();
    let text = deck.to_toml().replace("main = [", "main = [\n    \"1 \\\"One\\\"\",\n    \"1 BET:owl\",");
    deck = DeckFile::parse(&text).unwrap();
    let cards = std::collections::BTreeMap::new();
    deck.sort_area(Part::Main, Sort::Color, &cards);
    library.save_deck(KEY, &deck).unwrap();
    let (view, cx) = window(cx, &library);
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1000.), gpui_kit::px(1000.)));
    view.update_in(cx, |this, window, cx| this.open_deck(KEY, window, cx));
    settle(cx);
    let steps = [
        (true, 1, "sort it as free", (Sort::Color, Spread::Free)),
        (false, 2, "sort it by hand", (Sort::Custom, Spread::Free)),
        (true, 0, "sort it as columns", (Sort::Custom, Spread::Columns)),
        (true, 1, "sortera i fritt läge", (Sort::Custom, Spread::Free)),
    ];
    for (layout, item, words, want) in steps {
        let before = shown(&view, cx);
        match layout {
            true => pick_layout(cx, "main", item),
            false => pick_sort(cx, "main", item),
        }
        let by_hand = shown(&view, cx);
        assert_eq!((by_hand.layout.main.sort, by_hand.layout.main.spread), want);
        press(&view, "secondary-z", cx);
        save(cx);
        assert!(shown(&view, cx).cards() == before.cards());
        ask(&view, words, cx);
        let now = shown(&view, cx);
        assert_eq!(now.to_toml(), by_hand.to_toml(), "{words}");
        // The next from there.
        save(cx);
    }
}
