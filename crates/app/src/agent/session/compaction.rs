//! Seeding a new session from its chat, and compaction, modeled on
//! OpenClaw's: the chat's file keeps every message; a new session for a
//! chat with messages gets them within the thread's budget
//! ([`threads::HISTORY_CHARS`]): all of them when they fit; else the
//! chat's summary of the older ones ([`Compaction`]) and the newest whole.
//! When even that is over the budget, the older messages are summarized
//! first by one one-shot call to the same CLI ([`SUMMARY_REQUEST`]), a
//! request and its answer together, and the summary is kept with the
//! chat for the next new session. Only when that call fails, or comes
//! back empty or cut off, does the mechanical summary
//! ([`threads::capped_history`]: a line per request, the changed fields)
//! stand in. When there is nothing older to summarize (the newest
//! request alone is over the budget) there is no call: what doesn't fit
//! is cut ([`threads::capped_history_within`]).
//!
//! The app's errors are messages like any other here: they count toward
//! the budget, a seed's newest messages include them, and the summary
//! call reads them, labeled "App (error)" as the prompt has them
//! ([`prompt::thread_lines`]). An error goes with the request before it
//! ([`split_at`]).
//!
//! While a session lives, the CLI compacts its own context; this is only
//! for starting one.

use std::fmt::Write as _;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::{Mode, SessionCli};
use crate::agent::{AgentContext, Role, prompt, threads};

/// A summary of a chat's older messages, kept in its file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Compaction {
    /// It stands for the chat's messages before this one (an index into
    /// its messages, from the first).
    pub upto: usize,
    /// What the model wrote.
    pub summary: String,
    /// When, seconds since 1970.
    pub time: u64,
    /// The CLI that wrote it: "claude", "codex".
    pub backend: String,
}

/// Room kept for the summary within a seed's budget.
pub const SUMMARY_CHARS: usize = 16_000;
/// The most of the older messages a summary call reads (newest whole,
/// the rest as the mechanical summary).
pub const SUMMARY_INPUT_CHARS: usize = 300_000;
/// The last line of a whole summary; one without it was cut off.
pub const SUMMARY_END: &str = "END OF SUMMARY";

/// What the summary call asks. AI prompt: agent-compaction
pub const SUMMARY_REQUEST: &str = "Summarize the earlier part of this chat for yourself. The chat goes on in a new \
     session that gets your summary instead of these messages, with the newest messages whole after it. This is not a \
     request to change the set: answer with the summary only, without an actions block.\n\
     Keep, in order:\n\
     - each request of the user's and what came of it (made, changed, rejected or undone by the user, or failed as \
     the app's errors say), a request with its answer;\n\
     - card file names (ember_hound.toml), lore pages and other files, exactly as written;\n\
     - exact field values that were set, proposed or discussed (names, costs, rules text, flavor text, art prompts), \
     quoted;\n\
     - decisions and why, and the user's preferences and rules for the set;\n\
     - the user's requests that are still open, word for word when short.\n\
     Leave out greetings, and what the set's files already say unless it was discussed. Write plain text under short \
     headings (Requests and outcomes, Decisions and preferences, Still open), at most about 1,500 words, and end with a \
     line that says only END OF SUMMARY.";

/// The thread a new session starts with.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seed {
    /// The summary of the older messages and how many it stands for.
    pub summary: Option<(String, usize)>,
    /// The newest messages: whole, or shortened as [`Seed::shortened`]
    /// says.
    pub recent: Vec<(Role, String)>,
    /// A summary written for this seed, to keep with the chat.
    pub compaction: Option<Compaction>,
    /// Why the messages went shortened, without a new summary.
    pub shortened: Option<Shortened>,
}

/// Why a seed's messages went shortened ([`threads::capped_history_within`]:
/// the mechanical summary first, a message over the budget cut).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortened {
    /// The summary call failed, or came back empty or cut off.
    SummaryFailed,
    /// There was nothing older to summarize: the newest request with its
    /// answer and errors was over the budget by itself.
    Cut,
}

fn chars(messages: &[(Role, String)]) -> usize {
    messages.iter().map(|(_, text)| text.chars().count()).sum()
}

/// The thread for a new session of `history` (every message of the
/// chat, oldest first), with the chat's summary `kept`, summarizing with
/// `cli` in `root` when it is over the budget.
pub async fn seed<C: SessionCli>(cli: &C, root: &Path, history: &[(Role, String)], kept: Option<&Compaction>) -> Seed {
    let kept = kept.filter(|kept| kept.upto <= history.len() && !kept.summary.trim().is_empty());
    let start = kept.map_or(0, |kept| kept.upto);
    let summary = kept.map(|kept| (kept.summary.clone(), kept.upto));
    let room = |summary: &Option<(String, usize)>| {
        let used = summary.as_ref().map_or(0, |(text, _)| text.chars().count());
        threads::HISTORY_CHARS.saturating_sub(used).max(threads::HISTORY_CHARS / 4)
    };
    let tail = &history[start..];
    if chars(tail) <= room(&summary) {
        return Seed { summary, recent: tail.to_vec(), ..Seed::default() };
    }
    let split = split_at(history, start, threads::HISTORY_CHARS - SUMMARY_CHARS);
    if split <= start {
        // The newest request alone is over the budget: nothing to summarize.
        let recent = threads::capped_history_within(tail, room(&summary));
        let shortened = (recent != tail).then_some(Shortened::Cut);
        return Seed { summary, recent, compaction: None, shortened };
    }
    let input = summary_request(kept.map(|kept| kept.summary.as_str()), &history[start..split]);
    let written = cli.run(root, Mode::OneShot, input, None).await;
    match written.ok().and_then(|turn| whole_summary(&turn.answer)) {
        Some(text) => {
            let compaction =
                Compaction { upto: split, summary: text.clone(), time: threads::now(), backend: cli.kind().into() };
            let summary = Some((text, split));
            let recent = threads::capped_history_within(&history[split..], room(&summary));
            Seed { summary, recent, compaction: Some(compaction), shortened: None }
        }
        None => {
            let recent = threads::capped_history_within(tail, room(&summary));
            Seed { summary, recent, compaction: None, shortened: Some(Shortened::SummaryFailed) }
        }
    }
}

