//! The move to deck collections. Before them a collection was called a
//! format: its folder was in `formats/`, and its name in its `format.toml`
//! beside the sets. Opening such a library ([`Library::open`]):
//!
//! 1. moves each folder of `formats/` to `collections/`, whole, with its
//!    repository ([`Library::move_folders`]), and has what names a file
//!    there follow: the archive's entries, the folders of deleted
//!    collections, the tabs open last time, the agent's chats;
//! 2. gives each collection its `collection.toml` with the name, taken out
//!    of `format.toml` ([`Library::give_file`]): one commit in its own
//!    repository, [`GIVEN`]. The same is done to a repository opened from
//!    GitHub and to a folder brought back.
//!
//! In a collection's repository files are named as in its folder, so every
//! version of a deck stays where its History looks for it. A deck's key is
//! as it was, its first part still the folder's name.
//!
//! Cut short anywhere, it goes on at the next opening: each folder is moved
//! by one rename, `formats/` goes last, and what is done is left alone. A
//! folder whose versions are still in the library's one history (from before
//! each had its own, [`super::carry`]) notes what that calls it ([`CALLED`]),
//! so that they are found once git is there to carry them over.
//!
//! What [`Library::give_file`] writes comes from the files alone, never from
//! this computer, so two people who do it to one shared repository write the
//! same, which git merges as one.

use std::path::Path;

use anyhow::{Context as _, Result};

use super::Library;
use super::collections::{COLLECTION_FILE, COLLECTIONS_DIR, folder_for, is_folder};
use super::format::FORMAT_FILE;
use super::repos::{ASIDE, has_own};
use crate::archive::{ARCHIVE_DIR, ENTRY_FILE};
use crate::history::{APP_DIR, History};

/// The folder the collections' folders were in.
pub(super) const OLD_DIR: &str = "formats";
/// Where deleted ones' folders went, in the library's `.mtg/`.
const OLD_ASIDE: &str = "deleted-formats";
/// In a collection's `.mtg/`: the name its folder has in `formats/` in the
/// library's history, until its versions are carried over from there.
const CALLED: &str = "called-in-the-library";
/// The message of the commit that gives a collection its `collection.toml`.
pub const GIVEN: &str = "Put the collection's name in collection.toml";

/// `text`, a file's path in the library, by its name now.
fn moved(text: &str) -> Option<String> {
    let rest = text.strip_prefix(OLD_DIR).filter(|rest| rest.is_empty() || rest.starts_with('/'))?;
    Some(format!("{COLLECTIONS_DIR}{rest}"))
}

/// `text` (TOML) with every path in it that is `formats/…` in
/// `collections/…`; `None` when there is none, or it doesn't read.
fn moved_toml(text: &str) -> Option<String> {
    fn walk(value: &mut toml::Value, changed: &mut bool) {
        match value {
            toml::Value::String(text) => {
                if let Some(new) = moved(text) {
                    (*text, *changed) = (new, true);
                }
            }
            toml::Value::Array(list) => list.iter_mut().for_each(|value| walk(value, changed)),
            toml::Value::Table(table) => table.iter_mut().for_each(|(_, value)| walk(value, changed)),
            _ => {}
        }
    }
    let (mut value, mut changed) = (toml::Value::Table(text.parse().ok()?), false);
    walk(&mut value, &mut changed);
    changed.then(|| toml::to_string_pretty(&value).ok()).flatten()
}

/// [`moved_toml`] of JSON: a chat's.
fn moved_json(text: &str) -> Option<String> {
    use serde_json::Value;
    fn walk(value: &mut Value, changed: &mut bool) {
        match value {
            Value::String(text) => {
                if let Some(new) = moved(text) {
                    (*text, *changed) = (new, true);
                }
            }
            Value::Array(list) => list.iter_mut().for_each(|value| walk(value, changed)),
            Value::Object(map) => map.values_mut().for_each(|value| walk(value, changed)),
            _ => {}
        }
    }
    let (mut value, mut changed): (Value, bool) = (serde_json::from_str(text).ok()?, false);
    walk(&mut value, &mut changed);
    changed.then(|| serde_json::to_string_pretty(&value).ok()).flatten()
}

