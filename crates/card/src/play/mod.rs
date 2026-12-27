//! The Play library: constructed decks and constructed games that belong
//! to no set, in a folder of their own (the app keeps it in its data
//! directory), with a history as a set has. Limited play stays with its
//! set (`<set>/drafts/`, `<set>/games/`); [`commit_set_files`] records
//! those files when no editor has the set open.
//!
//! The layout, all of it made by [`Library::open`]:
//!
//! - `formats/<folder>/format.toml`: a constructed format, its name and
//!   the sets its cards come from ([`Format`]);
//! - `formats/<folder>/decks/<stem>.toml`: its decks ([`crate::decks`]),
//!   naming cards by set code (`4 SWE:shock`), in folders of any depth
//!   (`decks/Aggro/Burn.toml`);
//! - `games/<id>.json`: constructed games ([`crate::game::store`]);
//! - `sets.toml`: the sets Play Mode knows, by code, and its choices
//!   ([`Sets`]);
//! - `.mtg/`: the history ([`crate::history`]) and deleted decks
//!   ([`crate::archive`], `.mtg/archive/`).
//!
//! A library from before formats had its decks in `decks/<stem>.toml`
//! and one shared pool; opening it moves them into a format
//! ([`Library::migrate_constructed`]).
//!
//! Nothing else is written there. Every function works on the library a
//! [`Library`] was opened at: nothing here knows where the app keeps it.
//!
//! Changes are committed explicitly: [`Library::commit`] records what
//! changed (the UI debounces it, as the editor does with
//! `history::commit_due`), and each deck action that is one step
//! (rename, duplicate, delete, restore, a new game) commits itself with a
//! message a person can read ("Delete deck Burn"). Every commit goes
//! through [`History::commit_files`]. When an action's own commit fails
//! (another app's git holds the index, git is missing), the action still
//! stands: its files stay pending ([`Library::pending`]) and the next
//! [`Library::commit`] records them. Only [`Library::commit`] itself
//! reports a failed commit, so the UI can say so.

mod decks;
mod edits;
mod files;
mod folders;
mod formats;
mod games;
mod merge;
mod migrate;
mod pool;
mod set_files;
mod sets;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Context as _, Result};

use crate::attribution::AgentMark;
use crate::history::History;

pub use crate::game::store::{BrokenFile, GamesReport};
pub use decks::{DeckSave, DeckSummary};
pub use edits::{DeckOp, Done, Halted, PlayChange, apply_ops, sets_rename, slot_of};
pub use folders::{
    Moved, Restored, folder_key_of_rel, folder_of, folder_rel, is_deck_entry, is_folder_name, is_in, name_in_folder,
    rekey,
};
pub use formats::{
    FORMAT_FILE, FORMATS_DIR, Format, Formats, Illegal, auto_name, deck_key, deck_rel, deck_stem_for, folder_for,
    format_of_rel, key_of_path, key_of_rel, legality, split_key,
};
pub use games::{ConstructedSeat, merge_keywords};
pub use migrate::Migrated;
pub use pool::{Pool, PoolCard, PoolStamp};
pub use set_files::{SetCommit, commit_set_files, is_play_file};
pub use sets::{Candidate, KnownSet, Registered, SETS_FILE, Sets, Suggestion};

/// One commit at a time in this process: the UI may commit from several
/// background tasks, and git refuses a second writer of the same index.
pub(crate) static COMMITS: Mutex<()> = Mutex::new(());

fn commit_lock() -> std::sync::MutexGuard<'static, ()> {
    COMMITS.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A Play library on disk ([`Library::open`]). Cheap to clone: only its
/// folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Library {
    root: PathBuf,
}

