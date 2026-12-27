//! Each collection's own repository. A collection's folder is to its history what
//! a set's folder is to a set's: an unshared one keeps it in
//! `<collection>/.mtg/history.git`, a shared one in `<collection>/.git`
//! ([`History::open`] tells them apart), so that everything made for a
//! set's history and its syncing (`crates/sync`) works on a collection as it
//! is. The library's own history (`.mtg/history.git`) keeps what belongs
//! to no collection: `sets.toml` and `games/`.
//!
//! - The library's functions name files relative to the library
//!   (`collections/SWE + NOR/decks/Burn.toml`); [`place`] says which
//!   repository a file is in, and commits go there ([`Library::commit_as`]).
//!   Whatever changed in a collection's folder is recorded, as in a set's.
//! - A collection gets its repository with its first commit
//!   ([`Library::collection_history`]), carried over from the library's
//!   history when that has kept it until now ([`super::carry`]).
//! - A commit and a sync of one collection take turns by its one [`History`]
//!   in this process, behind a lock ([`Library::collection_history`]).
//! - While a sync works in a collection's folder ([`busy`]), the folder keeps
//!   its name and place: a rename changes the collection's name at once, and
//!   its folder after ([`Library::follow_name`]).
//! - A deleted collection's folder, with its repository, is put aside whole in
//!   `.mtg/deleted-collections/` ([`Library::put_aside`]), never deleted.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use anyhow::{Context as _, Result, anyhow, ensure};

use super::collections::{COLLECTION_FILE, COLLECTIONS_DIR, collection_of_rel, folder_for, is_folder, key_of_rel};
use super::format::FORMAT_FILE;
use super::{Library, lower_first};
use crate::attribution::AgentMark;
use crate::decks as files;
use crate::history::{self, APP_DIR, History};
use crate::platform::canonical_or_same;

/// Where deleted collections' folders go, in the library's `.mtg/`.
pub(super) const ASIDE: &str = "deleted-collections";

/// Which collection's folder the library's file `rel` is in, and its path in
/// it; `None` for the library's own files.
pub fn place(rel: &str) -> Option<(&str, &str)> {
    let (folder, rest) = rel.strip_prefix(COLLECTIONS_DIR)?.strip_prefix('/')?.split_once('/')?;
    (is_folder(folder) && !rest.is_empty()).then_some((folder, rest))
}

/// Whether the collection's folder `dir` has a repository of its own.
pub(super) fn has_own(dir: &Path) -> bool {
    history::is_shared(dir) || dir.join(APP_DIR).join("history.git").join("HEAD").is_file()
}

/// Each collection's history in this process, by its folder.
static OPEN: Mutex<BTreeMap<PathBuf, Arc<Mutex<History>>>> = Mutex::new(BTreeMap::new());

fn open() -> MutexGuard<'static, BTreeMap<PathBuf, Arc<Mutex<History>>>> {
    OPEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn locked(history: &Mutex<History>) -> Result<MutexGuard<'_, History>> {
    history.lock().map_err(|_| anyhow!("the history is poisoned"))
}

/// The folders a sync works in now.
static BUSY: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// A sync at work in a folder, until dropped ([`busy`]).
#[derive(Debug)]
pub struct Busy(PathBuf);

impl Busy {
    /// Marks the folder at `dir` as worked in.
    pub fn new(dir: &Path) -> Busy {
        let dir = canonical_or_same(dir);
        BUSY.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(dir.clone());
        Busy(dir)
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        let mut busy = BUSY.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(at) = busy.iter().position(|dir| *dir == self.0) {
            busy.swap_remove(at);
        }
    }
}

/// Whether a sync works in the folder at `dir` now ([`Busy`]): it isn't
/// renamed, moved or deleted under it.
pub fn busy(dir: &Path) -> bool {
    let dir = canonical_or_same(dir);
    BUSY.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).contains(&dir)
}

