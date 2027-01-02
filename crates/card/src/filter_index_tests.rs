use std::collections::BTreeMap;
use std::sync::Arc;

use super::FilterIndex;
use crate::art_match::normalize;
use crate::filter::{
    ArtFilter, CardFilter, ColorMode, CostMode, Facts, LintFilter, Prepared, RulesFilter, SearchText, TypeWords,
};
use crate::lang::Translation;
use crate::lint::Severity;
use crate::play::Pool;
use crate::{Card, Face};

/// A small, fixed random source, so a failure repeats.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % sides as u64) as usize
    }

    fn pick<'a, T>(&mut self, of: &'a [T]) -> &'a T {
        &of[self.roll(of.len())]
    }
}

const WORDS: [&str; 16] = [
    "goblin",
    "angel",
    "aether",
    "bolt",
    "shock",
    "vial",
    "jötun",
    "grunt",
    "lim-dûl's",
    "vault",
    "serra",
    "elf",
    "drake",
    "sphinx",
    "wall",
    "ooze",
];

const TYPES: [&str; 14] = [
    "Creature — Goblin",
    "Legendary Creature — Angel",
    "Instant",
    "Sorcery",
    "Artifact",
    "Artifact Creature — Golem",
    "Enchantment — Aura",
    "Enchantment — Saga",
    "Legendary Planeswalker — Jace",
    "Basic Land — Island",
    "Land",
    "Token Creature — Spirit",
    "Tribal Instant — Goblin",
    "Battle — Siege",
];

const COSTS: [&str; 9] = ["", "{R}", "{1}{U}", "{W}{W}", "{2}{B}{G}", "{X}{R}{R}", "{5}", "{U}{R}", "{3}{G}{G}"];

const RULES: [&str; 8] = [
    "",
    "Flying",
    "Flying, haste",
    "Lightning Bolt deals 3 damage to any target.",
    "When this enters, draw a card.\nTrample",
    "This card is red.",
    "Æther Vial gets a charge counter.",
    // The Kelvin sign lowercases into a Latin `k`: the text is kept whole.
    "It burns at 300\u{212A}: 4711 damage.",
];

/// The languages a Magic card may be printed in: each card's
/// `[lang.*]` tables, about two thirds of a file.
const LANGS: [&str; 10] = ["de", "es", "fr", "it", "ja", "ko", "pt", "ru", "zhs", "zht"];

/// A card of made-up but varied parts: costs, types, faces, rarities,
/// flags, and translations with accents and other scripts.
fn made_up(dice: &mut Dice, name: String) -> Card {
    let mut card = Card::named(name);
    card.mana_cost = Some(dice.pick(&COSTS).to_string()).filter(|cost| !cost.is_empty());
    card.type_line = Some(dice.pick(&TYPES).to_string());
    card.rules_text = Some(dice.pick(&RULES).to_string()).filter(|text| !text.is_empty());
    card.rarity = Some(dice.pick(&["common", "uncommon", "rare", "mythic", "special"]).to_string());
    if dice.roll(9) == 0 {
        card.flag = Some(String::new());
    }
    if dice.roll(7) == 0 {
        card.color = Some("red".into());
    }
    match dice.roll(8) {
        0 => {
            card.layout = Some("adventure".into());
            card.faces.push(Face {
                name: format!("{} Stomp", dice.pick(&WORDS)),
                mana_cost: Some("{1}{R}".into()),
                type_line: Some("Instant — Adventure".into()),
                rules_text: Some("Damage can't be prevented this turn.".into()),
                ..Default::default()
            });
        }
        1 => {
            card.layout = Some("split".into());
            card.faces.push(Face {
                name: "Ice".into(),
                mana_cost: Some("{1}{U}".into()),
                type_line: Some("Instant".into()),
                ..Default::default()
            });
        }
        2 => {
            card.layout = Some("transform".into());
            card.faces.push(Face {
                name: "Insectile Aberration".into(),
                type_line: Some("Creature — Human Insect".into()),
                rules_text: Some("Flying".into()),
                ..Default::default()
            });
        }
        _ => {}
    }
    if dice.roll(5) != 0 {
        for lang in LANGS {
            let rules = card.rules_text.as_deref().unwrap_or("");
            let (name, type_line, rules) = match lang {
                "ja" | "zhs" | "zht" | "ko" => {
                    ("ゴブリンの先達".to_string(), "クリーチャー — ゴブリン".to_string(), format!("飛行 {rules}"))
                }
                "ru" => ("Гоблин".to_string(), "Существо — Гоблин".to_string(), format!("Полёт {rules}")),
                _ => (
                    format!("{} {lang}é", card.name),
                    format!("Kreatur — {}", dice.pick(&WORDS)),
                    format!("{rules} Élan vital {lang} {}", "texte de règles ".repeat(12)),
                ),
            };
            let t = Translation {
                name: Some(name),
                type_line: Some(type_line),
                rules_text: Some(rules),
                ..Default::default()
            };
            card.lang.insert(lang.into(), t);
        }
    }
    card
}

