//! Several copies at once: where they land, that none is made or lost, and
//! that lines of cards with only a name stay as they are.
use super::super::super::tests::{library_cards, library_deck, piles};
use super::super::*;
use super::{CopyAt, To};

fn slot(key: &str) -> Slot {
    match BASICS.iter().position(|basic| *basic == key) {
        Some(index) => Slot::Basic(index),
        None => Slot::Card(key.into()),
    }
}

fn at(part: Part, key: &str, nth: usize) -> CopyAt {
    CopyAt { part, slot: slot(key), nth }
}

/// The library's deck (4 shock, 2 owl, 4 troll, 4 peak, 8 Mountains; 2
/// giants in the sideboard) arranged by hand.
fn arranged() -> (DeckFile, BTreeMap<String, Card>) {
    let (mut deck, cards) = (library_deck(), library_cards());
    deck.sort_area(Part::Main, Sort::Custom, &cards);
    (deck, cards)
}

fn shown(deck: &DeckFile, part: Part) -> Vec<Vec<String>> {
    piles(&deck.shown_layout(&library_cards()).area(part).columns)
}

/// The copies of every card in all of the deck.
fn held(deck: &DeckFile) -> BTreeMap<String, u32> {
    let mut held = BTreeMap::new();
    for part in Part::ALL {
        for (key, n) in deck.counts(part) {
            *held.entry(key).or_default() += n;
        }
        for (index, n) in deck.basics_of(part).counts().into_iter().enumerate() {
            *held.entry(basic_name(index).to_owned()).or_default() += n;
        }
    }
    held
}

/// `now` are copies the deck shows, those of `keys` in that order.
fn are(deck: &DeckFile, now: &[CopyAt], keys: &[&str]) {
    assert_eq!(now.iter().map(|copy| copy.slot.clone()).collect::<Vec<_>>(), keys.map_slots());
    let all = deck.copies_shown(now[0].part, &library_cards());
    assert!(now.iter().all(|copy| all.contains(copy)), "{now:?}");
}

trait Slots {
    fn map_slots(&self) -> Vec<Slot>;
}

impl Slots for [&str] {
    fn map_slots(&self) -> Vec<Slot> {
        self.iter().map(|key| slot(key)).collect()
    }
}

#[test]
fn a_group_lands_together_in_its_order() {
    let (mut deck, cards) = arranged();
    let before = held(&deck);
    // [4 shock] [2 owl] [4 troll] [4 peak] [8 Mountain]
    let group = [
        at(Part::Main, "SWE:shock", 1),
        at(Part::Main, "SWE:shock", 3),
        at(Part::Main, "SWE:troll", 0),
        at(Part::Main, "Mountain", 7),
    ];
    let now = deck.move_copies(&group, Part::Main, To::Column(1, 1), &cards).unwrap();
    let want = [
        vec!["2 SWE:shock"],
        vec!["1 NOR:owl", "2 SWE:shock", "1 SWE:troll", "1 Mountain", "1 NOR:owl"],
        vec!["3 SWE:troll"],
        vec!["4 NOR:peak"],
        vec!["7 Mountain"],
    ];
    assert_eq!(shown(&deck, Part::Main), want);
    are(&deck, &now, &["SWE:shock", "SWE:shock", "SWE:troll", "Mountain"]);
    assert_eq!(now.iter().map(|copy| copy.nth).collect::<Vec<_>>(), [2, 3, 0, 0]);
    // Down its own column: the place is as it was before they left.
    let now = deck.move_copies(&now[..2], Part::Main, To::Column(1, 5), &cards).unwrap();
    let want = ["1 NOR:owl", "1 SWE:troll", "1 Mountain", "2 SWE:shock", "1 NOR:owl"];
    assert_eq!(shown(&deck, Part::Main)[1], want);
    // Selected all along: to a new column, then another section.
    let now = deck.move_copies(&now, Part::Main, To::Column(9, 0), &cards).unwrap();
    assert_eq!(shown(&deck, Part::Main)[5], ["2 SWE:shock"]);
    let now = deck.move_copies(&now, Part::Interest, To::Column(0, 0), &cards).unwrap();
    assert_eq!((shown(&deck, Part::Interest), now.len()), (vec![vec!["2 SWE:shock".to_owned()]], 2));
    assert_eq!(held(&deck), before);
    // The file says the same.
    let again = DeckFile::parse(&deck.to_toml()).unwrap();
    assert_eq!(Part::ALL.map(|part| shown(&again, part)), Part::ALL.map(|part| shown(&deck, part)));
}

