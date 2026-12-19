use card::filter::{CardFilter, Facts, OTHER_TYPE, type_words};
use card::fresh::{FreshField, FreshRequest, strip};
use card::missing::missing_fields;
use card::{Card, CardLayout, Frame, lang, lint};

fn rune() -> Card {
    Card::from_toml(
        r#"
name = "Hearthstone"
type_line = "Rune"
mana_cost = "{R}"
strength = 3
rules_text = "Whenever a source deals damage to this rune, it deals 3 damage to that source."
art_prompt = "A farmer shields his face from a burst of sparks."
"#,
    )
    .unwrap()
}

fn has_lint(card: &Card, id: &str) -> bool {
    lint::lint(card).iter().any(|issue| issue.id == id)
}

#[test]
fn rune_round_trips_as_its_own_type_and_stat() {
    let c = rune();
    assert!(c.is_rune());
    assert_eq!(c.card_layout(), CardLayout::Normal);
    assert_eq!(c.frame(), Frame::Red);
    assert_eq!(c.shield_value(), Some("3"));
    assert!(c.loyalty.is_none() && c.defense.is_none() && !c.has_power_toughness());
    assert!(c.extra.is_empty());
    assert_eq!(Card::from_toml(&c.to_toml()).unwrap(), c);
    assert_eq!(lang::Locale::built_in("sv").type_line(&c), "Runa");
    assert!(lint::lint(&c).is_empty(), "{:?}", lint::lint(&c));
    assert!(missing_fields(&c).is_empty());
    assert_eq!(FreshField::stats(&c, 0), FreshField::Strength);
    assert!(FreshField::Loyalty.state(&c, 0).is_err());
    assert!(FreshField::Defense.state(&c, 0).is_err());
}

#[test]
fn rune_looks_for_a_positive_starting_strength_and_rules() {
    let mut c = rune();
    c.type_line = Some("Legendary Rune — Seal".into());
    c.strength = None;
    c.rules_text = None;
    assert!(!has_lint(&c, "type-line-dash"));
    assert!(has_lint(&c, "strength-missing") && has_lint(&c, "empty-rules"));
    assert_eq!(missing_fields(&c).iter().map(|f| f.field).collect::<Vec<_>>(), ["rules_text", "strength"]);
    for bad in ["0", "-1", "3.5", "X"] {
        c.strength = Some(bad.into());
        assert!(has_lint(&c, "strength-invalid"), "{bad}");
    }
}

#[test]
fn rune_subtype_neither_draws_a_shield_nor_matches_the_type_filter() {
    let filter = |word: &str| CardFilter { types: vec![word.into()], ..Default::default() };
    let mut c = rune();
    assert!(filter("rune").matches(&c, Facts::default()));
    assert!(!filter(OTHER_TYPE).matches(&c, Facts::default()));
    assert!(type_words([&c]).contains(&"rune"));
    for line in ["Enchantment — Rune", "Enchantment - Aura Rune", "Enchantment – Rune", "Artifact — Runestone"] {
        c.type_line = Some(line.into());
        assert!(!c.is_rune() && c.shield_value().is_none());
        assert!(!filter("rune").matches(&c, Facts::default()));
        assert!(!type_words([&c]).contains(&"rune"));
        assert!(has_lint(&c, "strength-non-rune"));
        c.strength = None;
        assert!(!has_lint(&c, "strength-missing"));
        assert!(FreshField::Strength.state(&c, 0).is_err());
        c.strength = Some("3".into());
    }
}

#[test]
fn rune_strength_belongs_to_its_own_face() {
    let source = "name = 'Stone'\nlayout = 'transform'\ntype_line = 'Rune'\nstrength = 3\n\
                  [[faces]]\nname = 'Ash'\ntype_line = 'Rune'\nstrength = '5'\n";
    let c = Card::from_toml(source).unwrap();
    assert_eq!(c.face(1).unwrap().shield_value(), Some("5"));
    let stripped = strip(source, FreshRequest::new(FreshField::Strength, 1)).unwrap();
    let c = Card::from_toml(&stripped).unwrap();
    assert_eq!(c.shield_value(), Some("3"));
    assert_eq!(c.face(1).unwrap().shield_value(), None);
    assert!(missing_fields(&c).iter().any(|f| f.field == "strength" && f.face == 1));
    assert!(has_lint(&c, "strength-missing"));
}
