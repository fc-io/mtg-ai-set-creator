//! The Play library: constructed decks and constructed games that belong
//! to no set, in a folder of their own (the app keeps it in its data
//! directory), with a history as a set has. Limited play stays with its
//! set (`<set>/drafts/`, `<set>/games/`); [`commit_set_files`] records
//! those files when no editor has the set open.
//!
//! The layout, all of it made by [`Library::open`]:
//!
//! - `collections/<folder>/format.toml`: a constructed collection, its name and
//!   the sets its cards come from ([`Collection`]);
//! - `collections/<folder>/decks/<stem>.toml`: its decks ([`crate::decks`]),
//!   naming cards by set code (`4 SWE:shock`), in folders of any depth
//!   (`decks/Aggro/Burn.toml`);
//! - `collections/<folder>/reviews/<deck>/<comment>.md`: a deck's review
//!   thread ([`crate::reviews`]);
//! - `games/<id>.json`: constructed games ([`crate::game::store`]);
//! - `sets.toml`: the sets Play Mode knows, by code, and its choices
//!   ([`Sets`]);
//! - `.mtg/`: the history ([`crate::history`]) of `sets.toml` and the
//!   games, deleted decks ([`crate::archive`], `.mtg/archive/`) and
//!   deleted collections' folders.
//!
//! Each collection has a repository of its own in its folder ([`repos`]); a
//! library from before that is moved to it as it is opened ([`carry`]).
//!
//! A library from before collections had its decks in `decks/<stem>.toml`
//! and one shared pool; opening it moves them into a collection
//! ([`Library::migrate_constructed`]).
//!
//! Nothing else is written there. Every function works on the library a
//! [`Library`] was opened at: nothing here knows where the app keeps it.
//!
//! Changes are committed explicitly: [`Library::commit`] records what
//! changed (the UI debounces it, as the editor does with
//! `history::commit_due`), and each deck action that is one step
//! (rename, duplicate, delete, restore, a new game) commits itself with a
//! message a person can read ("Delete deck Burn"), in the repository of
//! each file: its collection's, or the library's. Every commit goes
//! through [`History::commit_files`]. When an action's own commit fails
//! (another app's git holds the index, git is missing), the action still
//! stands: its files stay pending ([`Library::pending`]) and the next
//! [`Library::commit`] records them. Only [`Library::commit`] itself
//! reports a failed commit, so the UI can say so.

mod active;
mod carry;
mod collections;
mod compatibility;
pub mod custom;
mod decks;
mod edits;
mod files;
mod folders;
mod format;
pub use active::ACTIVE_GAMES;
mod games;
mod layout;
mod merge;
mod migrate;
mod moved;
pub mod official;
mod pool;
mod repos;
mod reviews;
mod set_files;
mod sets;
mod share;
mod steps;
mod transfer;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Context as _, Result};

use crate::attribution::AgentMark;
use crate::history::History;

pub use crate::game::store::{BrokenFile, GamesReport};
pub use collections::{
    COLLECTION_FILE, COLLECTIONS_DIR, Collection, Collections, auto_name, collection_of_rel, deck_key, deck_rel,
    deck_stem_for, folder_for, format_of_rel, key_of_path, key_of_rel, plain_name, split_key,
};
pub use decks::{DeckSave, DeckSummary};
pub use edits::{DeckOp, Done, Halted, Laying, PlaceCards, PlayChange, apply_ops, sets_rename, slot_of};
pub use folders::{
    Moved, Restored, folder_key_of_rel, folder_of, folder_rel, is_deck_entry, is_folder_name, is_in, name_in_folder,
    rekey,
};
pub use format::{Allowed, FORMAT_FILE, Format, Illegal, SetChoice, legality};
pub use games::{ConstructedSeat, merge_keywords};
pub use migrate::Migrated;
pub use pool::{Pool, PoolCard, PoolCards};
pub(crate) use pool::{Piece, each as pool_each, free_away};
pub use repos::{Busy, busy, place};
pub use reviews::{deck_of_comment, thread_folder};
pub use set_files::{SetCommit, commit_set_files, is_play_file};
pub use sets::{Candidate, KnownSet, Registered, SETS_FILE, Sets, Suggestion};
pub use steps::{Names, deleted_folder};
pub use transfer::{How, Transferred};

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
    /// Whose steps it records ([`Library::marked`]).
    mark: Option<AgentMark>,
}

