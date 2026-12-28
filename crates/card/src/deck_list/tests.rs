use std::collections::BTreeMap;

use super::*;
use crate::decks::{Slot, Sort, check_kinds, name_key, stem_for, to_game_deck};
use crate::lang::Translation;
use crate::{Card, Face, SetMeta};

const COD: &str = include_str!("../../tests/fixtures/deck_list/burn.cod");

/// `4 Shock`, `SB 2 Owl`, `? 1 Troll` (a card of interest).
fn read_text(text: &str) -> Vec<String> {
    shown(&parse(text).unwrap())
}

fn shown(list: &DeckList) -> Vec<String> {
    let mark = |part| match part {
        Part::Main => "",
        Part::Sideboard => "SB ",
        Part::Interest => "? ",
    };
    list.entries.iter().map(|e| format!("{}{} {}", mark(e.part), e.count, e.name)).collect()
}

fn printing(text: &str) -> (String, Option<String>, Option<String>) {
    let entry = parse(text).unwrap().entries.remove(0);
    (entry.name, entry.set, entry.number)
}

fn swedish(name: &str) -> BTreeMap<String, Translation> {
    BTreeMap::from([("sv".to_owned(), Translation { name: Some(name.into()), ..Translation::default() })])
}

fn numbered(name: &str, number: &str) -> Card {
    Card { collector_number: Some(number.into()), ..Card::named(name) }
}

fn cards() -> BTreeMap<String, Card> {
    let split = Card {
        layout: Some("split".into()),
        lang: swedish("Eld"),
        faces: vec![Face { name: "Ice".into(), lang: swedish("Is"), ..Face::default() }],
        ..numbered("Fire", "7")
    };
    let werewolf = Card {
        layout: Some("transform".into()),
        faces: vec![Face { name: "Night Howler".into(), ..Face::default() }],
        ..numbered("Village Smith", "8")
    };
    let mountain = Card { type_line: Some("Basic Land — Mountain".into()), ..numbered("Mountain", "270") };
    let token = Card { type_line: Some("Token Creature — Goblin".into()), ..Card::named("Goblin") };
    BTreeMap::from([
        ("SWE:shock".into(), numbered("Shock", "12")),
        ("NOR:shock".into(), numbered("Shock", "12")),
        ("SWE:bjara".into(), Card { lang: swedish("Bjäras gåva"), ..numbered("Bjära's Gift", "3") }),
        ("SWE:fire".into(), split),
        ("SWE:smith".into(), werewolf),
        ("SWE:runebolt".into(), numbered("Runebolt", "009")),
        ("SWE:mountain".into(), mountain),
        ("SWE:goblin".into(), token),
        ("NOR:owl".into(), numbered("Owl", "40")),
    ])
}

fn sets() -> BTreeMap<String, SetMeta> {
    let set = |code: &str| SetMeta { code: code.into(), name: code.into(), ..SetMeta::default() };
    // Play Mode's code for a set stays when the set's own changes.
    BTreeMap::from([("SWE".into(), set("SWE")), ("NOR".into(), set("N-26"))])
}

fn catalog() -> Catalog {
    Catalog::new(&cards(), &sets())
}

fn card(key: &str) -> Found {
    Found::Card(key.into())
}

#[test]
fn counts_are_read_in_every_form_and_default_to_one() {
    let text = "4 Shock\n4x Troll\n[3] Owl\n(2) Bear\n3X Wolf\nLone Hunter\n4xGrizzly\n4 Xantid Swarm\n2\tBig Bird\tSome Set\n3x\tFox";
    let want = [
        "4 Shock",
        "4 Troll",
        "3 Owl",
        "2 Bear",
        "3 Wolf",
        "1 Lone Hunter",
        "4 Grizzly",
        "4 Xantid Swarm",
        "2 Big Bird",
        "3 Fox",
    ];
    assert_eq!(read_text(text), want);
}

