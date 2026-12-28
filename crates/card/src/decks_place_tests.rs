//! Cards put in columns and rows by name: only those named move, whatever
//! the section was sorted by, and no copy is made or lost.
use super::super::super::tests::{library_cards, library_deck};
use super::super::*;

const MAIN: Part = Part::Main;

fn slot(key: &str) -> Slot {
    match BASICS.iter().position(|basic| *basic == key) {
        Some(index) => Slot::Basic(index),
        None => Slot::Card(key.into()),
    }
}

/// `part` as text: rows by `/`, columns by `|`, "4 SWE:shock".
fn shown(deck: &DeckFile, across: Option<usize>) -> String {
    let column = |column: &Vec<Slot>| {
        let piles = column.chunk_by(|a, b| a == b).map(|pile| {
            let name = match &pile[0] {
                Slot::Card(key) => key.split_once(':').map_or(key.as_str(), |(_, id)| id),
                Slot::Basic(index) => basic_name(*index),
            };
            format!("{} {name}", pile.len())
        });
        piles.collect::<Vec<_>>().join(", ")
    };
    let rows = deck.rows_shown(MAIN, across, &library_cards());
    let row = |row: &Vec<Vec<Slot>>| row.iter().map(column).collect::<Vec<_>>().join(" | ");
    rows.iter().map(row).collect::<Vec<_>>().join(" / ")
}

fn place(
    deck: &mut DeckFile,
    named: &[(&str, Option<u32>)],
    at: (usize, Option<usize>),
    across: Option<usize>,
) -> Result<bool> {
    let held = |deck: &DeckFile| Part::ALL.map(|part| (deck.counts(part), deck.basics_of(part)));
    let before = held(deck);
    let result = deck.place_cards(MAIN, &[to(named, at)], across, &library_cards());
    assert_eq!(held(deck), before, "every copy is still there");
    // What the file keeps is what shows.
    let read = DeckFile::parse(&deck.to_toml()).unwrap();
    assert_eq!(shown(&read, across), shown(deck, across));
    result.map(|placed| placed[0].moved)
}

fn to(named: &[(&str, Option<u32>)], (row, column): (usize, Option<usize>)) -> Place {
    Place { cards: named.iter().map(|(key, count)| (slot(key), *count)).collect(), row, column }
}

/// Two of four in one column and two in another, wherever they lay: a place
/// never takes what one before it in the same step got.
#[test]
fn copies_are_split_over_several_places() {
    let two = [("SWE:troll", Some(2))];
    for (first, second) in [(4, 5), (5, 4), (0, 6), (6, 0), (2, 5), (5, 2)] {
        let mut deck = library_deck();
        let places = [to(&two, (0, Some(first))), to(&two, (0, Some(second)))];
        let placed = deck.place_cards(MAIN, &places, None, &library_cards()).unwrap();
        assert_eq!((placed[0].column, placed[1].column), (first, second));
        let rows = deck.rows_shown(MAIN, None, &library_cards());
        let there = |c: usize| rows[0][c].iter().filter(|lies| **lies == slot("SWE:troll")).count();
        assert_eq!((there(first), there(second)), (2, 2), "{first} and {second}: {}", shown(&deck, None));
        // Again: nothing moves.
        assert!(deck.place_cards(MAIN, &places, None, &library_cards()).unwrap().iter().all(|placed| !placed.moved));
    }
    let mut deck = library_deck();
    let before = deck.clone();
    let three = to(&[("SWE:troll", Some(3))], (0, Some(5)));
    let err = deck.place_cards(MAIN, &[to(&two, (0, Some(4))), three], None, &library_cards()).unwrap_err();
    assert!(err.to_string().contains("too few for every place") && deck == before, "{err}");
    // Every one, said last, is every one.
    let all = to(&[("SWE:troll", None)], (0, Some(5)));
    deck.place_cards(MAIN, &[to(&two, (0, Some(4))), all], None, &library_cards()).unwrap();
    assert!(shown(&deck, None).ends_with("4 troll"), "{}", shown(&deck, None));
}

