//! The stub, scripted for tests of big jobs ([`super::job`]): a request
//! for `total` test cards, each request taking the next [`Step`] of the
//! script: so many of the stub's test cards (as many as the round asks
//! for at most), the last round's again, nothing, an answer cut off, one
//! whose JSON breaks, a failure, or a pause until the test lets it go.
//! Every answer says how
//! many cards are left, as a model would. After the script, it makes the
//! rest, a dozen a round. A repair round's message ([`super::check`])
//! takes no step: the stub fixes what it lists ([`super::stub_repair`]),
//! unless the script says [`Step::Unfixed`].

use std::collections::VecDeque;
use std::sync::Mutex;

use futures::FutureExt as _;
use futures::channel::oneshot;
use futures::future::BoxFuture;

use super::{AgentAction, AgentBackend, AgentContext, AgentReply, AgentRequest};

/// What one answer does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// The next `n` test cards (fewer when the round asks for fewer).
    Cards(usize),
    /// As `Cards`, the first of them sloppy (lint warnings for the
    /// check to find, [`super::stub_repair::with_flaws`]).
    Sloppy(usize),
    /// Meant for the next repair round: it answers without fixing.
    Unfixed,
    /// The last round's cards again, alike: no progress.
    Again,
    /// Only text: no progress.
    Nothing,
    /// An answer whose actions block breaks off after 21 begun actions.
    CutOff,
    /// An answer whose JSON breaks after the next `n` test cards (fewer
    /// when the round asks for fewer): a create_card's TOML with an
    /// unescaped quote, then one more card and a "remaining" of 0.
    Broken(usize),
    /// The backend fails.
    Fail,
    /// Waits for [`ScriptStub::go_on`], then takes the next step (none
    /// when it was stopped meanwhile).
    Pause,
}

pub struct ScriptStub {
    total: usize,
    steps: Mutex<VecDeque<Step>>,
    /// How many cards were made, and the last round's.
    made: Mutex<(usize, Vec<AgentAction>)>,
    /// The messages it got, in order.
    pub got: Mutex<Vec<String>>,
    paused: Mutex<Vec<Paused>>,
}

/// A request waiting for [`ScriptStub::go_on`].
type Paused = (oneshot::Sender<anyhow::Result<AgentReply>>, AgentContext, String);

impl ScriptStub {
    pub fn new(total: usize, steps: impl IntoIterator<Item = Step>) -> Self {
        Self {
            total,
            steps: Mutex::new(steps.into_iter().collect()),
            made: Mutex::default(),
            got: Mutex::default(),
            paused: Mutex::default(),
        }
    }

    /// The messages it got.
    pub fn got(&self) -> Vec<String> {
        self.got.lock().unwrap().clone()
    }

    /// Lets the paused answers go on, each with the next step.
    pub fn go_on(&self) {
        let paused: Vec<Paused> = self.paused.lock().unwrap().drain(..).collect();
        for (sender, context, message) in paused.into_iter().filter(|(sender, ..)| !sender.is_canceled()) {
            let step = self.next();
            sender.send(self.answer(&context, &message, step)).ok();
        }
    }

    fn next(&self) -> Step {
        self.steps.lock().unwrap().pop_front().unwrap_or(Step::Cards(12))
    }

    /// The answer to `message` for `step`.
    fn answer(&self, context: &AgentContext, message: &str, step: Step) -> anyhow::Result<AgentReply> {
        let mut made = self.made.lock().unwrap();
        let left = |made: usize| self.total.saturating_sub(made);
        let mut reply = match step {
            Step::Cards(n) | Step::Sloppy(n) => {
                let n = n.min(super::stub::at_most(message).unwrap_or(usize::MAX)).min(left(made.0));
                let mut reply = super::stub::test_cards(context, made.0 + 1, made.0 + n, n);
                if let (Step::Sloppy(_), Some(AgentAction::CreateCard { card, .. })) = (step, reply.actions.first_mut())
                {
                    super::stub_repair::with_flaws(card, "sloppy");
                }
                made.0 += n;
                made.1 = reply.actions.clone();
                reply
            }
            Step::Again => AgentReply { text: "These again.".into(), actions: made.1.clone(), ..Default::default() },
            Step::Nothing => AgentReply::text("I'm thinking about it."),
            Step::CutOff => {
                let action = r#"{"type": "open", "filename": "x.toml"}, "#.repeat(20);
                let answer = format!(
                    "Here they are.\n```actions\n{{\"actions\": [{action}{{\"type\": \"create_card\", \"toml\": \"na"
                );
                return Ok(super::actions::parse_reply(context, &answer));
            }
            Step::Broken(n) => {
                let n = n.min(super::stub::at_most(message).unwrap_or(usize::MAX)).min(left(made.0));
                let reply = super::stub::test_cards(context, made.0 + 1, made.0 + n, n);
                let mut actions: Vec<String> = reply.actions.iter().filter_map(card_json).collect();
                actions
                    .push(r#"{"type": "create_card", "filename": "broken.toml", "toml": "name = "Broken"\n"}"#.into());
                actions.extend(reply.actions.first().and_then(card_json));
                let answer = format!(
                    "All {} have a card now.\n```actions\n{{\"actions\": [\n{}\n], \"remaining\": 0}}\n```",
                    self.total,
                    actions.join(",\n")
                );
                made.0 += n;
                made.1 = reply.actions;
                return Ok(super::actions::parse_reply(context, &answer));
            }
            Step::Fail => anyhow::bail!("the stub failed on purpose"),
            Step::Pause => unreachable!("paused before"),
            Step::Unfixed => AgentReply::text("I'll leave those as they are."),
        };
        if left(made.0) > 0 {
            let to = self.total;
            reply.remaining = Some(left(made.0) as u32);
            reply.more = Some(format!("{} more test cards: Test Card {} to Test Card {to}", left(made.0), made.0 + 1));
        }
        Ok(reply)
    }
}

/// A new card as an answer's create_card action, in JSON.
fn card_json(action: &AgentAction) -> Option<String> {
    let AgentAction::CreateCard { card, .. } = action else { return None };
    let filename = format!("{}.toml", card::project::slug(&card.name));
    Some(serde_json::json!({"type": "create_card", "filename": filename, "toml": card.to_toml()}).to_string())
}

impl AgentBackend for ScriptStub {
    fn name(&self) -> &str {
        "script stub"
    }

    fn reply(&self, request: AgentRequest) -> BoxFuture<'static, anyhow::Result<AgentReply>> {
        self.got.lock().unwrap().push(request.message.clone());
        // A review takes no step: the draft stands.
        if request.message.starts_with(super::self_review::REVIEW_REQUEST) {
            return async { Ok(AgentReply::text(super::self_review::NO_CHANGES)) }.boxed();
        }
        if request.message.starts_with(super::check::REPAIR_REQUEST) {
            let unfixed = {
                let mut steps = self.steps.lock().unwrap();
                let unfixed = steps.front() == Some(&Step::Unfixed);
                if unfixed {
                    steps.pop_front();
                }
                unfixed
            };
            let reply = match unfixed {
                true => AgentReply::text("I'll leave those as they are."),
                false => super::stub_repair::repair(&request.context, &request.message),
            };
            return async move { Ok(reply) }.boxed();
        }
        let step = self.next();
        if step != Step::Pause {
            let reply = self.answer(&request.context, &request.message, step);
            return async move { reply }.boxed();
        }
        // Paused: the next step once the test lets it go.
        let (sender, receiver) = oneshot::channel();
        self.paused.lock().unwrap().push((sender, request.context, request.message));
        async move { receiver.await? }.boxed()
    }
}