#[test]
fn a_printing_and_foil_marks_arent_part_of_the_name() {
    let some = |text: &str| Some(text.to_owned());
    assert_eq!(printing("4 Shock (SWE) 12"), ("Shock".into(), some("SWE"), some("12")));
    assert_eq!(printing("4 Shock (swe) 12a *F*"), ("Shock".into(), some("SWE"), some("12a")));
    assert_eq!(printing("1 Shock (PLST) ABC-123"), ("Shock".into(), some("ABC"), some("123")));
    assert_eq!(printing("1 Shock *f*"), ("Shock".into(), None, None));
    assert_eq!(printing("1 Shock (SWE)"), ("Shock".into(), some("SWE"), None));
    // Names of their own with parentheses.
    assert_eq!(printing("1 Hazmat Suit (Used)").0, "Hazmat Suit (Used)");
    assert_eq!(printing("1 Erase (Not the Urza's Legacy One)").0, "Erase (Not the Urza's Legacy One)");
}

#[test]
fn the_sideboard_is_marked_headed_or_after_the_one_empty_line() {
    assert_eq!(read_text("4 Shock\nSB: 2 Owl\nsb: 1 Bear\n3 Wolf"), ["4 Shock", "SB 2 Owl", "SB 1 Bear", "3 Wolf"]);
    // Marked lines: an empty line says nothing.
    assert_eq!(read_text("4 Shock\n\n3 Wolf\nSB: 2 Owl"), ["4 Shock", "3 Wolf", "SB 2 Owl"]);
    assert_eq!(read_text("4 Shock\n\n3 Wolf\nSideboard (15)\n2 Owl"), ["4 Shock", "3 Wolf", "SB 2 Owl"]);
    assert_eq!(read_text("4 Shock\n3 Wolf\n\n2 Owl\n1 Bear"), ["4 Shock", "3 Wolf", "SB 2 Owl", "SB 1 Bear"]);
    // More empty lines group the main deck.
    assert_eq!(read_text("4 Shock\n\n3 Wolf\n\n2 Owl"), ["4 Shock", "3 Wolf", "2 Owl"]);
    assert_eq!(read_text("4 Shock\r\n\r\n2 Owl\r\n"), ["4 Shock", "SB 2 Owl"]);
}

#[test]
fn the_name_and_notes_are_the_comments_above_the_cards() {
    let list = parse("// Red Rush\n// Go face.\n// Fast.\n\n4 Shock\n// creatures\n2 Owl").unwrap();
    assert_eq!((list.name.as_str(), list.notes.as_str()), ("Red Rush", "Go face.\nFast."));
    assert_eq!(shown(&list), ["4 Shock", "2 Owl"]);
    assert_eq!(list.entries[1].line, Some(7));
    assert_eq!(read_text("Mainboard\n4 Shock\n\nSideboard\n1 Owl"), ["4 Shock", "SB 1 Owl"]);
}

#[test]
fn arenas_and_deck_sites_headings_are_read() {
    let text = "About\nName Izzet Fun\n\nCommander\n1 Smith\n\nCompanion\n1 Lurrus\n\nDeck\n4 Shock\n\n3 Wolf\n\nSideboard\n2 Owl\n1 Lurrus\n\nMaybeboard (2)\n1 Bear\n\n1 Fox";
    let list = parse(text).unwrap();
    assert_eq!(list.name, "Izzet Fun");
    let mut got = shown(&list);
    got.sort();
    // Arena lists the companion in the sideboard too: it is one card.
    assert_eq!(got, ["1 Smith", "3 Wolf", "4 Shock", "? 1 Bear", "? 1 Fox", "SB 1 Lurrus", "SB 2 Owl"]);
    assert_eq!(read_text("Companion\n1 Lurrus\n\nDeck\n4 Shock"), ["4 Shock", "1 Lurrus"]);
    let after = read_text("Sideboard\n1 Owl\n\nDeck\n4 Shock");
    assert!(after.contains(&"4 Shock".into()) && after.contains(&"SB 1 Owl".into()), "{after:?}");
}

#[test]
fn a_cockatrice_deck_is_read_and_what_it_doesnt_know_passed_over() {
    let list = read(COD.as_bytes()).unwrap();
    assert_eq!((list.name.as_str(), list.notes.as_str()), ("Burn & Ice", "Go face.\nThen go face again."));
    let want = ["4 Shock", "3 Fire // Ice", "2 Lightning Bolt", "20 Mountain", "SB 2 Bjära", "SB 1 Forest"];
    assert_eq!(shown(&list), want);
    assert_eq!((list.entries[0].set.as_deref(), list.entries[0].number.as_deref()), (Some("SWE"), Some("12")));
    let problems: Vec<_> = list.problems.iter().map(|p| p.message.as_str()).collect();
    assert_eq!(problems, ["The cards in the zone \"attic\" were left out."]);
}

