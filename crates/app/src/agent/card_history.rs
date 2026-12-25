//! The earlier versions of the cards a message is about, for the model:
//! the open card, the cards referenced with `@` and the cards the message
//! names, from the set's history (`card::history`, the same versions the
//! card tab's History lists). Each version is the fields it changed, with
//! their values before and after, not the whole file, so "bring back the
//! previous flavor" finds the old text without the user pasting it.
//!
//! The history commits edits in bursts (`card::history::commit_due`), so
//! the card as it is now may be newer than its last version: that
//! difference comes first, as edits not yet in the history.
//!
//! In a set opened from GitHub (a partial clone) a card's old versions
//! may not be downloaded yet: they come in one fetch per card
//! (`History::prefetch`), at most [`VERSIONS`] + 1 of them; offline,
//! that card's versions are left out.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex};

use card::history::{Author, Entry, History};

use super::AgentContext;
use super::review::{FieldChange, field_diff};

/// How many of a card's versions the model sees.
pub const VERSIONS: usize = 12;
/// How many cards' versions go with a request.
const CARDS: usize = 3;
/// A value in a change is cut to this many characters.
const VALUE_CHARS: usize = 400;
/// One card's versions, in characters at most.
const CARD_CHARS: usize = 5000;
/// A card name shorter than this isn't looked for in the message.
const NAME_CHARS: usize = 4;

/// One card's recent changes, newest first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CardVersions {
    /// The card as the agent names it ([`super::prompt::file_name`]).
    pub file: String,
    pub changes: Vec<Change>,
}

/// One version: what it changed against the one before it.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// Seconds since 1970; `None` for edits not yet in the history.
    pub time: Option<i64>,
    pub author: Author,
    /// The card's first version in the history: there is none before it
    /// to compare with.
    pub first: bool,
    pub fields: Vec<FieldChange>,
}

/// The versions of the cards `message` is about in `context` (the open
/// card, then cards referenced with `@`, then cards it names; at most
/// [`CARDS`]); empty when the set has no history. Runs git, so call it
/// off the main thread.
pub fn collect(context: &AgentContext, message: &str) -> Vec<CardVersions> {
    if context.root.as_os_str().is_empty() {
        return Vec::new();
    }
    let cards = cards_about(context, message);
    if cards.is_empty() {
        return Vec::new();
    }
    let Ok(history) = History::open(&context.root) else { return Vec::new() };
    let cards: Vec<(PathBuf, String, String)> = cards
        .into_iter()
        .filter_map(|(path, now)| Some((card::paths::try_rel(&context.root, &path)?, path, now)))
        .map(|(rel, path, now)| (path, rel, now))
        .collect();
    let rels: Vec<String> = cards.iter().map(|(_, rel, _)| rel.clone()).collect();
    let logs = history.file_logs(&rels, VERSIONS + 1);
    // Each card's versions read before, by its log's commits: a version's
    // text never changes.
    let keys: Vec<Option<Key>> = logs
        .iter()
        .zip(&rels)
        .map(|(log, rel)| {
            let log = log.as_ref().ok().filter(|log| !log.is_empty())?;
            let ids: Vec<&str> = log.iter().map(|entry| entry.id.as_str()).collect();
            Some((history.root().to_path_buf(), rel.clone(), ids.join(" ")))
        })
        .collect();
    let cached: Vec<Option<Read>> = keys.iter().map(|key| CACHE.lock().ok()?.get(key.as_ref()?).cloned()).collect();
    // A set opened from GitHub (a partial clone): a card's versions not
    // here come in one fetch; offline, the model goes without them rather
    // than each one trying GitHub in turn.
    let logs: Vec<Vec<Entry>> = logs
        .into_iter()
        .zip(&rels)
        .zip(&cached)
        .map(|((log, rel), cached)| {
            let log = log.unwrap_or_default();
            if cached.is_some() {
                return log;
            }
            let ids: Vec<String> = log.iter().map(|entry| entry.id.clone()).collect();
            if history.prefetch(rel, &ids).is_err() { Vec::new() } else { log }
        })
        .collect();
    let wanted: Vec<(String, String)> = logs
        .iter()
        .zip(&rels)
        .zip(&cached)
        .filter(|(_, cached)| cached.is_none())
        .flat_map(|((log, rel), _)| log.iter().map(|entry| (entry.id.clone(), rel.clone())))
        .collect();
    let mut texts = history
        .files_at(&wanted)
        .into_iter()
        .map(|bytes| bytes.map(|bytes| bytes.map(|bytes| String::from_utf8_lossy(&bytes).into_owned())));
    cards
        .into_iter()
        .zip(logs)
        .zip(cached.into_iter().zip(keys))
        .filter_map(|(((path, _, now), log), (cached, key))| {
            let texts = cached.unwrap_or_else(|| {
                let read: Vec<Result<Option<String>, _>> =
                    log.iter().map(|_| texts.next().unwrap_or(Ok(None))).collect();
                // A version that couldn't be read or fetched (offline: the log
                // left out) is tried again next time.
                let whole = !log.is_empty() && read.iter().all(Result::is_ok);
                let read: Read = read.into_iter().map(|text| text.ok().flatten()).collect::<Vec<_>>().into();
                if let Some(key) = key.filter(|_| whole)
                    && let Ok(mut cache) = CACHE.lock()
                {
                    cache.insert(key, read.clone());
                }
                read
            });
            let changes = versions(&log, &texts, &now);
            (!changes.is_empty()).then(|| CardVersions { file: super::prompt::file_name(&path), changes })
        })
        .collect()
}

