use std::path::PathBuf;
use std::sync::Mutex;

use futures::FutureExt as _;
use futures::future::BoxFuture;

use super::*;
use crate::agent::{AgentContext, Role};

const SLOPPY: &str = "Done.\n```actions\n{\"actions\": [{\"type\": \"create_card\", \"filename\": \"ash_hound.toml\", \
                      \"toml\": \"name = \\\"Ash Hound\\\"\\nrules_text = \\\"When this creature enters the battlefield, draw a card.\\\"\\n\"}]}\n```";
const FIXED: &str = "Used \"enters\".\n```actions\n{\"actions\": [{\"type\": \"create_card\", \"filename\": \"ash_hound.toml\", \
                     \"toml\": \"name = \\\"Ash Hound\\\"\\nrules_text = \\\"When this creature enters, draw a card.\\\"\\n\"}]}\n```";

/// Answers each message with the next answer (`Err` for a failure), and
/// keeps the messages and their sessions.
struct Answers {
    answers: Mutex<Vec<anyhow::Result<&'static str>>>,
    got: Mutex<Vec<(String, Option<usize>)>>,
}

impl Answers {
    fn new(answers: Vec<anyhow::Result<&'static str>>) -> Self {
        Self { answers: Mutex::new(answers), got: Mutex::default() }
    }
}

impl AgentBackend for Answers {
    fn name(&self) -> &str {
        "answers"
    }

    fn reply(&self, request: AgentRequest) -> BoxFuture<'static, anyhow::Result<AgentReply>> {
        let seen = request.chat.as_ref().and_then(|chat| chat.session.as_ref()).map(|session| session.seen);
        self.got.lock().unwrap().push((request.message.clone(), seen));
        let answer = self.answers.lock().unwrap().remove(0);
        let context = request.context.clone();
        async move {
            let mut reply = crate::agent::actions::parse_reply(&context, answer?);
            reply.usage = Some(Usage { input_tokens: 100, output_tokens: 10, ..Default::default() });
            let session = crate::agent::session::ChatSession { id: "s1".into(), seen: 3, ..Default::default() };
            reply.session = Some(crate::agent::session::SessionOutcome { session, ..Default::default() });
            Ok(reply)
        }
        .boxed()
    }
}

fn request(stream: Option<futures::channel::mpsc::UnboundedSender<String>>) -> AgentRequest {
    AgentRequest {
        context: AgentContext { root: PathBuf::from("/set"), ..Default::default() },
        message: "make a red creature, Ash Hound".into(),
        history: vec![(Role::User, "hi".into())],
        stream,
        chat: Some(ChatState { id: "chat".into(), ..Default::default() }),
    }
}

fn run(backend: &Answers, review: bool) -> AgentReply {
    futures::executor::block_on(reply(backend, request(None), review)).unwrap()
}

fn rules(reply: &AgentReply) -> String {
    let [AgentAction::CreateCard { card, .. }] = reply.actions.as_slice() else { panic!("{:?}", reply.actions) };
    card.rules_text.clone().unwrap_or_default()
}

#[test]
fn no_changes_keeps_the_draft_with_both_runs_tokens() {
    let backend = Answers::new(vec![Ok(SLOPPY), Ok("NO CHANGES")]);
    let reply = run(&backend, true);
    assert!(rules(&reply).contains("enters the battlefield"));
    let review = reply.review.clone().unwrap();
    assert_eq!(review.outcome, Outcome::Kept);
    assert_eq!(review.note(), "Reviewed before writing: no changes.");
    assert_eq!(reply.usage.unwrap().input_tokens, 200);
    let got = backend.got.lock().unwrap().clone();
    assert_eq!(got.len(), 2);
    // The review goes on in the session the draft left, with the request and the whole draft.
    assert_eq!(got[1].1, Some(3));
    assert!(got[1].0.starts_with(REVIEW_REQUEST), "{}", got[1].0);
    assert!(got[1].0.contains("The request:\nmake a red creature, Ash Hound"), "{}", got[1].0);
    assert!(got[1].0.contains("```actions") && got[1].0.contains("enters the battlefield"), "{}", got[1].0);
    for what in ["exactly what was asked", "Oracle templating", "never your own counting", "lore", "checks.toml"] {
        assert!(got[1].0.contains(what), "{what}");
    }
}

#[test]
fn a_correction_replaces_the_drafts_actions() {
    let backend = Answers::new(vec![Ok(SLOPPY), Ok(FIXED)]);
    let reply = run(&backend, true);
    assert_eq!(rules(&reply), "When this creature enters, draw a card.");
    assert_eq!(reply.text, "Done.", "the draft's text stays");
    let review = reply.review.unwrap();
    assert_eq!(review.outcome, Outcome::Corrected);
    assert_eq!(review.note(), "Reviewed before writing: corrected the answer. Used \"enters\".");
}

#[test]
fn a_failed_or_broken_review_keeps_the_draft() {
    let backend = Answers::new(vec![Ok(SLOPPY), Err(anyhow::anyhow!("the CLI quit"))]);
    let reply = run(&backend, true);
    assert!(rules(&reply).contains("enters the battlefield"));
    assert_eq!(reply.review.unwrap().note(), "Couldn't review the answer (the CLI quit); it is written as it came.");
    let broken = "Fixed.\n```actions\n{\"actions\": [{\"type\": \"create_card\", \"toml\": \"name = \"x\"}]}\n```";
    let backend = Answers::new(vec![Ok(SLOPPY), Ok(broken)]);
    let reply = run(&backend, true);
    assert!(rules(&reply).contains("enters the battlefield"));
    assert_eq!(reply.review.unwrap().outcome, Outcome::Unparsed);
}

#[test]
fn only_answers_that_change_something_whole_and_leave_nothing_are_reviewed() {
    // Off: one run.
    let backend = Answers::new(vec![Ok(SLOPPY)]);
    assert_eq!(run(&backend, false).review, None);
    // Words only, or a batch of a big job: not reviewed.
    for answer in [
        "Just words.",
        "Some.\n```actions\n{\"actions\": [{\"type\": \"create_card\", \"filename\": \"a.toml\", \"toml\": \"name = \\\"A\\\"\"}], \"remaining\": 9}\n```",
    ] {
        let backend = Answers::new(vec![Ok(answer)]);
        assert_eq!(run(&backend, true).review, None, "{answer}");
        assert_eq!(backend.got.lock().unwrap().len(), 1);
    }
}

#[test]
fn the_stream_says_when_the_review_starts() {
    let backend = Answers::new(vec![Ok(SLOPPY), Ok("NO CHANGES")]);
    let (tx, rx) = futures::channel::mpsc::unbounded();
    futures::executor::block_on(reply(&backend, request(Some(tx)), true)).unwrap();
    let chunks: Vec<String> = futures::executor::block_on(futures::StreamExt::collect(rx));
    assert_eq!(chunks, [REVIEWING]);
}

#[test]
fn a_review_that_gives_neither_keeps_the_draft() {
    let draft = AgentReply { text: "x".into(), ..Default::default() };
    let reply = combine(draft.clone(), Ok(AgentReply::text("Looks fine to me.")), 1.0);
    assert_eq!(reply.review.unwrap().outcome, Outcome::Kept);
}