#[test]
fn malformed_and_hostile_files_are_errors_never_panics() {
    let entity = "<?xml version=\"1.0\"?><!DOCTYPE d [<!ENTITY x SYSTEM \"file:///etc/passwd\">]><cockatrice_deck><deckname>&x;</deckname></cockatrice_deck>";
    let deep = format!("<cockatrice_deck>{}", "<a>".repeat(300_000));
    let nested = format!("<cockatrice_deck>{}{}</cockatrice_deck>", "<a>".repeat(40_000), "</a>".repeat(40_000));
    for bad in [entity, &deep, &nested, &COD[..COD.len() / 2], "<html/>", "<", "", "\n \n", "// only a comment", "\0\0"]
    {
        assert!(read(bad.as_bytes()).is_err(), "{:?} read", &bad[..bad.len().min(40)]);
    }
    assert!(read(&vec![b'a'; MAX_BYTES + 1]).is_err());
    // Any prefix, and bytes that aren't UTF-8.
    for end in 0..COD.len() {
        read(&COD.as_bytes()[..end]).ok();
    }
    assert_eq!(shown(&read(b"\xEF\xBB\xBF4 Shock").unwrap()), ["4 Shock"]);
    assert_eq!(shown(&read(b"2 Bj\xE4ra").unwrap()), ["2 Bjära"]);
    let utf16: Vec<u8> = "\u{feff}2 Bjära".encode_utf16().flat_map(u16::to_le_bytes).collect();
    assert_eq!(shown(&read(&utf16).unwrap()), ["2 Bjära"]);
}

#[test]
fn huge_counts_and_lists_are_capped_and_said() {
    let list = parse("99999999999999999999999 Shock\n300 Owl\n0 Bear\n4 Wolf").unwrap();
    assert_eq!(shown(&list), ["250 Shock", "250 Owl", "4 Wolf"]);
    assert_eq!(list.problems.len(), 3);
    assert_eq!(list.problems[2].line, Some(3));
    let long: String = (0..2000).map(|n| format!("1 Card {n}\n")).collect();
    let list = parse(&long).unwrap();
    assert_eq!((list.entries.len(), list.problems.len()), (500, 1));
    let list = parse("200 Owl\n200 owl").unwrap();
    let (deck, problems) = build(&list, &[]);
    assert_eq!((deck.main, problems.len()), (vec!["250 \"Owl\"".to_owned()], 1));
}

#[test]
fn a_line_is_matched_by_printing_then_name() {
    let catalog = catalog();
    let find = |text: &str| catalog.find(&parse(text).unwrap().entries[0]);
    assert_eq!(find("4 Shock (SWE) 12"), card("SWE:shock"));
    // The set's code in Cockatrice's export, and one it no longer has.
    assert_eq!(find("4 Shock (N26) 12"), card("NOR:shock"));
    assert_eq!(find("4 Shock (NOR) 99"), card("NOR:shock"));
    assert_eq!(find("4 Shock"), Found::Choose(vec!["NOR:shock".into(), "SWE:shock".into()]));
    assert_eq!(find("4 Shock (DSK) 12"), Found::Choose(vec!["NOR:shock".into(), "SWE:shock".into()]));
    // The number is another card's: the name counts.
    assert_eq!(find("1 Owl (SWE) 12"), card("NOR:owl"));
    assert_eq!(find("1 Runebolt (SWE) 9"), card("SWE:runebolt"));
}

#[test]
fn names_match_without_case_and_accents_in_every_language_and_by_face() {
    let catalog = catalog();
    let find = |name: &str| catalog.look_up(name, None, None);
    for name in ["bjara's gift", "BJÄRA’S  GIFT", "Bja\u{308}ra's Gift", "Bjäras gåva", "bjaras gava"] {
        assert_eq!(find(name), card("SWE:bjara"), "{name}");
    }
    for name in ["Fire // Ice", "Fire/Ice", "fire / ice", "Fire", "ice", "Eld // Is", "Is"] {
        assert_eq!(find(name), card("SWE:fire"), "{name}");
    }
    assert_eq!(find("Village Smith"), card("SWE:smith"));
    assert_eq!(find("Night Howler"), card("SWE:smith"));
    assert_eq!(find("Goblin"), Found::Missing(Vec::new()), "a token isn't a deck's card");
}

