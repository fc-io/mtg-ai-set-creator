//! Reviewing an answer before it is written (`docs/agent.md`, "Reviewing
//! answers before writing them"): Settings ▸ Agent ▸ Review answers
//! before writing them. When an answer to a message arrives and parses,
//! [`reply`] sends one more message in the same session, asking the
//! model to check its draft against the request, Oracle templating, the
//! set's facts, the lore and the set's own checks ([`request`]), and to
//! answer either `NO CHANGES` or the whole corrected actions block. Then
//! the draft, or its correction, goes the usual way: written, checked,
//! repaired.
//!
//! Only an answer that changes something, parsed whole, and is no batch
//! of a big job ([`wanted`]): a job's rounds would each cost a second
//! answer, and the mechanical check and repair after each round still
//! runs. Repair rounds and fresh values aren't reviewed either (the panel
//! doesn't ask). The panel and `agent-eval --self-review` share this.

use std::time::Instant;

use super::ran::Usage;
use super::session::ChatState;
use super::{AgentAction, AgentBackend, AgentReply, AgentRequest};

/// How the review's message starts; the stub knows it by this.
pub const REVIEW_REQUEST: &str = "Before the app writes your last answer, review it once.";

/// What the review answers when the draft is right.
pub const NO_CHANGES: &str = "NO CHANGES";

/// Sent down the answer's stream when the review starts: the panel shows
/// "Reviewing the answer" from then on, and none of the review's text.
pub const REVIEWING: &str = "\u{1}reviewing the answer\u{1}";

/// The most characters of the draft repeated in the review's message (it
/// is the session's last answer too).
const DRAFT_CHARS: usize = 30_000;

/// What came of the review.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// `NO CHANGES`: the draft is written.
    Kept,
    /// A corrected actions block, written instead of the draft's.
    Corrected,
    /// The review's actions didn't parse (cut off, broken JSON): the
    /// draft is written.
    Unparsed,
    /// The review failed: the draft is written.
    Failed(String),
}

/// The review of an answer ([`AgentReply::review`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Review {
    pub outcome: Outcome,
    /// What the review said (its text, without the actions block).
    pub said: String,
    pub seconds: f64,
    pub usage: Option<Usage>,
}

impl Review {
    /// The note under the answer.
    pub fn note(&self) -> String {
        match &self.outcome {
            Outcome::Kept => "Reviewed before writing: no changes.".into(),
            Outcome::Corrected => {
                let said = self.said.trim();
                match said.is_empty() {
                    true => "Reviewed before writing: corrected the answer.".into(),
                    false => format!("Reviewed before writing: corrected the answer. {}", short(said, 400)),
                }
            }
            Outcome::Unparsed => {
                "Reviewed before writing: the review's actions didn't parse, so the first answer is written.".into()
            }
            Outcome::Failed(err) => format!("Couldn't review the answer ({err}); it is written as it came."),
        }
    }
}

/// Whether `draft` gets a review: it changes something, parsed whole,
/// and leaves nothing for later rounds.
pub fn wanted(draft: &AgentReply) -> bool {
    let changes = draft.actions.iter().any(|action| !matches!(action, AgentAction::Open(_)));
    let job = draft.remaining.is_some_and(|n| n > 0) || draft.more.is_some();
    changes && !job && draft.cut_off.is_none() && draft.bad_json.is_none()
}

/// The review's message: what to check, the request and the draft.
pub fn request(message: &str, draft: &AgentReply) -> String {
    // AI prompt: agent-self-review
    format!(
        "{REVIEW_REQUEST} Nothing of it is written yet. Check your answer against the request and the set, \
         as a careful editor would:\n\
         1. It does exactly what was asked: every card, field and change asked for, with the names, counts, \
         colors and rarities asked for, and nothing that wasn't asked for.\n\
         2. Modern Oracle templating: \"enters\", \"this creature\", keyword order, mana and {{T}} in braces, an \
         em dash in type lines, reminder text where the set wants it.\n\
         3. Numbers come from the set's facts, the goals and the card list, never your own counting: mana values, \
         how many cards of a color, rarity or type there are, collector numbers.\n\
         4. It fits the set: the lore, the set's own rules (pages marked \"Agent: always\"), its creature types \
         and keywords, and the existing cards (no duplicate names, consistent wording).\n\
         5. No card breaks the set's own checks (checks.toml) or the lints.\n\
         If it is right, answer exactly {NO_CHANGES} and nothing else, with no actions block. Otherwise say in \
         one or two sentences what you corrected, then give the whole corrected actions block: every action of \
         the answer, also those you didn't change, as it is to be written; it replaces the first one.\n\n\
         The request:\n{}\n\nYour answer:\n{}",
        message.trim(),
        draft_text(draft)
    )
}

