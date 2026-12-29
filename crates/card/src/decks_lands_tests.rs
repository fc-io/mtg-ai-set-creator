use super::*;
use crate::decks::MIN_MAIN;

fn land(name: &str, number: &str) -> Card {
    Card {
        type_line: Some(format!("Basic Land — {name}")),
        collector_number: Some(number.to_owned()),
        ..Card::named(name)
    }
}

fn spell(name: &str, cost: &str) -> Card {
    Card { mana_cost: Some(cost.to_owned()), type_line: Some("Instant".into()), ..Card::named(name) }
}

fn released(day: &str) -> SetMeta {
    toml::from_str(&format!("name = 'M'\ncode = 'M'\n[scryfall]\nreleased = '{day}'\n")).unwrap()
}

/// OLD and NEW are Magic sets, OWN one of one's own without a Plains.
fn cards() -> BTreeMap<String, Card> {
    let mut cards = BTreeMap::new();
    let mut put = |key: &str, card: Card| cards.insert(key.to_owned(), card);
    put("OLD:plains-a", land("Plains", "301"));
    put("OLD:plains-b", land("Plains", "30"));
    put("OLD:plains-c", land("Plains", "30a"));
    put("OLD:mountain", land("Mountain", "40"));
    put("OLD:shock", spell("Shock", "{R}"));
    put("NEW:plains", land("Plains", "1"));
    put("NEW:mountain", land("Mountain", "2"));
    put("NEW:snow", land("Snow-Covered Plains", "0"));
    put("OWN:mountain", land("Mountain", "9"));
    put("OWN:peak", Card { name: "Snowy Peak".into(), ..land("Mountain", "1") });
    put("OWN:zap", spell("Zap", "{R}"));
    put("OWN:cat", spell("Cat", "{W}"));
    cards
}

fn metas() -> BTreeMap<String, SetMeta> {
    let magic = [("OLD", "2001-01-01"), ("NEW", "2024-09-27")];
    let mut metas: BTreeMap<_, _> = magic.into_iter().map(|(code, day)| (code.to_owned(), released(day))).collect();
    metas.insert("OWN".into(), SetMeta::default());
    metas
}

fn lands(sets: &[&str]) -> BasicLands {
    BasicLands::new(&cards(), &metas(), &sets.iter().map(|code| (*code).to_owned()).collect::<Vec<_>>())
}

fn deck(main: &[&str]) -> DeckFile {
    DeckFile { main: main.iter().map(|line| (*line).to_owned()).collect(), ..DeckFile::named("Test") }
}

fn card(key: &str) -> Slot {
    Slot::Card(key.to_owned())
}

const PLAINS: usize = 0;
const MOUNTAIN: usize = 3;

#[test]
fn a_format_without_a_land_gives_the_preset() {
    assert!(crate::magic_set::released(&released("2001-01-01")).is_some(), "the fixture is a Magic set");
    let presets: [Slot; 5] = std::array::from_fn(Slot::Basic);
    assert_eq!(lands(&[]).picks(&deck(&[]), &cards()), presets);
    // OWN has a Mountain only: "Snowy Peak" is a card of its own.
    let picks = lands(&["OWN"]).picks(&deck(&[]), &cards());
    assert_eq!(picks[MOUNTAIN], card("OWN:mountain"));
    assert_eq!(picks[PLAINS], Slot::Basic(PLAINS));
}

#[test]
fn of_several_sets_the_newest_gives_it_and_of_several_arts_the_lowest_number() {
    let cards = cards();
    assert_eq!(lands(&["OLD"]).pick(&deck(&[]), PLAINS, &cards), card("OLD:plains-b"));
    for sets in [["OLD", "NEW"], ["NEW", "OLD"]] {
        assert_eq!(lands(&sets).pick(&deck(&[]), PLAINS, &cards), card("NEW:plains"), "{sets:?}");
    }
    // One's own set is newer than any Magic set.
    assert_eq!(lands(&["NEW", "OWN"]).pick(&deck(&[]), MOUNTAIN, &cards), card("OWN:mountain"));
}