#[test]
fn a_whole_name_is_before_a_faces() {
    let mut cards = cards();
    cards.insert("NOR:fire".into(), Card::named("Fire"));
    assert_eq!(Catalog::new(&cards, &sets()).look_up("Fire", None, None), card("NOR:fire"));
}

#[test]
fn basic_lands_are_added_basics_unless_a_set_is_named() {
    let catalog = catalog();
    assert_eq!(catalog.look_up("mountain", None, None), Found::Basic(3));
    assert_eq!(catalog.look_up("Slätt", None, None), Found::Basic(0));
    assert_eq!(catalog.look_up("Mountain", Some("DSK"), Some("270")), Found::Basic(3));
    assert_eq!(catalog.look_up("Mountain", Some("SWE"), Some("270")), card("SWE:mountain"));
    let list = parse("10 Mountain\n2 Forest\n\n3 Island").unwrap();
    let (deck, _) = build(&list, &[Pick::Basic(3), Pick::Basic(4), Pick::Basic(1)]);
    assert_eq!((deck.basics.counts(), deck.side_basics.counts()), ([0, 0, 0, 10, 2], [0, 3, 0, 0, 0]));
}

#[test]
fn close_names_are_offered_the_closest_first() {
    let catalog = catalog();
    assert_eq!(catalog.look_up("Runebold", None, None), Found::Missing(vec!["SWE:runebolt".into()]));
    assert_eq!(catalog.look_up("Owl", None, None), card("NOR:owl"));
    assert_eq!(catalog.look_up("Shokc", None, None), Found::Missing(vec!["NOR:shock".into(), "SWE:shock".into()]));
    assert_eq!(catalog.look_up("Night Howlr", None, None), Found::Missing(vec!["SWE:smith".into()]));
    assert_eq!(catalog.look_up("Lightning Bolt", None, None), Found::Missing(Vec::new()));
}

fn bolt_deck() -> DeckFile {
    let text = r#"name = "X"
main = ['4 "Lightning Bolt"', "4 NOR:owl"]
sideboard = ['1 "Lightning Bolt"', '2 "Circle of Protection: Red"']

[layout.main]
sort = "custom"
columns = [["NOR:owl"], ['"Lightning Bolt"']]
"#;
    DeckFile::parse(text).unwrap()
}

#[test]
fn a_name_only_card_keeps_its_count_section_and_place() {
    let (cards, mut deck) = (cards(), bolt_deck());
    assert_eq!((deck.main_count(), deck.sideboard_count()), (8, 3));
    deck.repair_layout(&cards);
    deck.add(Part::Main, "\"Lightning Bolt\"", -1);
    let again = DeckFile::parse(&deck.to_toml()).unwrap();
    assert_eq!(again, deck);
    assert_eq!(again.main, ["4 NOR:owl", "3 \"Lightning Bolt\""]);
    assert_eq!(again.layout.main.columns[1], [Slot::Card("\"Lightning Bolt\"".into())]);
    assert_eq!(again.name_only(), ["\"Lightning Bolt\"", "\"Circle of Protection: Red\""]);
    deck.sort_area(Part::Main, Sort::Cost, &cards);
    assert_eq!(deck.main_count(), 7);
    // In a column of their own, after the cards of a set that isn't there.
    deck.main.push("1 NOR:gone".into());
    let shown = deck.shown_layout(&cards);
    let headings: Vec<_> = shown
        .main
        .columns
        .iter()
        .map(|column| crate::decks::heading(Sort::Cost, &column[0], &cards).unwrap())
        .collect();
    assert_eq!(headings, ["0", "Not in the pool", "Only a name"]);
    assert_eq!(name_key("  Kongming,  \"Sleeping Dragon\" ").as_deref(), Some("\"Kongming, \"Sleeping Dragon\"\""));
    assert_eq!((name_key(" "), name_key("a\nb").as_deref()), (None, Some("\"a b\"")));
}

