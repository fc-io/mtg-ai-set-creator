//! Actions on a card the same answer creates ([`super`]), and missing
//! cards' errors.

use super::super::actions::parse_reply;
use super::super::{AgentAction, AgentContext, AgentReply};
use card::Card;

/// A Swedish set with the Giant of Uvberget (Uvbergsjätten), whose art
/// shown is its second version, as in fc-io/swe.
fn swedish_set() -> (tempfile::TempDir, AgentContext) {
    let dir = tempfile::tempdir().unwrap();
    let cards = dir.path().join("card");
    std::fs::create_dir_all(&cards).unwrap();
    std::fs::write(
        cards.join("giant_of_uvberget.toml"),
        "name = \"Giant of Uvberget\"\nmana_cost = \"{4}{R}\"\ntype_line = \"Creature — Giant\"\n\
         art = \"card art/giant_of_uvberget-2.png\"\nflavor_text = \"He missed the church.\"\n\
         power = \"6\"\ntoughness = \"4\"\n\n[lang.sv]\nname = \"Uvbergsjätten\"\nflavor_text = \"Han missade kyrkan.\"\n",
    )
    .unwrap();
    let art = dir.path().join("card art");
    std::fs::create_dir_all(&art).unwrap();
    for file in ["giant_of_uvberget.png", "giant_of_uvberget-2.png"] {
        card::art::write_placeholder(&art.join(file), file, card::Frame::Red).unwrap();
    }
    let context = AgentContext { root: dir.path().to_path_buf(), ..Default::default() };
    (dir, context)
}

fn answer(actions: &[&str]) -> String {
    format!("Here it is.\n```actions\n{{\"actions\": [{}]}}\n```", actions.join(",\n"))
}

/// The new enchantment, as the agent wrote it for Fredrik.
const CREATE: &str = r#"{"type": "create_card", "filename": "the_leaning_tower_of_norrbarke.toml", "toml": "name = \"The Leaning Tower of Norrbärke\"\nmana_cost = \"{4}{R}\"\ntype_line = \"Enchantment\"\nart_prompt = \"A leaning church tower\"\n\n[lang.sv]\nname = \"Det lutande tornet i Norrbärke\""}"#;

fn only_new_card(reply: &AgentReply) -> &Card {
    assert!(reply.errors.is_empty(), "{:?}", reply.errors);
    let [AgentAction::CreateCard { card, .. }] = reply.actions.as_slice() else { panic!("{:?}", reply.actions) };
    card
}

#[test]
fn set_fields_and_copy_art_on_a_card_created_in_the_same_answer() {
    let (_dir, context) = swedish_set();
    let set = r#"{"type": "set_fields", "filename": "the_leaning_tower_of_norrbarke.toml", "fields": {"flavor_text": "He missed the church.", "lang.sv.flavor_text": "Han missade kyrkan.", "art": "card art/giant_of_uvberget-2.png"}}"#;
    let reply = parse_reply(&context, &answer(&[CREATE, set]));
    let card = only_new_card(&reply);
    assert_eq!(card.flavor_text.as_deref(), Some("He missed the church."));
    assert_eq!(card.lang["sv"].flavor_text.as_deref(), Some("Han missade kyrkan."));
    assert_eq!(card.lang["sv"].name.as_deref(), Some("Det lutande tornet i Norrbärke"));
    // Pointed at the giant's image; the app copies it when it writes the card.
    assert_eq!(card.art.as_deref(), Some("card art/giant_of_uvberget-2.png"));
}

#[test]
fn an_action_before_the_create_reaches_it_too() {
    let (_dir, context) = swedish_set();
    let set = r#"{"type": "set_fields", "filename": "the_leaning_tower_of_norrbarke", "fields": {"flavor_text": "Leaning."}}"#;
    let copy = r#"{"type": "copy_art", "from": "giant_of_uvberget.toml", "to": "the_leaning_tower_of_norrbarke.toml"}"#;
    let reply = parse_reply(&context, &answer(&[set, copy, CREATE]));
    let card = only_new_card(&reply);
    assert_eq!(card.flavor_text.as_deref(), Some("Leaning."));
    // The giant's art as it shows: its `art`, version 2.
    assert_eq!(card.art.as_deref(), Some("card art/giant_of_uvberget-2.png"));
}