#[test]
fn a_sorted_section_becomes_columns_and_the_rest_keeps_its_place() {
    let mut deck = library_deck();
    let before = shown(&deck, None);
    let columns: Vec<&str> = before.split(" | ").collect();
    assert_eq!(columns[columns.len() - 2..], ["4 peak", "8 Mountain"], "{before}");
    // To a column past the last: those between stay empty.
    assert!(place(&mut deck, &[("SWE:shock", None), ("Mountain", Some(3))], (0, Some(6)), None).unwrap());
    assert_eq!(deck.layout.main.sort, Sort::Custom);
    let after = shown(&deck, None);
    let now: Vec<&str> = after.split(" | ").collect();
    assert_eq!((now.len(), now[6]), (7, "4 shock, 3 Mountain"), "{after}");
    let lands = columns.len() - 1;
    assert_eq!(now[lands], "5 Mountain");
    for (c, column) in columns.iter().enumerate().take(lands).filter(|(_, column)| !column.contains("shock")) {
        assert_eq!(now[c], *column);
    }
    // There already: nothing, however often it is asked.
    assert!(!place(&mut deck, &[("SWE:shock", None), ("Mountain", Some(3))], (0, Some(6)), None).unwrap());
    // One more Mountain than lie there.
    assert!(place(&mut deck, &[("Mountain", Some(4))], (0, Some(6)), None).unwrap());
    assert!(shown(&deck, None).ends_with("| 4 shock, 4 Mountain"), "{}", shown(&deck, None));
}

#[test]
fn a_row_is_the_next_one_at_most_and_without_a_column_the_first_free() {
    let mut deck = library_deck();
    let before = shown(&deck, None);
    let lands = [("NOR:peak", None), ("Mountain", None)];
    assert!(place(&mut deck, &lands, (1, None), None).unwrap());
    let one = before.strip_suffix(" | 4 peak | 8 Mountain").unwrap();
    assert_eq!(shown(&deck, None), format!("{one} / 4 peak, 8 Mountain"));
    assert!(!place(&mut deck, &lands, (1, None), None).unwrap(), "in the row already");
    // Beside them in their row; a row far below is the one after the last.
    assert!(place(&mut deck, &[("SWE:shock", Some(1))], (1, None), None).unwrap());
    let placed = deck.place_cards(MAIN, &[to(&[("NOR:owl", Some(1))], (9, Some(1)))], None, &library_cards()).unwrap();
    assert_eq!(placed, [Placed { row: 2, column: 1, moved: true }]);
    assert!(shown(&deck, None).ends_with(" / 4 peak, 8 Mountain | 1 shock /  | 1 owl"), "{}", shown(&deck, None));
}

#[test]
fn a_section_drawn_in_rows_is_placed_in_by_those() {
    let mut deck = library_deck();
    let flat = shown(&deck, None).replace(" / ", " | ");
    let columns: Vec<&str> = flat.split(" | ").collect();
    let drawn = shown(&deck, Some(2));
    assert_eq!(drawn.split(" / ").count(), columns.len().div_ceil(2), "{drawn}");
    assert!(place(&mut deck, &[("Mountain", Some(3))], (0, Some(0)), Some(2)).unwrap());
    let now = shown(&deck, None);
    assert_eq!(now.split(" / ").count(), drawn.split(" / ").count(), "it keeps the rows it was drawn in: {now}");
    assert!(now.starts_with(&format!("{}, 3 Mountain", columns[0])), "{now}");
}

#[test]
fn what_cant_be_placed_changes_nothing() {
    let mut deck = library_deck();
    let before = deck.clone();
    for (named, at, why) in [
        (("SWE:shock", None), (0, Some(64)), "at most 64 columns"),
        (("SWE:shock", None), (32, Some(0)), "at most 32 rows"),
        (("SWE:shock", Some(5)), (0, Some(3)), "has 4 SWE:shock, not 5"),
        (("SWE:shock", Some(0)), (0, Some(3)), "at least 1"),
        (("SWE:nothing", None), (0, Some(3)), "has no SWE:nothing"),
        (("Forest", None), (0, Some(3)), "has no Forest"),
    ] {
        let err = place(&mut deck, &[("NOR:owl", None), named], at, None).unwrap_err().to_string();
        assert!(err.contains(why), "{err}");
        assert!(deck == before);
    }
    deck.arrange(MAIN, Some(Sort::Custom), Some(Spread::Free), None, &library_cards());
    let free = deck.clone();
    let err = place(&mut deck, &[("NOR:owl", None)], (0, Some(0)), None).unwrap_err().to_string();
    assert!(
        err.contains("arranged freely") && deck == free && deck.rows_shown(MAIN, None, &library_cards()).is_empty()
    );
}

/// The widest section there may be, filled by name.
#[test]
fn the_last_place_there_is_can_be_filled() {
    let mut deck = library_deck();
    for row in 0..32 {
        assert!(place(&mut deck, &[("Mountain", Some(1))], (row, Some(63)), None).unwrap() || row == 0, "{row}");
    }
    let rows = deck.rows_shown(MAIN, None, &library_cards());
    assert!(rows.len() <= 32 && rows.iter().all(|row| row.len() <= 64));
}
