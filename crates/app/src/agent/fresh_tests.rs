use card::Card;
use card::fresh::{FreshField, FreshRequest};
use serde_json::json;

use super::super::prompt::{SYSTEM_PROMPT, user_prompt};
use super::super::{AgentAction, AgentContext, Role, actions};
use super::*;

/// A card whose every value is unlike anything else in a prompt.
const ORACLE: &str = "name = \"Glimmerfen Oracle\"\nmana_cost = \"{3}{G}{U}\"\n\
                      type_line = \"Creature — Merfolk Druid\"\nrarity = \"mythic\"\n\
                      art = \"art/glimmerfen_oracle.png\"\n\
                      art_prompt = \"A merfolk seer wading through a glowing marsh\"\n\
                      rules_text = \"Ward {5}\\nAt the beginning of your end step, untap two lands.\"\n\
                      flavor_text = \"The bog remembers every footstep.\"\npower = \"7\"\ntoughness = \"9\"\n";

const DELVER: &str = "name = \"Delver\"\nlayout = \"transform\"\nmana_cost = \"{U}\"\n\
                      type_line = \"Creature — Human Wizard\"\npower = \"1\"\ntoughness = \"1\"\n\n\
                      [[faces]]\nname = \"Aberration\"\ntype_line = \"Creature — Human Insect\"\n\
                      rules_text = \"Flying\"\npower = \"3\"\ntoughness = \"2\"\n";

/// A set in a temporary folder with `text` open as `card/<file>` and
/// another card beside it.
fn set_with(file: &str, text: &str) -> (tempfile::TempDir, AgentContext) {
    let dir = tempfile::tempdir().unwrap();
    let cards = dir.path().join(card::folders::CARDS_DIR);
    std::fs::create_dir_all(&cards).unwrap();
    let path = cards.join(file);
    std::fs::write(&path, text).unwrap();
    let other = Card::from_toml("name = \"Reedling Scout\"\ntype_line = \"Creature — Elf Scout\"\n").unwrap();
    let context = AgentContext {
        root: dir.path().to_path_buf(),
        cards: vec![(path.clone(), Card::from_toml(text).unwrap()), (cards.join("reedling_scout.toml"), other)],
        active: Some((path, text.to_string())),
        ..Default::default()
    };
    (dir, context)
}

/// Everything the model is sent for `request`: the system prompt and the
/// user prompt, with an earlier thread that quoted the card.
fn whole_request(context: &AgentContext, request: FreshRequest) -> String {
    format!("{SYSTEM_PROMPT}\n{}", user_part(context, request))
}

/// The user prompt of [`whole_request`].
fn user_part(context: &AgentContext, request: FreshRequest) -> String {
    let mut context = context.clone();
    context.fresh = Some(request);
    let card = context.active_card().unwrap().1;
    let message = super::request(&card, request);
    let history = vec![(Role::User, card.to_toml()), (Role::Agent, "Glimmerfen Oracle looks fine.".into())];
    user_prompt(&context, &history, &message)
}

/// What must not be in a request for `field` of ORACLE: its value, as
/// text and as the card file has it.
fn old_values(field: FreshField) -> Vec<&'static str> {
    match field {
        FreshField::Name => vec!["Glimmerfen Oracle", "glimmerfen", "Glimmerfen"],
        FreshField::TypeLine => vec!["Merfolk Druid"],
        FreshField::RulesText => vec!["Ward {5}", "untap two lands"],
        FreshField::FlavorText => vec!["The bog remembers"],
        FreshField::Rarity => vec!["rarity = \"mythic\"", "| mythic |"],
        FreshField::ManaCost => vec!["{3}{G}{U}"],
        FreshField::PowerToughness => vec!["power = \"7\"", "toughness = \"9\"", "7/9"],
        FreshField::Loyalty | FreshField::Defense | FreshField::Counter => vec![],
    }
}

#[test]
fn a_custom_counter_uses_its_own_name_and_minimum() {
    let (dir, mut context) = set_with("gate.toml", "name='Gate'\ntype_line='Fortress'\ndurability=27\n");
    let file = card::card_types::create(dir.path()).unwrap();
    let source = std::fs::read_to_string(&file).unwrap().replace("minimum = 1", "minimum = 5");
    std::fs::write(file, source).unwrap();
    context.set = card::project::load_set(dir.path()).unwrap();
    let request = FreshRequest::new(FreshField::Counter, 0);
    let prompt = user_part(&context, request);
    assert!(
        prompt.contains("durability") && prompt.contains("at least 5") && prompt.contains("Opponents may attack"),
        "{prompt}"
    );
    assert!(!prompt.contains("durability=27"));
    let check = |fields| {
        super::check(
            &context,
            request,
            &[serde_json::json!({"type":"set_fields","filename":"gate.toml","fields":fields})],
        )
    };
    assert!(check(serde_json::json!({"strength":6})).is_err());
    assert!(check(serde_json::json!({"durability":4})).is_err());
    assert!(check(serde_json::json!({"durability":6})).is_ok());
}