#[test]
fn a_new_card_is_found_by_any_of_its_names_with_accents_folded() {
    let (_dir, context) = swedish_set();
    for reference in [
        "the_leaning_tower_of_norrbärke.toml",
        "The Leaning Tower of Norrbärke",
        "det_lutande_tornet_i_norrbarke.toml",
        "Det lutande tornet i Norrbärke",
        "card/det_lutande_tornet_i_norrbärke",
    ] {
        // Without a filename of its own: by its names only.
        let create = CREATE.replace(r#""filename": "the_leaning_tower_of_norrbarke.toml", "#, "");
        let set = format!(r#"{{"type": "set_fields", "filename": "{reference}", "fields": {{"rarity": "uncommon"}}}}"#);
        let reply = parse_reply(&context, &answer(&[&create, &set]));
        assert_eq!(only_new_card(&reply).rarity.as_deref(), Some("uncommon"), "{reference}");
    }
}

#[test]
fn a_set_card_is_found_with_accents_folded_and_by_its_translated_name() {
    let (_dir, context) = swedish_set();
    let set = r#"{"type": "set_fields", "filename": "uvbergsjätten.toml", "fields": {"power": "7"}}"#;
    let reply = parse_reply(&context, &answer(&[set]));
    assert!(reply.errors.is_empty(), "{:?}", reply.errors);
    let [AgentAction::UpdateCard { path, text }] = reply.actions.as_slice() else { panic!("{:?}", reply.actions) };
    assert!(path.ends_with("card/giant_of_uvberget.toml"));
    assert!(text.contains("power = \"7\""));
}

#[test]
fn a_missing_card_names_the_closest() {
    let (_dir, context) = swedish_set();
    let set = |file: &str| format!(r#"{{"type": "set_fields", "filename": "{file}", "fields": {{"power": "7"}}}}"#);
    let reply =
        parse_reply(&context, &answer(&[CREATE, &set("the_leaning_tower_of_norrbake.toml"), &set("giant_of_uvbergt")]));
    assert_eq!(
        reply.errors,
        [
            "There is no card file the_leaning_tower_of_norrbake.toml. Did you mean the_leaning_tower_of_norrbarke.toml?",
            "There is no card file giant_of_uvbergt. Did you mean giant_of_uvberget.toml?",
        ]
    );
    // The new card is still made: an action that fails doesn't stop the rest.
    assert!(matches!(reply.actions.as_slice(), [AgentAction::CreateCard { .. }]));
    let reply = parse_reply(&context, &answer(&[&set("nobody.toml")]));
    assert_eq!(reply.errors, ["There is no card file nobody.toml"]);
}

#[test]
fn copy_art_to_a_set_card_points_it_at_the_image() {
    let (dir, context) = swedish_set();
    std::fs::write(dir.path().join("card/bolt.toml"), "name = \"Bolt\"\n").unwrap();
    let copy = r#"{"type": "copy_art", "from": "card art/giant_of_uvberget.png", "to": "bolt.toml"}"#;
    let reply = parse_reply(&context, &answer(&[copy]));
    assert!(reply.errors.is_empty(), "{:?}", reply.errors);
    let [AgentAction::UpdateCard { text, .. }] = reply.actions.as_slice() else { panic!("{:?}", reply.actions) };
    assert!(text.contains("art = \"card art/giant_of_uvberget.png\""), "{text}");
    let bad = r#"{"type": "copy_art", "from": "../secret.png", "to": "bolt.toml"}"#;
    assert_eq!(
        parse_reply(&context, &answer(&[bad])).errors,
        ["copy_art: there is no image ../secret.png in the art folder"]
    );
}
