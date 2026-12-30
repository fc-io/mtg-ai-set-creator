//! A native CLI session per chat (`docs/agent.md`, "Sessions and
//! compaction"). A chat's first message starts a Claude or Codex session
//! with the full prompt; later messages resume it (`claude --resume`,
//! `codex exec resume`) and send only what changed ([`diff`]). While the
//! session lives, the CLI keeps the conversation and compacts it itself.
//!
//! The chat's JSON file is the full record ([`super::threads`]). When a
//! chat with messages needs a new session (another backend, the set
//! folder moved, the app's instructions changed, or a resume failing
//! because the session is gone or its context is full), the new one is
//! seeded from the chat, summarized first when it is over the budget
//! ([`compaction`]); a failed resume is then tried once more that way.
//!
//! Requests for a fresh value of one field, merges and the stub stay
//! one-shot; a big job's rounds go on in the chat's session.

pub mod compaction;
pub mod diff;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::path::Path;

use futures::channel::mpsc::UnboundedSender;
use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};

use super::{AgentReply, AgentRequest, actions, prompt};
pub use compaction::Compaction;

/// A chat's CLI session, as its file keeps it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ChatSession {
    /// The CLI: "claude" or "codex" ([`SessionCli::kind`]).
    pub backend: String,
    /// The CLI's id for it (a UUID).
    pub id: String,
    /// The set folder it runs in: the CLIs keep sessions by folder, and
    /// what it has seen names files there.
    pub folder: String,
    /// The hash of the instructions it started with: a session keeps the
    /// instructions it began with, so new ones (a newer app) start a new
    /// session.
    pub instructions: String,
    /// How many of the chat's messages it has seen, from the first; it
    /// gets the ones after with the next message ([`diff`]).
    pub seen: usize,
    /// The hash of each section of the request context as it last saw
    /// it, by [`prompt::Section::key`].
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sections: BTreeMap<String, String>,
    /// The hash of each earlier answer's changes note as it last saw it,
    /// by the answer's index: one undone or rejected since goes again.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub notes: BTreeMap<usize, String>,
    /// When it started, seconds since 1970.
    #[serde(default)]
    pub started: u64,
}

/// What a request carries of its chat, for its session
/// ([`super::AgentRequest::chat`]).
#[derive(Clone, Debug, Default)]
pub struct ChatState {
    /// Its id: its file is `.mtg/agent/chats/<id>.json`.
    pub id: String,
    pub session: Option<ChatSession>,
    pub compaction: Option<Compaction>,
}

/// What an answer did to its chat's session ([`super::AgentReply::session`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionOutcome {
    /// The session to keep. Its `seen` counts the messages before the
    /// one answered; the panel adds that message and the answer.
    pub session: ChatSession,
    /// A summary of the older messages written for it, to keep.
    pub compaction: Option<Compaction>,
    /// The line to show under the answer, when the chat went on in a new
    /// session: "New Codex session, continued from this chat".
    pub notice: Option<String>,
}

/// How a CLI run goes.
#[derive(Clone, Debug, PartialEq)]
pub enum Mode {
    /// No session kept: a fresh value, a summary, a merge.
    OneShot,
    /// A new session, kept.
    New,
    /// Goes on with the session of this id.
    Resume(String),
}

/// A run's answer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Turn {
    pub answer: String,
    /// The session's id as the CLI said it (a new one's).
    pub session: Option<String>,
    /// What it ran with ([`super::ran`]).
    pub ran: Option<super::ran::RanWith>,
    /// The tokens it used, when the CLI said.
    pub usage: Option<super::ran::Usage>,
}

/// A CLI that keeps sessions: the Claude CLI and the Codex CLI.
pub trait SessionCli: Send + Sync {
    /// What a [`ChatSession`] calls it: "claude", "codex".
    fn kind(&self) -> &'static str;
    /// Its name in notices: "Claude", "Codex".
    fn label(&self) -> &'static str;
    /// The instructions every run gets (the system prompt).
    fn instructions(&self) -> String;
    /// It may read the set's files (Codex, in its read-only sandbox), so
    /// a summarized chat can point it at the chat's file.
    fn reads_files(&self) -> bool;
    /// Runs `input` in `cwd` as `mode` says, streaming the answer.
    fn run(
        &self,
        cwd: &Path,
        mode: Mode,
        input: String,
        stream: Option<UnboundedSender<String>>,
    ) -> BoxFuture<'static, anyhow::Result<Turn>>;
}

