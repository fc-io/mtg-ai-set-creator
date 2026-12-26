//! The rule a repeated rewrite suggests, added to the Agent Instructions
//! with one click, in a real workspace; the chat's Save decisions link.

use std::sync::{Arc, Mutex};

use futures::FutureExt as _;
use futures::future::BoxFuture;
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;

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
    let (workspace, agent, cx, dir) = crate::workspace::tests::workspace_and_agent(&["Bolt"], replies.clone(), cx);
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
        notes::edited("", &["Keep flavor text short: 3 words at most.".into()], &[])
    );
    agent.read_with(cx, |panel, _| {
        assert!(panel.suggestion.is_none());
        let last = panel.chat.messages.last().unwrap();
        assert_eq!(
            last.text.as_ref(),
            "Added to the Agent Instructions (notes.md): Keep flavor text short: 3 words at most."
        );
    });
    assert_eq!(rejected::load(&root).suggested["flavor_text shorter"], "accepted");
    let log = card::history::History::open(&root).unwrap().log(0, 1).unwrap();
    assert_eq!(log[0].entry.message, "Add an Agent Instruction to notes.md");
    // Open notes.md shows them in a tab.
    agent.update_in(cx, |panel, window, cx| panel.open_instructions(window, cx));
    cx.run_until_parked();
    assert_eq!(workspace.read_with(cx, |this, cx| this.active_path(cx)), Some(root.join(notes::NOTES_FILE)));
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
fn a_long_rule_wraps_inside_the_narrowest_panel_with_both_buttons_in_view(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("set.toml"), "name = \"Test\"\n").unwrap();
    let (panel, cx) = super::tests::panel_with(Arc::new(crate::agent::stub::StubBackend), dir.path(), cx);
    let narrowest = gpui_kit::px(crate::workspace::resize::MIN_WIDTH);
    cx.simulate_resize(gpui_kit::size(narrowest, gpui_kit::px(700.)));
    // The set has no history to suggest from: its look finds nothing first.
    cx.run_until_parked();
    // It holds a word longer than the panel is wide.
    let rule = format!("Keep flavor text like \"{LONG} Stormcallerwavebreakerharborwarden\".");
    panel.update(cx, |panel, cx| {
        let why = "You shortened the agent's flavor text 3 times.".to_string();
        panel.suggestion = Some(rejected::Suggestion { key: "flavor_text shorter".into(), why, rule });
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    let width = cx.update(|window, _| window.viewport_size().width);
    let bounds = |selector: &'static str, cx: &mut gpui_kit::VisualTestContext| {
        cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} isn't drawn"))
    };
    for selector in
        ["agent-rule-why", "agent-rule-text", "agent-rule-explain", "agent-rule-accept", "agent-rule-dismiss"]
    {
        let at = bounds(selector, cx);
        assert!(at.left() >= gpui_kit::px(0.) && at.right() <= width, "{selector}: {at:?} in {width:?}");
    }
    let (text, accept, dismiss) =
        (bounds("agent-rule-text", cx), bounds("agent-rule-accept", cx), bounds("agent-rule-dismiss", cx));
    assert!(text.size.height > gpui_kit::px(100.), "the rule over many lines: {text:?}");
    assert!(dismiss.top() >= accept.bottom(), "Not now goes under Add to Agent Instructions: {accept:?} {dismiss:?}");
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
        notes::edited("", &["Red creatures are Dwarves, never Goblins.".into()], &[])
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

/// The strip says why it suggests, the instruction in plain words, what
/// Agent Instructions are and where to find them, and its buttons say
/// Agent Instructions too.
#[test]
fn the_strip_explains_agent_instructions() {
    let suggestion = rejected::Suggestion {
        key: "rules_text shorter".into(),
        why: "You shortened the agent's rules text 3 times.".into(),
        rule: "Keep rules text short: 20 words at most.".into(),
    };
    let lines = super::memory::strip_lines(&suggestion);
    assert_eq!(lines.why, "You shortened the agent's rules text 3 times.");
    assert_eq!(lines.rule, "Suggested instruction: \u{201c}Keep rules text short: 20 words at most.\u{201d}");
    assert_eq!(
        lines.explain,
        "Agent Instructions are standing instructions sent with every AI request for this set, so the agent \
         follows them from now on. They're kept in notes.md in the set's folder, where you can view and edit them."
    );
    assert_eq!(super::memory::ACCEPT, "Add to Agent Instructions");
    assert_eq!(super::memory::SAVE_LINK, "✎ Save this chat's decisions as Agent Instructions");
    assert!(super::memory::SAVE_TIP.contains("sent with every AI request for this set"), "{}", super::memory::SAVE_TIP);
    for text in [&lines.why, &lines.rule, &lines.explain] {
        assert!(!text.to_lowercase().contains("the user") && !text.to_lowercase().contains("set notes"), "{text}");
    }
}
