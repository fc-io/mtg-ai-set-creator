use super::{Match, Names, counted, distance, plain};
use crate::decks::{Slot, basic_name};
use crate::lang::{Locale, Translation};
use crate::{Card, Face, SetMeta};
use std::collections::BTreeMap;

fn swedish(name: &str) -> BTreeMap<String, Translation> {
    toml::from_str(&format!("sv = {{ name = {name:?} }}")).unwrap()
}

fn faced(name: &str, back: &str, layout: &str) -> Card {
    let faces = vec![Face { name: back.into(), ..Face::default() }];
    Card { layout: Some(layout.into()), faces, ..Card::named(name) }
}

fn cards() -> BTreeMap<String, Card> {
    let basic = |name: &str, own: &str| Card {
        type_line: Some(format!("Basic Land — {name}")),
        lang: swedish(own),
        ..Card::named(name)
    };
    let names = ["Shock", "Shockwave", "Aftershock", "Static Shock", "Lightning Bolt", "Urza's Saga", "+2 Mace"];
    let mut cards: BTreeMap<String, Card> =
        names.iter().map(|name| (format!("SWE:{}", plain(name).replace(' ', "_")), Card::named(*name))).collect();
    cards.extend([
        ("NOR:shock".to_owned(), Card::named("Shock")),
        ("NOR:owl".to_owned(), Card::named("Owl")),
        ("NOR:guys".to_owned(), Card::named("7 Dwarves")),
        ("SWE:bjorn".to_owned(), Card { lang: swedish("Björn"), ..Card::named("Brown Bear") }),
        ("SWE:fire".to_owned(), faced("Fire", "Ice", "split")),
        ("SWE:smith".to_owned(), faced("Village Smith", "Night Howler", "transform")),
        ("SWE:berg".to_owned(), basic("Mountain", "Berg")),
        ("SWE:goblin".to_owned(), Card { type_line: Some("Token Creature — Goblin".into()), ..Card::named("Goblin") }),
    ]);
    cards
}

fn names(sets: Option<&[String]>) -> Names {
    let swe = SetMeta { locale: Locale { code: "sv".into(), ..Locale::default() }, ..SetMeta::default() };
    Names::new(&cards(), &BTreeMap::from([("SWE".to_owned(), swe), ("NOR".to_owned(), SetMeta::default())]), sets)
}

fn shown(found: Vec<Match>) -> Vec<String> {
    let name = |found: Match| {
        let slot = match found.slot {
            Slot::Card(key) => key,
            Slot::Basic(basic) => basic_name(basic).to_owned(),
        };
        if found.count == 1 { slot } else { format!("{} {slot}", found.count) }
    };
    found.into_iter().map(name).collect()
}

fn find(text: &str) -> Vec<String> {
    shown(names(None).search(text))
}

#[test]
fn the_name_then_its_start_then_a_words_then_inside() {
    assert_eq!(find("shock"), ["NOR:shock", "SWE:shock", "SWE:shockwave", "SWE:static_shock", "SWE:aftershock"]);
    assert_eq!(find("SHOCKW"), ["SWE:shockwave"]);
    assert_eq!(find("bolt"), ["SWE:lightning_bolt"]);
    assert_eq!(find("lightning b"), ["SWE:lightning_bolt"]);
    for none in ["", "  ", "xyzzy", "goblin"] {
        assert_eq!(find(none), [""; 0], "{none}");
    }
}

#[test]
fn case_accents_signs_and_languages_dont_matter() {
    for text in ["björn", "bjorn", "BJÖRN", "Bjo\u{308}rn", "brown bear", "bear"] {
        assert_eq!(find(text), ["SWE:bjorn"], "{text}");
    }
    for text in ["urzas", "Urza's", "urza’s saga"] {
        assert_eq!(find(text), ["SWE:urzas_saga"], "{text}");
    }
}

#[test]
fn either_face_is_found_and_told() {
    let face = |text: &str| names(None).search(text).into_iter().map(|m| (shown(vec![m.clone()]), m.face)).next();
    assert_eq!(face("night"), Some((vec!["SWE:smith".to_owned()], 1)));
    assert_eq!(face("village"), Some((vec!["SWE:smith".to_owned()], 0)));
    for text in ["ice", "fire", "Fire // Ice", "fire ice"] {
        assert_eq!(find(text)[0], "SWE:fire", "{text}");
    }
}

