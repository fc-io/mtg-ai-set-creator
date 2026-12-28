//! Decks, and folders of them, brought back from the library's
//! archive (`restore_deck`): what a request that is about them lists, the
//! one an action means, and the question when several fit.

use std::fmt::Write as _;

use anyhow::{Context as _, bail};
use card::archive::Entry;
use card::decks::{base_of, dir_of};
use card::play::{Library, PlayChange, deleted_folder, key_of_rel, split_key};
use serde_json::{Value, json};

use super::desk::{Desk, change, list, text_of};
use super::{PlayContext, placing};
use crate::agent::archived::mentions_archive;

/// The most of them a request lists.
const LISTED: usize = 40;
/// The most the question which one names.
const ASKED: usize = 10;

/// What an archived deck is called, or the folder of them.
fn name_of(entry: &Entry) -> String {
    match deleted_folder(entry) {
        Some(folder) => base_of(split_key(&folder).map_or("", |(_, dir)| dir)).to_owned(),
        None => entry.card.clone().unwrap_or_else(|| entry.file_name().trim_end_matches(".toml").to_owned()),
    }
}

/// The collection's folder it was in, and the folder of its decks.
fn was_in(entry: &Entry) -> (String, String) {
    let key = deleted_folder(entry).or_else(|| key_of_rel(&entry.original)).unwrap_or_default();
    let (folder, stem) = split_key(&key).unwrap_or_default();
    (folder.to_owned(), dir_of(stem).to_owned())
}

/// "Aggro in Modern".
fn place(entry: &Entry, play: &PlayContext) -> String {
    let (folder, dir) = was_in(entry);
    match folder.is_empty() {
        true => "the old decks".to_owned(),
        false => play.place_name(&card::play::deck_key(&folder, &dir)),
    }
}

/// When it was archived, on the person's clock: "Dec 28, 2026", with the
/// time when `timed`.
fn archived_at(entry: &Entry, timed: bool) -> String {
    let at = chrono::DateTime::from_timestamp(entry.deleted_at, 0).unwrap_or_default().with_timezone(&chrono::Local);
    at.format(if timed { "%b %-d, %Y at %H:%M" } else { "%b %-d, %Y" }).to_string()
}

/// Which of several decks of one name a person means, as the chat's last
/// answer asked it: what they say next ("the first", "the one from Cube") is
/// the answer to it.
#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    /// What they are called.
    pub name: String,
    /// The question and the decks it numbers.
    pub text: String,
    /// When it was asked: what is archived since isn't among them.
    pub at: i64,
}

impl Question {
    /// The question `text`, an answer of `at`, ends with, if it asks one.
    pub fn in_answer(text: &str, at: i64) -> Option<Question> {
        let from = text.rfind("The archive has ")?;
        let text = &text[from..];
        let (first, _) = text.split_once('\n')?;
        let name = first.strip_suffix(". Which one?")?.split_once(" called ")?.1;
        Some(Question { name: name.to_owned(), text: text.trim_end().to_owned(), at })
    }

    /// For a request: what the player may be answering.
    pub fn facts(&self) -> String {
        format!(
            "\n# The app's last question, which the player may be answering now\n{}\nGive restore_deck with this name \
             and the \"number\" of the one they mean.\n",
            self.text
        )
    }
}

/// The archived decks for a request whose message is about them, the ones it
/// names first; empty for any other.
pub fn facts(play: &PlayContext, message: &str) -> String {
    if !mentions_archive(message) {
        return String::new();
    }
    let mut entries = Library::at(&play.root).deleted_decks();
    if entries.is_empty() {
        return "\n# The archive has no decks.\n".into();
    }
    let lower = message.to_lowercase();
    entries.sort_by_key(|entry| !lower.contains(&name_of(entry).to_lowercase()));
    let mut out = format!(
        "\n# Decks in the archive ({}), which restore_deck brings back: name | was in | archived\n",
        entries.len()
    );
    for entry in entries.iter().take(LISTED) {
        let what = if deleted_folder(entry).is_some() { " (a folder)" } else { "" };
        let _ = writeln!(out, "{}{what} | {} | {}", name_of(entry), place(entry, play), archived_at(entry, true));
    }
    if entries.len() > LISTED {
        let _ = writeln!(out, "... and {} more", entries.len() - LISTED);
    }
    out
}