/// A card's versions by set, card file and its log's commit ids.
type Key = (PathBuf, String, String);
/// The texts of a log's versions, newest first (`None`: deleted, or not read).
type Read = Arc<[Option<String>]>;
static CACHE: LazyLock<Mutex<HashMap<Key, Read>>> = LazyLock::new(Default::default);

/// The card files `message` is about, with their text now: the open
/// card's as its tab has it, the others' from disk.
fn cards_about(context: &AgentContext, message: &str) -> Vec<(PathBuf, String)> {
    let mut out: Vec<(PathBuf, String)> = Vec::new();
    let mut add = |path: PathBuf, text: Option<String>| {
        if out.len() < CARDS && !out.iter().any(|(seen, _)| *seen == path) {
            let Some(text) = text.or_else(|| std::fs::read_to_string(&path).ok()) else { return };
            out.push((path, text));
        }
    };
    if let Some((path, text)) = &context.active {
        add(path.clone(), Some(text.clone()));
    }
    for attachment in &context.references {
        let path = context.root.join(&attachment.rel);
        if context.cards.iter().any(|(card, _)| *card == path) {
            add(path, None);
        }
    }
    let message = message.to_lowercase();
    for (path, card) in &context.cards {
        let name = card.name.trim().to_lowercase();
        if name.chars().count() >= NAME_CHARS && message.contains(&name) {
            add(path.clone(), None);
        }
    }
    out
}

/// A card's last [`VERSIONS`] changes, newest first, from its `log` (up
/// to [`VERSIONS`] + 1 commits) and its `texts` in them, with `now` (its
/// text now) against its last version first when they differ. Versions
/// that change no field (formatting) are left out.
fn versions(log: &[Entry], texts: &[Option<String>], now: &str) -> Vec<Change> {
    let mut changes = Vec::new();
    if let Some(Some(last)) = texts.first() {
        let fields = field_diff(last, now);
        if !fields.is_empty() {
            changes.push(Change { time: None, author: Author::You, first: false, fields });
        }
    }
    for (ix, entry) in log.iter().enumerate().take(VERSIONS) {
        // A version that deleted the card.
        let Some(text) = &texts[ix] else { continue };
        let change = |first, fields| Change { time: Some(entry.time), author: entry.author, first, fields };
        match texts.get(ix + 1) {
            Some(Some(before)) => {
                let fields = field_diff(before, text);
                if !fields.is_empty() {
                    changes.push(change(false, fields));
                }
            }
            // Made again after a deletion, or its first version.
            Some(None) | None => changes.push(change(true, Vec::new())),
        }
    }
    changes
}

/// The prompt's section of `versions` (`now`: seconds since 1970); empty
/// when there are none. AI prompt: agent-card-history
pub fn prompt_section(versions: &[CardVersions], now: i64) -> String {
    if versions.is_empty() {
        return String::new();
    }
    let mut out = String::from(
        "\n# Earlier versions (the set's history, newest first: when, by whom, and each field the version changed, \
         before → after)\n",
    );
    for card in versions {
        let _ = writeln!(out, "## {}", card.file);
        let start = out.len();
        for (ix, change) in card.changes.iter().enumerate() {
            let line = change_line(change, now);
            if out.len() - start + line.len() > CARD_CHARS {
                let _ = writeln!(out, "- … {} older versions left out", card.changes.len() - ix);
                break;
            }
            out.push_str(&line);
        }
    }
    out
}

fn change_line(change: &Change, now: i64) -> String {
    let when = match change.time {
        None => "now, not yet a version (edits since the last one)".to_string(),
        Some(time) => {
            let by = match change.author {
                Author::Agent => "your change",
                Author::You => "by the user",
            };
            format!("{}, {by}", super::threads::ago(time.max(0) as u64, now.max(0) as u64))
        }
    };
    if change.first {
        return format!("- {when}: its first version in the history\n");
    }
    let fields: Vec<String> = change
        .fields
        .iter()
        .map(|field| format!("{}: {} → {}", field.field, value(&field.before), value(&field.after)))
        .collect();
    format!("- {when}: {}\n", fields.join("; "))
}

/// A value as the model reads it: quoted, newlines as `\n`; "(none)" for
/// a field that wasn't there.
fn value(value: &Option<String>) -> String {
    let Some(text) = value else { return "(none)".into() };
    let mut cut: String = text.chars().take(VALUE_CHARS).collect();
    if cut.len() < text.len() {
        cut.push('…');
    }
    serde_json::to_string(&cut).unwrap_or_default()
}

/// The section for `context`'s cards now, read from the set's history
/// (the AI Prompts page's example).
pub fn section_for(context: &AgentContext, message: &str) -> String {
    prompt_section(&collect(context, message), super::threads::now() as i64)
}

#[cfg(test)]
#[path = "card_history_tests.rs"]
mod tests;
