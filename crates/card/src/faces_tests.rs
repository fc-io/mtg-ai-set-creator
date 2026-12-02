use super::*;
use crate::Frame;

const FIRE_ICE: &str = r#"name = "Fire"
layout = "split"
mana_cost = "{1}{R}"
type_line = "Instant"
rarity = "uncommon"
rules_text = "Fire deals 2 damage divided as you choose among one or two targets."

[[faces]]
name = "Ice"
mana_cost = "{1}{U}"
type_line = "Instant"
rules_text = """
Tap target permanent.
Draw a card."""
"#;

const DELVER: &str = r#"name = "Delver of Secrets"
layout = "transform"
mana_cost = "{U}"
type_line = "Creature — Human Wizard"
rarity = "common"
artist = "Someone"
power = "1"
toughness = "1"

[[faces]]
name = "Insectile Aberration"
type_line = "Creature — Human Insect"
rules_text = "Flying"
power = "3"
toughness = "2"
"#;

#[test]
fn faces_round_trip() {
    for text in [FIRE_ICE, DELVER] {
        let card = Card::from_toml(text).unwrap();
        assert_eq!(card.faces.len(), 1);
        assert_eq!(Card::from_toml(&card.to_toml()).unwrap(), card);
    }
    assert_eq!(Card::from_toml(DELVER).unwrap().to_toml(), DELVER);
}

#[test]
fn unknown_fields_in_faces_and_after_them_survive() {
    let text = format!("watermark = \"izzet\"\n{FIRE_ICE}flavor_mood = \"cold\"\n");
    let card = Card::from_toml(&text).unwrap();
    assert_eq!(card.extra["watermark"].as_str(), Some("izzet"));
    assert_eq!(card.faces[0].extra["flavor_mood"].as_str(), Some("cold"));
    let again = Card::from_toml(&card.to_toml()).unwrap();
    assert_eq!(again, card);
}

#[test]
fn one_face_cards_are_written_as_before() {
    let card = Card::from_toml("name = \"Bolt\"\nmana_cost = \"{R}\"\n").unwrap();
    assert_eq!(card.to_toml(), "name = \"Bolt\"\nmana_cost = \"{R}\"\n");
    assert_eq!(card.card_layout(), CardLayout::Normal);
    assert_eq!((card.face_count(), card.sides()), (1, 1));
    assert_eq!(card.full_name(), "Bolt");
}

#[test]
fn layouts_parse_and_follow_the_type_line() {
    let layout = |text: &str| Card::from_toml(text).unwrap().card_layout();
    assert_eq!(layout("name = \"x\"\nlayout = \"MDFC\""), CardLayout::ModalDfc);
    assert_eq!(layout("name = \"x\"\nlayout = \"aftermath\""), CardLayout::Split);
    assert_eq!(layout("name = \"x\"\nlayout = \"prototype\"\ntype_line = \"Token Creature\""), CardLayout::Token);
    assert_eq!(layout("name = \"x\"\ntype_line = \"Enchantment — Class\""), CardLayout::Class);
    assert_eq!(layout("name = \"x\"\ntype_line = \"Token Creature — Soldier\""), CardLayout::Token);
    assert_eq!(layout("name = \"x\"\ntype_line = \"Enchantment — Saga\""), CardLayout::Saga);
    assert_eq!(layout("name = \"x\"\ntype_line = \"Battle — Siege\""), CardLayout::Battle);
    assert_eq!(layout("name = \"x\"\ntype_line = \"Creature — Sagittarius\""), CardLayout::Normal);
    assert_eq!(layout("name = \"x\"\nlayout = \"level up\""), CardLayout::Leveler);
    let student = "name = \"x\"\ntype_line = \"Creature — Human Soldier\"\nrules_text = \"Level up {W}\\nLEVEL 2-6\\n3/3\\nFirst strike\\nLEVEL 7+\\n4/4\\nDouble strike\"";
    assert_eq!(layout(student), CardLayout::Leveler);
    assert_eq!(layout("name = \"x\"\nlayout = \"level up\""), CardLayout::Leveler);
    let student = "name = \"x\"\ntype_line = \"Creature — Human Soldier\"\nrules_text = \"Level up {W}\\nLEVEL 2-6\\n3/3\\nFirst strike\\nLEVEL 7+\\n4/4\\nDouble strike\"";
    assert_eq!(layout(student), CardLayout::Leveler);
    for kind in CardLayout::ALL {
        assert_eq!(CardLayout::parse(kind.name()), Some(kind));
    }
}