/// Where the summarized part of `history` (from `start`) ends: the
/// newest messages that fit `budget` stay whole (at least the newest),
/// the app's errors counted like any message. A request stays together
/// with what follows it up to the next request (its answer and the app's
/// errors about either): when the split would fall inside one, the split
/// moves to the next request, so it is summarized whole, or, being the
/// newest, back to its request, so it is kept whole.
pub fn split_at(history: &[(Role, String)], start: usize, budget: usize) -> usize {
    let mut left = budget;
    let mut split = history.len();
    for (ix, (_, text)) in history.iter().enumerate().skip(start).rev() {
        let len = text.chars().count();
        if len > left {
            break;
        }
        left -= len;
        split = ix;
    }
    split = split.min(history.len().saturating_sub(1)).max(start);
    // The first message kept whole: an answer or an error whose request is summarized?
    let asked = history[start..split].iter().rposition(|(role, _)| *role == Role::User).map(|ix| start + ix);
    if history.get(split).is_some_and(|(role, _)| *role != Role::User)
        && let Some(asked) = asked
    {
        split = match history[split..].iter().position(|(role, _)| *role == Role::User) {
            Some(next) => split + next,
            None => asked,
        };
    }
    split
}

/// The summary call's input: [`SUMMARY_REQUEST`], the summary so far,
/// and `older`, within [`SUMMARY_INPUT_CHARS`].
pub fn summary_request(before: Option<&str>, older: &[(Role, String)]) -> String {
    let mut out = format!("{SUMMARY_REQUEST}\n");
    if let Some(before) = before {
        let _ =
            write!(out, "\n# The summary so far, of the messages before these (keep its facts)\n{}\n", before.trim());
    }
    let older = threads::capped_history_within(older, SUMMARY_INPUT_CHARS);
    let _ = writeln!(out, "\n# The messages to summarize ({}, oldest first)", older.len());
    out.push_str(&prompt::thread_lines(&older));
    out
}

/// The summary in `answer`, when it is whole: its last line is
/// [`SUMMARY_END`] (bold or with a full stop too), it has something
/// before it, and it isn't an answer with actions.
pub fn whole_summary(answer: &str) -> Option<String> {
    let answer = answer.trim_end();
    let (text, last) = answer.rsplit_once('\n').unwrap_or(("", answer));
    let marker = last.trim_matches(|c: char| matches!(c, '*' | '_' | '.' | '#' | '`') || c.is_whitespace());
    if !marker.eq_ignore_ascii_case(SUMMARY_END) {
        return None;
    }
    let text = text.trim();
    (!text.is_empty() && !text.contains("```actions")).then(|| text.to_string())
}

/// The chat's file, relative to the set.
pub fn chat_file(id: &str) -> String {
    format!("{}/agent/chats/{id}.json", card::history::APP_DIR)
}

/// The full prompt a new session starts with: the request context, the
/// summary of the older messages, the newest ones and `message`. A CLI
/// that reads files is told where the whole chat is (`chat_file`) when
/// part of it went summarized. AI prompt: agent-request
pub fn seed_prompt(context: &AgentContext, seed: &Seed, message: &str, chat_file: Option<&str>) -> String {
    seed_prompt_with(&prompt::sections(context, message, true), seed, message, chat_file)
}

/// [`seed_prompt`] with the request context's `sections` for `message`
/// ([`prompt::Parts::sections`]).
pub fn seed_prompt_with(sections: &[prompt::Section], seed: &Seed, message: &str, chat_file: Option<&str>) -> String {
    let mut out = prompt::joined(sections);
    if let Some((summary, count)) = &seed.summary {
        let _ = write!(
            out,
            "\n# Summary of this chat's first {count} messages (your summary, written when the chat moved to a new \
             session)\n{}\n",
            summary.trim()
        );
    }
    if let Some(file) = chat_file.filter(|_| seed.summary.is_some() || seed.shortened.is_some()) {
        let _ = writeln!(
            out,
            "\nThe whole chat, word for word, is in {file} (its \"messages\", oldest first). Only when you need the \
             exact words of an earlier message that the summary leaves out, you may read that file; no other."
        );
    }
    out.push_str(&prompt::thread_section(&seed.recent));
    out.push_str(&prompt::message_section(message));
    out
}