/// A made-up card named after a word and `n`.
fn named(dice: &mut Dice, n: usize) -> Card {
    let name = format!("{} {n}", dice.pick(&WORDS));
    made_up(dice, name)
}

/// `sets` sets of `per_set` cards each, most of them reprints of a card
/// of an earlier set (text, translations and all), and the sets' codes.
fn made_up_pool(sets: usize, per_set: usize, seed: u64) -> (Pool, Vec<String>) {
    let mut dice = Dice(seed);
    let mut cards = BTreeMap::new();
    let mut printed: Vec<Card> = Vec::new();
    let codes: Vec<String> = (0..sets).map(|ix| format!("S{ix:03}")).collect();
    for code in &codes {
        for number in 0..per_set {
            let mut card = match printed.len() {
                n if n > 20 && dice.roll(3) != 0 => printed[dice.roll(n)].clone(),
                n => {
                    let name = format!("{} {} {n}", dice.pick(&WORDS), dice.pick(&WORDS));
                    let card = made_up(&mut dice, name);
                    printed.push(card.clone());
                    card
                }
            };
            card.collector_number = Some(format!("{}", number + 1));
            card.rarity = Some(dice.pick(&["common", "uncommon", "rare", "mythic"]).to_string());
            cards.insert(format!("{code}:c{number}"), card);
        }
    }
    (Pool::of(cards), codes)
}

/// `CardFilter::matches` as it was before the index, word for word: the
/// oracle the new ways must agree with.
fn old_matches(filter: &CardFilter, card: &Card, facts: Facts) -> bool {
    (filter.rarities.is_empty() || filter.rarities.iter().any(|r| r == card.rarity().name()))
        && match filter.lints {
            LintFilter::Any => true,
            LintFilter::Errors => facts.worst == Some(Severity::Error),
            LintFilter::Warnings => facts.warnings,
            LintFilter::Clean => facts.worst.is_none_or(|worst| worst == Severity::Info),
        }
        && match filter.art {
            ArtFilter::Any => true,
            ArtFilter::Has => !facts.needs_art,
            ArtFilter::Missing => facts.needs_art,
        }
        && filter.matches_rules(card, facts)
        && (!filter.flagged || card.is_flagged())
        && old_matches_text(filter, card)
        && !filter.passing_parts(card).is_empty()
}