/// The question which of `found`, all called `name`, is meant: each by where
/// it was and when it was archived, with the time where the day doesn't tell.
fn which(found: &[Entry], name: &str, play: &PlayContext) -> String {
    let folders = found.iter().filter(|entry| deleted_folder(entry).is_some()).count();
    let what = match folders {
        0 => "decks",
        n if n == found.len() => "folders",
        _ => "decks and folders",
    };
    let mut said = format!("The archive has {} {what} called {name}. Which one?", found.len());
    for (n, entry) in found.iter().take(ASKED).enumerate() {
        let day = archived_at(entry, false);
        let timed = found.iter().filter(|other| archived_at(other, false) == day).count() > 1;
        let folder = if folders > 0 && deleted_folder(entry).is_some() { "the folder " } else { "" };
        let _ =
            write!(said, "\n{}. {folder}from {}, archived {}", n + 1, place(entry, play), archived_at(entry, timed));
    }
    if found.len() > ASKED {
        let _ = write!(said, "\n\nAnd {} older.", found.len() - ASKED);
    }
    said
}

impl Desk<'_> {
    pub(super) fn restore_deck(&mut self, action: &Value) -> anyhow::Result<()> {
        let asked = |key: &str| text_of(action, key);
        let name = asked("name").or_else(|| asked("deck")).or_else(|| asked("folder"));
        let name = name.context("no deck named to restore")?.to_owned();
        let mut found = self.library.deleted_decks();
        let names: Vec<String> = found.iter().map(name_of).collect();
        let own = card::decks::without_ending(&name).to_lowercase();
        // "Aggro/Burn" too, as the library's lists have it.
        let (dir, base) = (dir_of(&own).to_owned(), base_of(&own).to_owned());
        found.retain(|entry| {
            let called = name_of(entry).to_lowercase();
            called == own || (!dir.is_empty() && called == base && was_in(entry).1.to_lowercase() == dir)
        });
        let number = action.get("number").filter(|number| !number.is_null());
        if let Some(number) = number {
            // As the question numbered them, whatever was archived since.
            if let Some(question) = self.context.question.as_ref().filter(|asked| asked.name.to_lowercase() == own) {
                found.retain(|entry| entry.deleted_at <= question.at);
            }
            let n = number.as_u64().or_else(|| number.as_str()?.trim().parse().ok());
            let at = n.and_then(|n| usize::try_from(n).ok()?.checked_sub(1)).filter(|at| *at < found.len());
            let count = crate::ui::count(found.len(), "deck", "decks");
            let at =
                at.with_context(|| format!("there is no number {number}: the archive has {count} called {name}"))?;
            found = vec![found.swap_remove(at)];
        }
        if let Some(asked) = asked("collection") {
            // One deleted since goes by its folder.
            let folder = self.collection(Some(asked)).map(|at| self.collections[at].folder.clone());
            let folder = folder.unwrap_or_else(|_| asked.to_owned()).to_lowercase();
            found.retain(|entry| was_in(entry).0.to_lowercase() == folder);
        }
        if let Some(folder) = asked("folder").filter(|folder| *folder != name) {
            found.retain(|entry| was_in(entry).1.eq_ignore_ascii_case(folder.trim_matches('/')));
        }
        // Not one the answer brings back already.
        found.retain(|entry| {
            let same = |id: &str| id == entry.id;
            !self.steps.iter().any(|step| matches!(&step.change, PlayChange::RestoreDeck { id } if same(id)))
        });
        match found.as_slice() {
            [] if names.is_empty() => bail!("the archive has no decks"),
            [] => {
                let mut names: Vec<&str> = names.iter().map(String::as_str).collect();
                names.sort_unstable();
                names.dedup();
                bail!("the archive has no such deck {name} (it has: {})", list(&names))
            }
            [entry] => {
                let (title, place) = (name_of(entry), place(entry, self.context));
                let line = change("•", None, Some(format!("Back from the archive, to {place}")));
                let file = if deleted_folder(entry).is_some() { String::new() } else { entry.original.clone() };
                let step = PlayChange::RestoreDeck { id: entry.id.clone() };
                self.step(step, &title, file, vec![line]);
            }
            several => self.said.push(which(several, &name_of(&several[0]), self.context)),
        }
        Ok(())
    }
}