#[test]
fn a_rune_suggestion_replaces_only_a_valid_galder() {
    let (_dir, context) = set_with("seal.toml", "name = 'Seal'\ntype_line = 'Rune'\ngalder = 27\n");
    let request = FreshRequest::new(FreshField::Counter, 0);
    assert!(!user_part(&context, request).contains("galder = 27"));
    let suggest = |value: &str| {
        super::check(
            &context,
            request,
            &[serde_json::json!({
                "type":"set_fields", "filename":"seal.toml", "fields":{"galder":value}
            })],
        )
    };
    for value in ["0", "-1", "1.5", "X"] {
        assert!(suggest(value).is_err());
    }
    assert_eq!(suggest("3").unwrap()["fields"]["galder"], "3");
}

#[test]
fn a_request_leaves_out_only_its_fields_value() {
    let (_dir, context) = set_with("glimmerfen_oracle.toml", ORACLE);
    let fields = [
        FreshField::Name,
        FreshField::TypeLine,
        FreshField::RulesText,
        FreshField::FlavorText,
        FreshField::Rarity,
        FreshField::ManaCost,
        FreshField::PowerToughness,
    ];
    for field in fields {
        let request = whole_request(&context, FreshRequest::new(field, 0));
        for old in old_values(field) {
            assert!(!request.contains(old), "{field:?}: {old} in\n{request}");
        }
        // The other fields are all there.
        for other in fields.iter().filter(|other| **other != field) {
            // (The open card isn't in the card list: its full TOML is below.)
            for value in old_values(*other).into_iter().filter(|value| !value.starts_with('|') && *value != "7/9") {
                if field == FreshField::Name && value.to_lowercase().contains("glimmerfen") {
                    continue;
                }
                assert!(request.contains(value), "{field:?}: {value} missing from\n{request}");
            }
        }
        assert!(request.contains("A merfolk seer wading"), "{field:?}");
        // Other cards' names are there, to avoid; no thread and no lints.
        assert!(request.contains("Reedling Scout"));
        assert!(!request.contains("# The conversation so far"));
        assert!(!request.contains("# Lints for the open card"));
        assert!(request.contains(&format!("# The open card: {OPEN_CARD_FILE}")));
        assert!(request.contains(&format!("setting only {}", field.keys().join(" and "))), "{field:?}");
    }
}

#[test]
fn the_name_leaves_with_its_art_path_and_self_references() {
    let text = ORACLE.replace("untap two lands.", "Glimmerfen Oracle deals 1 damage to any target.");
    let (_dir, context) = set_with("glimmerfen_oracle.toml", &text);
    let request = whole_request(&context, FreshRequest::new(FreshField::Name, 0));
    assert!(!request.to_lowercase().contains("glimmerfen"), "{request}");
    assert!(request.contains("CARDNAME deals 1 damage"));
    assert!(!request.contains("open_card.png"), "the art path is named after the card");
}

#[test]
fn a_back_face_request_leaves_out_the_backs_value() {
    let (_dir, context) = set_with("delver.toml", DELVER);
    // (The system prompt's example has a 3/2 back.)
    let request = user_part(&context, FreshRequest::new(FreshField::PowerToughness, 1));
    // The back's P/T is gone, the front's stays.
    assert!(!request.contains("power = \"3\"") && !request.contains("toughness = \"2\""), "{request}");
    assert!(request.contains("power = \"1\"") && request.contains("toughness = \"1\""));
    assert!(request.contains("its back") && request.contains("\"face\": 2"));

    let request = whole_request(&context, FreshRequest::new(FreshField::Name, 1));
    assert!(!request.contains("Aberration"), "{request}");
    assert!(request.contains("name = \"Delver\""));
}

