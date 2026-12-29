//! Several cards of a draft's deck area at once: the pool is the same
//! before and after, whatever moves.
use super::super::tests::{check, draft};
use super::super::*;
use super::CopyAt;

/// Its first 23 cards the deck, with 9 added basics and 2 in the sideboard.
fn built() -> Draft {
    let mut d = draft();
    d.working.main = d.pool(0)[..23].to_vec();
    d.working.basics = [0, 5, 0, 4, 0];
    d.working.side_basics = [0, 0, 0, 2, 0];
    d.repair_layout();
    d
}

/// What no move may change: the pool, and how many basics are added.
fn owned(d: &Draft) -> (Vec<Id>, [usize; 5]) {
    let mut cards: Vec<Id> = [true, false]
        .into_iter()
        .flat_map(|main| d.copies_shown(main))
        .filter_map(|(_, slot, _)| if let Slot::Card(id) = slot { Some(id) } else { None })
        .collect();
    cards.sort();
    (cards, std::array::from_fn(|i| d.working.basics[i] + d.working.side_basics[i]))
}

#[test]
fn a_group_move_never_makes_or_loses_a_card() {
    let mut d = built();
    let was = owned(&d);
    let mut pool = d.pool(0);
    pool.sort();
    assert_eq!(was.0, pool);
    // Many moves, each of every third card of both sides, to all kinds of
    // places.
    let flat = [(0, 0), (3, 2), (usize::MAX, 0), (1, usize::MAX)].map(|at| Some(Spot::from(at)));
    let cell = |row, column, index| Some(Spot::Cell(Cell { row, column, index, per_row: 6 }));
    let cells = [cell(0, 9, 0), cell(2, 1, 0), cell(1, 0, 3), cell(9, 90, 9)];
    let places: Vec<Option<Spot>> = flat.into_iter().chain([None]).chain(cells).collect();
    for (n, at) in places.into_iter().cycle().take(20).enumerate() {
        let all: Vec<CopyAt> = [d.copies_shown(true), d.copies_shown(false)].concat();
        let group: Vec<CopyAt> = all.into_iter().skip(n % 3).step_by(3).collect();
        let to = n % 2 == 0;
        let now = d.move_copies(&group, to, at, None).unwrap();
        assert_eq!(owned(&d), was, "move {n}");
        assert_eq!(now.len(), group.len());
        let shown = d.copies_shown(to);
        assert!(now.iter().all(|copy| shown.contains(copy)), "the cards moved are the ones selected after");
        check(&d);
        crate::draft::validate(&d).unwrap();
    }
}

#[test]
fn a_group_lands_together() {
    let mut d = built();
    let main = d.copies_shown(true);
    let group = [main[0], main[5], main[22], d.copies_shown(false)[3]];
    d.move_copies(&group, true, Some((usize::MAX, 0).into()), None).unwrap();
    let shown = d.layout.shown(&d);
    assert_eq!(shown.main.sort, Sort::Custom);
    assert_eq!(*shown.main.columns.last().unwrap(), group.map(|copy| copy.1));
    assert_eq!(d.working.main.len(), 23 + usize::from(matches!(group[3].1, Slot::Card(_))));
}

#[test]
fn removing_takes_basics_and_sends_cards_to_the_sideboard() {
    let mut d = built();
    let was = owned(&d);
    let main = d.copies_shown(true);
    let islands = main.iter().filter(|copy| copy.1 == Slot::Basic(1)).take(3);
    let cards = main.iter().filter(|copy| matches!(copy.1, Slot::Card(_))).take(4);
    let group: Vec<CopyAt> = islands.chain(cards).copied().collect();
    d.remove_copies(&group).unwrap();
    assert_eq!((owned(&d).0, d.working.main.len(), d.working.basics[1]), (was.0, 19, 2));
    check(&d);
}

#[test]
fn a_card_that_left_moves_nothing() {
    let mut d = built();
    let (card, basic) = (d.copies_shown(false)[0], (true, Slot::Basic(1), 5));
    let was = d.clone();
    assert!(d.move_copies(&[(true, card.1, 0)], false, None, None).is_err());
    assert!(d.move_copies(&[basic], false, None, None).is_err(), "there are five Islands");
    assert_eq!(d, was);
}

#[test]
fn the_deck_is_put_back_and_the_picks_stay() {
    let mut d = built();
    let was = d.arranged();
    let group = d.copies_shown(true)[2..9].to_vec();
    d.move_copies(&group, false, Some((0, 0).into()), None).unwrap();
    assert_ne!(d.arranged(), was);
    d.arrange(was.clone());
    assert_eq!(d.arranged(), was);
    // A card picked since is in the deck at every step.
    let mut before = was;
    let new = d.pool(0)[30];
    before.picked(new);
    d.arrange(before);
    assert!(d.working.main.contains(&new) && d.working.main.len() == 24);
    check(&d);
}

#[test]
fn a_draft_keeps_its_rows_and_reads_without_them() {
    let mut d = built();
    assert!(!serde_json::to_string(&d.layout).unwrap().contains("rows"), "as drafts from before");
    let first = d.copies_shown(true)[0];
    let at = Spot::Cell(Cell { row: 1, column: 3, index: 0, per_row: 20 });
    d.move_copies(&[first], true, Some(at), None).unwrap();
    let area = d.layout.shown(&d).main;
    let rows = area.rows.clone().unwrap();
    assert_eq!((rows.len(), rows[1]), (2, 4));
    assert_eq!(area.columns.last().unwrap(), &[first.1]);
    let text = serde_json::to_string(&d.layout).unwrap();
    let again: Layout = serde_json::from_str(&text).unwrap();
    assert_eq!(again, d.layout);
    // An older version leaves them out, and nonsense reads as none: no card
    // is lost.
    let rows_text = format!(",\"rows\":[{},4]", rows[0]);
    assert!(text.contains(&rows_text), "{text}");
    for other in ["", ",\"rows\":-3", ",\"rows\":[-1,\"a\"]", ",\"rows\":[9999999]"] {
        let mut read = d.clone();
        read.layout = serde_json::from_str(&text.replace(&rows_text, other)).unwrap();
        read.repair_layout();
        assert_eq!(owned(&read), owned(&d), "{other}");
    }
    // Sorted, it has none.
    d.sort_area(true, Sort::Color);
    assert_eq!(d.layout.main.rows, None);
}

#[test]
fn only_added_basics_are_doubled() {
    let mut d = built();
    d.working.add_basics(true, 1, 3);
    d.repair_layout();
    let was = d.clone();
    let card = d.copies_shown(true).into_iter().find(|copy| matches!(copy.1, Slot::Card(_))).unwrap();
    let had = d.working.basics[1];
    let island = |nth| (true, Slot::Basic(1), nth);
    // With one of the pool's: that one stays the only one.
    let now = d.duplicate_basics(&[card, island(0), island(1)]).unwrap();
    assert_eq!(now, [island(2), island(3)]);
    assert_eq!((d.working.basics[1], &d.working.main), (had + 2, &was.working.main));
    check(&d);
    let next = d.clone();
    let err = d.duplicate_basics(&[card]).unwrap_err().to_string();
    assert!(err.starts_with("Only added basic lands"), "{err}");
    assert!(d.duplicate_basics(&[island(99)]).is_err());
    assert_eq!(d, next);
}