#[test]
fn a_group_from_several_sections_goes_where_the_section_puts_it() {
    let (mut deck, cards) = arranged();
    let before = held(&deck);
    let group = [at(Part::Main, "SWE:shock", 0), at(Part::Main, "Mountain", 2), at(Part::Sideboard, "SWE:giant", 1)];
    let now = deck.move_copies(&group, Part::Sideboard, To::Own(None), &cards).unwrap();
    assert_eq!(shown(&deck, Part::Sideboard), [vec!["1 SWE:shock"], vec!["2 SWE:giant"], vec!["1 Mountain"]]);
    assert_eq!(now.len(), 3, "the giant that was there stays in the group");
    assert!(now.contains(&at(Part::Sideboard, "SWE:giant", 1)));
    // Into an area arranged by hand: each joins its others, and which
    // copies they are follows.
    let (mut deck, cards) = arranged();
    deck.move_copies(&[at(Part::Main, "SWE:shock", 0)], Part::Main, To::Column(9, 0), &cards).unwrap();
    deck.move_copies(&[at(Part::Main, "SWE:shock", 0)], Part::Sideboard, To::Own(None), &cards).unwrap();
    // [2 shock] … [1 shock]; one comes back beside the two, the last one
    // selected with it.
    let group = [at(Part::Main, "SWE:shock", 2), at(Part::Sideboard, "SWE:shock", 0)];
    let now = deck.move_copies(&group, Part::Main, To::Own(None), &cards).unwrap();
    assert_eq!(shown(&deck, Part::Main)[0], ["3 SWE:shock"]);
    assert_eq!(now, [at(Part::Main, "SWE:shock", 3), at(Part::Main, "SWE:shock", 2)]);
    assert_eq!(held(&deck), before);
}

#[test]
fn a_free_area_keeps_how_they_lie_to_each_other() {
    let (mut deck, cards) = arranged();
    deck.arrange(Part::Main, Some(Sort::Custom), Some(Spread::Free), None, &cards);
    let before = held(&deck);
    let places = |deck: &DeckFile, copies: &[CopyAt]| -> Vec<(f32, f32)> {
        let shown = deck.shown_layout(&library_cards());
        copies.iter().map(|copy| super::spot(shown.area(copy.part), &copy.slot, copy.nth)).collect()
    };
    let group = [at(Part::Main, "SWE:shock", 1), at(Part::Main, "SWE:troll", 0), at(Part::Main, "NOR:peak", 3)];
    let was = places(&deck, &group);
    let by = |now: &[(f32, f32)], n: usize| (now[n].0 - now[0].0, now[n].1 - now[0].1);
    // Held by the troll.
    let to = To::Free { x: 700., y: 400., held: 1, drawn: None };
    let group = deck.move_copies(&group, Part::Main, to, &cards).unwrap();
    let now = places(&deck, &group);
    assert_eq!(now[1], (700., 400.));
    assert_eq!((by(&now, 1), by(&now, 2)), (by(&was, 1), by(&was, 2)));
    // Past the edge too: the held one exactly there, none pushed in, and
    // the file has them where they are.
    let group = deck.move_copies(&group, Part::Main, To::Free { x: 0., y: 0., held: 1, drawn: None }, &cards).unwrap();
    let now = places(&deck, &group);
    assert_eq!((by(&now, 1), by(&now, 2)), (by(&was, 1), by(&was, 2)));
    assert_eq!(now[1], (0., 0.));
    assert!(now.iter().any(|(x, y)| *x < 0. || *y < 0.), "{now:?}");
    let again = DeckFile::parse(&deck.to_toml()).unwrap();
    assert_eq!(places(&again, &group), now);
    assert_eq!(held(&deck), before);
    // From columns to a free area: as the columns lie.
    deck.arrange(Part::Sideboard, Some(Sort::Custom), Some(Spread::Free), None, &cards);
    deck.sort_area(Part::Main, Sort::Cost, &cards);
    let group = [at(Part::Main, "SWE:shock", 0), at(Part::Main, "SWE:shock", 1), at(Part::Main, "NOR:owl", 0)];
    let group =
        deck.move_copies(&group, Part::Sideboard, To::Free { x: 50., y: 60., held: 0, drawn: None }, &cards).unwrap();
    assert_eq!(places(&deck, &group), [(50., 60.), (50., 84.), (223., 60.)]);
    assert_eq!(held(&deck), before);
}