impl Library {
    /// The library at `root`, made if it isn't there: its folders, an
    /// empty `sets.toml`, and its history with a first commit. Decks from
    /// before formats move into one ([`Self::migrate_constructed`]).
    pub fn open(root: &Path) -> Result<Library> {
        for dir in [root.to_path_buf(), root.join(FORMATS_DIR), root.join(crate::game::store::DIR)] {
            std::fs::create_dir_all(&dir).with_context(|| format!("Can't make {}", dir.display()))?;
        }
        let library = Library { root: root.to_path_buf() };
        let sets = root.join(SETS_FILE);
        let new = sets.symlink_metadata().is_err();
        if new {
            crate::project::atomic_write(&sets, &Sets::default().to_toml())
                .with_context(|| format!("Can't write {}", sets.display()))?;
        }
        let empty = || library.history().and_then(|history| history.log(0, 1)).is_ok_and(|log| log.is_empty());
        if new || empty() {
            library.record("Create the Play library", &[SETS_FILE.to_owned()]);
        }
        if let Err(err) = library.migrate_constructed() {
            eprintln!("mtg-ai-set-creator: Play library: moving the decks into a format: {err:#}");
        }
        Ok(library)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The library's history, `.mtg/history.git` ([`History::open`]), for
    /// listing versions; commit through [`Self::commit`].
    pub fn history(&self) -> Result<History> {
        History::open(&self.root).context("No history for the Play library")
    }

    /// The library's files that changed since the last commit, relative
    /// to it: decks, games, formats' `format.toml` and `sets.toml`,
    /// nothing else.
    pub fn pending(&self) -> Result<Vec<String>> {
        Ok(self.history()?.changed_files()?.into_iter().filter(|file| self.is_library_file(file)).collect())
    }

    /// Commits every pending change ([`Self::pending`]), with `message` or
    /// one made from the files ("Save deck Burn", "Record game …"); the
    /// commit's id, or `None` when nothing changed. Call it once edits
    /// settle (`history::commit_due`) and when Play Mode closes.
    pub fn commit(&self, message: Option<&str>) -> Result<Option<String>> {
        self.commit_as(message, None)
    }

    /// [`Self::commit`], an agent's change when `agent` says who asked and
    /// which AI ([`History::commit_as`]).
    pub fn commit_as(&self, message: Option<&str>, agent: Option<&AgentMark>) -> Result<Option<String>> {
        let files = self.pending()?;
        if files.is_empty() {
            return Ok(None);
        }
        let message = message.map(str::to_owned).unwrap_or_else(|| self.describe(&files));
        self.commit_only(&message, &files, agent)
    }

    /// Commits `files` (relative to the library) alone, other changes left
    /// for the next commit. A file made and gone again since the last
    /// commit is in no version, so there is nothing to record of it (and
    /// git refuses a name that matches nothing).
    fn commit_only(&self, message: &str, files: &[String], agent: Option<&AgentMark>) -> Result<Option<String>> {
        let _one = commit_lock();
        let history = self.history()?;
        let changed = history.changed_files()?;
        let files: Vec<String> = files.iter().filter(|file| changed.contains(file)).cloned().collect();
        if files.is_empty() {
            return Ok(None);
        }
        history.commit_files_as(message, &files, agent)
    }

    /// An action's own commit ([`Self::commit_only`]). Failing doesn't
    /// undo or fail the action: its files stay pending for the next
    /// [`Self::commit`].
    fn record(&self, message: &str, files: &[String]) {
        if let Err(err) = self.commit_only(message, files, None) {
            eprintln!("mtg-ai-set-creator: Play library history ({message}): {err:#}");
        }
    }

    fn is_library_file(&self, rel: &str) -> bool {
        rel == SETS_FILE
            || format_of_rel(rel).is_some()
            || key_of_rel(rel).is_some()
            || rel
                .strip_prefix("games/")
                .and_then(|name| name.strip_suffix(".json"))
                .is_some_and(|id| !id.is_empty() && id.bytes().all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c)))
    }

    /// A commit message for changes to the library's `files`.
    fn describe(&self, files: &[String]) -> String {
        let mut parts: Vec<String> = Vec::new();
        for file in files {
            let exists = self.root.join(file).is_file();
            let part = if file == SETS_FILE {
                "Change the sets".to_owned()
            } else if let Some(folder) = format_of_rel(file) {
                match exists {
                    true => {
                        format!("Change format {}", self.format(folder).map_or_else(|_| folder.to_owned(), |f| f.name))
                    }
                    false => format!("Delete format {folder}"),
                }
            } else if let Some(key) = key_of_rel(file) {
                match exists {
                    true => format!("Save deck {}", self.deck_name(&key)),
                    false => format!("Delete deck {}", crate::decks::base_of(&key)),
                }
            } else {
                let id = file.trim_start_matches("games/").trim_end_matches(".json");
                if exists { format!("Record game {id}") } else { format!("Delete game {id}") }
            };
            if !parts.contains(&part) {
                parts.push(part);
            }
        }
        match parts.len() {
            0 => "Change the Play library".to_owned(),
            1..=3 => {
                let rest = parts[1..].iter().map(|part| lower_first(part));
                std::iter::once(parts[0].clone()).chain(rest).collect::<Vec<_>>().join(", ")
            }
            n => format!("Change {n} files of the Play library"),
        }
    }
}

fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|first| first.to_lowercase().chain(chars).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests;