#[test]
fn faces_as_cards() {
    let delver = Card::from_toml(DELVER).unwrap();
    assert_eq!(delver.sides(), 2);
    assert_eq!(delver.full_name(), "Delver of Secrets // Insectile Aberration");
    let back = delver.face(1).unwrap();
    assert_eq!(back.name, "Insectile Aberration");
    assert_eq!(back.rarity.as_deref(), Some("common"));
    assert_eq!(back.artist.as_deref(), Some("Someone"));
    assert_eq!(back.mana_cost, None);
    // A costless back takes the front's colour.
    assert_eq!(back.frame(), Frame::Blue);
    assert!(back.faces.is_empty());
    assert!(delver.face(0).unwrap().faces.is_empty());
    assert!(delver.face(2).is_none());
    assert_eq!(delver.face_cards().len(), 2);

    let fire = Card::from_toml(FIRE_ICE).unwrap();
    assert_eq!(fire.sides(), 1);
    assert_eq!(fire.mana_value(), 4);
    assert_eq!(fire.face(1).unwrap().frame(), Frame::Blue);
    assert_eq!(crate::mana::colors(&fire.colour_costs()).len(), 2);
    assert!(fire.face_wants_art(1));
}

#[test]
fn a_battles_back_is_a_transform_back_and_lands_keep_their_frame() {
    let battle = Card::from_toml(
        "name = \"Invasion\"\nmana_cost = \"{1}{R}\"\ntype_line = \"Battle — Siege\"\ndefense = 5\n\n[[faces]]\nname = \"Back\"\ntype_line = \"Creature\"\n",
    )
    .unwrap();
    assert_eq!(battle.defense.as_deref(), Some("5"));
    assert_eq!(battle.sides(), 2);
    assert_eq!(battle.face(1).unwrap().card_layout(), CardLayout::Transform);
    let mdfc = Card::from_toml(
        "name = \"Awakening\"\nlayout = \"modal_dfc\"\nmana_cost = \"{2}{R}{R}\"\n\n[[faces]]\nname = \"Stoneforge\"\ntype_line = \"Land\"\n",
    )
    .unwrap();
    assert_eq!(mdfc.face(1).unwrap().frame(), Frame::Land);
    assert!(
        !Card::from_toml("name = \"x\"\nlayout = \"adventure\"\n\n[[faces]]\nname = \"y\"\n")
            .unwrap()
            .face_wants_art(1)
    );
}

#[test]
fn split_kinds_come_from_the_field_the_layout_or_keywords() {
    let kind = |text: &str| Card::from_toml(text).unwrap().split_kind();
    let halves = "\n\n[[faces]]\nname = \"b\"\n";
    assert_eq!(kind(&format!("name = \"a\"\nlayout = \"split\"{halves}")), SplitKind::Plain);
    assert_eq!(kind(&format!("name = \"a\"\nlayout = \"aftermath\"{halves}")), SplitKind::Aftermath);
    assert_eq!(kind(&format!("name = \"a\"\nlayout = \"split\"\nsplit_kind = \"fuse\"{halves}")), SplitKind::Fuse);
    let fuse = "name = \"Turn\"\nlayout = \"split\"\nrules_text = \"Untap.\\nFuse (You may cast…)\"\n\n[[faces]]\nname = \"Burn\"\n";
    assert_eq!(kind(fuse), SplitKind::Fuse);
    let after =
        "name = \"a\"\nlayout = \"split\"\n\n[[faces]]\nname = \"b\"\nrules_text = \"Aftermath (Cast…)\\nDraw.\"\n";
    assert_eq!(kind(after), SplitKind::Aftermath);
}

#[test]
fn flip_and_meld_cards_have_two_views() {
    let flip = Card::from_toml("name = \"a\"\nlayout = \"flip\"\n\n[[faces]]\nname = \"b\"\n").unwrap();
    assert_eq!((flip.sides(), flip.views()), (1, 2));
    assert!(!flip.face_wants_art(1));
    let partner = Card::from_toml("name = \"Bruna\"\nlayout = \"meld\"\nmeld_with = \"Gisela\"\n").unwrap();
    assert_eq!((partner.sides(), partner.views()), (2, 2));
}

#[test]
fn a_meld_card_finds_the_melded_card() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("cards")).unwrap();
    let gisela =
        "name = \"Gisela\"\nlayout = \"meld\"\nmeld_with = \"Bruna\"\n\n[[faces]]\nname = \"Brisela\"\npower = \"9\"\n";
    std::fs::write(dir.path().join("cards/gisela.toml"), gisela).unwrap();
    let bruna = "name = \"Bruna\"\nlayout = \"meld\"\nmeld_with = \"Gisela\"\nmelds_into = \"Brisela\"\n";
    std::fs::write(dir.path().join("cards/bruna.toml"), bruna).unwrap();
    let (top, half) = meld_result(dir.path(), &Card::from_toml(gisela).unwrap()).unwrap();
    assert_eq!((top.name.as_str(), half), ("Brisela", MeldHalf::Top));
    let (bottom, half) = meld_result(dir.path(), &Card::from_toml(bruna).unwrap()).unwrap();
    assert_eq!((bottom.name.as_str(), bottom.power.as_deref(), half), ("Brisela", Some("9"), MeldHalf::Bottom));
    let lone = Card::from_toml("name = \"Lone\"\nlayout = \"meld\"\nmelds_into = \"Nobody\"\n").unwrap();
    assert!(meld_result(dir.path(), &lone).is_none());
}