fn old_matches_text(filter: &CardFilter, card: &Card) -> bool {
    let words: Vec<&str> = filter.text.split_whitespace().collect();
    if words.is_empty() {
        return true;
    }
    let faces = card
        .faces
        .iter()
        .flat_map(|face| [Some(face.name.as_str()), face.type_line.as_deref(), face.rules_text.as_deref()]);
    let langs = std::iter::once(&card.lang).chain(card.faces.iter().map(|face| &face.lang));
    let translated = langs
        .flat_map(|lang| lang.values())
        .flat_map(|t| [t.name.as_deref(), t.type_line.as_deref(), t.rules_text.as_deref()]);
    let text = [Some(card.name.as_str()), card.type_line.as_deref(), card.rules_text.as_deref()]
        .into_iter()
        .chain(faces)
        .chain(translated)
        .flatten()
        .collect::<Vec<_>>()
        .join("\n");
    let lower = text.to_lowercase();
    let key = text.lines().map(normalize).collect::<Vec<_>>().join("\n");
    words.iter().all(|word| {
        let word = word.to_lowercase();
        let word_key = normalize(&word);
        lower.contains(&word) || (!word_key.is_empty() && key.contains(&word_key))
    })
}

const SEARCHES: [&str; 33] = [
    "",
    "g",
    "gob",
    "goblin",
    "GOBLIN angel",
    "aether",
    "Æther",
    "jotun",
    "jötun",
    "lim-dûl's",
    "limduls",
    "kreatur",
    "élan",
    "elan",
    "ゴブリン",
    "гоблин",
    "'",
    "'s",
    "zz",
    "bolt deals",
    "a_b",
    "ice",
    "3",
    "300",
    "300k",
    "k",
    "4711",
    "ゴブ",
    "飛行",
    "—",
    ".",
    "3 damage",
    "{",
];

/// Filters of every part, picked at random.
fn filters(dice: &mut Dice, count: usize, codes: &[String]) -> Vec<CardFilter> {
    (0..count)
        .map(|_| {
            let mut filter = CardFilter {
                colors: dice.pick(&["", "", "", "U", "WU", "R", "BG", "WUBRG"]).to_string(),
                color_mode: *dice.pick(&[ColorMode::Including, ColorMode::Exactly]),
                costs: *dice.pick(&[CostMode::Card, CostMode::Card, CostMode::EachFace]),
                multicolor: dice.roll(6) == 0,
                colorless: dice.roll(6) == 0,
                land: dice.roll(6) == 0,
                text: dice.pick(&SEARCHES).to_string(),
                ..CardFilter::default()
            };
            if dice.roll(3) == 0 {
                filter.rarities = vec![dice.pick(&["common", "rare", "mythic", "special"]).to_string()];
            }
            if dice.roll(3) == 0 {
                let types = [
                    "creature",
                    "instant",
                    "land",
                    "other",
                    "token",
                    "legendary",
                    "adventure",
                    "battle",
                    "aura",
                    "goblin",
                ];
                filter.types = vec![dice.pick(&types).to_string()];
                if dice.roll(3) == 0 {
                    filter.types.push(dice.pick(&types).to_string());
                }
            }
            if dice.roll(4) == 0 {
                filter.mana_min = Some(dice.roll(4) as u32);
            }
            if dice.roll(4) == 0 {
                filter.mana_max = Some(2 + dice.roll(4) as u32);
            }
            if dice.roll(5) == 0 {
                filter.rules_text = *dice.pick(&[RulesFilter::Has, RulesFilter::Vanilla, RulesFilter::FrenchVanilla]);
            }
            if dice.roll(8) == 0 {
                filter.lints = *dice.pick(&[LintFilter::Errors, LintFilter::Warnings, LintFilter::Clean]);
            }
            if dice.roll(8) == 0 {
                filter.art = *dice.pick(&[ArtFilter::Has, ArtFilter::Missing]);
            }
            filter.flagged = dice.roll(8) == 0;
            if dice.roll(4) == 0 && !codes.is_empty() {
                filter.sets = vec![dice.pick(codes).clone()];
            }
            filter
        })
        .collect()
}