impl Library {
    /// The history of the collection in `folder`: its own repository's, made
    /// if it has none (from the library's history, where that kept it
    /// until now: [`super::carry`]). One for the process, so that a commit
    /// and a sync take turns by its lock.
    pub fn collection_history(&self, folder: &str) -> Result<Arc<Mutex<History>>> {
        ensure!(is_folder(folder), "Invalid collection folder: {folder}");
        let dir = self.collection_dir(folder);
        ensure!(
            dir.symlink_metadata().is_ok_and(|meta| meta.is_dir()),
            "{COLLECTIONS_DIR}/{folder} isn't a folder of the Play library"
        );
        let key = canonical_or_same(&dir);
        let mut open = open();
        if !has_own(&dir) {
            open.remove(&key);
            self.carry(folder).with_context(|| format!("Can't make the history of the collection {folder}"))?;
        }
        if let Some(known) = open.get(&key) {
            // Shared, or no longer, by another app since: opened anew. One
            // in use is a commit's or a sync's here, which knows.
            if let Ok(mut history) = known.try_lock()
                && history.is_shared() != history::is_shared(&dir)
            {
                *history = History::open(&dir)?;
            }
            return Ok(known.clone());
        }
        let history = Arc::new(Mutex::new(History::open(&dir)?));
        open.insert(key, history.clone());
        Ok(history)
    }

    /// Forgets the history of a folder about to be renamed or put aside.
    fn forget(&self, folder: &str) {
        open().remove(&canonical_or_same(&self.collection_dir(folder)));
    }

    /// Whether the collection in `folder` is shared on GitHub.
    pub fn is_shared(&self, folder: &str) -> bool {
        is_folder(folder) && history::is_shared(&self.collection_dir(folder))
    }