/// For the stub: the answer to the app's question which deck is meant: "the
/// first", "the one from Cube", "den andra", "2".
pub fn answered(play: &PlayContext, message: &str) -> Option<Value> {
    let question = play.question.as_ref()?;
    let small = [
        "the",
        "one",
        "ones",
        "number",
        "no",
        "deck",
        "in",
        "from",
        "of",
        "please",
        "restore",
        "take",
        "den",
        "det",
        "leken",
        "nummer",
        "nr",
        "från",
        "i",
        "ur",
        "ta",
        "återställ",
        "tack",
        "that",
        "was",
        "som",
        "var",
    ];
    let bare = |word: &&str| word.trim_matches(['.', ',', '!', '#', ')', ' ']).to_owned();
    let words: Vec<String> = message.split_whitespace().map(|word| bare(&word)).collect();
    let said: Vec<&str> = words
        .iter()
        .map(String::as_str)
        .filter(|word| !word.is_empty() && !small.contains(&word.to_lowercase().as_str()))
        .collect();
    let said = said.join(" ");
    let named = |key: &str, value: Value| Some(json!({"type": "restore_deck", "name": question.name, key: value}));
    let count = question.text.lines().skip(1).filter(|line| line.contains("from ")).count();
    match said.to_lowercase().as_str() {
        "" => None,
        "last" | "oldest" | "sista" | "äldsta" => named("number", json!(count)),
        "newest" | "latest" | "nyaste" | "senaste" => named("number", json!(1)),
        word if placing::number(word).is_some() => named("number", json!(placing::number(word)? + 1)),
        _ if play.has_collection(&said) => named("collection", json!(said)),
        // A folder it was in, or a collection deleted since.
        word if question.text.to_lowercase().contains(&format!("from {word} in ")) => named("folder", json!(said)),
        word if question.text.to_lowercase().contains(&format!("from {word},")) => named("collection", json!(said)),
        _ => None,
    }
}

/// For the stub: "restore Burn", "restore the deck Burn from Modern",
/// "återställ Burn från arkivet".
pub fn request(message: &str) -> Option<Value> {
    let message = message.trim_end_matches(['.', '?', '!', ' ']);
    let starts = ["restore ", "bring back ", "återställ ", "ta tillbaka ", "hämta tillbaka "];
    let rest = starts.iter().find_map(|start| {
        let head = message.get(..start.len())?;
        (head.to_lowercase() == **start).then(|| message[start.len()..].trim())
    })?;
    let mut rest = rest.to_owned();
    for archive in [" from the archive", " från arkivet", " ur arkivet"] {
        if let Some(at) = rest.to_lowercase().rfind(archive) {
            rest.replace_range(at..at + archive.len(), "");
        }
    }
    let split = [" from ", " från "].iter().find_map(|between| rest.rsplit_once(between));
    let (name, collection) = split.map_or((rest.as_str(), None), |(name, from)| (name, Some(from.trim())));
    let small = ["the", "deck", "leken", "folder", "mappen", "my", "min", "deleted"];
    let name: Vec<&str> =
        name.split_whitespace().skip_while(|word| small.contains(&word.to_lowercase().as_str())).collect();
    let name = name.join(" ");
    if name.is_empty() {
        return None;
    }
    Some(json!({"type": "restore_deck", "name": name, "collection": collection}))
}

#[cfg(test)]
#[path = "deleted_tests.rs"]
mod tests;