/// What the overview showed before the index: the pool's cards that
/// aren't tokens, in a chosen set, kept and matched, sorted by the set's
/// place in `listed`, collector number and key.
fn old_shown(pool: &Pool, filter: &CardFilter, listed: &[String], keep: &dyn Fn(&str) -> bool) -> Vec<String> {
    let order = |code: &str| listed.iter().position(|c| c == code).unwrap_or(usize::MAX);
    let mut shown: Vec<_> = pool
        .iter()
        .filter(|card| !card.is_token() && filter.in_set(card.set))
        .filter(|card| keep(card.key))
        .filter(|card| old_matches(filter, card.card, Facts::default()))
        .map(|card| (order(card.set), crate::stats::collector_key(card.card), card.key.to_owned()))
        .collect();
    shown.sort();
    shown.into_iter().map(|(_, _, key)| key).collect()
}

fn keys(index: &FilterIndex, rows: &[u32]) -> Vec<String> {
    rows.iter().map(|&row| index.key(row).to_owned()).collect()
}

#[test]
fn matching_by_the_prepared_facts_agrees_with_the_card_itself() {
    let mut dice = Dice(0x5eed);
    let cards: Vec<Card> = (0..200).map(|n| named(&mut dice, n)).collect();
    let prepared: Vec<(Prepared, SearchText, TypeWords)> =
        cards.iter().map(|card| (Prepared::of(card), SearchText::of(card), TypeWords::of(card))).collect();
    let all_facts = [
        Facts::default(),
        Facts { worst: Some(Severity::Error), warnings: true, needs_art: true, rules: None },
        Facts { worst: Some(Severity::Info), ..Facts::default() },
    ];
    let mut passed = 0;
    for filter in filters(&mut dice, 300, &[]) {
        let matcher = filter.matcher();
        for (ix, (card, (prepared, text, types))) in cards.iter().zip(&prepared).enumerate() {
            let facts = all_facts[ix % all_facts.len()];
            let old = old_matches(&filter, card, facts);
            assert_eq!(filter.matches(card, facts), old, "{filter:?} on {card:?}");
            assert_eq!(
                matcher.matches_prepared(card, prepared, Some(text), None, facts),
                old,
                "{filter:?} on {card:?}"
            );
            let types = Some(*types);
            assert_eq!(
                matcher.matches_prepared(card, prepared, Some(text), types, facts),
                old,
                "{filter:?} on {card:?}"
            );
            passed += usize::from(old);
        }
    }
    assert!(passed > 2_000, "the filters let some cards through: {passed}");
}

#[test]
fn the_search_text_keeps_of_the_lowercased_text_only_what_a_key_cant_find() {
    let card = |rules: &str| {
        let mut card = Card::named("Lim-Dûl's Vault");
        card.rules_text = Some(rules.into());
        card.lang.insert("ja".into(), Translation { name: Some("リム＝ドゥールの櫃".into()), ..Default::default() });
        card
    };
    let text = SearchText::of(&card("Look at the top 5 cards of your library."));
    assert!(!text.is_whole());
    let lower = SearchText::joined(&card("Look at the top 5 cards of your library.")).to_lowercase();
    assert!(text.size() < lower.len() + lower.len() * 3 / 4, "{} of {}", text.size(), lower.len() * 2);
    let found = |words: &str, text: &SearchText| crate::filter::Words::of(words).found_in(text);
    for words in ["limduls", "lim-dûl's", "5", "リム", "top 5 cards", "櫃 vault"] {
        assert!(found(words, &text), "{words}");
    }
    // "5c" would be found by its key, "c", as before.
    for words in ["6", "56", "リムx", "vaults"] {
        assert!(!found(words, &text), "{words}");
    }
    assert!(SearchText::of(&card("300\u{212A}")).is_whole());
    // Whole just where lowercasing changes a line's key, as the lines' keys tell.
    let changes_key = |ch: char| {
        let text = ch.to_string();
        normalize(&text.to_lowercase()) != normalize(&text)
    };
    let chars = ('\u{0}'..='\u{2FFF}').chain('\u{FF00}'..='\u{FFEF}');
    for ch in chars {
        assert_eq!(crate::fold::lowercase_keeps_key(ch), !changes_key(ch), "{ch:?} {:x}", ch as u32);
    }
}

