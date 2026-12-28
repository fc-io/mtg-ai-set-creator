//! "Put the bolts in column 3", asked in the panel and answered by the stub:
//! the open deck shows it at once, as one step of its own undo, and Undo and
//! Redo under the answer take it back and make it again, alone and with
//! other changes.
use card::decks::{DeckFile, Part, Slot, Sort};
use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::super::Workspace;
use super::agent_redo_tests::press_button;
use super::agent_sort_tests::{KEY, arranged, ask, press, save, shown};
use super::tests::{preview, settle, window};
use crate::deck_sections::test_row::pick_sort;

/// The column and row, from 1, of every copy of `key` in the main deck.
fn places(view: &Entity<Workspace>, key: &str, cx: &mut VisualTestContext) -> Vec<(usize, usize)> {
    let slot = if key == "Mountain" { Slot::Basic(3) } else { Slot::Card(key.into()) };
    let deck = shown(view, cx);
    let view = preview(view, KEY, cx);
    let rows = view.read_with(cx, |view, _| {
        deck.rows_shown(Part::Main, view.drawn(Part::Main).map(|drawn| drawn.columns), &view.pool.cards)
    });
    let mut out = Vec::new();
    for (r, row) in rows.iter().enumerate() {
        for (c, column) in row.iter().enumerate() {
            out.extend(column.iter().filter(|lies| **lies == slot).map(|_| (c + 1, r + 1)));
        }
    }
    out
}

fn open<'a>(
    library: &card::play::Library,
    cx: &'a mut TestAppContext,
) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    let (view, cx) = window(cx, library);
    view.update_in(cx, |this, window, cx| {
        this.right_open = true;
        this.open_deck(KEY, window, cx)
    });
    settle(cx);
    (view, cx)
}

#[gpui_kit::test]
fn cards_go_to_the_column_and_row_asked_for(cx: &mut TestAppContext) {
    let (_dir, library) = arranged();
    let (view, cx) = open(&library, cx);
    let before = shown(&view, cx);
    ask(&view, "put Bolt in column 5", cx);
    assert_eq!(places(&view, "ALP:bolt", cx), [(5, 1); 4]);
    assert_eq!(places(&view, "ALP:bear", cx), [(3, 1); 2], "not named, not moved");
    ask(&view, "lägg länderna på andra raden", cx);
    assert_eq!(places(&view, "Mountain", cx), [(1, 2); 3]);
    let both = shown(&view, cx);
    // The deck's own ⌘Z and ⌘⇧Z: a step each.
    press(&view, "secondary-z", cx);
    save(cx);
    assert_eq!(places(&view, "Mountain", cx), [(1, 1); 3]);
    press(&view, "secondary-z", cx);
    save(cx);
    assert!(shown(&view, cx).cards() == before.cards());
    press(&view, "secondary-shift-z secondary-shift-z", cx);
    save(cx);
    assert!(shown(&view, cx).cards() == both.cards());
    // Undo and Redo under the last answer: the same one step.
    press_button("undo", cx);
    assert_eq!(places(&view, "Mountain", cx), [(1, 1); 3]);
    press_button("redo", cx);
    assert!(shown(&view, cx).cards() == both.cards());
    press(&view, "secondary-z", cx);
    save(cx);
    assert_eq!(places(&view, "Mountain", cx), [(1, 1); 3]);
}

/// A sorted section, drawn in rows by the window's width: the column meant is
/// the one that shows, and it is columns arranged by hand from then on.
#[gpui_kit::test]
fn a_sorted_section_becomes_columns_as_it_is_drawn(cx: &mut TestAppContext) {
    let (_dir, library) = arranged();
    let (view, cx) = open(&library, cx);
    pick_sort(cx, "main", 0);
    save(cx);
    let sorted = shown(&view, cx);
    assert_eq!(sorted.layout.main.sort, Sort::Cost);
    ask(&view, "creatures left, spells right", cx);
    let now = shown(&view, cx);
    assert_eq!(now.layout.main.sort, Sort::Custom);
    assert_eq!((places(&view, "ALP:bear", cx), places(&view, "ALP:bolt", cx)), (vec![(1, 1); 2], vec![(2, 1); 4]));
    press_button("undo", cx);
    assert!(shown(&view, cx).cards() == sorted.cards());
    press_button("redo", cx);
    assert!(shown(&view, cx).cards() == now.cards());
}

/// With cards added in the same answer: one Undo for all of it.
#[gpui_kit::test]
fn placing_goes_with_an_answers_other_changes(cx: &mut TestAppContext) {
    let (_dir, library) = arranged();
    let (view, cx) = open(&library, cx);
    let before = shown(&view, cx);
    ask(&view, "add 1 Owl; put Owl in column 6; rename it to Birds", cx);
    let key = "SWE/Birds";
    let deck = library.deck(key).unwrap();
    assert_eq!((deck.count_of(Part::Main, "BET:owl"), deck.name.as_str()), (1, "Birds"));
    assert_eq!(deck.layout.main.columns[5], [Slot::Card("BET:owl".into())]);
    press_button("undo", cx);
    let now: DeckFile = library.deck(KEY).unwrap();
    assert!(now.cards() == before.cards() && now.name == before.name);
    press_button("redo", cx);
    assert!(library.deck(key).unwrap().cards() == deck.cards());
}

/// Many of a card, without a place asked for: piles of eight beside the
/// others, by how wide the open deck is drawn; asked for a column, they are
/// one.
#[gpui_kit::test]
fn many_added_go_in_piles_unless_a_column_is_asked_for(cx: &mut TestAppContext) {
    let (_dir, library) = arranged();
    let (view, cx) = open(&library, cx);
    let before = shown(&view, cx);
    let columns = |cx: &mut VisualTestContext| -> Vec<usize> {
        let main = shown(&view, cx).layout.main;
        let of = |column: &Vec<Slot>| column.iter().filter(|slot| **slot == Slot::Basic(1)).count();
        main.columns.iter().map(of).filter(|&n| n > 0).collect()
    };
    ask(&view, "add 20 Island", cx);
    assert_eq!(columns(cx), [8, 8, 4]);
    let drawn = preview(&view, KEY, cx).read_with(cx, |deck, _| deck.drawn(Part::Main).unwrap().columns);
    let main = shown(&view, cx).layout.main;
    assert!(main.rows.unwrap().iter().all(|&n| n <= drawn), "where it shows");
    for (c, column) in before.layout.main.columns.iter().enumerate() {
        assert_eq!(main.columns[c], *column, "nothing there moved");
    }
    press_button("undo", cx);
    assert!(shown(&view, cx).cards() == before.cards());
    press_button("redo", cx);
    assert_eq!(columns(cx), [8, 8, 4]);
    ask(&view, "put Island in column 6", cx);
    // A card named once stands for all twenty.
    assert_eq!((columns(cx), shown(&view, cx).basics.island), (vec![1], 20));
}