fn rename_in(file: &Path, moved: fn(&str) -> Option<String>) -> Result<()> {
    // Not there, or a link: not the app's.
    if !file.symlink_metadata().is_ok_and(|meta| meta.is_file()) {
        return Ok(());
    }
    match moved(&std::fs::read_to_string(file).unwrap_or_default()) {
        // slash-ok: a file on this computer, in an error
        Some(text) => {
            crate::project::atomic_write(file, &text).with_context(|| format!("Can't write {}", file.display()))
        }
        None => Ok(()),
    }
}

fn is_dir(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|meta| meta.is_dir())
}

/// What the library's history calls the folder at `dir` in `formats/`, when
/// its versions are still to come from there.
pub(super) fn called(dir: &Path) -> Option<String> {
    let name = std::fs::read_to_string(dir.join(APP_DIR).join(CALLED)).ok()?;
    is_folder(&name).then_some(name)
}

/// Its versions are here now.
pub(super) fn forget_called(dir: &Path) {
    std::fs::remove_file(dir.join(APP_DIR).join(CALLED)).ok();
}

impl Library {
    /// Moves what is in `formats/` to `collections/` ([`self`](super::layout)).
    /// Nothing to do in a library without `formats/`.
    pub(super) fn move_folders(&self) -> Result<()> {
        let old = self.root.join(OLD_DIR);
        if !is_dir(&old) {
            return Ok(());
        }
        // What waits in the library's history, while git can still pair a
        // folder renamed there with what it was.
        if let Err(err) = self.settle_waiting() {
            eprintln!("mtg-ai-set-creator: Play library: what waited in {OLD_DIR}/: {err:#}");
        }
        self.move_archive()?;
        rename_in(&self.root.join(APP_DIR).join("session.toml"), moved_toml)?;
        let chats = self.root.join(APP_DIR).join("agent").join("chats");
        for chat in std::fs::read_dir(chats).into_iter().flatten().flatten() {
            rename_in(&chat.path(), moved_json)?;
        }
        let new = self.collections_dir();
        crate::links::create_dir_all(&new)?;
        for entry in std::fs::read_dir(&old)?.flatten() {
            let Ok(name) = entry.file_name().into_string() else { continue };
            let from = entry.path();
            if !is_dir(&from) || !is_folder(&name) {
                // Not a collection's: along, unless something is there.
                if new.join(&name).symlink_metadata().is_err() {
                    std::fs::rename(&from, new.join(&name)).ok();
                }
                continue;
            }
            if !has_own(&from) && called(&from).is_none() {
                let app = crate::app_dir::real_dir(&from, "")?;
                crate::app_dir::write_replacing(&app.join(CALLED), name.as_bytes())?;
            }
            // Beside one made here by the name meanwhile.
            let to = match new.join(&name).symlink_metadata() {
                Ok(_) => folder_for(&name, &self.taken_folders(None)),
                Err(_) => name.clone(),
            };
            std::fs::rename(&from, new.join(&to))
                .with_context(|| format!("Can't move {OLD_DIR}/{name} to {COLLECTIONS_DIR}/{to}"))?;
        }
        std::fs::remove_file(old.join(".DS_Store")).ok();
        // Only once empty.
        std::fs::remove_dir(&old).ok();
        Ok(())
    }

