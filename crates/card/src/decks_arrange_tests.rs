//! Sort and Layout in every combination, and what a change of one keeps.
use super::super::super::tests::{library_cards, library_deck};
use super::*;
use crate::deck_rows::Cell;

const MAIN: Part = Part::Main;
const SORTS: [Sort; 3] = [Sort::Cost, Sort::Color, Sort::Custom];

/// As a window draws it whose cards are so wide.
fn drawn(columns: usize, width: f32) -> Option<Drawn> {
    let card = CardSize::new(width, width * 1.397, (width * 0.15).floor().max(15.));
    Some(Drawn { columns, points: 900, card: Some(card) })
}

fn deck() -> (DeckFile, BTreeMap<String, Card>) {
    let (mut deck, cards) = (library_deck(), library_cards());
    deck.basics.island = 20;
    deck.repair_layout(&cards);
    (deck, cards)
}

/// The deck's lines and lands, in no order.
fn held(deck: &DeckFile) -> Vec<String> {
    let mut all = Vec::new();
    for part in Part::ALL {
        all.extend(deck.lines(part).0.into_iter().map(|line| format!("{part:?} {} {}", line.count, line.key())));
        all.push(format!("{:?}", deck.basics_of(part).counts()));
    }
    all.sort();
    all
}

fn area(deck: &DeckFile, cards: &BTreeMap<String, Card>, drawn: Option<Drawn>) -> Area {
    let mut area = deck.shown_layout(cards).area(MAIN).clone();
    area.lie(drawn);
    area
}

fn saved(deck: &DeckFile) -> DeckFile {
    DeckFile::parse(&deck.to_toml()).unwrap()
}

fn is(area: &Area) -> (Sort, Spread) {
    (area.sort, area.spread)
}

#[test]
fn sorted_in_free_lies_as_its_columns_are_drawn_and_no_card_on_another_column() {
    let (mut deck, cards) = deck();
    for sort in [Sort::Cost, Sort::Color] {
        for (columns, width) in [(4, 165.), (7, 112.), (6, 134.)] {
            let how = drawn(columns, width);
            deck.arrange(MAIN, Some(sort), Some(Spread::Columns), how, &cards);
            let in_columns = area(&deck, &cards, how);
            deck.arrange(MAIN, None, Some(Spread::Free), how, &cards);
            let free = area(&deck, &cards, how);
            assert_eq!(is(&free), (sort, Spread::Free), "it stays sorted");
            assert_eq!(free.columns, in_columns.columns, "the same groups, order and piles of eight");
            assert_eq!(free.places, in_columns.places_of_columns(how));
            // By columns: none beside or under another lies on it.
            let mut from = 0;
            let mut boxes = Vec::new();
            for column in &free.columns {
                let own = &free.places[from..from + column.len()];
                assert!(column.len() <= PILE && own.iter().all(|(_, x, _)| *x == own[0].1));
                boxes.push((own[0].1, own[0].2, own[0].1 + width, own[column.len() - 1].2 + width * 1.397));
                from += column.len();
            }
            for (i, a) in boxes.iter().enumerate() {
                assert!(a.2 <= (width + 8.) * columns as f32, "wrapped to the width");
                for b in &boxes[i + 1..] {
                    assert!(a.2 <= b.0 || b.2 <= a.0 || a.3 <= b.1 || b.3 <= a.1, "{a:?} {b:?}");
                }
            }
            assert_eq!(area(&saved(&deck), &cards, how), free, "read back");
        }
    }
}

