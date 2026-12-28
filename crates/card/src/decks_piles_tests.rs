//! Piles in a deck: what an answer's steps, an edit and a file make of them.
//! Where each goes in columns: `deck_piles`' own tests.
use super::super::tests::{library_cards, library_deck, piles};
use super::*;
use crate::play::{DeckOp, PlaceCards, apply_ops};

const MAIN: Part = Part::Main;

/// The library's deck without its Mountains: [4 shock] [2 owl] [4 troll]
/// [4 peak], in columns.
fn arranged() -> (DeckFile, BTreeMap<String, Card>) {
    let (mut deck, cards) = (library_deck(), library_cards());
    deck.basics = Basics::default();
    deck.sort_area(MAIN, Sort::Custom, &cards);
    (deck, cards)
}

/// The rows of the main deck, as the file says too.
fn rows(deck: &DeckFile) -> Vec<Vec<String>> {
    let cards = library_cards();
    let of = |deck: &DeckFile| {
        let shown = deck.shown_layout(&cards).main;
        let mut columns = piles(&shown.columns).into_iter().map(|column| column.join(" + "));
        let rows = shown.rows.unwrap_or(vec![shown.columns.len()]);
        rows.iter().map(|&n| columns.by_ref().take(n).collect::<Vec<String>>()).collect::<Vec<_>>()
    };
    let again = DeckFile::parse(&deck.to_toml()).unwrap();
    assert_eq!(of(&again), of(deck));
    of(deck)
}

fn drawn(columns: usize) -> DeckOp {
    DeckOp::Drawn { part: MAIN, columns, points: 1200, card: None }
}

fn set(card: &str, count: u32) -> DeckOp {
    DeckOp::Set { part: MAIN, card: card.into(), count }
}

fn made(columns: usize, ops: &[DeckOp]) -> DeckFile {
    let (mut deck, cards) = arranged();
    let ops: Vec<DeckOp> = std::iter::once(drawn(columns)).chain(ops.iter().cloned()).collect();
    apply_ops(&mut deck, &ops, &cards).unwrap();
    deck
}

const CARDS: [&str; 4] = ["4 SWE:shock", "2 NOR:owl", "4 SWE:troll", "4 NOR:peak"];

#[test]
fn an_answers_lands_go_together_beside_the_cards_or_below() {
    let lands = [set("Mountain", 12), set("Forest", 8)];
    let beside = [&CARDS[..], &["8 Mountain", "4 Mountain", "8 Forest"]].concat();
    assert_eq!(rows(&made(7, &lands)), [beside]);
    // Room for the Mountains alone: all of them below.
    assert_eq!(rows(&made(6, &lands)), [CARDS.to_vec(), vec!["8 Mountain", "4 Mountain", "8 Forest"]]);
}

#[test]
fn a_column_asked_for_is_one_and_later_answers_leave_it() {
    let place = |column| DeckOp::Place {
        part: MAIN,
        places: vec![PlaceCards { cards: vec![("Island".into(), None)], row: 0, column: Some(column) }],
        across: Some(8),
    };
    let mut deck = made(8, &[set("Island", 20), place(4)]);
    let want = [&CARDS[..], &["20 Island"]].concat();
    assert_eq!(rows(&deck)[0], want);
    let cards = library_cards();
    let ops = [drawn(8), set("Swamp", 9), DeckOp::Remove { part: MAIN, card: "SWE:shock".into(), count: Some(1) }];
    apply_ops(&mut deck, &ops, &cards).unwrap();
    let mut now = [want, vec!["8 Swamp", "1 Swamp"]].concat();
    now[0] = "3 SWE:shock";
    assert_eq!(rows(&deck)[0], now);
    // More of them: none in the tall pile. Fewer: the last ones go.
    apply_ops(&mut deck, &[drawn(8), set("Island", 23)], &cards).unwrap();
    now.push("3 Island");
    assert_eq!(rows(&deck)[0], now);
    apply_ops(&mut deck, &[drawn(8), set("Island", 20)], &cards).unwrap();
    now.pop();
    assert_eq!(rows(&deck), [now]);
}

#[test]
fn split_piles_are_as_if_just_added() {
    let (mut deck, cards) = arranged();
    let islands = vec![Slot::Basic(1); 20];
    deck.add_copies(&islands, MAIN, To::Column(2, 1), &cards).unwrap();
    assert_eq!(rows(&deck)[0][2], "1 SWE:troll + 20 Island + 3 SWE:troll");
    let splits = |deck: &DeckFile, c: usize| deck_piles::splits(&deck.shown_layout(&library_cards()).main.columns[c]);
    assert!(splits(&deck, 2) && !splits(&deck, 0));
    let held = deck.main_count();
    let wide = Some(Drawn { columns: 7, points: 1200, card: None });
    deck.split_piles(MAIN, 2, wide, &cards).unwrap();
    let mut want = [&CARDS[..], &["8 Island", "4 Island"]].concat();
    want[2] = "1 SWE:troll + 8 Island + 3 SWE:troll";
    assert_eq!((rows(&deck), deck.main_count()), (vec![want.into_iter().map(str::to_owned).collect()], held));
    deck.sort_area(MAIN, Sort::Cost, &cards);
    assert!(!splits(&deck, 3) && !splits(&deck, 4), "a sorted section has none to split");
    assert!(deck.split_piles(MAIN, 3, wide, &cards).is_err());
}

/// A sorted section may have more columns than one keeps without rows.
#[test]
fn a_sorted_section_of_many_piles_becomes_columns_as_it_shows() {
    let (mut deck, cards) = arranged();
    deck.basics = Basics::from_counts([60, 60, 60, 60, 60]);
    deck.sort_area(MAIN, Sort::Cost, &cards);
    let columns = deck.shown_layout(&cards).main.columns;
    assert!(columns.len() > MAX_COLUMNS && columns.iter().all(|column| column.len() <= PILE));
    deck.sort_area(MAIN, Sort::Custom, &cards);
    let again = DeckFile::parse(&deck.to_toml()).unwrap();
    assert_eq!(again.shown_layout(&cards).main.columns, columns);
}

#[test]
fn in_a_free_section_plus_adds_in_its_pile_and_a_file_keeps_the_piles() {
    let (mut deck, cards) = arranged();
    deck.arrange(MAIN, Some(Sort::Custom), Some(Spread::Free), None, &cards);
    let mut slots = vec![Slot::Basic(1); 20];
    slots.push(Slot::Card("SWE:giant".into()));
    let wide = Some(Drawn { columns: 9, points: 2000, card: None });
    let now = deck.add_copies(&slots, MAIN, To::Own(wide), &cards).unwrap();
    assert_eq!(now.len(), 21);
    let of = |deck: &DeckFile| {
        let deck = DeckFile::parse(&deck.to_toml()).unwrap();
        let places = deck.shown_layout(&library_cards()).main.places;
        deck_piles::free_piles(&places, &Slot::Basic(1)).iter().map(Vec::len).collect::<Vec<_>>()
    };
    assert_eq!(of(&deck), [8, 8, 4]);
    deck.add_copy(MAIN, &Slot::Basic(1), 3, &cards);
    assert_eq!((of(&deck), deck.basics.island), (vec![9, 8, 4], 21), "a person's own pile may be taller");
    deck.remove_copy(MAIN, &Slot::Basic(1), 0, &cards);
    assert_eq!(deck.basics.island, 20);
}
