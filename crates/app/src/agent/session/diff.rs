//! What a resumed session gets with a message: the sections of the
//! request context ([`prompt::sections`]) that changed since it last saw
//! them, in full, and one line for each that didn't; the open card, its
//! lints and the files referenced with @ every time; the chat's messages
//! it hasn't seen (local notes, a balance check's cards, a message whose
//! answer failed, the app's errors such as an action of its last answer
//! that didn't apply), labeled as the prompt labels them
//! ([`prompt::thread_lines`]); what became of its earlier answers' changes
//! when that is new to it (applied, undone, rejected); then the message.
//! Never the conversation so far: the session has it.
//!
//! A session keeps a hash per section ([`super::ChatSession::sections`])
//! rather than the text: the chat's file stays small, and a hash is all a
//! comparison needs. The earlier versions are hashed without their times
//! ("5 min ago"), which change by themselves.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::{ChatSession, hash};
use crate::agent::{AgentContext, Role, prompt, threads};

/// How a resumed message starts.
pub const RESUMED: &str = "# The set now\nThis chat goes on from your last message. Each part of the set that \
     didn't change since then is one line (\"unchanged since your last message\"); the parts that changed are here \
     in full, as they are now. The open card is always here.\n";
/// The line for a section that didn't change.
pub const UNCHANGED: &str = "unchanged since your last message";
/// The heading of the messages the session hasn't seen.
pub const SINCE: &str = "# In the chat since your last answer";
/// The heading of what became of earlier answers' changes.
pub const OUTCOMES: &str = "# What became of your earlier answers' changes";

/// A resumed message, and what the session will have seen after it.
#[derive(Clone, Debug, PartialEq)]
pub struct Resumed {
    pub input: String,
    /// The sections it gave as one line, unchanged, by key.
    pub unchanged: Vec<&'static str>,
    pub sections: BTreeMap<String, String>,
    pub notes: BTreeMap<usize, String>,
}

/// The hash a section is kept by.
fn section_hash(section: &prompt::Section) -> String {
    hash(section.stable.as_deref().unwrap_or(&section.text))
}

/// The message for `session`, resumed: what changed of the set, what it
/// hasn't seen of the chat (`history`, every message before `message`),
/// and `message`. AI prompt: agent-resumed
pub fn resumed(context: &AgentContext, history: &[(Role, String)], message: &str, session: &ChatSession) -> Resumed {
    resumed_with(prompt::sections(context, message, true), history, message, session)
}

/// [`resumed`] with the request context's `sections` for `message`
/// ([`prompt::Parts::sections`]).
pub fn resumed_with(
    request: Vec<prompt::Section>,
    history: &[(Role, String)],
    message: &str,
    session: &ChatSession,
) -> Resumed {
    let mut out = String::from(RESUMED);
    let mut sections = session.sections.clone();
    let mut unchanged = Vec::new();
    for section in request {
        // Left out for this request: the session keeps its copy.
        if section.skipped.is_some() {
            continue;
        }
        let text = section.text.trim_matches('\n');
        if text.trim().is_empty() {
            // Gone from the set (no gaps any more): say so, once.
            let removed = sections.remove(section.key).is_some();
            if removed && !section.per_message && !section.always {
                let _ = writeln!(out, "\n# {}: none now", section.label);
            }
            continue;
        }
        let hash = section_hash(&section);
        if section.always || sections.get(section.key) != Some(&hash) {
            let _ = writeln!(out, "\n{text}");
        } else {
            let _ = writeln!(out, "\n# {}: {UNCHANGED}", section.label);
            unchanged.push(section.key);
        }
        sections.insert(section.key.to_string(), hash);
    }
    let seen = session.seen.min(history.len());
    let since = threads::capped_history(&history[seen..]);
    if !since.is_empty() {
        let _ = write!(out, "\n{SINCE}\n{}", prompt::thread_lines(&since));
    }
    out.push_str(&outcomes(history, seen, &session.notes));
    out.push_str(&prompt::message_section(message));
    Resumed { input: out, unchanged, sections, notes: notes(history) }
}

/// What a new session has seen once it started with the full prompt for
/// `message`: each section's hash, and each answer's changes note's.
pub fn record(
    context: &AgentContext,
    history: &[(Role, String)],
    message: &str,
) -> (BTreeMap<String, String>, BTreeMap<usize, String>) {
    record_of(&prompt::sections(context, message, true), history)
}

/// [`record`] of the request context's `sections` for the message
/// ([`prompt::Parts::sections`]).
pub fn record_of(
    sections: &[prompt::Section],
    history: &[(Role, String)],
) -> (BTreeMap<String, String>, BTreeMap<usize, String>) {
    let sections = sections
        .iter()
        .filter(|section| section.skipped.is_none() && !section.text.trim().is_empty())
        .map(|section| (section.key.to_string(), section_hash(section)))
        .collect();
    (sections, notes(history))
}

/// The hash of each answer's changes note in `history`, by index.
fn notes(history: &[(Role, String)]) -> BTreeMap<usize, String> {
    history
        .iter()
        .enumerate()
        .filter(|(_, (role, _))| *role == Role::Agent)
        .filter_map(|(ix, (_, text))| {
            let (_, note) = threads::split_changes(text);
            (!note.is_empty()).then(|| (ix, hash(note)))
        })
        .collect()
}

/// The changes notes of the answers among the first `seen` of `history`
/// that the session doesn't know as they are now (`known`): the answer
/// it wrote last (what was applied is known only after it), and any
/// whose changes were undone or rejected since.
fn outcomes(history: &[(Role, String)], seen: usize, known: &BTreeMap<usize, String>) -> String {
    let mut out = String::new();
    for (ix, (role, text)) in history[..seen].iter().enumerate() {
        let (_, note) = threads::split_changes(text);
        if *role != Role::Agent || note.is_empty() || known.get(&ix) == Some(&hash(note)) {
            continue;
        }
        if out.is_empty() {
            let _ = writeln!(out, "\n{OUTCOMES}");
        }
        let asked = history[..ix].iter().rev().find(|(role, _)| *role == Role::User);
        let asked = asked.map_or_else(String::new, |(_, text)| first_line(text, 80));
        let _ = writeln!(out, "Your answer to “{asked}”: {}", note.trim_start());
    }
    out
}

/// `text`'s first line, cut at `max` characters.
fn first_line(text: &str, max: usize) -> String {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or("");
    match line.chars().count() > max {
        true => format!("{}…", line.chars().take(max - 1).collect::<String>()),
        false => line.to_string(),
    }
}
