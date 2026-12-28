//! Goals and set settings, line by line.
use std::path::Path;

use serde_json::json;

use super::*;
use crate::agent::AgentReply;
use crate::agent::actions::parse_reply;

const SET: &str =
    "# Mine\nname = \"Test\" # its name\ncode = \"TST\"\n\n[[archetypes]]\npair = \"WU\"\nname = \"Fliers\"\n";

fn set() -> (tempfile::TempDir, AgentContext) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("set.toml"), SET).unwrap();
    std::fs::write(dir.path().join("goals.toml"), "# Ours\npreset = \"zendikar\"\n").unwrap();
    let set = card::project::load_set(dir.path()).unwrap();
    let context = AgentContext { root: dir.path().to_path_buf(), set, ..Default::default() };
    (dir, context)
}

fn answer(context: &AgentContext, actions: Value) -> AgentReply {
    parse_reply(context, &format!("Done.\n```actions\n{}\n```", json!({ "actions": actions })))
}

/// The answer's one change: its lines, once written.
fn written(root: &Path, reply: &AgentReply) -> Vec<String> {
    assert_eq!(reply.errors, Vec::<String>::new());
    let [AgentAction::Step(edit)] = reply.actions.as_slice() else { panic!("{:?}", reply.actions) };
    let out = crate::agent::apply_files::apply(root, reply.actions.clone());
    assert!(out.failed.is_empty(), "{:?}", out.failed);
    let some = |value: &Option<String>| value.clone().unwrap_or_else(|| "none".into());
    edit.changes
        .iter()
        .map(|change| format!("{}: {} → {}", change.field, some(&change.before), some(&change.after)))
        .collect()
}

fn read(root: &Path, file: &str) -> String {
    std::fs::read_to_string(root.join(file)).unwrap()
}

#[test]
fn goals_are_set_one_by_one_and_the_rest_stays() {
    let (_dir, context) = set();
    let before = card::goals::load(&context.root).unwrap().unwrap().resolve();
    let action = json!([{"type": "set_goals", "rarities": {"common": 77}, "types": {"creature": 120},
        "curve": {"2": 50}, "creature_share": "61%", "colors": {"white": 40}}]);
    let lines = written(&context.root, &answer(&context, action));
    assert!(lines.contains(&format!("common: {} → 77", before.rarities[0])), "{lines:?}");
    assert_eq!(lines.len(), 5);
    let text = read(&context.root, "goals.toml");
    assert!(text.starts_with("# Ours\npreset = \"zendikar\"\n"), "{text}");
    let goals = card::goals::from_toml(&text).unwrap().resolve();
    assert_eq!((goals.rarities[0], goals.rarities[1]), (77, before.rarities[1]));
    assert_eq!((goals.types[0], goals.curve[2], goals.colors[0]), (120, 50, 40));
    assert_eq!((goals.creature_share * 100.).round(), 61.);
    // Back to what they are based on.
    let back = json!([{"type": "set_goals", "reset": ["common", "curve"]}]);
    let lines = written(&context.root, &answer(&context, back));
    assert!(lines[0].starts_with("common: 77 → ") && lines[0].ends_with("(as Zendikar)"), "{lines:?}");
    let goals = card::goals::from_toml(&read(&context.root, "goals.toml")).unwrap().resolve();
    assert_eq!((goals.rarities[0], goals.curve[2]), (before.rarities[0], before.curve[2]));
}

#[test]
fn goals_can_be_based_on_another_set_and_changed_in_the_same_answer() {
    let (_dir, context) = set();
    let actions = json!([{"type": "set_goals", "preset": "Bloomburrow"}, {"type": "set_goals", "size": 200}]);
    let lines = written(&context.root, &answer(&context, actions));
    assert!(lines[0].starts_with("based on: Zendikar → Bloomburrow ("), "{lines:?}");
    assert!(lines[1].ends_with(" → 200"), "{lines:?}");
    let goals = card::goals::from_toml(&read(&context.root, "goals.toml")).unwrap().resolve();
    assert_eq!((goals.preset.name.as_str(), goals.size), ("Bloomburrow", 200));
}

