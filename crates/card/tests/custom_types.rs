use card::{
    Card,
    card_types::{self, Catalog, Definition},
    filter::{ALL_CUSTOM_TYPES, CardFilter, CostMode, Facts, MAIN_TYPES, OTHER_TYPE, type_words},
    fresh::{FreshField, FreshRequest, strip_for},
    lint,
    missing::missing_fields,
    project::load_set,
};
use std::fs;

const GATE: &str = "name='North Gate'\ntype_line='Legendary Fortress — Gate'\nmana_cost='{2}{W}'\ndurability=4\nrules_text='Draw a card.'\nnotes='keep'";
fn filter(word: &str) -> CardFilter {
    CardFilter { types: vec![word.into()], ..Default::default() }
}
fn has(c: &Card, id: &str) -> bool {
    lint::lint(c).iter().any(|issue| issue.id == id)
}

#[test]
fn the_starter_works_on_a_real_card_without_changing_the_card_schema() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("set.toml"), "name='Gates'\nlanguage='sv'").unwrap();
    let path = card_types::create(root).unwrap();
    let original = fs::read_to_string(&path).unwrap();
    let next = card_types::create(root).unwrap();
    assert_ne!(path, next);
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    let set = load_set(root).unwrap();
    assert_eq!(set.card_types.errors(), &[] as &[String]);
    let card = set.parse_card(GATE).unwrap();
    assert!(card.definition(0).unwrap().attackable);
    assert_eq!(card.shield_value().as_deref(), Some("4"));
    assert_eq!(card.definition(0).unwrap().counter_label("sv"), Some("Hållbarhet"));
    assert!(set.locale.type_line(&card).contains("Fästning"));
    assert_eq!(set.locale.dict.type_line("Creature — Fortress").split('—').next_back().unwrap().trim(), "Fortress");
    assert!(!has(&card, "type-line-dash") && !has(&card, "unknown-field") && !has(&card, "counter-invalid"));
    assert!(filter("fortress").matches(&card, Facts::default()));
    assert!(!filter(OTHER_TYPE).matches(&card, Facts::default()));
    let aura = set.parse_card("name='Aura'\ntype_line='Enchantment — Fortress'").unwrap();
    assert!(!filter("fortress").matches(&aura, Facts::default()));
    assert!(aura.counter(0).is_none());
    assert_eq!(card, set.parse_card(&card.to_toml()).unwrap());
    assert!(!card.to_toml().contains("defender"));
    assert!(!card.to_toml().contains("types"));
    assert!(!set.to_toml().contains("Fortress"));
    let xml = card::cockatrice::to_xml(&set, &[Card::from_toml(GATE).unwrap()], |_, _| None);
    for expected in ["<maintype>Fortress</maintype>", "Hållbarhet: 4", "<tablerow>2</tablerow>"] {
        assert!(xml.contains(expected), "{xml}");
    }
    assert!(Card::from_toml(GATE).unwrap().counter(0).is_none());
    fs::write(path, original.replace("minimum = 1", "minimum = 5").replace("shield", "plate")).unwrap();
    let reloaded = load_set(root).unwrap();
    let updated = reloaded.bind(&card);
    assert_eq!(updated.plate_value().as_deref(), Some("4"));
    assert!(updated.shield_value().is_none() && has(&updated, "counter-invalid"));
    assert!(!has(&card, "counter-invalid"));
    assert!(lint::lint_for_set(&card, &reloaded).iter().any(|l| l.id == "counter-invalid"));
}
#[test]
fn a_new_counter_is_face_local_and_preserves_every_other_field() {
    let dir = tempfile::tempdir().unwrap();
    card_types::create(dir.path()).unwrap();
    let set = load_set(dir.path()).unwrap();
    let source = format!("{GATE}\nlayout='transform'\n[[faces]]\nname='Tower'\ntype_line='Fortress'\ndurability='8'\n");
    let card = set.parse_card(&source).unwrap();
    let request = FreshRequest::new(FreshField::stats(&card, 1), 1);
    assert_eq!(request.keys(&card), ["durability"]);
    assert_eq!(card.face(1).unwrap().shield_value().as_deref(), Some("8"));
    let stripped = strip_for(&source, request, &card).unwrap();
    let c = set.parse_card(&stripped).unwrap();
    assert_eq!(c.extra["notes"].as_str(), Some("keep"));
    assert_eq!(c.counter_value(0).as_deref(), Some("4"));
    assert!(c.counter_value(1).is_none());
    assert!(missing_fields(&c).iter().any(|m| m.face == 1 && m.field == "durability"));
    assert!(has(&c, "counter-missing"));
    for bad in ["0", "-1", "1.5", "'X'", "true", "{}", "[]"] {
        assert!(has(
            &set.parse_card(&GATE.replace("durability=4", &format!("durability={bad}"))).unwrap(),
            "counter-invalid"
        ));
    }
}
#[test]
fn definitions_are_checked_and_do_not_shadow_builtin_fields() {
    assert!(Definition::parse(card_types::RUNE).is_ok());
    for bad in [
        "name='Creature'",
        "name='Not Valid'",
        "name='Site'\nattackable=true",
        "name='Site'\ndefender='controller'",
        "name='Site'\nlayout='anything'",
        "name='Site'\nattackble=true",
    ] {
        assert!(Definition::parse(bad).is_err(), "{bad}");
    }
    for key in ["name", "art", "loyalty", "lang", "faces", "x_old", "notes", "card_image", "../bad", "bad.key", "Upper"]
    {
        assert!(
            Definition::parse(&card_types::RUNE.replace("field = \"galder\"", &format!("field = \"{key}\""))).is_err(),
            "{key}"
        );
    }
    let dir = tempfile::tempdir().unwrap();
    let types = dir.path().join(card_types::DIR);
    fs::create_dir_all(&types).unwrap();
    fs::write(types.join("a.toml"), "name='Site'").unwrap();
    fs::write(types.join("b.toml"), "name='site'").unwrap();
    fs::write(types.join("c.toml"), "bad=true").unwrap();
    fs::write(types.join("rune.toml"), card_types::RUNE.replace("minimum = 1", "minimum = 0")).unwrap();
    let set = load_set(dir.path()).unwrap();
    assert_eq!(set.card_types.errors().len(), 2);
    assert_eq!(set.card_types.get("site").unwrap().name, "Site");
    assert!(set.card_types.get("Site").unwrap().counter.is_none());
    let card = set.parse_card("name='Seal'\ntype_line='Rune'\ngalder=0").unwrap();
    assert!(!has(&card, "counter-invalid"));
    assert!(!Catalog::default().get("Rune").unwrap().counter.as_ref().unwrap().valid("0"));
    assert!(has(&set.parse_card("name='Both'\ntype_line='Site Rune'").unwrap(), "counter-ambiguous"));
}

