//! The set's lints counted and fixed exactly.
use serde_json::json;

use super::*;
use crate::agent::actions::parse_reply;
use crate::agent::tools::calls::{Scope, call_in};

/// Bolt (open) with an old wording and a hyphen, Drake with an old wording,
/// Bear with nothing the app fixes.
pub(crate) fn set() -> (tempfile::TempDir, AgentContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::write(root.join("set.toml"), "name = 'Test'\ncode = 'TST'\n").unwrap();
    let card = |name: &str, types: &str, rules: &str| {
        format!(
            "name = \"{name}\"\nmana_cost = \"{{1}}{{R}}\"\ntype_line = \"{types}\"\nrarity = \"common\"\n\
             rules_text = \"{rules}\"\npower = \"2\"\ntoughness = \"2\"\n"
        )
    };
    let bolt = card("Bolt", "Creature - Hound", "When Bolt enters the battlefield, draw a card.");
    std::fs::write(root.join("card/bolt.toml"), &bolt).unwrap();
    let drake = card("Drake", "Creature — Drake", "When this creature enters the battlefield, you gain 2 life.");
    std::fs::write(root.join("card/drake.toml"), drake).unwrap();
    std::fs::write(root.join("card/bear.toml"), "name = \"Bear\"\ntype_line = \"Creature — Bear\"\n").unwrap();
    let set = card::project::load_set(root).unwrap();
    let cards = crate::workspace::Workspace::agent_cards(root, &set);
    let active = Some((root.join("card/bolt.toml"), bolt));
    let context = AgentContext { root: root.to_path_buf(), set, cards, active, ..Default::default() };
    (dir, context)
}

fn answer(context: &AgentContext, action: Value) -> crate::agent::AgentReply {
    parse_reply(context, &format!("Done.\n```actions\n{}\n```", json!({ "actions": [action] })))
}

fn look(context: &AgentContext, args: Value) -> anyhow::Result<String> {
    call_in(&Scope::Set(context.root.clone()), "list_lints", &args)
}

#[test]
fn every_problem_is_counted_as_issues_lists_them() {
    let (_dir, context) = set();
    let text = look(&context, json!({})).unwrap();
    assert!(text.contains(" of 3 cards: ") && text.contains("| type-line-hyphen | "), "{text}");
    assert!(text.contains("| etb-wording | warn | 2 | 2 | Bolt, Drake |") && !text.contains("- bolt.toml: "), "{text}");
    // As many as the lints themselves are.
    let count: usize = context
        .cards
        .iter()
        .map(|(path, _)| all_lints(&context.root, &std::fs::read_to_string(path).unwrap(), &context.set).unwrap().len())
        .sum();
    assert!(text.starts_with(&format!("{count} problems on 3 of 3 cards")), "{count}: {text}");
    let bear = look(&context, json!({"cards": ["Bear"]})).unwrap();
    assert!(bear.contains("- bear.toml: ") && bear.contains("settle 0 of them"), "{bear}");
    assert!(
        look(&context, json!({"kinds": ["loyalty-hyphen"]}))
            .unwrap_err()
            .to_string()
            .contains("No card has that problem (Hyphen instead of a minus sign")
    );
}

#[test]
fn the_apps_fixes_are_exact_and_the_answer_says_how_many() {
    let (_dir, context) = set();
    let reply = answer(&context, json!({"type": "fix_lints"}));
    assert_eq!(reply.errors, Vec::<String>::new());
    assert!(
        reply.text.contains("problems on 2 cards: “Enters the battlefield” instead of “enters” (2)"),
        "{}",
        reply.text
    );
    assert!(reply.text.contains("Left, without a fix of the app's: "), "{}", reply.text);
    let [AgentAction::Step(edit)] = reply.actions.as_slice() else { panic!("{:?}", reply.actions) };
    assert!(edit.title.ends_with("on 2 cards") && edit.changes[0].field == "Bolt", "{edit:?}");
    // Nothing is written until the answer is.
    assert!(std::fs::read_to_string(context.root.join("card/bolt.toml")).unwrap().contains("the battlefield"));
    let out = crate::agent::apply_files::apply(&context.root, reply.actions.clone());
    assert!(out.failed.is_empty() && out.applied.len() == 2, "{out:?}");
    for chip in &out.applied {
        let text = std::fs::read_to_string(&chip.path).unwrap();
        assert!(!text.contains("the battlefield") && !text.contains(" - "), "{text}");
        assert!(chip.before.as_ref().unwrap().contains("the battlefield") && chip.after.as_ref() == Some(&text));
    }
}

#[test]
fn only_what_is_asked_for_is_fixed() {
    let (_dir, context) = set();
    let one = json!({"type": "fix_lints", "lints": ["etb-wording"], "cards": ["bolt.toml"]});
    let reply = answer(&context, one);
    assert!(
        reply.text.contains("Fixed 1 problem on 1 card: “Enters the battlefield” instead of “enters” (1)."),
        "{}",
        reply.text
    );
    crate::agent::apply_files::apply(&context.root, reply.actions);
    let bolt = std::fs::read_to_string(context.root.join("card/bolt.toml")).unwrap();
    assert!(bolt.contains("Creature - Hound") && !bolt.contains("the battlefield"), "{bolt}");
    assert!(std::fs::read_to_string(context.root.join("card/drake.toml")).unwrap().contains("the battlefield"));
    let none = answer(&context, json!({"type": "fix_lints", "cards": ["bear.toml"]}));
    assert!(
        none.actions.is_empty() && none.text.contains("The app has nothing to fix there by itself. Left"),
        "{}",
        none.text
    );
    assert_eq!(answer(&context, json!({"type": "fix_lints", "cards": ["nope.toml"]})).errors.len(), 1);
}