#[test]
fn the_deck_says_which_set_before_the_dates_do() {
    let (cards, all) = (cards(), lands(&["OLD", "NEW", "OWN"]));
    // The set most of its cards are from.
    assert_eq!(all.pick(&deck(&["4 OLD:shock", "2 OWN:zap"]), MOUNTAIN, &cards), card("OLD:mountain"));
    // Its cards of interest aren't in it.
    let interest = DeckFile { interest: vec!["4 OLD:shock".into()], ..deck(&[]) };
    assert_eq!(all.pick(&interest, MOUNTAIN, &cards), card("OWN:mountain"));
    // The set its other basic lands are from, before that.
    assert_eq!(all.pick(&deck(&["4 OLD:shock", "1 NEW:plains"]), MOUNTAIN, &cards), card("NEW:mountain"));
    // The printing it has already, before all; in the sideboard too.
    let side = DeckFile { sideboard: vec!["1 OLD:plains-c".into()], ..deck(&["9 NEW:mountain"]) };
    assert_eq!(all.pick(&side, PLAINS, &cards), card("OLD:plains-c"));
    assert_eq!(all.pick(&deck(&["1 NEW:plains", "2 OLD:plains-a"]), PLAINS, &cards), card("OLD:plains-a"));
    // But for one the format no longer has.
    assert_eq!(lands(&["NEW"]).pick(&deck(&["3 OLD:plains-a"]), PLAINS, &cards), card("NEW:plains"));
}

#[test]
fn a_deck_goes_on_with_the_printing_it_got() {
    let (cards, all) = (cards(), lands(&["OLD", "NEW", "OWN"]));
    let mut deck = deck(&["4 OWN:zap"]);
    let first = all.pick(&deck, MOUNTAIN, &cards);
    deck.add_slot(Part::Main, &first, 1);
    // Many cards of another set later.
    deck.add(Part::Main, "OLD:shock", 40);
    assert_eq!(all.pick(&deck, MOUNTAIN, &cards), first);
}

#[test]
fn suggest_lands_gives_the_formats_own_and_counts_those_it_has() {
    let (cards, all) = (cards(), lands(&["NEW", "OWN"]));
    let mut deck = deck(&["12 OWN:zap", "12 OWN:cat"]);
    let picks = all.picks(&deck, &cards);
    deck.suggest_lands(&cards, MIN_MAIN, &picks);
    assert_eq!((deck.main_count(), deck.basics.total()), (60, 0));
    assert_eq!(deck.count_of(Part::Main, "OWN:mountain") + deck.count_of(Part::Main, "NEW:plains"), 36);
    // Again, nothing changes; a spell more is a land less.
    let before = deck.clone();
    deck.suggest_lands(&cards, MIN_MAIN, &all.picks(&before, &cards));
    assert_eq!(deck, before);
    deck.add(Part::Main, "OWN:zap", 1);
    deck.suggest_lands(&cards, MIN_MAIN, &all.picks(&before, &cards));
    assert_eq!(deck.main_count(), 60);
}

#[test]
fn suggest_lands_takes_presets_for_the_formats_own_and_leaves_what_it_cant_judge() {
    let (cards, all) = (cards(), lands(&["NEW"]));
    let mut old = deck(&["20 OLD:shock"]);
    old.basics.mountain = 40;
    old.suggest_lands(&cards, MIN_MAIN, &all.picks(&old.clone(), &cards));
    assert_eq!((old.basics.total(), old.count_of(Part::Main, "NEW:mountain")), (0, 40));
    // No color to go by.
    let mut none = deck(&["2 NEW:plains"]);
    none.basics.island = 3;
    let before = none.clone();
    none.suggest_lands(&cards, MIN_MAIN, &all.picks(&before, &cards));
    assert_eq!(none, before);
}

