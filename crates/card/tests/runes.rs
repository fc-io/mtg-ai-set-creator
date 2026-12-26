use card::filter::{ALL_CUSTOM_TYPES, CardFilter, CostMode, Facts, MAIN_TYPES, OTHER_TYPE, type_words};
use card::fresh::{FreshField, FreshRequest, strip};
use card::missing::missing_fields;
use card::{Card, CardLayout, Frame, lang, lint};

fn rune() -> Card {
    Card::from_toml(
        r#"
name = "Hearthstone"
type_line = "Rune"
mana_cost = "{R}"
galder = 3
rules_text = "(Either player may use or attack this Rune. At zero Galder counters, put it into its owner's graveyard.)\nWhenever a source deals damage to this rune, it deals 3 damage to that source."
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
    assert!(c.definition(0).is_some());
    assert_eq!(c.card_layout(), CardLayout::Normal);
    assert_eq!(c.frame(), Frame::Red);
    assert_eq!(c.shield_value().as_deref(), Some("3"));
    assert!(c.loyalty.is_none() && c.defense.is_none() && !c.has_power_toughness());
    assert!(c.extra["galder"].as_integer() == Some(3));
    assert_eq!(Card::from_toml(&c.to_toml()).unwrap(), c);
    assert_eq!(lang::Locale::built_in("sv").type_line(&c), "Runa");
    assert!(lint::lint(&c).is_empty(), "{:?}", lint::lint(&c));
    // Without its reminder text, the app draws none for it.
    let mut bare = c.clone();
    bare.rules_text = Some("Whenever a source deals damage to this rune, it deals 3 damage to that source.".into());
    assert!(has_lint(&bare, "type-reminder"));
    assert!(missing_fields(&c).is_empty());
    assert_eq!(FreshField::stats(&c, 0), FreshField::Counter);
    assert!(FreshField::Loyalty.state(&c, 0).is_err());
    assert!(FreshField::Defense.state(&c, 0).is_err());
}

#[test]
fn planeswalker_frame_is_a_per_card_choice_not_a_type_change() {
    let mut c = rune();
    c.layout = Some("planeswalker".into());
    c.rules_text =
        Some("−1: Whenever a source deals damage to this Rune, remove that many Galder counters from it.".into());
    assert_eq!(c.card_layout(), CardLayout::Planeswalker);
    assert_eq!((c.sides(), c.views()), (1, 1));
    assert!(!has_lint(&c, "layout-unknown"));
    assert_eq!(c.shield_value().as_deref(), Some("3"));
    assert_eq!(FreshField::stats(&c, 0), FreshField::Counter);
    assert!(missing_fields(&c).is_empty());
    assert_eq!(Card::from_toml(&c.to_toml()).unwrap(), c);
    assert_eq!(rune().card_layout(), CardLayout::Normal);
}

#[test]
fn rune_looks_for_a_positive_starting_galder_and_rules() {
    let mut c = rune();
    c.type_line = Some("Legendary Rune — Seal".into());
    c.extra.remove("galder");
    c.rules_text = None;
    assert!(!has_lint(&c, "type-line-dash"));
    assert!(has_lint(&c, "counter-missing") && has_lint(&c, "empty-rules"));
    assert_eq!(missing_fields(&c).iter().map(|f| f.field.as_str()).collect::<Vec<_>>(), ["rules_text", "galder"]);
    for bad in ["0", "-1", "3.5", "X"] {
        c.extra.insert("galder".into(), bad.into());
        assert!(has_lint(&c, "counter-invalid"), "{bad}");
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
        assert!(!c.definition(0).is_some() && c.shield_value().is_none());
        assert!(!filter("rune").matches(&c, Facts::default()));
        assert!(!type_words([&c]).contains(&"rune"));
        assert!(has_lint(&c, "counter-wrong-type"));
        c.extra.remove("galder");
        assert!(!has_lint(&c, "counter-missing"));
        assert!(FreshField::Counter.state(&c, 0).is_err());
        c.extra.insert("galder".into(), "3".into());
    }
}

#[test]
fn rune_galder_belongs_to_its_own_face() {
    let source = "name = 'Stone'\nlayout = 'transform'\ntype_line = 'Rune'\ngalder = 3\n\
                  [[faces]]\nname = 'Ash'\ntype_line = 'Rune'\ngalder = '5'\n";
    let c = Card::from_toml(source).unwrap();
    assert_eq!(c.face(1).unwrap().shield_value().as_deref(), Some("5"));
    let stripped = strip(source, FreshRequest::new(FreshField::Counter, 1)).unwrap();
    let c = Card::from_toml(&stripped).unwrap();
    assert_eq!(c.shield_value().as_deref(), Some("3"));
    assert_eq!(c.face(1).unwrap().shield_value(), None);
    assert!(missing_fields(&c).iter().any(|f| f.field == "galder" && f.face == 1));
    assert!(has_lint(&c, "counter-missing"));
}

#[test]
fn old_counter_files_remain_editable_but_new_cards_use_galder() {
    let source = "name='Stone'\ntype_line='Rune'\nstrength=3\n";
    let card = Card::from_toml(source).unwrap();
    let def = card.definition(0).unwrap();
    assert!(def.shared && def.attackable);
    assert_eq!(def.counter.as_ref().unwrap().name, "Galder");
    assert!(!def.rules.to_lowercase().contains("damage"));
    assert_eq!(card.shield_value().as_deref(), Some("3"));
    let request = FreshRequest::new(FreshField::Counter, 0);
    assert_eq!(request.keys(&card), ["strength"]);
    assert_eq!(request.keys(&rune()), ["galder"]);
    assert!(!has_lint(&card, "counter-wrong-type"));
    let both = Card::from_toml(&format!("{source}galder=4")).unwrap();
    assert!(has_lint(&both, "counter-ambiguous"));
    let stripped = strip(&format!("{source}galder=4"), request).unwrap();
    assert!(!stripped.contains("strength") && !stripped.contains("galder"));
}

/// Björketorpsstenen: `layout = "planeswalker"` picks the frame, the type
/// line says what the card is.
#[test]
fn a_rune_on_the_planeswalker_frame_is_no_planeswalker_in_the_filter() {
    let stone = Card::from_toml(
        "name = \"The Stone\"\nmana_cost = \"{R}\"\ntype_line = \"Rune\"\ngalder = 4\nlayout = \"planeswalker\"\n",
    )
    .unwrap();
    let jace =
        Card::from_toml("name = \"Jace\"\ntype_line = \"Legendary Planeswalker — Jace\"\nloyalty = 3\n").unwrap();
    for costs in [CostMode::Card, CostMode::EachFace] {
        let passes = |card: &Card, word: &str| {
            CardFilter { types: vec![word.into()], costs, ..Default::default() }.matches(card, Facts::default())
        };
        assert!(!passes(&stone, "planeswalker"), "{costs:?}");
        assert!(passes(&stone, "rune") && passes(&stone, ALL_CUSTOM_TYPES), "{costs:?}");
        assert!(!passes(&stone, OTHER_TYPE), "{costs:?}");
        assert!(passes(&jace, "planeswalker") && !passes(&jace, "rune"), "{costs:?}");
    }
    assert_eq!(&type_words([&stone])[MAIN_TYPES.len()..], [ALL_CUSTOM_TYPES, "rune"]);
    // Nor in the counts, nor to the bots.
    assert_eq!(card::stats::CardType::all_of(&stone), [card::stats::CardType::Other]);
    assert_eq!(stone.card_layout().rules_name(), "normal");
}
