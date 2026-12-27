//! Who wrote each field of a card as it is now, the user or the agent
//! (`docs/agent.md`, "Who wrote what"), from the card's versions in the
//! set's history: a field's text is the author's of the newest version
//! that changed it (or of the card's first version, when none did since).
//! Edits not yet committed are the user's, as is an Undo (the text it puts
//! back is what the user kept). The model is told which fields the user
//! wrote, for the cards it gets whole, and leaves them alone unless the
//! request is about them; the check-and-repair round too.
//!
//! Read once per card version: the result is kept by the card's newest
//! commit and its text now ([`CACHE`]), so a message about the same cards
//! costs one `git log` of them all ([`of_each`]).

use std::collections::HashMap;
use std::hash::{Hash as _, Hasher as _};
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use card::history::{Author, History};

use super::super::review::field_diff;

/// How many of a card's versions are read; a field unchanged in all of
/// them is the oldest one's.
pub const VERSIONS: usize = 20;

/// The fields worth marking: the card's words and numbers. Their face
/// fields too ("Back: flavor_text").
pub const MARKED: &[&str] = &[
    "name",
    "mana_cost",
    "type_line",
    "rules_text",
    "flavor_text",
    "art_prompt",
    "power",
    "toughness",
    "loyalty",
    "lang",
];

/// Who wrote a card's fields, each list in the card's field order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Authorship {
    pub user: Vec<String>,
    pub agent: Vec<String>,
}

impl Authorship {
    /// Both wrote some of it: only then is it worth a line to the model
    /// (a card the user wrote alone is theirs throughout; one the agent
    /// wrote alone has nothing to protect).
    pub fn is_mixed(&self) -> bool {
        !self.user.is_empty() && !self.agent.is_empty()
    }
}

/// Results by set, card file, its newest commit and the hash of its text.
type Key = (PathBuf, String, String, u64);
static CACHE: LazyLock<Mutex<HashMap<Key, Authorship>>> = LazyLock::new(Default::default);

/// Who wrote the fields of each card file `rel` (relative to the set)
/// whose text is `now`, in their order: `None` for one the history has no
/// version of. Their logs are read together (`History::file_logs`), then
/// the versions not known yet in one go (`History::files_at`).
pub fn of_each(history: &History, cards: &[(String, String)]) -> Vec<Option<Authorship>> {
    let files: Vec<String> = cards.iter().map(|(rel, _)| rel.clone()).collect();
    let logs = history.file_logs(&files, VERSIONS);
    let mut found: Vec<Option<Authorship>> = vec![None; cards.len()];
    // The cards not in the cache: their index, log and key.
    let mut todo = Vec::new();
    for (ix, ((rel, now), log)) in cards.iter().zip(logs).enumerate() {
        let Some(newest) = log.ok().filter(|log| !log.is_empty()) else { continue };
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        now.hash(&mut hasher);
        let key = (history.root().to_path_buf(), rel.clone(), newest[0].id.clone(), hasher.finish());
        match CACHE.lock().ok().and_then(|cache| cache.get(&key).cloned()) {
            Some(cached) => found[ix] = Some(cached),
            None => todo.push((ix, newest, key)),
        }
    }
    let wanted: Vec<(String, String)> =
        todo.iter().flat_map(|(ix, log, _)| log.iter().map(|entry| (entry.id.clone(), cards[*ix].0.clone()))).collect();
    let mut texts = history
        .files_at(&wanted)
        .into_iter()
        .map(|bytes| bytes.ok().flatten().map(|b| String::from_utf8_lossy(&b).into_owned()));
    for (ix, log, key) in todo {
        let texts: Vec<Option<String>> = log.iter().map(|_| texts.next().flatten()).collect();
        let mut versions: Vec<(Author, Option<String>)> = Vec::new();
        let mut at = 0;
        while at < log.len() {
            // An Undo and the Redo after it leave the text as whoever
            // wrote it did: neither is a version of anyone's.
            let undone = log.get(at + 1).is_some_and(|undo| undo.message.starts_with("Undo Agent"));
            if undone && log[at].message.starts_with("Redo Agent") && texts.get(at + 2) == Some(&texts[at]) {
                at += 2;
                continue;
            }
            versions.push((log[at].author, texts[at].clone()));
            at += 1;
        }
        let authorship = from_versions(&cards[ix].1, &versions);
        if let Ok(mut cache) = CACHE.lock() {
            cache.insert(key, authorship.clone());
        }
        found[ix] = Some(authorship);
    }
    found
}

/// [`of_each`] of one card from its versions, newest first (`None`: a version that
/// deleted it), with an Undo counted as the user's.
pub fn from_versions(now: &str, versions: &[(Author, Option<String>)]) -> Authorship {
    // Each version's changed fields, newest first: the edits not yet
    // committed, then each version against the one before it.
    let mut changes: Vec<(Author, Option<Vec<String>>)> = Vec::new();
    if let Some((_, Some(last))) = versions.first() {
        let fields: Vec<String> = field_diff(last, now).into_iter().map(|field| field.field).collect();
        if !fields.is_empty() {
            changes.push((Author::You, Some(fields)));
        }
    }
    for (ix, (author, text)) in versions.iter().enumerate() {
        let Some(text) = text else { break };
        match versions.get(ix + 1) {
            Some((_, Some(before))) => {
                let fields = field_diff(before, text).into_iter().map(|field| field.field).collect();
                changes.push((*author, Some(fields)));
            }
            // The card's first version (or made again after a deletion):
            // every field is its author's.
            Some((_, None)) => {
                changes.push((*author, None));
                break;
            }
            // The oldest read: maybe its first version, maybe not; its
            // fields are its author's either way, as far as can be told.
            None => changes.push((*author, None)),
        }
    }
    let mut out = Authorship::default();
    for field in fields_of(now) {
        let author = changes
            .iter()
            .find(|(_, fields)| fields.as_ref().is_none_or(|fields| fields.contains(&field)))
            .map_or(Author::You, |(author, _)| *author);
        match author {
            Author::You => out.user.push(field),
            Author::Agent => out.agent.push(field),
        }
    }
    out
}

/// The card's [`MARKED`] fields that have a value, as [`field_diff`]
/// names them ("Back: flavor_text" for a later face's).
fn fields_of(text: &str) -> Vec<String> {
    let empty = "";
    field_diff(empty, text)
        .into_iter()
        .map(|field| field.field)
        .filter(|field| {
            let bare = field.rsplit(": ").next().unwrap_or(field);
            MARKED.contains(&bare)
        })
        .collect()
}

/// The line the model reads under a card, when the user wrote some of its
/// fields and the agent others. AI prompt: agent-authorship
pub fn line(user: &[String]) -> String {
    format!(
        "Written by the user (keep their text unless the request asks to change these fields): {}\n",
        user.join(", ")
    )
}