#[test]
fn a_search_typed_on_finds_no_card_the_shorter_one_missed() {
    let mut dice = Dice(7);
    let cards: Vec<Card> = (0..150).map(|n| named(&mut dice, n)).collect();
    let mut narrowed = 0;
    for before in SEARCHES {
        for after in SEARCHES {
            let (before, after) = (
                CardFilter { text: before.into(), ..CardFilter::default() },
                CardFilter { text: after.into(), ..CardFilter::default() },
            );
            if !after.narrows(&before) {
                continue;
            }
            narrowed += 1;
            for card in &cards {
                assert!(
                    !old_matches(&after, card, Facts::default()) || old_matches(&before, card, Facts::default()),
                    "{:?} after {:?} found {}",
                    after.text,
                    before.text,
                    card.name
                );
            }
        }
    }
    assert!(narrowed > 40, "{narrowed}");
    let typed = |before: &str, after: &str| {
        let filter = |text: &str| CardFilter { text: text.into(), ..CardFilter::default() };
        filter(after).narrows(&filter(before))
    };
    assert!(typed("gob", "gobl"));
    assert!(typed("gob", "gob angel"));
    assert!(typed("", "g"));
    assert!(!typed("gobl", "gob"), "shorter finds more");
    assert!(!typed("g", ""));
    // A word found by its key alone doesn't narrow one that has no key.
    assert!(!typed("'", "'s"));
    let other_part = CardFilter { text: "gobl".into(), rarities: vec!["rare".into()], ..CardFilter::default() };
    assert!(!other_part.narrows(&CardFilter { text: "gob".into(), ..CardFilter::default() }));
}

#[test]
fn the_index_shows_what_the_overview_showed_in_the_same_order() {
    let (pool, codes) = made_up_pool(12, 40, 11);
    let pool = Arc::new(pool);
    // Listed in another order than the keys', one set not at all.
    let listed: Vec<String> = codes.iter().rev().skip(1).cloned().collect();
    let index = FilterIndex::new(pool.clone(), &listed, &codes);
    let never = || false;
    let mut dice = Dice(99);
    let some: std::collections::HashSet<&str> =
        pool.iter().filter(|_| dice.roll(3) != 0).map(|card| card.key).collect();
    let by_ai = |key: &str| some.contains(key);
    let everything = |_: &str| true;
    for (ix, filter) in filters(&mut dice, 300, &codes).into_iter().enumerate() {
        let keep: &dyn Fn(&str) -> bool = if ix % 5 == 0 { &by_ai } else { &everything };
        let rows = index.filter(&filter, keep, None, &never).unwrap();
        assert_eq!(keys(&index, &rows), old_shown(&pool, &filter, &listed, keep), "{filter:?}");
    }
    assert_eq!(index.total(), pool.iter().filter(|card| !card.is_token()).count());
    assert_eq!(
        keys(&index, &index.filter(&CardFilter::default(), &everything, None, &never).unwrap()).len(),
        index.total()
    );
}

#[test]
fn a_search_typed_on_scans_what_the_last_found_with_the_same_result() {
    let (pool, codes) = made_up_pool(6, 50, 3);
    let index = FilterIndex::new(Arc::new(pool), &codes, &codes);
    let never = || false;
    let all = |_: &str| true;
    let base = CardFilter { colors: "R".into(), color_mode: ColorMode::Including, ..CardFilter::default() };
    let mut before = (CardFilter { text: String::new(), ..base.clone() }, Vec::new());
    before.1 = index.filter(&before.0, &all, None, &never).unwrap();
    for text in ["g", "go", "gob", "gobl", "gobli", "goblin", "goblin a", "goblin an"] {
        let filter = CardFilter { text: text.into(), ..base.clone() };
        assert!(filter.narrows(&before.0), "{text}");
        let narrowed = index.filter(&filter, &all, Some((&before.0, &before.1)), &never).unwrap();
        assert_eq!(narrowed, index.filter(&filter, &all, None, &never).unwrap(), "{text}");
        before = (filter, narrowed);
    }
    // Back a letter is a new scan, not a narrowing.
    let shorter = CardFilter { text: "goblin".into(), ..base.clone() };
    let rows = index.filter(&shorter, &all, Some((&before.0, &before.1)), &never).unwrap();
    assert_eq!(rows, index.filter(&shorter, &all, None, &never).unwrap());
    assert!(rows.len() >= before.1.len());
    assert!(index.filter(&shorter, &all, None, &|| true).is_none(), "stopped");
}