#[test]
fn a_count_set_or_taken_is_of_every_printing() {
    let cards = cards();
    let to = card("NEW:plains");
    let mut deck = deck(&["3 OLD:plains-a", "4 NEW:plains"]);
    deck.basics.plains = 2;
    assert_eq!(deck.land_counts(Part::Main, &cards)[PLAINS], 9);
    let set = |count| deck.lands_set(Part::Main, PLAINS, count, &to, &cards);
    assert_eq!(set(12), [(Slot::Basic(0), 0), (to.clone(), 9)]);
    assert_eq!(set(5), [(Slot::Basic(0), 0), (card("OLD:plains-a"), 1)]);
    assert_eq!(set(0), [(Slot::Basic(0), 0), (card("OLD:plains-a"), 0), (to.clone(), 0)]);
    let taken = |count| deck.lands_taken(Part::Main, PLAINS, count, &to, &cards);
    assert_eq!(taken(1), [(Slot::Basic(0), 1)]);
    assert_eq!(taken(6), [(Slot::Basic(0), 2), (card("OLD:plains-a"), 3), (to.clone(), 1)]);
}

#[test]
fn a_sets_own_land_exports_and_counts_as_a_basic_land() {
    use crate::deck_list::export::{to_cod, to_text};
    let (cards, metas) = (cards(), metas());
    let mut deck = deck(&["20 NEW:mountain"]);
    deck.basics.plains = 3;
    let text = to_text(&deck, &cards, &metas).text;
    assert!(text.lines().any(|line| line.starts_with("20 Mountain")), "{text}");
    assert!(text.lines().any(|line| line.trim() == "3 Plains"), "{text}");
    let cod = to_cod(&deck, &cards, &metas, &BTreeMap::new()).text;
    let line = |n: u32, name: &str| cod.lines().any(|l| l.contains(&format!("number=\"{n}\"")) && l.contains(name));
    assert!(line(20, "name=\"Mountain\"") && line(3, "name=\"Plains\""), "{cod}");
    // Any number of them: no hint of a fifth copy.
    let hints = crate::decks::check_kinds(&deck, &cards);
    assert!(hints.iter().all(|hint| hint.kind != crate::decks::HintKind::Copies), "{hints:?}");
}

#[test]
fn at_random_every_printing_of_the_land_comes_and_no_other_card() {
    let (all, mut rng) = (lands(&["OLD", "NEW", "OWN"]), Rng::new(1));
    let mut rolled = |lands: &BasicLands, index| {
        let mut seen: Vec<Slot> = (0..200).map(|_| lands.random(index, &mut rng)).collect();
        seen.sort_by_key(|slot| format!("{slot:?}"));
        seen.dedup();
        seen
    };
    assert_eq!(rolled(&all, PLAINS), ["NEW:plains", "OLD:plains-a", "OLD:plains-b", "OLD:plains-c"].map(card));
    assert_eq!(rolled(&all, MOUNTAIN), ["NEW:mountain", "OLD:mountain", "OWN:mountain"].map(card));
    // Only of the format's sets; the preset when they have none.
    assert_eq!(rolled(&lands(&["OWN"]), MOUNTAIN), [card("OWN:mountain")]);
    assert_eq!(rolled(&lands(&["OWN"]), PLAINS), [Slot::Basic(PLAINS)]);
}

#[test]
fn a_lists_presets_become_the_formats_own_in_every_section() {
    let picks = lands(&["NEW"]).picks(&deck(&[]), &cards());
    let mut deck = deck(&["1 NEW:plains"]);
    deck.basics = Basics::from_counts([3, 2, 0, 0, 0]);
    deck.side_basics = Basics::from_counts([0, 0, 0, 4, 0]);
    deck.presets_to(&picks);
    assert_eq!((deck.main, deck.sideboard), (vec!["4 NEW:plains".to_owned()], vec!["4 NEW:mountain".to_owned()]));
    assert_eq!((deck.basics.counts(), deck.side_basics.total()), ([0, 2, 0, 0, 0], 0), "no set has an Island");
}
