//! Checking an answer's changes and the repair round ([`super::repair`]),
//! in a real workspace on a set in a temporary folder, with the stub (its
//! sloppy cards and its repairs, [`crate::agent::stub_repair`]) or a
//! backend answering in turn.

use std::path::Path;
use std::sync::{Arc, Mutex};

use futures::FutureExt as _;
use futures::future::BoxFuture;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::AgentPanel;
use super::run::Request;
use crate::agent::check::REPAIR_REQUEST;
use crate::agent::review::ReviewStatus;
use crate::agent::stub_script::{ScriptStub, Step};
use crate::agent::{AgentAction, AgentBackend, AgentContext, AgentReply, AgentRequest, Role, prompt, stub};

type Answer = Box<dyn Fn(&AgentContext, &str) -> AgentReply + Send + Sync>;

/// Answers each message with the next of its answers (the stub's own
/// after them), and keeps the messages it got.
#[derive(Default)]
struct Answers {
    answers: Mutex<std::collections::VecDeque<Answer>>,
    got: Mutex<Vec<String>>,
}

impl Answers {
    fn new(answers: impl IntoIterator<Item = Answer>) -> Arc<Self> {
        Arc::new(Self { answers: Mutex::new(answers.into_iter().collect()), ..Self::default() })
    }

    fn got(&self) -> Vec<String> {
        self.got.lock().unwrap().clone()
    }
}

impl AgentBackend for Answers {
    fn name(&self) -> &str {
        "answers"
    }

    fn reply(&self, request: AgentRequest) -> BoxFuture<'static, anyhow::Result<AgentReply>> {
        self.got.lock().unwrap().push(request.message.clone());
        let answer = self.answers.lock().unwrap().pop_front();
        let reply = match answer {
            Some(answer) => answer(&request.context, &request.message),
            None => stub::answer(&request.context, &request.message),
        };
        async move { Ok(reply) }.boxed()
    }
}

/// The stub's answer.
fn stub_answer() -> Answer {
    Box::new(stub::answer)
}

/// Text only.
fn words(text: &'static str) -> Answer {
    Box::new(move |_, _| AgentReply::text(text))
}

fn setup(
    backend: Arc<dyn AgentBackend>,
    checks: bool,
    cx: &mut TestAppContext,
) -> (Entity<AgentPanel>, &mut VisualTestContext, tempfile::TempDir) {
    let (_workspace, agent, cx, dir) = crate::workspace::tests::workspace_and_agent(&[], backend, cx);
    agent.update(cx, |panel, _| panel.set_checks(checks));
    (agent, cx, dir)
}

fn ask(agent: &Entity<AgentPanel>, message: &str, cx: &mut VisualTestContext) {
    agent.update_in(cx, |panel, window, cx| panel.start(None, Request::new(message), window, cx));
    cx.run_until_parked();
}

/// Each agent message's text and note.
fn answers(agent: &Entity<AgentPanel>, cx: &mut VisualTestContext) -> Vec<(String, Option<String>)> {
    agent.read_with(cx, |panel, _| {
        let agents = panel.chat.messages.iter().skip(1).filter(|message| message.role == Role::Agent);
        agents.map(|message| (message.text.to_string(), message.note.clone())).collect()
    })
}