/// Why a resumed session can't go on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lost {
    /// Its context is full: the CLI's own compaction didn't make room.
    Full,
    /// The CLI doesn't know it (deleted, another computer, bad id).
    Gone,
}

/// What the CLIs say when a session's context is full ("Prompt is too
/// long", Codex's "ran out of room in the model's context window"), in
/// lower case.
const FULL: [&str; 7] = [
    "prompt is too long",
    "ran out of room",
    "context window",
    "context_length_exceeded",
    "context length",
    "input is too long",
    "too many tokens",
];
/// What they say when a session isn't there ("No conversation found with
/// session ID", Codex's "No saved session found with ID", "no rollout
/// found", "thread not found").
const GONE: [&str; 6] = [
    "no conversation found",
    "no saved session",
    "no rollout found",
    "thread not found",
    "session not found",
    "invalid session",
];

/// Why `err`, a resumed run's, means the session can't go on; `None` for
/// any other failure (no network, not signed in), which a new session
/// wouldn't mend.
pub fn lost(err: &anyhow::Error) -> Option<Lost> {
    let text = format!("{err:#}").to_lowercase();
    if FULL.iter().any(|said| text.contains(said)) {
        Some(Lost::Full)
    } else if GONE.iter().any(|said| text.contains(said)) {
        Some(Lost::Gone)
    } else {
        None
    }
}

/// A short, stable hash of `text`, as sessions keep them.
pub fn hash(text: &str) -> String {
    blake3::hash(text.as_bytes()).to_hex()[..16].to_string()
}

/// The set folder as a session keeps it (only compared).
pub fn folder_key(root: &Path) -> String {
    root.display().to_string()
}

/// Whether `session` can go on for a request that `new` would start: the
/// same CLI, folder and instructions, and a chat no shorter than it saw.
fn goes_on(session: &ChatSession, new: &ChatSession) -> bool {
    !session.id.is_empty()
        && session.backend == new.backend
        && session.folder == new.folder
        && session.instructions == new.instructions
        && session.seen <= new.seen
}