#[test]
fn a_set_without_goals_gets_the_file_and_an_older_one_keeps_them_in_set_toml() {
    let (_dir, context) = set();
    std::fs::remove_file(context.root.join("goals.toml")).unwrap();
    let action = json!([{"type": "set_goals", "size": 120}]);
    written(&context.root, &answer(&context, action.clone()));
    assert!(read(&context.root, "goals.toml").contains("size = 120"));
    std::fs::remove_file(context.root.join("goals.toml")).unwrap();
    std::fs::write(context.root.join("set.toml"), format!("{SET}\n[targets]\nsize = 60\n")).unwrap();
    written(&context.root, &answer(&context, action));
    let text = read(&context.root, "set.toml");
    assert!(text.contains("size = 120") && text.contains("name = \"Test\" # its name"), "{text}");
    assert!(!context.root.join("goals.toml").exists());
}

#[test]
fn settings_change_their_lines_and_archetypes_come_and_go() {
    let (_dir, context) = set();
    let action = json!([{"type": "update_set", "description": "Gothic tales.", "name": "Dusk",
        "archetypes": [{"pair": "ur", "name": "Spells"}, {"pair": "UW", "description": "Evade."}]}]);
    let lines = written(&context.root, &answer(&context, action));
    assert!(
        lines.contains(&"name: Test → Dusk".to_owned()) && lines.contains(&"archetype UR: none → added".to_owned())
    );
    let text = read(&context.root, "set.toml");
    assert!(text.starts_with("# Mine\nname = \"Dusk\" # its name\ncode = \"TST\"\n"), "{text}");
    let set = card::project::load_set(&context.root).unwrap();
    let archetypes: Vec<_> =
        set.archetypes.iter().map(|a| (a.pair.as_str(), a.name.as_str(), a.description.as_str())).collect();
    assert_eq!(archetypes, [("WU", "Fliers", "Evade."), ("UR", "Spells", "")]);
    let gone = json!([{"type": "update_set", "remove_archetypes": ["WU"]}]);
    assert_eq!(written(&context.root, &answer(&context, gone)), ["archetype WU: in the set → removed"]);
    assert_eq!(card::project::load_set(&context.root).unwrap().archetypes.len(), 1);
}

#[test]
fn what_reaches_further_is_said_and_what_isnt_a_setting_refused() {
    let (_dir, context) = set();
    let reply = answer(&context, json!([{"type": "update_set", "code": "DSK", "language": "sv"}]));
    assert!(reply.text.contains("go on calling this set TST") && reply.text.contains("drawn in"), "{}", reply.text);
    for (action, why) in [
        (json!({"type": "update_set", "api_key": "x"}), "isn't a setting the agent changes"),
        (json!({"type": "update_set", "symbol": "/etc/x.svg"}), "isn't a setting the agent changes"),
        (json!({"type": "update_set", "name": ""}), "needs a name"),
        (json!({"type": "update_set", "art_style": "nope"}), "no art style nope"),
        (json!({"type": "update_set", "archetypes": [{"pair": "XY"}]}), "isn't a pair"),
        (json!({"type": "update_set", "remove_archetypes": ["BR"]}), "no archetype BR"),
        (json!({"type": "update_set"}), "it doesn't say what to change"),
        (json!({"type": "set_goals", "rarities": {"epic": 3}}), "no rarity epic"),
        (json!({"type": "set_goals", "size": 5000}), "size is 1 to 1000"),
        (json!({"type": "set_goals", "curve": {"9": 3}}), "0 to 7"),
        (json!({"type": "set_goals", "preset": "Alara"}), "no goals of Alara"),
        (json!({"type": "set_goals", "speed": 3}), "no goal speed"),
    ] {
        let reply = answer(&context, json!([action]));
        assert!(reply.actions.is_empty() && reply.errors.len() == 1, "{action}: {:?}", reply.errors);
        assert!(reply.errors[0].contains(why), "{action}: {}", reply.errors[0]);
    }
}