#[test]
fn custom_choices_are_unique_and_come_from_used_types_on_any_face() {
    let dir = tempfile::tempdir().unwrap();
    card_types::create(dir.path()).unwrap();
    fs::write(dir.path().join(card_types::DIR).join("quest.toml"), "name='Quest'").unwrap();
    let set = load_set(dir.path()).unwrap();
    let aura = set.parse_card("name='Mark'\ntype_line='Enchantment — Rune'").unwrap();
    let gate = set.parse_card(GATE).unwrap();
    let back = set
        .parse_card(
            "name='Map'\ntype_line='Artifact'\nlayout='modal_dfc'\n[[faces]]\nname='Stone'\ntype_line='Rune'\ngalder=3",
        )
        .unwrap();
    assert_eq!(type_words([]), MAIN_TYPES);
    assert_eq!(type_words([&aura]), MAIN_TYPES);
    let words = type_words([&back, &gate, &gate, &aura]);
    assert!(words.ends_with(&[ALL_CUSTOM_TYPES, "fortress", "rune"]));
    assert!(!words.contains(&"quest"));
    // Each face: a back's type counts.
    let filter = |word: &str| CardFilter { costs: CostMode::EachFace, ..filter(word) };
    let all = filter(ALL_CUSTOM_TYPES);
    assert!(all.matches(&gate, Facts::default()));
    assert!(all.untyped().matches(&gate, Facts::default()));
    assert!(!all.matches(&aura, Facts::default()));
    // A costless back matches the card, but isn't counted as a separate spell.
    assert_eq!(all.passing_parts(&back), [None]);
    let mut back = back;
    back.faces[0].mana_cost = Some("{R}".into());
    assert_eq!(all.passing_parts(&back), [Some(1)]);
    assert_eq!(filter("rune").passing_parts(&back), [Some(1)]);
    assert!(!filter("fortress").matches(&back, Facts::default()));
    assert!(!CardFilter { costs: CostMode::Card, ..all }.matches(&back, Facts::default()));
}

#[test]
fn selecting_the_custom_group_replaces_only_individual_custom_choices() {
    let mut f = filter("creature");
    f.toggle_type("fortress");
    f.toggle_type("rune");
    assert_eq!(f.types, ["creature", "fortress", "rune"]);
    f.toggle_type(ALL_CUSTOM_TYPES);
    assert_eq!(f.types, ["creature", ALL_CUSTOM_TYPES]);
    f.toggle_type("rune");
    assert_eq!(f.types, ["creature", "rune"]);
    f.toggle_type("rune");
    assert_eq!(f.types, ["creature"]);
}