impl Library {
    /// The library at `root`, made if it isn't there: its folders, an
    /// empty `sets.toml`, and its history with a first commit. Decks from
    /// before collections move into one ([`Self::migrate_constructed`]).
    ///
    /// Its root is resolved ([`crate::platform::canonical_or_same`]), however
    /// `root` spells it (a symbolic link, Windows' short names and `\\?\`):
    /// the paths of its files are compared with the editor's and the
    /// watcher's, which are resolved too.
    pub fn open(root: &Path) -> Result<Library> {
        std::fs::create_dir_all(root).with_context(|| format!("Can't make {}", root.display()))?;
        let root = &crate::platform::canonical_or_same(root);
        for dir in [root.join(COLLECTIONS_DIR), root.join(crate::game::store::DIR)] {
            std::fs::create_dir_all(&dir).with_context(|| format!("Can't make {}", dir.display()))?;
        }
        let library = Library { root: root.to_path_buf(), mark: None };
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
        if let Err(err) = library.move_folders() {
            eprintln!("mtg-ai-set-creator: Play library: moving formats/ to {COLLECTIONS_DIR}/: {err:#}");
        }
        if let Err(err) = library.migrate_constructed() {
            eprintln!("mtg-ai-set-creator: Play library: moving the decks into a collection: {err:#}");
        }
        library.separate_collections_or_say();
        library.give_files();
        Ok(library)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The library's own history, `.mtg/history.git` ([`History::open`]):
    /// of `sets.toml` and the games. A collection's is
    /// [`Self::collection_history`]; commit through [`Self::commit`].
    pub fn history(&self) -> Result<History> {
        History::open(&self.root).context("No history for the Play library")
    }

    /// [`Self::separate_collections`], tried again at the next opening when it
    /// can't be done now.
    fn separate_collections_or_say(&self) {
        if let Err(err) = self.separate_collections() {
            eprintln!("mtg-ai-set-creator: Play library: a history for each collection: {err:#}");
        }
    }

    /// The library's files that changed since the last commit of their
    /// repository, relative to the library: `sets.toml`, games and what is
    /// in the collections' folders.
    pub fn pending(&self) -> Result<Vec<String>> {
        let mut files = self.own_pending()?;
        for folder in self.collection_folders() {
            let changed = self.collection_pending(&folder)?;
            files.extend(changed.into_iter().map(|file| format!("{COLLECTIONS_DIR}/{folder}/{file}")));
        }
        Ok(files)
    }

    /// [`Self::pending`] of no collection.
    fn own_pending(&self) -> Result<Vec<String>> {
        Ok(self.history()?.changed_files()?.into_iter().filter(|file| self.is_own_file(file)).collect())
    }

    /// Commits every pending change ([`Self::pending`]), each repository's
    /// with `message` or one made from its files ("Save deck Burn", "Record
    /// game …"); a commit's id, or `None` when nothing changed. Call it once
    /// edits settle (`history::commit_due`) and when Play Mode closes.
    pub fn commit(&self, message: Option<&str>) -> Result<Option<String>> {
        self.commit_as(message, None)
    }

    /// [`Self::commit`], an agent's change when `agent` says who asked and
    /// which AI ([`History::commit_as`]).
    pub fn commit_as(&self, message: Option<&str>, agent: Option<&AgentMark>) -> Result<Option<String>> {
        // Every repository, whatever another's says; then what went wrong.
        let own = self.own_pending().and_then(|files| {
            if files.is_empty() {
                return Ok(None);
            }
            let message = message.map(str::to_owned).unwrap_or_else(|| self.describe(&files));
            self.commit_own(&message, &files, agent)
        });
        let mut results = vec![own];
        for folder in self.collection_folders() {
            results.push(self.commit_collection(&folder, None, message, agent));
        }
        let mut id = None;
        for result in results {
            id = result?.or(id);
        }
        Ok(id)
    }

    /// Commits `files` (relative to the library) alone, each in its
    /// repository, other changes left for the next commit. What came in
    /// somewhere is recorded before what went elsewhere, so that a deck
    /// moved between collections is in one's history or both's, never neither's.
    fn commit_only(&self, message: &str, files: &[String], agent: Option<&AgentMark>) -> Result<()> {
        let mut by_collection: std::collections::BTreeMap<&str, Vec<String>> = Default::default();
        let mut own = Vec::new();
        for file in files {
            match place(file) {
                // A folder renamed or gone took its repository along.
                Some((folder, rest)) if self.collection_dir(folder).is_dir() => {
                    by_collection.entry(folder).or_default().push(rest.to_owned())
                }
                Some(_) => {}
                None => own.push(file.clone()),
            }
        }
        let mut collections: Vec<(&str, Vec<String>)> = by_collection.into_iter().collect();
        collections
            .sort_by_key(|(folder, files)| !files.iter().any(|file| self.collection_dir(folder).join(file).exists()));
        let mut results: Vec<Result<Option<String>>> = collections
            .iter()
            .map(|(folder, files)| self.commit_collection(folder, Some(files), Some(message), agent))
            .collect();
        if !own.is_empty() {
            results.push(self.commit_own(message, &own, agent));
        }
        results.into_iter().try_for_each(|result| result.map(drop))
    }

    /// Commits `files` alone to the library's own history. A file made and
    /// gone again since the last commit is in no version, so there is
    /// nothing to record of it (and git refuses a name that matches nothing).
    fn commit_own(&self, message: &str, files: &[String], agent: Option<&AgentMark>) -> Result<Option<String>> {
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
        self.record_as(message, files, self.mark.as_ref());
    }

    /// [`Self::record`] of what was there before an action, so that the
    /// action alone is the next version: never as an agent's.
    fn record_before(&self, message: &str, files: &[String]) {
        self.record_as(message, files, None);
    }

    fn record_as(&self, message: &str, files: &[String], agent: Option<&AgentMark>) {
        if let Err(err) = self.commit_only(message, files, agent) {
            eprintln!("mtg-ai-set-creator: Play library history ({message}): {err:#}");
        }
    }

    /// [`Self::record`] in the library's own history, whatever the files:
    /// the move from before collections ([`migrate`]).
    fn record_in_library(&self, message: &str, files: &[String]) {
        if let Err(err) = self.commit_own(message, files, None) {
            eprintln!("mtg-ai-set-creator: Play library history ({message}): {err:#}");
        }
    }

    /// Whether `rel` is a file of the library's own history: `sets.toml`, a
    /// game, or a deck from before collections.
    fn is_own_file(&self, rel: &str) -> bool {
        rel == SETS_FILE
            || key_of_rel(rel).is_some_and(|key| split_key(&key).is_none())
            || rel
                .strip_prefix("games/")
                .and_then(|name| name.strip_suffix(".json"))
                .is_some_and(|id| !id.is_empty() && id.bytes().all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c)))
    }

    /// Whether `rel` is a collection's `format.toml`, a deck of it or a deck's comment.
    fn is_collection_file(&self, rel: &str) -> bool {
        collection_of_rel(rel).is_some()
            || key_of_rel(rel).is_some_and(|key| split_key(&key).is_some())
            || deck_of_comment(rel).is_some()
    }

    /// A commit message for changes to the library's `files`.
    fn describe(&self, files: &[String]) -> String {
        let mut parts: Vec<String> = Vec::new();
        for file in files {
            let part = if file == SETS_FILE {
                // "Add sets SWE, NOR": what an import left to commit.
                self.sets_message()
            } else if let Some(part) = self.describe_file(file) {
                part
            } else {
                let id = file.trim_start_matches("games/").trim_end_matches(".json");
                let exists = self.root.join(file).is_file();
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