fn users(agent: &Entity<AgentPanel>, cx: &mut VisualTestContext) -> usize {
    agent.read_with(cx, |panel, _| panel.chat.messages.iter().filter(|message| message.role == Role::User).count())
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

const SLOPPY: &str = "create a sloppy red creature named Ash Hound, 2/2";

#[gpui_kit::test]
fn a_new_lint_problem_gets_a_repair_round_that_fixes_it(cx: &mut TestAppContext) {
    let backend = Answers::new([]);
    let (agent, cx, dir) = setup(backend.clone(), true, cx);
    let path = dir.path().join("card/ash_hound.toml");
    ask(&agent, SLOPPY, cx);

    let got = backend.got();
    assert_eq!(got.len(), 2, "the request, then one repair round: {got:?}");
    assert!(got[1].starts_with(REPAIR_REQUEST), "{}", got[1]);
    assert!(got[1].contains("\ncard/ash_hound.toml (Ash Hound):\n"), "{}", got[1]);
    assert!(got[1].contains("- warning (etb-wording): ") && got[1].contains("Fix: Use \"enters\""), "{}", got[1]);
    assert!(got[1].contains("- warning (art-prompt-style): "), "{}", got[1]);
    let text = read(&path);
    assert!(text.contains("When this creature enters, draw a card.") && !text.contains("oil painting"), "{text}");
    // The chat: no message of the user's for the repair; a note under each answer.
    assert_eq!(users(&agent, cx), 1);
    let answers = answers(&agent, cx);
    assert_eq!(answers.len(), 2, "{answers:?}");
    assert_eq!(answers[0].1.as_deref(), Some("Checked the changes: 2 problems, asking the agent to fix them."));
    assert_eq!(answers[1].1.as_deref(), Some("Fixed 2 problems."));
    // The repair's changes are a list of their own, written, with their own Undo.
    let (ix, repair) = agent.read_with(cx, |panel, _| {
        let ix = panel.chat.messages.iter().rposition(|message| message.role == Role::Agent).unwrap();
        (ix, panel.chat.messages[ix].review.iter().map(|item| item.status).collect::<Vec<_>>())
    });
    assert_eq!(repair, [ReviewStatus::Accepted]);
    agent.update_in(cx, |panel, window, cx| panel.undo(ix, window, cx));
    cx.run_until_parked();
    assert!(read(&path).contains("enters the battlefield"), "the repair undone: the answer as it came");
    assert_eq!(backend.got().len(), 2, "an Undo is checked by nobody");
}

#[gpui_kit::test]
fn a_clean_answer_gets_no_repair_round(cx: &mut TestAppContext) {
    let backend = Answers::new([]);
    let (agent, cx, _dir) = setup(backend.clone(), true, cx);
    ask(&agent, "create a red creature named Ember Hound with haste, 3/2", cx);
    assert_eq!(backend.got().len(), 1);
    assert_eq!(answers(&agent, cx).iter().filter_map(|(_, note)| note.clone()).count(), 0);
}

#[gpui_kit::test]
fn old_problems_on_untouched_fields_and_cards_get_no_repair_round(cx: &mut TestAppContext) {
    let old = "name = \"Bolt\"\nmana_cost = \"{R}\"\ntype_line = \"Instant\"\npower = \"3\"\n\
               rules_text = \"When this enters the battlefield, it deals 3 damage to any target.\"\n\
               art_prompt = \"A bolt of lightning over a field, oil painting\"\n";
    let flavor = Box::new(|context: &AgentContext, _: &str| {
        let path = context.root.join("card/bolt.toml");
        let text = std::fs::read_to_string(&path).unwrap() + "flavor_text = \"Quick.\"\n";
        AgentReply {
            text: "Gave it flavor.".into(),
            actions: vec![AgentAction::UpdateCard { path, text }],
            ..Default::default()
        }
    });
    let backend = Answers::new([flavor as Answer]);
    let (agent, cx, dir) = setup(backend.clone(), true, cx);
    std::fs::write(dir.path().join("card/bolt.toml"), old).unwrap();
    std::fs::write(dir.path().join("card/other.toml"), old.replace("Bolt", "Other")).unwrap();
    ask(&agent, "Flavor for Bolt", cx);
    assert!(read(&dir.path().join("card/bolt.toml")).contains("Quick."));
    assert_eq!(backend.got().len(), 1, "P/T on an instant, old wording and style words were there before");
    assert_eq!(answers(&agent, cx)[0].1, None);
}

#[gpui_kit::test]
fn the_repair_stops_after_its_round_and_says_what_is_left(cx: &mut TestAppContext) {
    let backend = Answers::new([stub_answer(), words("I'd rather keep them."), stub_answer()]);
    let (agent, cx, _dir) = setup(backend.clone(), true, cx);
    ask(&agent, SLOPPY, cx);
    assert_eq!(backend.got().len(), 1 + crate::agent::check::REPAIR_ROUNDS);
    let answers = answers(&agent, cx);
    let left = answers.last().unwrap().1.clone().unwrap();
    assert!(left.starts_with("2 problems left:\ncard/ash_hound.toml: "), "{left}");
    // The next message of the user's starts afresh.
    ask(&agent, "create a sloppy blue creature named Mist Hound, 1/3", cx);
    let got = backend.got();
    assert_eq!(got.len(), 4, "{got:?}");
    assert!(got[3].contains("card/mist_hound.toml") && !got[3].contains("ash_hound"), "{}", got[3]);
}

#[gpui_kit::test]
fn a_repair_that_fixes_some_says_how_many(cx: &mut TestAppContext) {
    // The repair fixes the wording, not the art prompt.
    let partly = Box::new(|context: &AgentContext, _: &str| {
        let path = context.root.join("card/ash_hound.toml");
        let text = std::fs::read_to_string(&path).unwrap().replace("enters the battlefield", "enters");
        AgentReply {
            text: "Fixed the wording.".into(),
            actions: vec![AgentAction::UpdateCard { path, text }],
            ..Default::default()
        }
    });
    let backend = Answers::new([stub_answer(), partly as Answer]);
    let (agent, cx, _dir) = setup(backend.clone(), true, cx);
    ask(&agent, SLOPPY, cx);
    let left = answers(&agent, cx).last().unwrap().1.clone().unwrap();
    assert!(left.starts_with("Fixed 1 of 2 problems. 1 problem left:\ncard/ash_hound.toml: Art prompt"), "{left}");
}

#[gpui_kit::test]
fn with_the_setting_off_there_is_no_check(cx: &mut TestAppContext) {
    let backend = Answers::new([]);
    let (agent, cx, dir) = setup(backend.clone(), false, cx);
    ask(&agent, SLOPPY, cx);
    assert_eq!(backend.got().len(), 1);
    assert!(read(&dir.path().join("card/ash_hound.toml")).contains("enters the battlefield"));
    assert_eq!(answers(&agent, cx)[0].1, None);
}

#[gpui_kit::test]
fn a_big_jobs_round_is_repaired_before_the_next_round(cx: &mut TestAppContext) {
    let script = Arc::new(ScriptStub::new(24, [Step::Sloppy(12), Step::Cards(12)]));
    let (agent, cx, dir) = setup(script.clone(), true, cx);
    ask(&agent, "Make 24 cards", cx);

    let got = script.got();
    assert_eq!(got.len(), 3, "round 1, its repair, round 2: {got:?}");
    assert!(got[1].starts_with(REPAIR_REQUEST) && got[1].contains("card/test_card_1.toml"), "{}", got[1]);
    assert!(got[2].starts_with(prompt::FOLLOW_UP_REQUEST), "{}", got[2]);
    // The repair isn't one of the job's rounds, nor its changes the job's.
    assert!(got[2].contains("Done for it so far (12: 12 new cards)"), "{}", got[2]);
    assert!(agent.read_with(cx, |panel, _| panel.chat.job.is_none()), "done");
    let first = read(&dir.path().join("card/test_card_1.toml"));
    assert!(first.contains("enters, draw a card") && !first.contains("oil painting"), "{first}");
    assert!(dir.path().join("card/test_card_24.toml").exists());
    let notes: Vec<String> = answers(&agent, cx).into_iter().filter_map(|(_, note)| note).collect();
    assert_eq!(notes, ["Checked the changes: 2 problems, asking the agent to fix them.", "Fixed 2 problems."]);
}

#[gpui_kit::test]
fn a_repair_left_unfixed_in_a_big_job_lets_the_job_go_on(cx: &mut TestAppContext) {
    let script = Arc::new(ScriptStub::new(24, [Step::Sloppy(12), Step::Unfixed, Step::Cards(12)]));
    let (agent, cx, _dir) = setup(script.clone(), true, cx);
    ask(&agent, "Make 24 cards", cx);
    let got = script.got();
    assert_eq!(got.len(), 3, "{got:?}");
    assert!(got[2].starts_with(prompt::FOLLOW_UP_REQUEST));
    assert!(agent.read_with(cx, |panel, _| panel.chat.job.is_none() && !panel.chat.answering()));
    let notes: Vec<String> = answers(&agent, cx).into_iter().filter_map(|(_, note)| note).collect();
    assert!(notes[1].starts_with("2 problems left:"), "{notes:?}");
}

#[gpui_kit::test]
fn a_custom_check_of_the_set_gets_a_repair_round(cx: &mut TestAppContext) {
    // The repair gives it menace instead.
    let menace = Box::new(|context: &AgentContext, _: &str| {
        let path = context.root.join("card/ember_hound.toml");
        let mut card = card::Card::from_toml(&std::fs::read_to_string(&path).unwrap()).unwrap();
        card.rules_text = Some("Menace".into());
        AgentReply {
            text: "Gave it menace.".into(),
            actions: vec![AgentAction::UpdateCard { path, text: card.to_toml() }],
            ..Default::default()
        }
    });
    let backend = Answers::new([stub_answer(), menace as Answer]);
    let (agent, cx, dir) = setup(backend.clone(), true, cx);
    std::fs::write(
        dir.path().join(card::checks::CHECKS_FILE),
        "[[check]]\nid = \"no-haste\"\nseverity = \"warning\"\nmessage = \"No haste in this set\"\n\
         fix = \"Use menace.\"\nforbid_words = \"haste\"\n",
    )
    .unwrap();
    ask(&agent, "create a red creature named Ember Hound with haste, 3/2", cx);

    let got = backend.got();
    assert_eq!(got.len(), 2, "the request, then one repair round: {got:?}");
    assert!(got[1].starts_with(REPAIR_REQUEST), "{}", got[1]);
    assert!(
        got[1].contains("- warning (no-haste): No haste in this set: uses “haste”. Fix: Use menace."),
        "{}",
        got[1]
    );
    assert!(read(&dir.path().join("card/ember_hound.toml")).contains("Menace"));
    let answers = answers(&agent, cx);
    assert_eq!(answers[0].1.as_deref(), Some("Checked the changes: 1 problem, asking the agent to fix them."));
    assert_eq!(answers[1].1.as_deref(), Some("Fixed 1 problem."));
}