#[test]
fn copies_are_added_and_removed_together() {
    let (mut deck, cards) = arranged();
    let new = [slot("SWE:giant"), slot("\"Lightning Bolt\""), slot("Island")];
    let now = deck.add_copies(&new, Part::Main, To::Column(0, 1), &cards).unwrap();
    assert_eq!(
        shown(&deck, Part::Main)[0],
        ["1 SWE:shock", "1 SWE:giant", "1 \"Lightning Bolt\"", "1 Island", "3 SWE:shock"]
    );
    let mut out = now.clone();
    out.push(at(Part::Main, "SWE:shock", 3));
    out.push(at(Part::Sideboard, "SWE:giant", 0));
    deck.remove_copies(&out, &cards).unwrap();
    assert_eq!(shown(&deck, Part::Main)[0], ["3 SWE:shock"]);
    assert_eq!((deck.count_of(Part::Sideboard, "SWE:giant"), deck.basics.island), (1, 0));
}

#[test]
fn lines_with_only_a_name_and_lines_that_dont_read_stay_as_written() {
    let text =
        "name = \"Mine\"\nmain = [\"4 \\\"Lightning Bolt\\\"\", \"3 SWE:shock\", \"what is this\", \"2 XYZ:gone\"]\n";
    let (mut deck, cards) = (DeckFile::parse(text).unwrap(), library_cards());
    let bolts: Vec<_> = (0..4).map(|nth| at(Part::Main, "\"Lightning Bolt\"", nth)).collect();
    // Arranged within its section, no line changes.
    deck.move_copies(&bolts[1..3], Part::Main, To::Column(9, 0), &cards).unwrap();
    let mut lines = deck.main.clone();
    lines.sort();
    assert_eq!(lines, ["2 XYZ:gone", "3 SWE:shock", "4 \"Lightning Bolt\"", "what is this"]);
    let group = [bolts, vec![at(Part::Main, "XYZ:gone", 0), at(Part::Main, "XYZ:gone", 1)]].concat();
    let now = deck.move_copies(&group, Part::Sideboard, To::Own(None), &cards).unwrap();
    assert_eq!(now.len(), 6);
    assert_eq!(deck.main, ["3 SWE:shock", "what is this"]);
    let mut lines = deck.sideboard.clone();
    lines.sort();
    assert_eq!(lines, ["2 XYZ:gone", "4 \"Lightning Bolt\""]);
}

#[test]
fn a_move_that_would_lose_cards_changes_nothing() {
    let cards = library_cards();
    let text = "name = \"Mine\"\nmain = [\"3 SWE:shock\"]\nsideboard = [\"249 SWE:shock\"]\n";
    let deck = DeckFile::parse(text).unwrap();
    let all: Vec<_> = (0..3).map(|nth| at(Part::Main, "SWE:shock", nth)).collect();
    let mut tried = deck.clone();
    assert!(tried.move_copies(&all, Part::Sideboard, To::Own(None), &cards).is_err(), "252 copies");
    assert_eq!(tried, deck);
    tried.move_copies(&all[..1], Part::Sideboard, To::Own(None), &cards).unwrap();
    assert_eq!((tried.count_of(Part::Main, "SWE:shock"), tried.count_of(Part::Sideboard, "SWE:shock")), (2, 250));
    // A card that is no longer there.
    let mut tried = deck.clone();
    assert!(tried.move_copies(&[at(Part::Main, "SWE:troll", 0)], Part::Sideboard, To::Own(None), &cards).is_err());
    assert_eq!(tried, deck);
}

#[test]
fn the_cards_alone_are_put_back() {
    let (mut deck, cards) = arranged();
    let was = deck.cards();
    deck.move_copies(&[at(Part::Main, "SWE:shock", 0)], Part::Sideboard, To::Own(None), &cards).unwrap();
    assert!(deck.cards() != was);
    // Renamed and flagged since.
    deck.name = "Other".into();
    deck.flag = Some("look".into());
    deck.set_cards(was.clone());
    assert!(deck.cards() == was);
    assert_eq!((deck.name.as_str(), deck.flag.as_deref()), ("Other", Some("look")));
    assert_eq!(shown(&deck, Part::Main), shown(&arranged().0, Part::Main));
}

