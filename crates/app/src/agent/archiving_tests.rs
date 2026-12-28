//! Which files an answer archives, and when it asks first.
use serde_json::json;

use super::*;
use crate::agent::actions::parse_reply;
use crate::agent::{AgentReply, prompt};

/// Fifteen cards, a lore page and a keyword.
pub(crate) fn set() -> (tempfile::TempDir, AgentContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for folder in ["card", "lore/places", "keywords"] {
        std::fs::create_dir_all(root.join(folder)).unwrap();
    }
    std::fs::write(root.join("set.toml"), "name = 'Test'\ncode = 'TST'\n").unwrap();
    for n in 1..=15 {
        std::fs::write(root.join(format!("card/card_{n}.toml")), format!("name = \"Card {n}\"\n")).unwrap();
    }
    std::fs::write(root.join("lore/places/bog.md"), "# The Bog\n\nWet.\n").unwrap();
    std::fs::write(root.join("keywords/swarm.toml"), "name = \"Swarm\"\nreminder = \"Many.\"\n").unwrap();
    let set = card::project::load_set(root).unwrap();
    let cards = crate::workspace::Workspace::agent_cards(root, &set);
    let active = Some((root.join("card/card_1.toml"), "name = \"Card 1\"\n".to_owned()));
    let context = AgentContext { root: root.to_path_buf(), set, cards, active, ..Default::default() };
    (dir, context)
}

fn answer(context: &AgentContext, action: Value) -> AgentReply {
    parse_reply(context, &format!("Done.\n```actions\n{}\n```", json!({ "actions": [action] })))
}

fn files(reply: &AgentReply) -> Vec<&str> {
    let steps = reply.actions.iter().map(|action| match action {
        AgentAction::Step(edit) => edit.step.file(),
        other => panic!("{other:?}"),
    });
    steps.collect()
}

#[test]
fn cards_pages_and_keywords_are_found_by_file_or_name() {
    let (_dir, context) = set();
    let names = json!(["card_2.toml", "Card 3", "places/bog.md", "Swarm", "keywords/swarm.toml", "card 3"]);
    let reply = answer(&context, json!({"type": "archive_files", "files": names}));
    assert_eq!(reply.errors, Vec::<String>::new());
    assert_eq!(files(&reply), ["card/card_2.toml", "card/card_3.toml", "lore/places/bog.md", "keywords/swarm.toml"]);
    let titles: Vec<&str> = reply
        .actions
        .iter()
        .map(|action| match action {
            AgentAction::Step(edit) => edit.title.as_str(),
            _ => "",
        })
        .collect();
    assert_eq!(titles, ["Card 2", "Card 3", "The Bog", "Swarm"]);
    for name in
        ["Nope", "../set.toml", "set.toml", "goals.toml", "lore/../set.toml", "keywords/../set.toml", "/etc/hosts"]
    {
        let reply = answer(&context, json!({"type": "archive_files", "files": [name]}));
        assert!(reply.actions.is_empty() && reply.errors.len() == 1, "{name}: {reply:?}");
    }
}

#[test]
fn more_than_ten_wait_for_a_yes_to_the_question_that_named_them() {
    let (_dir, mut context) = set();
    let many: Vec<String> = (1..=12).map(|n| format!("card_{n}.toml")).collect();
    let action = json!({"type": "archive_files", "files": many});
    let asked = answer(&context, action.clone());
    assert!(asked.actions.is_empty() && asked.errors.is_empty(), "{asked:?}");
    assert!(
        asked.text.contains("Nothing is archived yet: that is 12 files.\n\n- Card 1\n- Card 2\n"),
        "{}",
        asked.text
    );
    assert!(asked.text.ends_with(YES), "{}", asked.text);
    // A model that says yes for the person isn't taken at its word.
    let own = answer(&context, json!({"type": "archive_files", "files": many, "confirmed": true}));
    assert!(own.actions.is_empty() && own.text.contains("Nothing is archived yet"), "{own:?}");
    // The question is known from the chat, and told in the next request.
    let question = Question::in_answer(&asked.text).unwrap();
    assert_eq!((question.titles.len(), question.titles[0].as_str()), (12, "Card 1"));
    context.question = Some(question);
    let request = prompt::user_prompt(&context, &[], "yes");
    assert!(request.contains("Whether to archive 12 files"), "{request}");
    let yes = answer(&context, json!({"type": "archive_files", "confirmed": true}));
    assert_eq!(files(&yes).len(), 12, "{yes:?}");
    crate::agent::tools::tests::assert_for_a_person(&asked.text);
    // The yes was to those files, no others.
    let others: Vec<String> = (2..=13).map(|n| format!("card_{n}.toml")).collect();
    assert!(answer(&context, json!({"type": "archive_files", "files": others, "confirmed": true})).actions.is_empty());
    assert_eq!(Question::in_answer("Archived three cards."), None);
}

#[test]
fn several_actions_count_together_and_a_whole_set_is_refused() {
    let (_dir, context) = set();
    let part = |from: usize, to: usize| {
        let files: Vec<String> = (from..=to).map(|n| format!("card_{n}.toml")).collect();
        json!({"type": "archive_files", "files": files})
    };
    let both = json!({"actions": [part(1, 6), part(7, 12)]});
    let reply = parse_reply(&context, &format!("Done.\n```actions\n{both}\n```"));
    assert!(reply.actions.is_empty() && reply.text.contains("that is 12 files"), "{reply:?}");
    let all = answer(&context, part(1, 15));
    assert!(all.actions.is_empty() && all.errors[0].contains("every card of the set"), "{all:?}");
}