    /// Records in the library's own history what changed in `formats/`
    /// since its last commit there, where that kept it until now.
    fn settle_waiting(&self) -> Result<()> {
        let history = self.history()?;
        if !holds(&history, &[OLD_DIR])? {
            return Ok(());
        }
        let theirs = |file: &String| {
            let Some((folder, rest)) = file.strip_prefix("formats/").and_then(|rest| rest.split_once('/')) else {
                return false;
            };
            let ours = [FORMAT_FILE, COLLECTION_FILE].contains(&rest)
                || rest.starts_with("decks/")
                || rest.starts_with("reviews/");
            is_folder(folder) && ours && !has_own(&self.root.join(OLD_DIR).join(folder))
        };
        let waiting: Vec<String> = history.changed_files()?.into_iter().filter(theirs).collect();
        if !waiting.is_empty() {
            let _one = super::commit_lock();
            history.commit_files("Save the changes that waited", &waiting)?;
        }
        Ok(())
    }

    /// The archive's entries of decks and collections, and the folders of
    /// deleted ones, by their names now.
    fn move_archive(&self) -> Result<()> {
        let app = self.root.join(APP_DIR);
        for entry in std::fs::read_dir(app.join(ARCHIVE_DIR)).into_iter().flatten().flatten() {
            // The files first: a description is only rewritten once they are
            // where it then says.
            let files = entry.path().join("files");
            if is_dir(&files.join(OLD_DIR)) && files.join(COLLECTIONS_DIR).symlink_metadata().is_err() {
                std::fs::rename(files.join(OLD_DIR), files.join(COLLECTIONS_DIR))?;
            }
            rename_in(&entry.path().join(ENTRY_FILE), moved_toml)?;
        }
        let (from, to) = (app.join(OLD_ASIDE), app.join(ASIDE));
        if is_dir(&from) {
            match to.symlink_metadata() {
                Err(_) => std::fs::rename(&from, &to)?,
                Ok(_) => {
                    for entry in std::fs::read_dir(&from)?.flatten() {
                        if to.join(entry.file_name()).symlink_metadata().is_err() {
                            std::fs::rename(entry.path(), to.join(entry.file_name()))?;
                        }
                    }
                    std::fs::remove_dir(&from).ok();
                }
            }
        }
        Ok(())
    }

    /// Gives the collection in `folder` its `collection.toml`, its name
    /// taken there out of its `format.toml`, uncommitted; the files written,
    /// none when it has it. A `format.toml` that doesn't read is left as it
    /// is, until it does.
    pub(super) fn give_file(&self, folder: &str) -> Result<Vec<String>> {
        let own = self.root.join(Self::collection_rel(folder)).symlink_metadata().is_ok();
        let collection = self.collection(folder)?;
        if collection.format.error.is_some() || own && collection.format.old_name.is_none() {
            return Ok(Vec::new());
        }
        if !own {
            // A shared one keeps its name for everyone; else as it goes by.
            let written = collection.written.clone().filter(|_| self.is_shared(folder));
            self.save_collection(&super::Collection { written, ..collection.clone() })?;
        }
        self.save_format(folder, &collection.format)?;
        Ok(Self::own_rels(folder).into())
    }

    /// [`Self::give_file`] of every collection, each committed.
    pub(super) fn give_files(&self) {
        for collection in self.collections().0.list {
            self.give_file_and_commit(&collection.folder);
        }
    }

    /// [`Self::give_file`], committed as [`GIVEN`].
    pub(super) fn give_file_and_commit(&self, folder: &str) {
        match self.give_file(folder) {
            Ok(files) if files.is_empty() => {}
            Ok(files) => self.record(GIVEN, &files),
            Err(err) => eprintln!("mtg-ai-set-creator: Play library: {COLLECTION_FILE} of {folder}: {err:#}"),
        }
    }
}

/// Whether the last version in the library's history holds files at one of
/// `paths` (`collections`, or a folder in it).
pub(super) fn holds(history: &History, paths: &[&str]) -> Result<bool> {
    if history.head()?.is_none() {
        return Ok(false);
    }
    let args = [&["ls-tree", "-z", "--name-only", "HEAD", "--"], paths].concat();
    Ok(!history.git(&args)?.is_empty())
}