#[test]
fn only_one_set_fields_of_the_field_is_accepted() {
    let (_dir, mut context) = set_with("delver.toml", DELVER);
    context.fresh = Some(FreshRequest::new(FreshField::PowerToughness, 1));
    let reply = |actions: serde_json::Value| {
        actions::parse_reply(&context, &format!("Done.\n```actions\n{}\n```", json!({ "actions": actions })))
    };
    let pt = json!({"power": "4", "toughness": "3"});
    let good = reply(json!([{"type": "set_fields", "filename": OPEN_CARD_FILE, "face": 2, "fields": pt}]));
    let [AgentAction::UpdateCard { path, text }] = good.actions.as_slice() else {
        panic!("{good:?}");
    };
    assert!(path.ends_with("delver.toml"), "the real file");
    assert_eq!(actions::field_changes(DELVER, text), ["Aberration: power: 3 → 4", "Aberration: toughness: 2 → 3"]);
    // The real file name works too.
    let named = reply(json!([{"type": "set_fields", "filename": "delver.toml", "face": "back", "fields": pt}]));
    assert_eq!(named.actions.len(), 1, "{named:?}");

    let refused = [
        // Another field as well.
        json!([{"type": "set_fields", "filename": OPEN_CARD_FILE, "face": 2,
                "fields": {"power": "4", "toughness": "3", "name": "Bug"}}]),
        // Only half of the pair.
        json!([{"type": "set_fields", "filename": OPEN_CARD_FILE, "face": 2, "fields": {"power": "4"}}]),
        // The front.
        json!([{"type": "set_fields", "filename": OPEN_CARD_FILE, "fields": pt}]),
        // Two actions.
        json!([{"type": "set_fields", "filename": OPEN_CARD_FILE, "face": 2, "fields": pt},
               {"type": "open", "filename": OPEN_CARD_FILE}]),
        // Another card, a whole rewrite, a blank value.
        json!([{"type": "set_fields", "filename": "reedling_scout.toml", "face": 2, "fields": pt}]),
        json!([{"type": "update_card", "filename": OPEN_CARD_FILE, "toml": "name = \"X\""}]),
        json!([{"type": "set_fields", "filename": OPEN_CARD_FILE, "face": 2, "fields": {"power": "", "toughness": "3"}}]),
    ];
    for actions in refused {
        let reply = reply(actions.clone());
        assert!(reply.actions.is_empty(), "{actions}: {reply:?}");
        assert!(reply.errors[0].contains("wasn't one set_fields action with only power and toughness"), "{reply:?}");
    }
}

#[test]
fn a_rarity_must_be_one() {
    let (_dir, mut context) = set_with("glimmerfen_oracle.toml", ORACLE);
    context.fresh = Some(FreshRequest::new(FreshField::Rarity, 0));
    let answer = |rarity: &str| {
        let action = json!({"type": "set_fields", "filename": OPEN_CARD_FILE, "fields": {"rarity": rarity}});
        actions::parse_reply(&context, &format!("```actions\n{}\n```", json!({ "actions": [action] })))
    };
    assert_eq!(answer("rare").actions.len(), 1);
    assert!(answer("legendary").actions.is_empty());
}

#[test]
fn the_stub_changes_only_the_field() {
    let (_dir, mut context) = set_with("glimmerfen_oracle.toml", ORACLE);
    for field in [FreshField::Name, FreshField::Rarity, FreshField::ManaCost, FreshField::PowerToughness] {
        context.fresh = Some(FreshRequest::new(field, 0));
        let reply = super::super::stub::answer(&context, "Suggest a new …");
        let [AgentAction::UpdateCard { text, .. }] = reply.actions.as_slice() else {
            panic!("{field:?}: {reply:?}");
        };
        let changes = actions::field_changes(ORACLE, text);
        let keys: Vec<&str> = changes.iter().map(|change| change.split(':').next().unwrap()).collect();
        assert_eq!(keys, field.keys(), "{field:?}: {changes:?}");
        // The file keeps its name and its art path.
        assert!(text.contains("art = \"art/glimmerfen_oracle.png\""));
    }
    let (_dir, mut context) = set_with("delver.toml", DELVER);
    context.fresh = Some(FreshRequest::new(FreshField::Name, 1));
    let reply = super::super::stub::answer(&context, "Suggest a new name");
    let [AgentAction::UpdateCard { text, .. }] = reply.actions.as_slice() else { panic!("{reply:?}") };
    let changes = actions::field_changes(DELVER, text);
    assert_eq!(changes.len(), 1, "{changes:?}");
    assert!(changes[0].starts_with("Face 2: name: Aberration →") || changes[0].contains(": name: Aberration →"));
}
