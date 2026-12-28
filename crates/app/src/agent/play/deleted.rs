//! Deleted decks, and folders of them, brought back from the library's
//! archive (`restore_deck`): what a request that is about them lists, the
//! one an action means, and the question when several fit.

use std::fmt::Write as _;
use std::path::Path;

use anyhow::{bail, ensure};
use card::archive::{Entry, utc_date};
use card::decks::{base_of, dir_of};
use card::play::{Library, PlayChange, deleted_folder, key_of_rel, split_key};
use serde_json::{Value, json};

use super::PlayContext;
use super::desk::{Desk, change, list, text_of};
use crate::agent::archived::mentions_archive;

/// The most of them a request lists.
const LISTED: usize = 40;
/// The most the question which one names.
const ASKED: usize = 10;

/// What a deleted deck is called, or the folder of them.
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

/// The deleted decks for a request whose message is about them, the ones it
/// names first; empty for any other.
pub fn facts(root: &Path, message: &str) -> String {
    if !mentions_archive(message) {
        return String::new();
    }
    let mut entries = Library::at(root).deleted_decks();
    if entries.is_empty() {
        return "\n# The archive has no deleted decks.\n".into();
    }
    let lower = message.to_lowercase();
    entries.sort_by_key(|entry| !lower.contains(&name_of(entry).to_lowercase()));
    let mut out = format!(
        "\n# Deleted decks in the archive ({}), for restore_deck: id | name | was in | deleted (UTC)\n",
        entries.len()
    );
    for entry in entries.iter().take(LISTED) {
        let (folder, dir) = was_in(entry);
        let what = if deleted_folder(entry).is_some() { " (a folder)" } else { "" };
        let place = if dir.is_empty() { folder } else { format!("{folder}/{dir}") };
        let _ = writeln!(out, "{} | {}{what} | {place} | {}", entry.id, name_of(entry), utc_date(entry.deleted_at));
    }
    if entries.len() > LISTED {
        let _ = writeln!(out, "... and {} more", entries.len() - LISTED);
    }
    out
}

impl Desk<'_> {
    pub(super) fn restore_deck(&mut self, action: &Value) -> anyhow::Result<()> {
        let id = text_of(action, "id");
        let name = text_of(action, "name").or_else(|| text_of(action, "deck")).or_else(|| text_of(action, "folder"));
        ensure!(id.is_some() || name.is_some(), "no deck named to restore");
        let mut found = self.library.deleted_decks();
        // Not one the answer brings back already.
        found.retain(|entry| {
            let same = |id: &str| id == entry.id;
            !self.steps.iter().any(|step| matches!(&step.change, PlayChange::RestoreDeck { id } if same(id)))
        });
        let names: Vec<String> = found.iter().map(name_of).collect();
        let shown = name.or(id).unwrap_or_default().to_owned();
        if let Some(id) = id {
            found.retain(|entry| entry.id == id);
        } else if let Some(name) = name {
            let name = card::decks::without_ending(name).to_lowercase();
            // "Aggro/Burn" too, as the library's lists have it.
            let (dir, own) = (dir_of(&name).to_owned(), base_of(&name).to_owned());
            found.retain(|entry| {
                let called = name_of(entry).to_lowercase();
                called == name || (!dir.is_empty() && called == own && was_in(entry).1.to_lowercase() == dir)
            });
        }
        if let Some(asked) = text_of(action, "collection") {
            // One deleted since goes by its folder.
            let folder = self.collection(Some(asked)).map(|at| self.collections[at].folder.clone());
            let folder = folder.unwrap_or_else(|_| asked.to_owned()).to_lowercase();
            found.retain(|entry| was_in(entry).0.to_lowercase() == folder);
        }
        match found.as_slice() {
            [] if names.is_empty() => bail!("the archive has no deleted decks"),
            [] => {
                let mut names: Vec<&str> = names.iter().map(String::as_str).collect();
                names.dedup();
                bail!("no deleted deck {shown} in the archive (it has: {})", list(&names))
            }
            [entry] => {
                let (title, place) = (name_of(entry), place(entry, self.context));
                let line = change("•", None, Some(format!("Back from the archive, to {place}")));
                let file = if deleted_folder(entry).is_some() { String::new() } else { entry.original.clone() };
                let step = PlayChange::RestoreDeck { id: entry.id.clone() };
                self.step(step, &title, file, vec![line]);
            }
            several => {
                let mut said = format!("The archive has {} called {shown}. Which one?", several.len());
                for entry in several.iter().take(ASKED) {
                    let (place, date) = (place(entry, self.context), utc_date(entry.deleted_at));
                    let _ = write!(said, "\n- from {place}, deleted {date} ({})", entry.id);
                }
                if several.len() > ASKED {
                    let _ = write!(said, "\n- and {} older", several.len() - ASKED);
                }
                self.said.push(said);
            }
        }
        Ok(())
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
    // An entry's id, as the question gives it.
    let is_id = name.len() > 15 && name.bytes().all(|c| c.is_ascii_digit() || c == b'-');
    Some(match is_id {
        true => json!({"type": "restore_deck", "id": name}),
        false => json!({"type": "restore_deck", "name": name, "collection": collection}),
    })
}

#[cfg(test)]
#[path = "deleted_tests.rs"]
mod tests;
