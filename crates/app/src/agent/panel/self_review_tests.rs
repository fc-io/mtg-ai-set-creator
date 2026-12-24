//! Reviewing an answer before it is written ([`crate::agent::self_review`])
//! in a real workspace on a set in a temporary folder: the draft held back
//! until the review answers, the correction written instead, the note
//! under the answer, and no review for a job's rounds or a repair.

use std::sync::{Arc, Mutex};

use futures::FutureExt as _;
use futures::future::BoxFuture;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::AgentPanel;
use super::run::Request;
use crate::agent::check::REPAIR_REQUEST;
use crate::agent::self_review::REVIEW_REQUEST;
use crate::agent::{AgentBackend, AgentContext, AgentReply, AgentRequest, Role, stub};

type Answer = Box<dyn Fn(&AgentContext, &str) -> anyhow::Result<AgentReply> + Send + Sync>;

/// Answers each message with the next of its answers (the stub's own
/// after them), keeping the messages, and whether the card was on disk
/// when each came.
#[derive(Default)]
struct Answers {
    answers: Mutex<std::collections::VecDeque<Answer>>,
    got: Mutex<Vec<(String, bool)>>,
}

impl AgentBackend for Answers {
    fn name(&self) -> &str {
        "answers"
    }

    fn reply(&self, request: AgentRequest) -> BoxFuture<'static, anyhow::Result<AgentReply>> {
        let written = request.context.root.join("card/ash_hound.toml").exists();
        self.got.lock().unwrap().push((request.message.clone(), written));
        let answer = self.answers.lock().unwrap().pop_front();
        let reply = match answer {
            Some(answer) => answer(&request.context, &request.message),
            None => Ok(stub::answer(&request.context, &request.message)),
        };
        async move { reply }.boxed()
    }
}

fn backend(answers: Vec<Answer>) -> Arc<Answers> {
    Arc::new(Answers { answers: Mutex::new(answers.into()), ..Answers::default() })
}

fn parsed(answer: &'static str) -> Answer {
    Box::new(move |context, _| Ok(crate::agent::actions::parse_reply(context, answer)))
}

const SLOPPY: &str = "Made it.\n```actions\n{\"actions\": [{\"type\": \"create_card\", \"filename\": \"ash_hound.toml\", \
                      \"toml\": \"name = \\\"Ash Hound\\\"\\nmana_cost = \\\"{1}{R}\\\"\\ntype_line = \\\"Creature — Elemental Dog\\\"\\n\
                      power = \\\"2\\\"\\ntoughness = \\\"2\\\"\\nart_prompt = \\\"A dog of ash in a burnt field\\\"\\n\
                      rules_text = \\\"When this creature enters the battlefield, draw a card.\\\"\\n\"}]}\n```";

fn setup(
    backend: Arc<Answers>,
    review: bool,
    cx: &mut TestAppContext,
) -> (Entity<AgentPanel>, &mut VisualTestContext, tempfile::TempDir) {
    let (_workspace, agent, cx, dir) = crate::workspace::tests::workspace_and_agent(&[], backend, cx);
    agent.update(cx, |panel, _| {
        panel.set_review(review);
        panel.set_checks(true);
    });
    (agent, cx, dir)
}

fn ask(agent: &Entity<AgentPanel>, message: &str, cx: &mut VisualTestContext) {
    agent.update_in(cx, |panel, window, cx| panel.start(None, Request::new(message), window, cx));
    cx.run_until_parked();
}

fn notes(agent: &Entity<AgentPanel>, cx: &mut VisualTestContext) -> Vec<Option<String>> {
    agent.read_with(cx, |panel, _| {
        panel.chat.messages.iter().skip(1).filter(|m| m.role == Role::Agent).map(|m| m.note.clone()).collect()
    })
}

#[gpui_kit::test]
fn a_reviewed_correction_is_written_instead_and_needs_no_repair(cx: &mut TestAppContext) {
    let fixed: Answer = Box::new(|context, _| {
        let fixed = SLOPPY.replace("enters the battlefield", "enters").replace("Made it.", "Used enters.");
        Ok(crate::agent::actions::parse_reply(context, &fixed))
    });
    let backend = backend(vec![parsed(SLOPPY), fixed]);
    let (agent, cx, dir) = setup(backend.clone(), true, cx);
    ask(&agent, "Make Ash Hound", cx);
    let got = backend.got.lock().unwrap().clone();
    assert_eq!(got.len(), 2, "the request and its review, no repair: {got:?}");
    assert!(got[1].0.starts_with(REVIEW_REQUEST), "{}", got[1].0);
    assert!(!got[1].1, "nothing is written before the review answers");
    let text = std::fs::read_to_string(dir.path().join("card/ash_hound.toml")).unwrap();
    assert!(text.contains("When this creature enters, draw a card.") && !text.contains("battlefield"), "{text}");
    let notes = notes(&agent, cx);
    assert_eq!(notes.len(), 1, "one answer in the chat: {notes:?}");
    assert!(notes[0].as_deref().unwrap().starts_with("Reviewed before writing: corrected the answer."), "{notes:?}");
}

#[gpui_kit::test]
fn no_changes_writes_the_draft_and_the_check_still_repairs_it(cx: &mut TestAppContext) {
    let backend = backend(vec![parsed(SLOPPY), parsed("NO CHANGES")]);
    let (agent, cx, dir) = setup(backend.clone(), true, cx);
    ask(&agent, "Make Ash Hound", cx);
    let got: Vec<String> = backend.got.lock().unwrap().iter().map(|(message, _)| message.clone()).collect();
    assert_eq!(got.len(), 3, "the request, its review and the repair round: {got:?}");
    assert!(got[1].starts_with(REVIEW_REQUEST));
    assert!(got[2].starts_with(REPAIR_REQUEST), "a repair is never reviewed: {got:?}");
    let text = std::fs::read_to_string(dir.path().join("card/ash_hound.toml")).unwrap();
    assert!(text.contains("enters, draw a card."), "the stub's repair: {text}");
    let notes = notes(&agent, cx);
    let first = notes[0].clone().unwrap();
    assert!(first.starts_with("Reviewed before writing: no changes.\nChecked the changes: 1 problem"), "{first}");
}

#[gpui_kit::test]
fn off_by_default_no_review(cx: &mut TestAppContext) {
    let backend = backend(vec![parsed(SLOPPY)]);
    let (agent, cx, _dir) = setup(backend.clone(), false, cx);
    agent.update(cx, |panel, _| panel.set_checks(false));
    ask(&agent, "Make Ash Hound", cx);
    assert_eq!(backend.got.lock().unwrap().len(), 1);
    assert_eq!(notes(&agent, cx), [None]);
    assert!(!crate::settings::Key::ReviewAnswers.default().parse::<bool>().unwrap());
}

#[gpui_kit::test]
fn a_big_jobs_rounds_are_not_reviewed(cx: &mut TestAppContext) {
    let backend = backend(Vec::new());
    let (agent, cx, _dir) = setup(backend.clone(), true, cx);
    ask(&agent, "make 30 test cards", cx);
    let got: Vec<String> = backend.got.lock().unwrap().iter().map(|(message, _)| message.clone()).collect();
    assert_eq!(got.len(), 3, "three rounds: {got:?}");
    assert!(got.iter().all(|message| !message.starts_with(REVIEW_REQUEST)), "{got:?}");
}