#[test]
fn a_name_only_card_is_hinted_at_once_and_counts_as_copies() {
    let mut deck = bolt_deck();
    let hints = check_kinds(&deck, &cards());
    let of = |kind| hints.iter().filter(|h| h.kind == kind).map(|h| h.message.as_str()).collect::<Vec<_>>();
    use crate::decks::HintKind;
    assert_eq!(
        of(HintKind::NameOnly),
        [
            "Lightning Bolt is only a name: not in any of the format's sets.",
            "Circle of Protection: Red is only a name: not in any of the format's sets."
        ]
    );
    assert_eq!(of(HintKind::Copies), ["5 copies of Lightning Bolt: the usual limit is 4."]);
    assert!(of(HintKind::Unknown).is_empty() && of(HintKind::Line).is_empty());
    let format = crate::play::Format::of(&["NOR".into()]);
    let collection = crate::play::Collection { format, ..Default::default() };
    assert!(crate::play::legality(&deck, &collection, |_| None).is_empty());
    deck.main.clear();
}

#[test]
fn a_name_only_card_is_a_blank_card_in_a_game() {
    let game = to_game_deck(&bolt_deck(), &cards()).unwrap();
    assert_eq!(game.stems.len(), 8);
    let stem = stem_for("\"Lightning Bolt\"");
    assert_eq!(game.cards[&stem], Card::named("Lightning Bolt"));
    // A stem is path-like, and names of one slug stay apart.
    let odd = stem_for("\"Who: What/When\\ ?\"");
    assert!(!odd.contains([':', '\\', '"', ' ']) && odd.starts_with("~name/"), "{odd}");
    assert_ne!(stem_for("\"Fire Ice\""), stem_for("\"Fire // Ice\""));
}

#[test]
fn matching_now_puts_the_card_where_its_name_was() {
    let (mut cards, mut deck) = (cards(), bolt_deck());
    let key = "\"Lightning Bolt\"";
    cards.insert("NOR:bolt".into(), Card::named("Lightning Bolt"));
    assert_eq!(Catalog::new(&cards, &sets()).look_up("Lightning Bolt", None, None), card("NOR:bolt"));
    deck.link_name(key, &Slot::Card("NOR:bolt".into()));
    assert_eq!((deck.main[0].as_str(), deck.sideboard[0].as_str()), ("4 NOR:bolt", "1 NOR:bolt"));
    assert_eq!(deck.layout.main.columns[1], [Slot::Card("NOR:bolt".into())]);
    // Into a card the section holds already: the copies add up.
    let mut deck = bolt_deck();
    deck.link_name(key, &Slot::Card("NOR:owl".into()));
    assert_eq!(deck.main, ["8 NOR:owl"]);
    assert_eq!(deck.shown_layout(&cards).main.columns.iter().flatten().count(), 8);
    assert_eq!(deck.layout.main.columns.iter().flatten().count(), 1, "one pile, named once");
    let mut deck = bolt_deck();
    deck.link_name(key, &Slot::Basic(3));
    assert_eq!((deck.main_count(), deck.basics.counts()[3], deck.side_basics.counts()[3]), (8, 4, 1));
}

/// What a deck read back from an export becomes, each line found.
fn import(text: &str) -> DeckFile {
    let (list, catalog) = (read(text.as_bytes()).unwrap(), catalog());
    assert_eq!(list.problems, []);
    let picks: Vec<Pick> = list
        .entries
        .iter()
        .map(|entry| match catalog.find(entry) {
            Found::Card(key) => Pick::Card(key),
            Found::Basic(index) => Pick::Basic(index),
            Found::Choose(keys) => panic!("{} is ambiguous: {keys:?}", entry.name),
            Found::Missing(_) => Pick::NameOnly,
        })
        .collect();
    build(&list, &picks).0
}

