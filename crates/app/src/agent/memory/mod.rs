//! What the agent remembers about a set between chats, from the set's
//! history and its own records (`docs/agent.md`, "Memory"):
//!
//! - [`recent`]: the set's last changes, who made them and the request
//!   each came from, so "do the same for blue" needs no re-explaining;
//! - [`authorship`]: per card field, whether the user or the agent wrote
//!   the text it has now, so the agent leaves the user's wording alone;
//! - [`rejected`]: the agent's changes the user undid or rewrote soon
//!   after, kept in `.mtg/agent/memory.json` as negative examples, and
//!   the rules for the Agent Instructions a repeated pattern suggests;
//! - [`notes`]: the Agent Instructions, `notes.md`, the user's decisions for the
//!   set, which every request carries in full near the top, and the
//!   `update_notes` action.
//!
//! [`collect`] reads them from the history (git) off the main thread when
//! a message is sent, as the earlier versions are
//! ([`super::card_history`]); the prompt's parts are built from what it
//! read ([`Memory`]).

pub mod authorship;
pub mod notes;
pub mod recent;
pub mod rejected;
#[cfg(test)]
mod tests;

use std::path::PathBuf;

use super::AgentContext;

/// What [`collect`] read for one message.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Memory {
    /// The set's last changes, newest first ([`recent`]).
    pub recent: Vec<recent::RecentCommit>,
    /// The fields the user wrote of the cards the request carries whole,
    /// for those the agent wrote some of ([`authorship`]).
    pub authors: Vec<(PathBuf, authorship::Authorship)>,
    /// The agent's changes the user undid or rewrote ([`rejected`]).
    pub rejected: Vec<rejected::Rejection>,
    /// The Agent Instructions' text, as `notes.md` has it ([`notes`]).
    pub notes: String,
}

impl Memory {
    /// The user's fields of the card at `path`, when the agent wrote some
    /// of the card too.
    pub fn user_fields(&self, path: &std::path::Path) -> Option<&[String]> {
        self.authors.iter().find(|(card, _)| card == path).map(|(_, authorship)| authorship.user.as_slice())
    }
}

/// The cards whose authorship a request shows: the open card, the files
/// referenced with `@` and the cards chosen for it in full.
fn cards_shown(context: &AgentContext, message: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let mut add = |path: PathBuf| {
        if !out.contains(&path) {
            out.push(path);
        }
    };
    if let Some((path, _)) = &context.active {
        add(path.clone());
    }
    for attachment in &context.references {
        let path = context.root.join(&attachment.rel);
        if context.cards.iter().any(|(card, _)| *card == path) {
            add(path);
        }
    }
    for ranked in super::relevance::top_cards(context, message) {
        add(ranked.path);
    }
    out
}

// [`collect`] reads the recent changes from the rejected changes' days.
const _: () = assert!(recent::DAYS <= rejected::DAYS);

/// The set's history when it has one; never makes one.
pub fn history_of(root: &std::path::Path) -> Option<card::history::History> {
    if root.as_os_str().is_empty() {
        return None;
    }
    let has =
        root.join(card::history::APP_DIR).join("history.git").join("HEAD").exists() || card::history::is_shared(root);
    has.then(|| card::history::History::open(root).ok()).flatten()
}

/// Reads the memory for `message` in `context` from the set's history:
/// the recent changes, the authorship of the cards the request shows
/// whole, and the rejected changes (recording new ones first), and the
/// Agent Instructions. Only those without a history. Runs git, so call it off the main
/// thread.
pub fn collect(context: &AgentContext, message: &str) -> Memory {
    let notes = notes::read(&context.root);
    let Some(history) = history_of(&context.root) else { return Memory { notes, ..Memory::default() } };
    // The rejected changes' days hold the recent changes': one read.
    let commits = rejected::commits_of(&history);
    let recent = recent::of_commits(&history, &commits);
    // The cards shown and their text now, read together.
    let mut shown = Vec::new();
    for path in cards_shown(context, message) {
        let Some(rel) = card::paths::try_rel(&context.root, &path) else { continue };
        let now = match &context.active {
            Some((active, text)) if *active == path => Some(text.clone()),
            _ => super::linked::read(&path),
        };
        let Some(now) = now else { continue };
        shown.push((path, rel, now));
    }
    let cards: Vec<(String, String)> = shown.iter().map(|(_, rel, now)| (rel.clone(), now.clone())).collect();
    let authors = shown
        .into_iter()
        .zip(authorship::of_each(&history, &cards))
        .filter_map(|((path, _, _), found)| Some((path, found.filter(authorship::Authorship::is_mixed)?)))
        .collect();
    let rejected = rejected::scan_of(&history, &commits).rejected;
    Memory { recent, authors, rejected, notes }
}