    /// The folders of `collections/` that hold something to record: a collection,
    /// decks or a repository.
    pub(super) fn collection_folders(&self) -> Vec<String> {
        let entries = std::fs::read_dir(self.collections_dir()).into_iter().flatten().flatten();
        let mut folders: Vec<String> = entries
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|folder| is_folder(folder))
            .filter(|folder| {
                let dir = self.collection_dir(folder);
                has_own(&dir)
                    || [COLLECTION_FILE, FORMAT_FILE].iter().any(|file| dir.join(file).is_file())
                    || !files::stems(&dir).is_empty()
            })
            .collect();
        folders.sort();
        folders
    }

    /// The files of the collection in `folder` that changed since its last
    /// commit, relative to its folder.
    pub fn collection_pending(&self, folder: &str) -> Result<Vec<String>> {
        let history = self.collection_history(folder)?;
        let changed = locked(&history)?.changed_files()?;
        Ok(changed)
    }

    /// Commits `files` (relative to the collection's folder; every changed one
    /// for `None`) to the collection's repository, with `message` or one made
    /// from them. The one place a collection's files are committed.
    pub fn commit_collection(
        &self,
        folder: &str,
        files: Option<&[String]>,
        message: Option<&str>,
        agent: Option<&AgentMark>,
    ) -> Result<Option<String>> {
        let _one = super::commit_lock();
        let history = self.collection_history(folder)?;
        let history = locked(&history)?;
        let mut changed = history.changed_files()?;
        if let Some(files) = files {
            changed.retain(|file| files.contains(file));
        }
        if changed.is_empty() {
            return Ok(None);
        }
        let message = message.map(str::to_owned).unwrap_or_else(|| self.describe_collection(folder, &changed));
        history.commit_files_as(&message, &changed, agent)
    }

    /// A commit message for changes to `files` of the collection in `folder`:
    /// "Save deck Burn", "Change collection Nordic", "Edit README.md".
    fn describe_collection(&self, folder: &str, changed: &[String]) -> String {
        let mut parts: Vec<String> = Vec::new();
        for file in changed {
            let rel = format!("{COLLECTIONS_DIR}/{folder}/{file}");
            let part = self.describe_file(&rel).unwrap_or_else(|| format!("Edit {file}"));
            if !parts.contains(&part) {
                parts.push(part);
            }
        }
        match parts.split_first() {
            None => format!("Change collection {folder}"),
            Some((first, rest)) if rest.len() < 3 => std::iter::once(first.clone())
                .chain(rest.iter().map(|part| lower_first(part)))
                .collect::<Vec<_>>()
                .join(", "),
            Some(_) => {
                let name = self.collection(folder).map_or_else(|_| folder.to_owned(), |collection| collection.name);
                format!("Change {} files of collection {name}", parts.len())
            }
        }
    }

    /// What a change to a deck's or a collection's file is called; `None` for
    /// any other file.
    pub(super) fn describe_file(&self, rel: &str) -> Option<String> {
        let exists = self.root.join(rel).is_file();
        if let Some(folder) = collection_of_rel(rel) {
            let name = || self.collection(folder).map_or_else(|_| folder.to_owned(), |collection| collection.name);
            return Some(match exists {
                true if super::format_of_rel(rel).is_some() => format!("Change the sets of collection {}", name()),
                true => format!("Change collection {}", name()),
                false => format!("Delete collection {folder}"),
            });
        }
        if let Some(key) = super::deck_of_comment(rel) {
            return Some(format!("Comment on deck {}", self.deck_name(&self.deck_by_id(&key))));
        }
        let key = key_of_rel(rel)?;
        Some(match exists {
            true => format!("Save deck {}", self.deck_name(&key)),
            false => format!("Delete deck {}", files::base_of(&key)),
        })
    }

    /// Renames a collection's folder on disk, its repository with it.
    pub(super) fn rename_folder(&self, from: &str, to: &str) -> Result<()> {
        ensure!(!busy(&self.collection_dir(from)), "{from} is syncing: try again once it's done.");
        self.forget(from);
        std::fs::rename(self.collection_dir(from), self.collection_dir(to))
            .with_context(|| format!("Can't rename the folder {from} to {to}"))
    }

    /// Renames the folder of a collection after its name, where a rename
    /// couldn't while a sync worked in it. Its folder now.
    pub fn follow_name(&self, folder: &str) -> Result<String> {
        let collection = self.collection(folder)?;
        let wanted = folder_for(&collection.name, &self.taken_folders(Some(folder)));
        if collection.error.is_some() || wanted == folder || busy(&self.collection_dir(folder)) {
            return Ok(folder.to_owned());
        }
        self.rename_folder(folder, &wanted)?;
        Ok(wanted)
    }

    /// Puts the folder of a deleted collection aside, whole, with its
    /// repository: `.mtg/deleted-collections/<when>/<folder>`.
    pub(super) fn put_aside(&self, folder: &str) -> Result<()> {
        let dir = self.collection_dir(folder);
        if dir.symlink_metadata().is_err() {
            return Ok(());
        }
        ensure!(!busy(&dir), "{folder} is syncing: try again once it's done.");
        self.forget(folder);
        let aside = crate::app_dir::real_dir(&self.root, ASIDE)?;
        let millis = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |at| at.as_millis());
        let place = (0..).map(|n: u32| aside.join(format!("{millis:015}-{n}"))).find(|place| !place.exists());
        let place = place.context("no place for the deleted collection")?;
        std::fs::create_dir(&place)?;
        std::fs::rename(&dir, place.join(folder)).with_context(|| format!("Can't put the collection {folder} aside"))
    }

    /// Brings back the folder [`Self::put_aside`] kept last for `folder`,
    /// when its place is free, so that a deck restored from the archive has
    /// its earlier versions again. Not a shared collection's: its decks are all
    /// still in it, and it is on GitHub to open again.
    pub(super) fn bring_back(&self, folder: &str) {
        let dir = self.collection_dir(folder);
        let aside = self.root.join(APP_DIR).join(ASIDE);
        if !is_folder(folder) || dir.symlink_metadata().is_ok() {
            return;
        }
        let mut places: Vec<PathBuf> =
            std::fs::read_dir(&aside).into_iter().flatten().flatten().map(|entry| entry.path().join(folder)).collect();
        places.sort();
        let plain = |kept: &PathBuf| kept.symlink_metadata().is_ok_and(|meta| meta.is_dir());
        let Some(kept) = places.into_iter().rfind(plain).filter(|kept| !history::is_shared(kept)) else { return };
        if std::fs::rename(&kept, &dir).is_ok()
            && let Some(place) = kept.parent()
        {
            // Only once empty.
            std::fs::remove_dir(place).ok();
        }
    }
}
