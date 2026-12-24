//! The rule a repeated rewrite suggests, added to the set notes with one
//! click, in a real workspace; the chat's Save decisions link.

use std::sync::{Arc, Mutex};

use futures::FutureExt as _;
use futures::future::BoxFuture;
use gpui_kit::TestAppContext;

use super::run::Request;
use crate::agent::memory::{notes, rejected};
use crate::agent::{AgentAction, AgentBackend, AgentReply, AgentRequest, Role};

/// Answers each message at once with the next of its replies, keeping
/// the messages it got.
#[derive(Default)]
struct Replies(Mutex<std::collections::VecDeque<AgentReply>>, Mutex<Vec<String>>);

impl AgentBackend for Replies {
    fn name(&self) -> &str {
        "replies"
    }

    fn reply(&self, request: AgentRequest) -> BoxFuture<'static, anyhow::Result<AgentReply>> {
        self.1.lock().unwrap().push(request.message.clone());
        let reply = self.0.lock().unwrap().pop_front().unwrap_or_else(|| AgentReply::text("Nothing more."));
        async move { Ok(reply) }.boxed()
    }
}

const LONG: &str = "The kiln remembers every name it has ever been given, and it burns them all at dawn.";

#[gpui_kit::test]
fn shortening_the_agents_flavor_three_times_suggests_a_rule_added_with_one_click(cx: &mut TestAppContext) {
    let replies = Arc::new(Replies::default());
    let (_workspace, agent, cx, dir) = crate::workspace::tests::workspace_and_agent(&["Bolt"], replies.clone(), cx);
    let root = dir.path().to_path_buf();
    let path = root.join("card/Bolt.toml");
    agent.update(cx, |panel, _| panel.set_checks(false));
    for (round, kept) in ["Burn bright.", "Ash and ember.", "Gone by dawn."].iter().enumerate() {
        let text = format!("name = \"Bolt\"\ntype_line = \"Creature\"\nflavor_text = \"{LONG} {round}\"\n");
        let update = AgentAction::UpdateCard { path: path.clone(), text };
        let answer = AgentReply { text: "Flavor.".into(), actions: vec![update], ..Default::default() };
        replies.0.lock().unwrap().push_back(answer);
        agent.update_in(cx, |panel, window, cx| panel.start(None, Request::new("Flavor for Bolt"), window, cx));
        cx.run_until_parked();
        // The user shortens it, and the history takes it in.
        std::fs::write(&path, format!("name = \"Bolt\"\ntype_line = \"Creature\"\nflavor_text = \"{kept}\"\n"))
            .unwrap();
        card::history::History::open(&root).unwrap().commit("Edit card/Bolt.toml").unwrap();
        agent.update(cx, |panel, cx| panel.refresh_memory(cx));
        cx.run_until_parked();
        let suggestion = agent.read_with(cx, |panel, _| panel.suggestion.clone());
        assert_eq!(suggestion.is_some(), round == 2, "round {round}: {suggestion:?}");
    }
    let suggestion = agent.read_with(cx, |panel, _| panel.suggestion.clone().unwrap());
    assert_eq!(suggestion.why, "You shortened the agent's flavor text 3 times.");
    assert_eq!(suggestion.rule, "Keep flavor text short: 3 words at most.");
    let record = rejected::load(&root);
    assert_eq!(record.rejected.len(), 3, "{record:?}");
    assert!(record.rejected.iter().all(|r| r.asked.as_deref() == Some("Flavor for Bolt")));

    agent.update_in(cx, |panel, window, cx| panel.decide_suggestion(true, window, cx));
    cx.run_until_parked();
    assert_eq!(
        std::fs::read_to_string(root.join(notes::NOTES_FILE)).unwrap(),
        "# Set notes\n\n- Keep flavor text short: 3 words at most.\n"
    );
    agent.read_with(cx, |panel, _| {
        assert!(panel.suggestion.is_none());
        let last = panel.chat.messages.last().unwrap();
        assert_eq!(last.text.as_ref(), "Added to the set notes (notes.md): Keep flavor text short: 3 words at most.");
    });
    assert_eq!(rejected::load(&root).suggested["flavor_text shorter"], "accepted");
    let log = card::history::History::open(&root).unwrap().log(0, 1).unwrap();
    assert_eq!(log[0].entry.message, "Add a rule to notes.md");
    // Not suggested again.
    agent.update(cx, |panel, cx| panel.refresh_memory(cx));
    cx.run_until_parked();
    assert!(agent.read_with(cx, |panel, _| panel.suggestion.is_none()));

    // The next request carries the notes, near the top.
    replies.0.lock().unwrap().push_back(AgentReply::text("Done."));
    agent.update_in(cx, |panel, window, cx| panel.start(None, Request::new("Hi"), window, cx));
    cx.run_until_parked();
    assert!(agent.read_with(cx, |panel, _| panel.offers_save()), "three messages of the user's");
}

#[gpui_kit::test]
fn save_decisions_asks_the_agent_and_its_lines_are_written_with_undo(cx: &mut TestAppContext) {
    let replies = Arc::new(Replies::default());
    let (_workspace, agent, cx, dir) = crate::workspace::tests::workspace_and_agent(&["Bolt"], replies.clone(), cx);
    let root = dir.path().to_path_buf();
    agent.update(cx, |panel, _| panel.set_checks(false));
    for _ in 0..super::memory::SAVE_AFTER {
        agent.update_in(cx, |panel, window, cx| {
            panel.start(None, Request::new("Red is Dwarves, never Goblins"), window, cx)
        });
        cx.run_until_parked();
    }
    assert!(agent.read_with(cx, |panel, _| panel.offers_save()));
    let context = crate::agent::AgentContext { root: root.clone(), ..Default::default() };
    let mut actions = Vec::new();
    let json = serde_json::json!({"type": "update_notes", "add": ["Red creatures are Dwarves, never Goblins."]});
    notes::add(&context, &json, &mut actions).unwrap();
    replies.0.lock().unwrap().push_back(AgentReply { text: "Saved.".into(), actions, ..Default::default() });
    agent.update_in(cx, |panel, window, cx| {
        panel.ask_shown(notes::SAVE_DECISIONS, notes::SAVE_DECISIONS_SHOWN.into(), window, cx)
    });
    cx.run_until_parked();
    assert_eq!(replies.1.lock().unwrap().last().map(String::as_str), Some(notes::SAVE_DECISIONS));
    let notes_path = root.join(notes::NOTES_FILE);
    assert_eq!(
        std::fs::read_to_string(&notes_path).unwrap(),
        "# Set notes\n\n- Red creatures are Dwarves, never Goblins.\n"
    );
    let ix = agent.read_with(cx, |panel, _| {
        assert!(!panel.offers_save(), "not again right after");
        let user = panel.chat.messages.iter().rposition(|m| m.role == Role::User).unwrap();
        assert_eq!(panel.chat.messages[user].text.as_ref(), notes::SAVE_DECISIONS_SHOWN);
        panel.chat.messages.iter().rposition(|m| m.role == Role::Agent && !m.applied.is_empty()).unwrap()
    });
    agent.update_in(cx, |panel, window, cx| panel.undo(ix, window, cx));
    cx.run_until_parked();
    assert!(!notes_path.exists() || std::fs::read_to_string(&notes_path).unwrap().trim().is_empty());
}
