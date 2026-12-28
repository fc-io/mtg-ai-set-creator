//! The history told, and an earlier version brought back as a new save.
use card::attribution::AgentMark;
use serde_json::json;

use super::*;
use crate::agent::AgentReply;
use crate::agent::actions::parse_reply;
use crate::agent::tools::calls::{Scope, call_in};

fn card_text(cost: &str, power: u32) -> String {
    format!(
        "name = \"Bolt\"\nmana_cost = \"{cost}\"\ntype_line = \"Creature\"\npower = \"{power}\"\ntoughness = \"2\"\n"
    )
}

/// Bolt saved four times: made, made dearer by an agent asked to, its power
/// raised in the same answer, then its power by hand.
fn set() -> (tempfile::TempDir, AgentContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::write(root.join("set.toml"), "name = 'Test'\ncode = 'TST'\n").unwrap();
    let path = root.join("card/bolt.toml");
    let history = History::open(root).unwrap();
    let mark = AgentMark::new("codex", "gpt-6", "Anna").with_prompt("Bolt is too cheap, one more mana");
    let save = |cost: &str, power: u32, message: &str, mark: Option<&AgentMark>| {
        std::fs::write(&path, card_text(cost, power)).unwrap();
        history.commit_as(message, mark).unwrap().unwrap();
    };
    save("{R}", 1, "Add Bolt", None);
    save("{1}{R}", 1, "Agent: updated card/bolt.toml", Some(&mark));
    save("{1}{R}", 2, "Agent: updated card/bolt.toml again", Some(&mark));
    save("{1}{R}", 3, "Edit Bolt", None);
    let set = card::project::load_set(root).unwrap();
    let cards = crate::workspace::Workspace::agent_cards(root, &set);
    let active = Some((path.clone(), card_text("{1}{R}", 3)));
    let context = AgentContext { root: root.to_path_buf(), set, cards, active, ..Default::default() };
    (dir, context)
}

fn look(context: &AgentContext, args: Value) -> String {
    call_in(&Scope::Set(context.root.clone()), "read_history", &args).unwrap()
}

fn answer(context: &AgentContext, action: Value) -> AgentReply {
    parse_reply(context, &format!("Done.\n```actions\n{}\n```", json!({ "actions": [action] })))
}

/// The text of the version an answer brings back.
fn restored(reply: &AgentReply) -> String {
    match reply.actions.as_slice() {
        [AgentAction::Step(edit)] => match &edit.step {
            SetStep::Write { text, restored: true, .. } => text.clone(),
            step => panic!("{step:?}"),
        },
        actions => panic!("{actions:?}"),
    }
}

#[test]
fn a_change_is_explained_with_who_why_and_what_one_answers_saves_together() {
    let (_dir, context) = set();
    let text = look(&context, json!({"of": "Bolt"}));
    assert!(text.starts_with("# The history of Bolt: 4 versions, newest first\n"), "{text}");
    assert_eq!(text.matches("one answer in 2 saves").count(), 1, "{text}");
    assert!(text.contains("via Agent (") && text.contains("asked “Bolt is too cheap, one more mana”"), "{text}");
    assert!(text.contains("mana_cost: {R} → {1}{R}") && text.contains("power: 2 → 3"), "{text}");
    assert!(text.contains("the first version"), "{text}");
    let short = look(&context, json!({"of": "bolt.toml", "limit": 1}));
    assert!(short.contains("power: 2 → 3") && short.contains("… and 3 older"), "{short}");
    let all = look(&context, json!({}));
    assert!(all.starts_with("# The last changes to the set") && all.contains("M card/bolt.toml"), "{all}");
}

#[test]
fn a_version_comes_back_as_a_change_like_any_other() {
    let (_dir, context) = set();
    let history = History::open_existing(&context.root).unwrap();
    let first = history.file_log("card/bolt.toml", 0, 10).unwrap().pop().unwrap().id;
    let reply = answer(&context, json!({"type": "restore_version", "filename": "bolt.toml", "version": &first[..10]}));
    assert_eq!(reply.errors, Vec::<String>::new());
    assert!(reply.text.contains("Bolt is as it was ") && reply.text.contains("as a new save"), "{}", reply.text);
    let out = crate::agent::apply_files::apply(&context.root, reply.actions);
    assert!(out.failed.is_empty(), "{:?}", out.failed);
    let path = context.root.join("card/bolt.toml");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), card_text("{R}", 1));
    assert_eq!(history.file_count("card/bolt.toml").unwrap(), 4, "nothing left the history");
    let previous = answer(&context, json!({"type": "restore_version", "filename": "bolt.toml", "version": "previous"}));
    let text = &restored(&previous);
    assert_eq!(*text, card_text("{1}{R}", 2));
    // By the number a person is told: the first is 1.
    let first = answer(&context, json!({"type": "restore_version", "filename": "bolt.toml", "version": "1"}));
    let text = &restored(&first);
    assert_eq!(*text, card_text("{R}", 1));
    let newest = history.file_log("card/bolt.toml", 0, 1).unwrap().pop().unwrap().id;
    let same = answer(&context, json!({"type": "restore_version", "filename": "bolt.toml", "version": newest}));
    assert!(same.actions.is_empty() && same.text.contains("already"), "{same:?}");
}

#[test]
fn what_isnt_there_is_said() {
    let (_dir, context) = set();
    for (file, version, why) in [
        ("bolt.toml", "ffffffffff", "has no version"),
        ("bolt.toml", "HEAD", "has no version"),
        ("bolt.toml", "--all", "has no version"),
        ("nope.toml", "previous", "nope.toml"),
        ("set.toml", "previous", "no earlier version"),
    ] {
        let reply = answer(&context, json!({"type": "restore_version", "filename": file, "version": version}));
        assert!(reply.actions.is_empty() && reply.errors.len() == 1, "{file} {version}: {reply:?}");
        assert!(reply.errors[0].contains(why), "{}", reply.errors[0]);
    }
}

/// The number is the set's order's: the one the card has now stays, so none
/// is given twice.
#[test]
fn a_restored_card_keeps_the_number_it_has_now() {
    let old = "name = \"Bolt\" # its name\ncollector_number = \"007\"\npower = \"1\"\n";
    assert_eq!(numbered_as(old, "name = \"Bolt\"\ncollector_number = \"005\"\n"), old.replace("007", "005"));
    assert_eq!(numbered_as(old, "name = \"Bolt\"\n"), old.replace("collector_number = \"007\"\n", ""));
    let without = "name = \"Bolt\"\n";
    assert_eq!(numbered_as(without, "collector_number = \"005\"\n"), "name = \"Bolt\"\ncollector_number = \"005\"\n");
}

/// What comes out of the archive isn't checked for faults to repair either.
#[test]
fn a_file_out_of_the_archive_is_left_as_it_is() {
    let chip = crate::agent::Applied::new("Restored", PathBuf::from("/set/card/bolt.toml"));
    assert!(crate::agent::check::written(&[chip]).is_empty());
}