#[test]
fn a_file_says_sorted_and_free_so_that_older_versions_show_its_columns() {
    let (mut deck, cards) = deck();
    let how = drawn(6, 134.);
    deck.arrange(MAIN, Some(Sort::Color), Some(Spread::Free), how, &cards);
    let text = deck.to_toml();
    assert!(text.contains("sort = \"color\"") && text.contains("layout = \"free\""), "{text}");
    assert!(!text.contains("places") && !text.contains("card_width"), "{text}");
    // An older version that arranged it in columns left our keys behind:
    // columns it is, and sorted again it isn't free.
    let old = "main = [\"4 SWE:troll\"]\n[layout.main]\nlayout = \"free\"\ncard_width = 120\nsort = \"custom\"\n\
               columns = [[], [\"SWE:troll\"]]\n";
    let mut old = DeckFile::parse(old).unwrap();
    assert_eq!(is(&old.layout.main), (Sort::Custom, Spread::Columns));
    assert_eq!(old.shown_layout(&cards).main.columns.len(), 2);
    old.sort_area(MAIN, Sort::Cost, &cards);
    assert_eq!(is(&saved(&old).layout.main), (Sort::Cost, Spread::Columns));
    // Freely arranged is the sort `free`, as before there were two.
    deck.arrange(MAIN, Some(Sort::Custom), None, how, &cards);
    let text = deck.to_toml();
    assert!(text.contains("sort = \"free\"") && text.contains("card_width = 134"), "{text}");
    assert!(!text.contains("layout = \"free\""), "{text}");
    // A layout of a newer version stays as it was, until it is changed.
    let new = "main = [\"4 SWE:troll\"]\n\n[layout.main]\nlayout = \"stack\"\nsort = \"color\"\n";
    let mut new = DeckFile::parse(new).unwrap();
    assert_eq!(is(&new.layout.main), (Sort::Color, Spread::Columns));
    assert!(new.to_toml().contains("layout = \"stack\""));
    new.arrange(MAIN, None, Some(Spread::Free), None, &cards);
    assert!(new.to_toml().contains("layout = \"free\""));
}

#[test]
fn old_free_files_read_as_before_and_are_written_the_same() {
    let text = "main = [\"2 SWE:troll\", \"1 NOR:owl\"]\n\n[layout.main]\nsort = \"free\"\nplaces = [{ card = \
                \"SWE:troll\", x = 40, y = 30 }, { card = \"NOR:owl\", x = 170.5, y = 30 }]\n";
    let deck = DeckFile::parse(text).unwrap();
    let area = area(&deck, &library_cards(), drawn(6, 134.));
    assert_eq!((is(&area), area.card_width), ((Sort::Custom, Spread::Free), None));
    let at: Vec<_> = area.places.iter().map(|(_, x, y)| (*x, *y)).collect();
    assert_eq!(at, [(40., 30.), (40., 54.), (170.5, 30.)]);
    let again = deck.to_toml();
    assert!(!again.contains("card_width") && !again.contains("layout = "), "{again}");
    assert_eq!(DeckFile::parse(&again).unwrap(), deck);
}

#[test]
fn from_columns_to_free_every_card_stays_where_it_is_drawn_and_comes_back() {
    let (mut deck, cards) = deck();
    for (columns, width) in [(4, 165.), (7, 112.), (6, 134.4)] {
        let how = drawn(columns, width);
        deck.arrange(MAIN, Some(Sort::Cost), Some(Spread::Columns), how, &cards);
        // By hand, with a gap, an empty row, a card before the others.
        let troll = Slot::Card("SWE:troll".into());
        let cell = |row, column| To::Cell(Cell { row, column, index: 0, per_row: columns });
        let copy = |nth| vec![CopyAt { part: MAIN, slot: troll.clone(), nth }];
        deck.move_copies(&copy(1), MAIN, cell(0, 12), &cards).unwrap();
        deck.move_copies(&copy(0), MAIN, cell(6, 3), &cards).unwrap();
        let before = area(&deck, &cards, how);
        let all = held(&deck);
        deck.arrange(MAIN, None, Some(Spread::Free), how, &cards);
        let free = area(&deck, &cards, how);
        assert_eq!((is(&free), free.card_width), ((Sort::Custom, Spread::Free), Some(width)));
        assert_eq!(free.places, before.places_of_columns(how));
        // In a window of another width, and from the file, too.
        let mut again = saved(&deck);
        let moved = again.arrange(MAIN, None, Some(Spread::Columns), drawn(3, 90.), &cards);
        let after = area(&again, &cards, how);
        assert_eq!((&after.columns, &after.rows), (&before.columns, &before.rows));
        assert_eq!((moved, held(&again)), (Moved::new(), all));
    }
}

