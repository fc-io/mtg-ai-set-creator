use super::*;

fn card(toml: &str) -> Card {
    toml::from_str(toml).unwrap()
}

fn pack() -> Vec<Keyword> {
    vec![Keyword {
        name: "Pack".into(),
        pattern: "Pack {N}".into(),
        reminder: "Pack reminder.".into(),
        ..Default::default()
    }]
}

fn kind(text: &str) -> RulesKind {
    face_kind(text, &pack())
}

#[test]
fn a_vanilla_creature_has_flavour_text_at_most() {
    let bears = card(
        "name = \"Bears\"\ntype_line = \"Creature — Bear\"\npower = \"2\"\ntoughness = \"2\"\nflavor_text = \"Grr.\"\n",
    );
    assert_eq!(kind_of(&bears, &[]), RulesKind::Vanilla);
    assert_eq!(kind(""), RulesKind::Vanilla);
    assert_eq!(kind("  \n "), RulesKind::Vanilla);
}

#[test]
fn keyword_lines_are_french_vanilla() {
    for text in [
        "Flying",
        "Vigilance, lifelink",
        "Ward {2}",
        "Ward—Pay 3 life.",
        "Pack 1",
        "Flying\nPack 2",
        "Protection from red",
        "Toxic 2",
        "Equip {1}{W}",
        "Kicker {2}{R}",
        "Flash; hexproof from black",
        "Forestwalk",
        "Plainscycling {2}",
        "Suspend 4—{U}",
        "<i>Flying</i>",
    ] {
        assert_eq!(kind(text), RulesKind::KeywordsOnly, "{text}");
    }
}

#[test]
fn reminder_text_belongs_to_its_keyword() {
    assert_eq!(
        kind("Flying (This creature can't be blocked except by creatures with flying or reach.)"),
        RulesKind::KeywordsOnly
    );
    assert_eq!(kind("Pack 1 (When this enters, look at the top card.)"), RulesKind::KeywordsOnly);
    // Reminder text alone, as a basic land's, is rules text.
    assert_eq!(kind("({T}: Add {G}.)"), RulesKind::Abilities);
}

#[test]
fn other_abilities_are_rules_text() {
    for text in [
        "{T}: Draw a card.",
        "Flying\n{T}: Draw a card.",
        "Flying creatures you control get +1/+1.",
        "Ward {2}. Draw a card.",
        "Toxic many",
        "Scry 1.",
        "Pack",
        "Enchant creature\nEnchanted creature gets +2/+2.",
    ] {
        assert_eq!(kind(text), RulesKind::Abilities, "{text}");
    }
    // A set's keyword only counts for that set.
    assert_eq!(face_kind("Pack 1", &[]), RulesKind::Abilities);
}

#[test]
fn a_leveler_has_rules_text() {
    let leveler = "Level up {1}{W}\nLEVEL 2-6\n3/3\nFlying\nLEVEL 7+\n4/4\nFlying, lifelink";
    assert_eq!(kind(leveler), RulesKind::Abilities);
    assert_eq!(kind("Level up {1}{W}"), RulesKind::KeywordsOnly);
}

#[test]
fn faces_count_together() {
    let dfc = card(
        "name = \"Front\"\nlayout = \"transform\"\ntype_line = \"Creature — Human\"\n\
         [[faces]]\nname = \"Back\"\ntype_line = \"Creature — Werewolf\"\nrules_text = \"Trample\"\n",
    );
    assert_eq!(kind_of(&dfc, &[]), RulesKind::KeywordsOnly);
    let mut abilities = dfc.clone();
    abilities.faces[0].rules_text = Some("When this creature transforms, draw a card.".into());
    assert_eq!(kind_of(&abilities, &[]), RulesKind::Abilities);
    let mut blank = dfc.clone();
    blank.faces[0].rules_text = None;
    blank.faces[0].flavor_text = Some("Howl.".into());
    assert_eq!(kind_of(&blank, &[]), RulesKind::Vanilla);
    let split = card(
        "name = \"Fire\"\nlayout = \"split\"\ntype_line = \"Instant\"\n\
         rules_text = \"Fire deals 2 damage divided as you choose among one or two targets.\"\n\
         [[faces]]\nname = \"Ice\"\ntype_line = \"Instant\"\nrules_text = \"Tap target permanent.\\nDraw a card.\"\n",
    );
    assert_eq!(kind_of(&split, &[]), RulesKind::Abilities);
    let mut half = split.clone();
    half.rules_text = None;
    assert_eq!(kind_of(&half, &[]), RulesKind::Abilities, "has rules text when any face has");
}