#[test]
fn one_printing_per_name_is_the_preferred_sets_first_by_collector_number() {
    let card = |name: &str, number: &str, rarity: &str| {
        let mut card = Card::named(name);
        card.type_line = Some("Instant".into());
        card.collector_number = Some(number.into());
        card.rarity = Some(rarity.into());
        card
    };
    let cards = [
        ("OLD:bolt", card("Lightning Bolt", "161", "common")),
        ("OLD:shock", card("Shock", "170", "common")),
        ("NEW:bolt", card("Lightning Bolt", "12", "uncommon")),
        ("NEW:bolt-2", card("Lightning Bolt", "300", "rare")),
        ("MID:bolt", card("Lightning Bolt", "5", "common")),
        ("MID:spirit", {
            let mut token = card("Spirit", "1", "common");
            token.type_line = Some("Token Creature — Spirit".into());
            token
        }),
    ];
    let pool = Pool::of(cards.into_iter().map(|(key, card)| (key.to_owned(), card)).collect());
    let listed = ["OLD", "MID", "NEW"].map(String::from);
    let newest = ["NEW", "MID", "OLD"].map(String::from);
    let index = FilterIndex::new(Arc::new(pool), &listed, &newest);
    let (all, never) = (|_: &str| true, || false);
    assert_eq!((index.total(), index.names()), (5, 2), "tokens left out");
    let rows = index.filter(&CardFilter::default(), &all, None, &never).unwrap();
    assert_eq!(keys(&index, &rows), ["OLD:bolt", "OLD:shock", "MID:bolt", "NEW:bolt", "NEW:bolt-2"]);
    assert_eq!(keys(&index, &index.one_per_name(&rows)), ["OLD:shock", "NEW:bolt"]);
    // Of the printings the filter lets through.
    let common = CardFilter { rarities: vec!["common".into()], ..CardFilter::default() };
    let rows = index.filter(&common, &all, None, &never).unwrap();
    assert_eq!(keys(&index, &index.one_per_name(&rows)), ["OLD:shock", "MID:bolt"]);
    let old = CardFilter { sets: vec!["OLD".into()], ..CardFilter::default() };
    let rows = index.filter(&old, &all, None, &never).unwrap();
    assert_eq!(keys(&index, &index.one_per_name(&rows)), ["OLD:bolt", "OLD:shock"]);
    assert_eq!(index.row_of("NEW:bolt").map(|row| index.key(row)), Some("NEW:bolt"));
    assert_eq!(index.row_of("NEW:gone"), None);
}