#[test]
fn sorting_and_layout_are_two_choices_in_every_order() {
    let (mut deck, cards) = deck();
    let (how, all) = (drawn(6, 134.), held(&deck));
    for from in SORTS {
        for to in SORTS {
            for (a, b) in [(Spread::Columns, Spread::Free), (Spread::Free, Spread::Columns)] {
                deck.arrange(MAIN, Some(Sort::Cost), Some(a), how, &cards);
                deck.arrange(MAIN, Some(from), None, how, &cards);
                assert_eq!(is(&deck.layout.main), (from, a), "a sort keeps the layout");
                let sorted = area(&deck, &cards, how);
                deck.arrange(MAIN, None, Some(b), how, &cards);
                assert_eq!(is(&deck.layout.main), (from, b), "a layout keeps the sort");
                deck.arrange(MAIN, Some(to), None, how, &cards);
                assert_eq!(is(&deck.layout.main), (to, b));
                assert_eq!(held(&deck), all);
                if to == Sort::Custom {
                    // By hand from now on, all as it lay.
                    let now = area(&deck, &cards, how);
                    let places = if b == Spread::Free { now.places } else { now.places_of_columns(how) };
                    let was = if a == Spread::Free { sorted.places } else { sorted.places_of_columns(how) };
                    let order = |mut places: Vec<(Slot, f32, f32)>| {
                        places.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.2.total_cmp(&b.2)));
                        places
                    };
                    assert_eq!(order(places), order(was), "{from:?} {a:?}");
                }
            }
        }
    }
}

#[test]
fn a_card_dropped_in_a_sorted_free_area_leaves_the_others_where_they_lay() {
    let (mut deck, cards) = deck();
    let how = drawn(4, 134.);
    let troll = Slot::Card("SWE:troll".into());
    deck.arrange(MAIN, Some(Sort::Color), Some(Spread::Free), how, &cards);
    let before = area(&deck, &cards, how);
    let copy = CopyAt { part: MAIN, slot: troll.clone(), nth: 1 };
    let was = before.nth_place(&troll, 1).unwrap();
    let to = To::Free { x: 333.3, y: 222.2, held: 0, drawn: how };
    deck.move_copies(&[copy], MAIN, to, &cards).unwrap();
    let after = area(&deck, &cards, None);
    assert_eq!(is(&after), (Sort::Custom, Spread::Free));
    let mut want = before.places.clone();
    want.remove(was);
    want.push((troll.clone(), 333.3, 222.2));
    assert_eq!(after.places, want);
    // Added without a place, the sort says where, and it stays sorted.
    deck.arrange(MAIN, Some(Sort::Color), None, how, &cards);
    let n = area(&deck, &cards, how).places.len();
    deck.add_copies(&[troll.clone(), Slot::Basic(0)], MAIN, To::Own(how), &cards).unwrap();
    deck.add_copy(MAIN, &troll, 0, &cards);
    deck.remove_copy(MAIN, &Slot::Basic(0), 0, &cards);
    let now = area(&deck, &cards, how);
    assert_eq!((is(&now), now.places.len()), ((Sort::Color, Spread::Free), n + 2));
    assert_eq!(now.places, now.places_of_columns(how));
    // Chosen again after a drag, it sorts again, in the layout one is in.
    deck.move_copies(&[CopyAt { part: MAIN, slot: troll, nth: 0 }], MAIN, to, &cards).unwrap();
    deck.arrange(MAIN, Some(Sort::Color), None, how, &cards);
    assert_eq!(area(&deck, &cards, how), now);
}

#[test]
fn a_copy_that_counts_as_another_in_columns_is_told() {
    let (mut deck, cards) = deck();
    let (how, troll) = (drawn(6, 134.), Slot::Card("SWE:troll".into()));
    deck.arrange(MAIN, Some(Sort::Custom), Some(Spread::Free), how, &cards);
    // The last by its place in the file, the first from the left.
    let to = To::Free { x: -400., y: 24., held: 0, drawn: how };
    let now = deck.move_copies(&[CopyAt { part: MAIN, slot: troll.clone(), nth: 0 }], MAIN, to, &cards).unwrap();
    assert_eq!(now[0].nth, 3);
    let moved = deck.arrange(MAIN, None, Some(Spread::Columns), how, &cards);
    assert!(moved.contains(&(troll.clone(), 3, 0)), "{moved:?}");
    assert_eq!(area(&deck, &cards, how).columns[0], [troll]);
}