#[test]
fn a_typo_or_two_only_when_nothing_else_fits() {
    assert_eq!(find("lighning bolt"), ["SWE:lightning_bolt"]);
    assert_eq!(find("ligthnig"), ["SWE:lightning_bolt"], "two");
    assert_eq!(find("shokc"), ["NOR:shock", "SWE:shock", "SWE:shockwave", "SWE:static_shock"]);
    assert_eq!(find("mounatin"), ["Mountain"]);
    assert_eq!(find("4 shokc")[0], "4 NOR:shock");
    assert_eq!(find("olw"), [""; 0], "too short to guess");
    assert_eq!(find(&"shokc".repeat(20)), [""; 0]);
}

#[test]
fn the_five_basics_once_each() {
    assert_eq!(find("mountain"), ["Mountain"], "the set's own is the basic");
    assert_eq!(find("berg"), ["Mountain"]);
    assert_eq!(find("plains"), ["Plains"]);
    assert_eq!(shown(names(Some(&[])).search("forest")), ["Forest"], "in any format");
}

#[test]
fn only_the_formats_sets() {
    let names = names(Some(&["SWE".to_owned()]));
    assert_eq!(shown(names.search("7 dwarves")), [""; 0]);
    assert_eq!(shown(names.search("shock"))[0], "SWE:shock");
}

#[test]
fn a_count_before_the_name() {
    assert_eq!(counted("4 shock"), Some((4, "shock")));
    assert_eq!(counted(" 4x  shock "), Some((4, "shock")));
    for none in ["4", "4 ", "4x", "4x ", "4shock", "shock", "0 shock", "251 shock", "99999999999 shock"] {
        assert_eq!(counted(none), None, "{none}");
    }
    assert_eq!(find("4 shock")[..2], ["4 NOR:shock", "4 SWE:shock"]);
    assert_eq!(find("4x bjorn"), ["4 SWE:bjorn"]);
    assert_eq!(find("17 mountain"), ["17 Mountain"]);
    // Names that start with a number.
    assert_eq!(find("7 dw"), ["NOR:guys"]);
    assert_eq!(find("7"), ["NOR:guys"]);
    assert_eq!(find("2 mace"), ["SWE:2_mace"]);
    assert_eq!(find("+2 m"), ["SWE:2_mace"]);
    assert_eq!(find("3 7 dwarves"), ["3 NOR:guys"]);
}

#[test]
fn distances() {
    let of = |query: &str, text: &str, most| distance(&query.chars().collect::<Vec<_>>(), text, most);
    for (query, text, is) in [
        ("shock", "shock", Some(0)),
        ("shock", "shockwave", Some(0)),
        ("shokc", "shockwave", Some(1)),
        ("shck", "shock", Some(1)),
        ("shoock", "shock", Some(1)),
        ("shick", "shock", Some(1)),
        ("hsokc", "shock", Some(2)),
        ("shocking", "shock", None),
        ("shockin", "shock", Some(2)),
        ("shock", "", None),
        ("bolt", "bear", None),
    ] {
        assert_eq!(of(query, text, 2), is, "{query} {text}");
        assert_eq!(of(query, text, 1), is.filter(|&n| n < 2), "{query} {text}, one");
    }
}

/// `cargo test --release -p card search_of -- --ignored --nocapture`
#[test]
#[ignore = "a measurement"]
fn search_of_thirty_thousand_cards() {
    let syllables = ["ar", "bol", "cen", "dra", "el", "fi", "gor", "hal", "ice", "jun", "kra", "light", "mon", "ning"];
    let word = |n: usize| [n, n / 14, n / 196].map(|n| syllables[n % 14]).concat();
    let cards: BTreeMap<String, Card> = (0..30_000)
        .map(|n| {
            (format!("S{:02}:c{n}", n % 90), Card::named(format!("{} {} of {}", word(n), word(n * 7), word(n * 31))))
        })
        .collect();
    let start = std::time::Instant::now();
    let names = Names::new(&cards, &BTreeMap::new(), None);
    println!("made ready in {:?}", start.elapsed());
    for text in
        ["a", "li", "lightning", "of", "4 lightning", "lihgtnign", "dragoncenbol", "zzzzzz", "4 lightnign of icd"]
    {
        let start = std::time::Instant::now();
        let found = names.search(text).len();
        println!("{text:>20}: {found:>6} in {:?}", start.elapsed());
    }
}