/// How long the overview's filtering takes on a Legacy-sized collection:
/// the shared fixture's ([`crate::fixtures::Spec::legacy`], 410 sets of 240
/// cards, 30% reprints, ten languages), made in memory. Run with `cargo
/// test --release -p card filter_index -- --ignored --nocapture`.
#[test]
#[ignore]
fn time_filtering_a_big_pool() {
    let started = std::time::Instant::now();
    let spec = crate::fixtures::Spec::legacy();
    let codes: Vec<String> = (0..spec.sets).map(|set| spec.code(set)).collect();
    let cards = (0..spec.sets).flat_map(|set| (0..spec.cards).map(move |n| (set, n)));
    let cards = cards.map(|(set, n)| (format!("{}:c{n}", spec.code(set)), spec.card(set, n))).collect();
    let pool = Arc::new(Pool::of(cards));
    println!("made {} cards in {:?}", pool.iter().count(), started.elapsed());
    let time = |what: &str, runs: u32, mut f: Box<dyn FnMut() -> usize + '_>| {
        let started = std::time::Instant::now();
        let mut n = 0;
        for _ in 0..runs {
            n = f();
        }
        println!("{what}: {:.2} ms ({n})", started.elapsed().as_secs_f64() * 1000. / f64::from(runs));
    };
    let all = |_: &str| true;
    let never = || false;
    let searches = [
        ("empty filter", CardFilter::default()),
        ("3-letter search", CardFilter { text: "bra".into(), ..CardFilter::default() }),
        ("a name's number", CardFilter { text: "4711".into(), ..CardFilter::default() }),
        ("color filter", CardFilter { colors: "R".into(), ..CardFilter::default() }),
        ("type filter", CardFilter { types: vec!["creature".into()], ..CardFilter::default() }),
    ];
    for (what, filter) in &searches {
        time(&format!("before, {what}"), 3, Box::new(|| old_shown(&pool, filter, &codes, &all).len()));
    }
    let started = std::time::Instant::now();
    let index = FilterIndex::new(pool.clone(), &codes, &codes);
    println!("index made in {:?}", started.elapsed());
    let started = std::time::Instant::now();
    index.texts();
    println!("search text made in {:?}", started.elapsed());
    let started = std::time::Instant::now();
    index.types();
    println!("type words made in {:?}", started.elapsed());
    let (shared, total) = index.text_bytes();
    println!("search text: {} MB shared, {} MB unshared", shared >> 20, total >> 20);
    let lowered: usize = pool
        .iter()
        .filter(|card| !card.is_token())
        .map(|card| SearchText::joined(card.card))
        .collect::<std::collections::HashSet<_>>()
        .iter()
        .map(|text| text.to_lowercase().len())
        .sum();
    println!("of it the lowercased text whole would be {} MB", lowered >> 20);
    let texts: Vec<String> =
        pool.iter().filter(|card| !card.is_token()).map(|card| SearchText::joined(card.card)).collect();
    let texts: Vec<&String> = texts.iter().collect::<std::collections::HashSet<_>>().into_iter().collect();
    let started = std::time::Instant::now();
    let old: usize = texts
        .iter()
        .map(|text| text.to_lowercase().len() + text.lines().map(normalize).collect::<Vec<_>>().join("\n").len())
        .sum();
    println!("before, {} texts made in {:?}: {} MB", texts.len(), started.elapsed(), old >> 20);
    let started = std::time::Instant::now();
    let new: usize = texts.iter().map(|text| SearchText::of_text(text).size()).sum();
    println!("after, {} texts made in {:?}: {} MB", texts.len(), started.elapsed(), new >> 20);
    for (what, filter) in &searches {
        time(&format!("after, {what}"), 20, Box::new(|| index.filter(filter, &all, None, &never).unwrap().len()));
    }
    let before = CardFilter { text: "br".into(), ..CardFilter::default() };
    let br = index.filter(&before, &all, None, &never).unwrap();
    time(
        "after, typed on (br → bra)",
        20,
        Box::new(|| index.filter(&searches[1].1, &all, Some((&before, &br)), &never).unwrap().len()),
    );
    let rows = index.filter(&CardFilter::default(), &all, None, &never).unwrap();
    time("one printing per name", 20, Box::new(|| index.one_per_name(&rows).len()));
    time("before, counting the pool (each draw)", 20, Box::new(|| pool.iter().filter(|c| !c.is_token()).count()));
    let shown: Vec<&str> = rows.iter().take(30).map(|&row| index.key(row)).collect();
    time(
        "before, cloning 30 cells' cards (each draw)",
        20,
        Box::new(|| shown.iter().filter_map(|key| pool.get(key).cloned()).map(|card| card.lang.len()).sum()),
    );
}