#[test]
fn copies_are_doubled_below_themselves() {
    let (mut deck, cards) = arranged();
    let before = held(&deck);
    // Two in the middle of a pile, one lower in it, a Mountain, and one of
    // the sideboard; one named twice is one.
    let group = [
        at(Part::Main, "SWE:shock", 0),
        at(Part::Main, "SWE:shock", 1),
        at(Part::Main, "SWE:shock", 3),
        at(Part::Main, "SWE:shock", 3),
        at(Part::Main, "Mountain", 7),
        at(Part::Sideboard, "SWE:giant", 0),
    ];
    let now = deck.duplicate_copies(&group, &cards).unwrap();
    let want = [
        at(Part::Main, "SWE:shock", 2),
        at(Part::Main, "SWE:shock", 3),
        at(Part::Main, "SWE:shock", 6),
        at(Part::Main, "Mountain", 8),
        at(Part::Sideboard, "SWE:giant", 1),
    ];
    assert_eq!(now, want);
    let main = shown(&deck, Part::Main);
    assert_eq!((&main[0], main.last().unwrap()), (&vec!["7 SWE:shock".to_owned()], &vec!["9 Mountain".to_owned()]));
    let after = held(&deck);
    let more = |key: &str| after[key] - before[key];
    assert_eq!((more("SWE:shock"), more("Mountain"), more("SWE:giant"), more("SWE:troll")), (3, 1, 1, 0));
    // Again, those: the next ones.
    let again = deck.duplicate_copies(&now, &cards).unwrap();
    assert_eq!(again.len(), 5);
    assert_eq!(held(&deck)["SWE:shock"], after["SWE:shock"] + 3);
}

#[test]
fn copies_are_doubled_in_free_and_sorted_areas() {
    let (mut deck, cards) = arranged();
    deck.arrange(Part::Main, None, Some(Spread::Free), None, &cards);
    let places = deck.shown_layout(&cards).main.places.clone();
    let group = [at(Part::Main, "SWE:shock", 1), at(Part::Main, "SWE:shock", 2), at(Part::Main, "SWE:troll", 0)];
    let now = deck.duplicate_copies(&group, &cards).unwrap();
    are(&deck, &now, &["SWE:shock", "SWE:shock", "SWE:troll"]);
    let after = deck.shown_layout(&cards).main.places.clone();
    assert_eq!(after[..places.len()], places, "those there stay");
    let bottom = places.iter().filter(|place| place.0 == slot("SWE:shock")).map(|place| place.2).fold(0., f32::max);
    let new: Vec<f32> = after[places.len()..].iter().take(2).map(|place| place.2).collect();
    assert_eq!(new, [bottom + 24., bottom + 48.], "at the bottom of their pile");
    // Sorted, it stays sorted, a land in piles of eight.
    deck.arrange(Part::Main, Some(Sort::Cost), Some(Spread::Columns), None, &cards);
    let now = deck.duplicate_copies(&[at(Part::Main, "Mountain", 7)], &cards).unwrap();
    assert_eq!(now, [at(Part::Main, "Mountain", 8)]);
    assert_eq!(deck.layout.main.sort, Sort::Cost);
    let piles = shown(&deck, Part::Main);
    assert_eq!(piles[piles.len() - 2..], [vec!["8 Mountain".to_owned()], vec!["1 Mountain".to_owned()]]);
}

#[test]
fn doubling_adds_all_or_none() {
    let (mut deck, cards) = arranged();
    deck.set_count(Part::Main, "SWE:shock", MAX_COUNT);
    deck.repair_layout(&cards);
    let was = deck.clone();
    let group = [at(Part::Main, "SWE:troll", 0), at(Part::Main, "SWE:shock", 0)];
    let err = deck.duplicate_copies(&group, &cards).unwrap_err().to_string();
    assert!(err.contains("more than 250"), "{err}");
    assert!(deck.duplicate_copies(&[at(Part::Main, "SWE:troll", 9)], &cards).is_err());
    assert_eq!(deck, was);
}