/// Answers `request` with `cli`: in its chat's session when it has a
/// chat ([`AgentRequest::chat`]) and isn't a fresh value, else one-shot,
/// as every request was before sessions.
pub async fn reply<C: SessionCli>(cli: &C, request: AgentRequest) -> anyhow::Result<AgentReply> {
    let AgentRequest { context, message, history, stream, chat } = request;
    // Include the live view state in new, resumed and compacted turns alike.
    // Do not change the stored user text or the deck edit authorization.
    let with_controls = |input: String| match &context.navigation {
        Some(review) => format!("{}\n\n{input}", review.prompt(context.play.is_some())),
        None => input,
    };
    let chat = match chat {
        Some(chat) if context.fresh.is_none() => chat,
        _ => {
            // The prompt and the context inspector's plan from one build.
            let (input, plan) = match context.fresh {
                Some(_) => (prompt::user_prompt(&context, &history, &message), None),
                None => {
                    let parts = prompt::Parts::of(&context, &message, true);
                    let (input, plan) = prompt::prompt_and_plan(&parts, &history, &message);
                    (input, Some(std::sync::Arc::new(plan)))
                }
            };
            let turn = cli.run(&context.root, Mode::OneShot, with_controls(input), stream).await?;
            let mut reply = actions::parse_reply(&context, &turn.answer);
            reply.ran = turn.ran;
            reply.usage = turn.usage;
            reply.plan = plan;
            return Ok(reply);
        }
    };
    // The request context, built once for what is sent, the plan and the
    // session's record (a chat's request is never a fresh value).
    let parts = prompt::Parts::of(&context, &message, true);
    let sections = parts.sections(&message);
    let new = ChatSession {
        backend: cli.kind().into(),
        folder: folder_key(&context.root),
        instructions: hash(&cli.instructions()),
        seen: history.len(),
        started: super::threads::now(),
        ..ChatSession::default()
    };
    let mut lost_one = None;
    if let Some(session) = chat.session.as_ref().filter(|session| goes_on(session, &new)) {
        let resumed = diff::resumed_with(sections.clone(), &history, &message, session);
        let mode = Mode::Resume(session.id.clone());
        match cli.run(&context.root, mode, with_controls(resumed.input), stream.clone()).await {
            Ok(turn) => {
                let session = ChatSession {
                    id: turn.session.unwrap_or_else(|| session.id.clone()),
                    seen: history.len(),
                    sections: resumed.sections,
                    notes: resumed.notes,
                    ..session.clone()
                };
                let mut reply = actions::parse_reply(&context, &turn.answer);
                reply.ran = turn.ran;
                reply.usage = turn.usage;
                reply.plan = Some(std::sync::Arc::new(resumed_plan(&parts, &history, &message, &resumed.unchanged)));
                reply.session = Some(SessionOutcome { session, ..SessionOutcome::default() });
                return Ok(reply);
            }
            Err(err) => match lost(&err) {
                Some(why) => lost_one = Some(why),
                None => return Err(err),
            },
        }
    }
    // A new session: seeded from the chat when it has messages.
    let seed = compaction::seed(cli, &context.root, &history, chat.compaction.as_ref()).await;
    let chat_file = cli.reads_files().then(|| compaction::chat_file(&chat.id));
    let input = compaction::seed_prompt_with(&sections, &seed, &message, chat_file.as_deref());
    let turn = cli.run(&context.root, Mode::New, with_controls(input), stream).await?;
    let mut reply = actions::parse_reply(&context, &turn.answer);
    reply.ran = turn.ran;
    reply.usage = turn.usage;
    reply.plan = Some(std::sync::Arc::new(parts.plan_for(&history, &message)));
    let Some(id) = turn.session.filter(|id| !id.is_empty()) else {
        eprintln!("the {} CLI didn't say its session's id; the next message starts a new one", cli.label());
        return Ok(reply);
    };
    let (sections, notes) = diff::record_of(&sections, &history);
    // Seeded with the chat's messages, its errors too.
    let continued = !history.is_empty();
    reply.session = Some(SessionOutcome {
        session: ChatSession { id, sections, notes, ..new },
        notice: continued.then(|| notice(cli.label(), lost_one, &seed)),
        compaction: seed.compaction,
    });
    Ok(reply)
}

/// What a request for `message` carried, for the context inspector
/// ([`prompt::plan`]); for a resumed session (`unchanged`: the parts it
/// got as one line), marked so. None for a fresh value of one field,
/// whose prompt is its own ([`super::fresh`]).
pub fn plan_of(
    context: &super::AgentContext,
    history: &[(super::Role, String)],
    message: &str,
    unchanged: Option<&[&'static str]>,
) -> Option<std::sync::Arc<prompt::Plan>> {
    if context.fresh.is_some() {
        return None;
    }
    let parts = prompt::Parts::of(context, message, true);
    Some(std::sync::Arc::new(match unchanged {
        Some(unchanged) => resumed_plan(&parts, history, message, unchanged),
        None => parts.plan_for(history, message),
    }))
}

/// [`plan_of`] a resumed session's message from its `parts`.
fn resumed_plan(
    parts: &prompt::Parts,
    history: &[(super::Role, String)],
    message: &str,
    unchanged: &[&'static str],
) -> prompt::Plan {
    let mut plan = parts.plan_for(history, message);
    plan.resumed = true;
    for section in &mut plan.sections {
        section.unchanged = unchanged.contains(&section.key);
    }
    plan
}

/// The line under an answer that went on in a new session seeded from
/// the chat: "New Codex session, continued from this chat (the last one
/// was full) · earlier messages summarized".
fn notice(label: &str, lost: Option<Lost>, seed: &compaction::Seed) -> String {
    use compaction::Shortened;
    let why = match lost {
        Some(Lost::Full) => " (the last one was full)",
        Some(Lost::Gone) => " (the last one was gone)",
        None => "",
    };
    let summarized = match (&seed.compaction, seed.shortened) {
        (Some(_), _) => " · earlier messages summarized",
        (None, Some(Shortened::SummaryFailed)) => " · earlier messages shortened (summarizing them failed)",
        (None, Some(Shortened::Cut)) => " · a long message cut to fit",
        (None, None) => "",
    };
    format!("New {label} session, continued from this chat{why}{summarized}")
}