#[test]
fn an_exported_deck_imports_as_the_same_deck() {
    let text = r#"name = "Ett & <annat>"
notes = "Rad ett.\n\nRad \"två\"."
main = ["4 SWE:shock", "2 NOR:shock", "3 SWE:fire", "2 SWE:smith", "1 SWE:bjara", "4 SWE:mountain", '4 "Lightning Bolt"', '1 "Kongming, "Sleeping Dragon""']
sideboard = ["2 NOR:owl", '1 "Circle of Protection: Red"']

[basics]
mountain = 10
forest = 3

[sideboard_basics]
island = 1
"#;
    let deck = DeckFile::parse(text).unwrap();
    let (cards, mut sets) = (cards(), sets());
    let cod = export::to_cod(&deck, &cards, &sets, &BTreeMap::new());
    assert_eq!(import(&cod.text), deck, "{}", cod.text);
    assert_eq!(cod.left_out, Vec::<String>::new());
    assert!(cod.text.contains("name=\"Fire // Ice\" setShortName=\"SWE\" collectorNumber=\"7\""), "{}", cod.text);
    assert!(cod.text.contains("name=\"Village Smith\" setShortName"), "a double-faced card is its front");

    let list = export::to_text(&deck, &cards, &sets).text;
    assert!(list.starts_with("Deck\n4 Shock (SWE) 12\n2 Shock (N26) 12\n"), "{list}");
    let back = import(&list);
    assert_eq!((&back.main, &back.sideboard), (&deck.main, &deck.sideboard), "{list}");
    assert_eq!((back.basics, back.side_basics), (deck.basics, deck.side_basics));

    // A set in Swedish is exported with its cards' Swedish names.
    sets.get_mut("SWE").unwrap().locale = crate::lang::Locale::from_texts("sv", None).unwrap();
    let cod = export::to_cod(&deck, &cards, &sets, &BTreeMap::new());
    assert!(cod.text.contains("name=\"Eld // Is\"") && cod.text.contains("name=\"Bjäras gåva\""), "{}", cod.text);
    assert_eq!(import(&cod.text), deck);
}

#[test]
fn an_export_says_what_it_leaves_out() {
    let deck = DeckFile::parse("main = [\"1 NOR:gone\", \"2 NOR:owl\"]\ninterest = [\"3 NOR:owl\"]").unwrap();
    let out = export::to_text(&deck, &cards(), &sets());
    assert_eq!(out.text, "Deck\n2 Owl (N26) 40\n");
    assert_eq!(out.left_out.len(), 2);
}

#[test]
fn a_draft_keeps_the_choices_that_fit_and_says_what_needs_the_person() {
    let catalog = catalog();
    let text = "4 Shock\n2 Runebold\n4 Lightning Bolt\n9 Mountain\n\n1 shock";
    let mut choices = Choices::new();
    let draft = Draft::new(parse(text).unwrap(), &catalog, &choices);
    assert_eq!(draft.attention().len(), 3, "a name once");
    assert_eq!(draft.unchosen(), ["Shock"]);
    assert_eq!(
        draft.missing().iter().map(|r| r.entry.name.as_str()).collect::<Vec<_>>(),
        ["Runebold", "Lightning Bolt"]
    );
    assert_eq!((draft.count(Part::Main), draft.count(Part::Sideboard)), (19, 1));

    choices.insert(matching::normal("SHOCK"), Pick::Card("SWE:shock".into()));
    choices.insert(matching::normal("runebold"), Pick::Card("SWE:runebolt".into()));
    // A choice that is none of its cards is no choice.
    choices.insert(matching::normal("Lightning Bolt"), Pick::Card("NOR:owl".into()));
    let draft = Draft::new(parse(text).unwrap(), &catalog, &choices);
    assert!(draft.unchosen().is_empty());
    let (deck, _) = draft.deck();
    assert_eq!(deck.main, ["4 SWE:shock", "2 SWE:runebolt", "4 \"Lightning Bolt\""]);
    assert_eq!((deck.sideboard.as_slice(), deck.basics.counts()[3]), (&["1 SWE:shock".to_owned()][..], 9));
}

#[test]
fn matching_now_offers_only_cards_of_the_name() {
    let mut deck = bolt_deck();
    assert_eq!(matches_now(&deck, &catalog()), []);
    deck.main.push("1 \"Shock\"".into());
    deck.main.push("1 \"Runebold\"".into());
    let choose = Found::Choose(vec!["NOR:shock".into(), "SWE:shock".into()]);
    assert_eq!(matches_now(&deck, &catalog()), [("\"Shock\"".to_owned(), choose)]);
}
