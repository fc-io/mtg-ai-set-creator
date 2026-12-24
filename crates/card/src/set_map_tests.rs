use super::*;
use crate::keywords::Keyword;
use crate::targets::Archetype;

fn card(name: &str, cost: &str, types: &str, rarity: &str, rules: &str) -> Card {
    let mut card = Card::named(name);
    card.mana_cost = (!cost.is_empty()).then(|| cost.into());
    card.type_line = Some(types.into());
    card.rarity = Some(rarity.into());
    card.rules_text = (!rules.is_empty()).then(|| rules.into());
    card
}

fn set() -> SetMeta {
    SetMeta {
        keywords: vec![Keyword::from_toml("name = \"Pack\"\npattern = \"Pack {N}\"\nreminder = \"x\"\n").unwrap()],
        archetypes: vec![
            Archetype { pair: "BG".into(), name: "Graveyard".into(), ..Default::default() },
            Archetype { pair: "WU".into(), name: "Skies".into(), ..Default::default() },
        ],
        ..Default::default()
    }
}

fn cards() -> Vec<Card> {
    let mut ghoul = card("Ashen Ghoul", "{1}{B}", "Creature — Zombie", "common", "Deathtouch");
    ghoul.archetype = vec!["BG".into()];
    vec![
        ghoul,
        card("Hollow Leech", "{2}{B}", "Creature — Zombie", "common", "Lifelink"),
        card("Grave Lord", "{3}{B}{B}", "Creature — Zombie Noble", "rare", "Deathtouch"),
        card("Mire Grasp", "{B}", "Instant", "common", "Target creature gets -2/-2 until end of turn."),
        card("Wolf Pup", "{G}", "Creature — Wolf", "common", "Pack 1"),
        card("Forest", "", "Basic Land — Forest", "common", ""),
    ]
}

fn map() -> String {
    let cards = cards();
    summary(&set(), &cards.iter().collect::<Vec<_>>())
}

#[test]
fn each_color_says_what_it_is_made_of() {
    let map = map();
    let black = map.lines().find(|line| line.starts_with("- Black")).unwrap();
    assert_eq!(
        black,
        "- Black 4 (C3 U0 R1 M0): creature 3, instant 1 · types Zombie 3, Noble 1 · keywords Deathtouch 2, \
         Lifelink 1 · mana value 1–5 · e.g. Ashen Ghoul, Hollow Leech, Mire Grasp, Grave Lord"
    );
    assert!(map.contains("- Green 1 (C1 U0 R0 M0): creature 1 · types Wolf 1 · keywords Pack 1"), "{map}");
    // Basic lands are left out, as the facts leave them.
    assert!(!map.contains("Forest") && !map.contains("- Land"), "{map}");
}

#[test]
fn archetypes_list_their_tagged_cards_and_mechanics_their_rarities() {
    let map = map();
    assert!(map.contains("- Archetype cards (tagged): BG Graveyard 1 (Ashen Ghoul)"), "{map}");
    // An archetype without tagged cards isn't listed.
    assert!(!map.contains("Skies"), "{map}");
    // The set's own keyword first, then the most used.
    assert!(
        map.contains("- Mechanics by rarity (common/uncommon/rare/mythic): Pack 1 (1/0/0/0; set keyword), Deathtouch 2 (1/0/1/0), Lifelink 1"),
        "{map}"
    );
}

#[test]
fn a_big_set_stays_within_the_budget() {
    let mut cards = Vec::new();
    for color in ["W", "U", "B", "R", "G"] {
        for n in 0..200 {
            let types = format!("Creature — Kind{n} Other{n}");
            let name = format!("A Rather Long Card Name {color} {n}");
            cards.push(card(&name, &format!("{{{color}}}"), &types, "common", "Flying\nLifelink\nMenace"));
        }
    }
    let map = summary(&set(), &cards.iter().collect::<Vec<_>>());
    assert!(map.chars().count() <= MAP_CHARS, "{} characters", map.chars().count());
    assert!(map.contains("- White 200"), "{map}");
}

#[test]
fn a_set_without_cards_has_no_map() {
    assert_eq!(summary(&set(), &[]), "");
}