/// The draft as the model wrote it, its actions block included (cut
/// after [`DRAFT_CHARS`]); for a backend that gives no raw answer (the
/// stub), its text and actions.
fn draft_text(draft: &AgentReply) -> String {
    let text = match &draft.answer {
        Some(answer) => answer.clone(),
        None => {
            let mut out = draft.text.clone();
            for action in &draft.actions {
                out.push_str(&format!("\n- {}", short(&format!("{action:?}"), 2_000)));
            }
            out
        }
    };
    match text.chars().count() > DRAFT_CHARS {
        true => format!(
            "{}\n… (cut here: the rest is your last answer in this session)",
            text.chars().take(DRAFT_CHARS).collect::<String>()
        ),
        false => text,
    }
}

/// `request` answered by `backend` and, when `review` is on and the
/// answer is [`wanted`], reviewed once in the same session
/// ([`self::request`]): the draft, or its correction, with
/// [`AgentReply::review`] saying which, the tokens of both together.
pub async fn reply(backend: &dyn AgentBackend, request: AgentRequest, review: bool) -> anyhow::Result<AgentReply> {
    if !review || request.context.fresh.is_some() {
        return backend.reply(request).await;
    }
    let (context, message, history, stream, chat) = (
        request.context.clone(),
        request.message.clone(),
        request.history.clone(),
        request.stream.clone(),
        request.chat.clone(),
    );
    let draft = backend.reply(request).await?;
    if !wanted(&draft) {
        return Ok(draft);
    }
    if let Some(stream) = &stream {
        stream.unbounded_send(REVIEWING.to_string()).ok();
    }
    // The same session, as the draft left it.
    let chat = chat.map(|chat| ChatState {
        session: draft.session.as_ref().map(|outcome| outcome.session.clone()).or(chat.session),
        compaction: draft.session.as_ref().and_then(|outcome| outcome.compaction.clone()).or(chat.compaction),
        id: chat.id,
    });
    let review = AgentRequest { context, message: self::request(&message, &draft), history, stream: None, chat };
    let started = Instant::now();
    let answer = backend.reply(review).await;
    let seconds = (started.elapsed().as_secs_f64() * 10.0).round() / 10.0;
    Ok(combine(draft, answer, seconds))
}

/// The reply to write: `draft`, or the review's correction in `answer`.
pub fn combine(mut draft: AgentReply, answer: anyhow::Result<AgentReply>, seconds: f64) -> AgentReply {
    let mut answer = match answer {
        Ok(answer) => answer,
        Err(err) => {
            let outcome = Outcome::Failed(short(&format!("{err:#}"), 300));
            draft.review = Some(Review { outcome, said: String::new(), seconds, usage: None });
            return draft;
        }
    };
    let usage = answer.usage;
    let said = answer.text.trim().to_string();
    let outcome = if answer.cut_off.is_some() || answer.bad_json.is_some() {
        Outcome::Unparsed
    } else if said.to_uppercase().starts_with(NO_CHANGES) && answer.actions.is_empty() {
        Outcome::Kept
    } else if answer.answer.is_some() || !answer.actions.is_empty() {
        Outcome::Corrected
    } else {
        // No block and no NO CHANGES: nothing to replace the draft with.
        Outcome::Kept
    };
    // The session went on with the review: keep its state, with what the
    // draft's said of a new session.
    let session = match (draft.session.take(), answer.session.take()) {
        (Some(first), Some(mut last)) => {
            last.notice = last.notice.or(first.notice);
            last.compaction = last.compaction.or(first.compaction);
            Some(last)
        }
        (first, last) => last.or(first),
    };
    let total = add_usage(draft.usage, usage);
    let review = Review { outcome: outcome.clone(), said, seconds, usage };
    let mut out = match outcome {
        Outcome::Corrected => AgentReply { text: draft.text.clone(), ran: answer.ran.or(draft.ran.take()), ..answer },
        _ => draft,
    };
    out.session = session;
    out.usage = total;
    out.review = Some(review);
    out
}

/// Two runs' tokens together.
pub fn add_usage(a: Option<Usage>, b: Option<Usage>) -> Option<Usage> {
    match (a, b) {
        (Some(a), Some(b)) => Some(Usage {
            input_tokens: a.input_tokens + b.input_tokens,
            cached_input_tokens: a.cached_input_tokens + b.cached_input_tokens,
            output_tokens: a.output_tokens + b.output_tokens,
            cost_usd: match (a.cost_usd, b.cost_usd) {
                (None, None) => None,
                (a, b) => Some(a.unwrap_or(0.0) + b.unwrap_or(0.0)),
            },
        }),
        (a, b) => a.or(b),
    }
}

fn short(text: &str, max: usize) -> String {
    match text.chars().count() > max {
        true => format!("{}…", text.chars().take(max).collect::<String>()),
        false => text.to_string(),
    }
}

#[cfg(test)]
#[path = "self_review_tests.rs"]
mod tests;
