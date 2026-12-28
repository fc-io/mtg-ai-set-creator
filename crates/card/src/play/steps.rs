//! The changes of an answer ([`super::edits`]) that are whole steps of the
//! library's own: decks and folders moved or copied, and folders made. Each
//! is what the sidebar does ([`Library::transfer`], [`super::folders`]),
//! records itself in the history as that, and has a way back that is one
//! too, so an answer's Undo and Redo go there and back any number of times.
//!
//! A change names everything as it was before the answer; [`Names`] says
//! where that is by the time it is made.

use anyhow::{Context as _, Result, bail, ensure};

use super::collections::{COLLECTIONS_DIR, deck_rel, key_of_rel, split_key};
use super::edits::{Done, PlayChange};
use super::folders::{folder_of, folder_rel, is_in, rekey, shown};
use super::{How, Library};
use crate::archive::Entry;
use crate::attribution::AgentMark;
use crate::decks as files;

/// Where decks, folders and collections named as they were before an answer
/// are, after what it did so far.
#[derive(Clone, Debug, Default)]
pub struct Names {
    /// What moved, in order: from, to, and whether it is a folder (or a
    /// collection), taking everything in it along.
    moves: Vec<(String, String, bool)>,
}

impl Names {
    fn now(&self, key: &str, is_dir: bool) -> String {
        self.moves.iter().fold(key.to_owned(), |key, (from, to, dir)| match dir {
            true => rekey(&key, from, to),
            false if !is_dir && key == *from => to.clone(),
            false => key,
        })
    }

    pub fn deck(&self, key: &str) -> String {
        self.now(key, false)
    }

    /// A folder of decks, or (`Modern/`) a collection's `decks/`.
    pub fn folder(&self, key: &str) -> String {
        self.now(key, true)
    }

    pub fn collection(&self, folder: &str) -> String {
        self.now(folder, true)
    }

    /// The new collection planned in the folder `planned` got `folder`.
    pub(super) fn made(&mut self, planned: &str, folder: &str) {
        if planned != folder {
            self.moves.push((planned.to_owned(), folder.to_owned(), true));
        }
    }

    /// Takes in what `done` moved.
    pub fn follow(&mut self, done: &Done) {
        match done {
            Done::Renamed { from, to } => match (key_of_rel(from), key_of_rel(to)) {
                (Some(from), Some(to)) => self.moves.push((from, to, false)),
                _ => {
                    let folder = |rel: &str| rel.strip_prefix(COLLECTIONS_DIR)?.strip_prefix('/').map(str::to_owned);
                    self.moves.extend(folder(from).zip(folder(to)).map(|(from, to)| (from, to, true)));
                }
            },
            Done::Transferred(done) if done.how == How::Move => {
                self.moves.push((done.from.clone(), done.to.clone(), done.is_dir))
            }
            Done::FolderRenamed { from, to } => self.moves.push((from.clone(), to.clone(), true)),
            _ => {}
        }
    }
}

/// The folder of decks `entry` is, by its key; `None` for a deck's.
pub fn deleted_folder(entry: &Entry) -> Option<String> {
    // "Aggro (2 decks)", as `Library::archive_folder` calls it.
    let (path, count) = entry.card.as_deref()?.rsplit_once(" (")?;
    let decks = count.strip_suffix(" decks)").or_else(|| count.strip_suffix(" deck)"))?;
    decks.parse::<usize>().ok()?;
    let (collection, stem) = key_of_rel(&entry.original)
        .and_then(|key| split_key(&key).map(|(folder, stem)| (folder.to_owned(), stem.to_owned())))?;
    stem.strip_prefix(path).is_some_and(|rest| rest.starts_with('/')).then(|| super::deck_key(&collection, path))
}

impl PlayChange {
    /// Whether it records itself in the history, a step of its own.
    pub fn is_step(&self) -> bool {
        matches!(
            self,
            PlayChange::Transfer { .. }
                | PlayChange::NewFolder { .. }
                | PlayChange::RenameFolder { .. }
                | PlayChange::RemoveFolder { .. }
                | PlayChange::RestoreDeck { .. }
        )
    }
}

impl Library {
    /// This library, whose own steps are recorded as an agent's: who asked
    /// and which AI.
    pub fn marked(&self, mark: &AgentMark) -> Library {
        Library { mark: Some(mark.clone()), ..self.clone() }
    }

    /// Whether moving `key` into the folder `into` takes decks from others:
    /// out of a shared collection. The person is asked first.
    pub fn leaves_shared(&self, key: &str, is_dir: bool, into: &str, how: How) -> bool {
        let home = |key: &str| split_key(key).map_or(key, |(folder, _)| folder).to_owned();
        how == How::Move
            && home(key) != home(into)
            && self.is_shared(&home(key))
            && !self.decks_in(key, is_dir).is_empty()
    }

    /// Whether the step `change` can be made as the library is now, as far as
    /// can be told before the changes that go before it.
    pub(super) fn check_step(&self, change: &PlayChange, new: &[&str]) -> Result<()> {
        let there = |key: &str| -> Result<()> {
            let Some((folder, _)) = split_key(key) else { bail!("{key} isn't in a collection") };
            if !new.contains(&folder) {
                self.collection(folder)?.reads()?;
            }
            Ok(())
        };
        match change {
            PlayChange::Transfer { key, is_dir, into, .. } => {
                match is_dir {
                    true => ensure!(self.folder_path(key)?.is_dir(), "The folder {} isn't there any more", shown(key)),
                    false => drop(self.own_file(&deck_rel(key))?),
                }
                there(into)
            }
            // A folder may be one the answer makes.
            PlayChange::NewFolder { key } | PlayChange::RemoveFolder { key } => there(key),
            PlayChange::RenameFolder { key, name } => {
                ensure!(super::is_folder_name(name.trim()), "“{name}” isn't a folder name");
                there(key)
            }
            PlayChange::RestoreDeck { id } => self.deleted(id).map(drop),
            _ => Ok(()),
        }
    }

    /// Makes the step `change`, whose names are those of now; `None` when it
    /// is so already.
    pub(super) fn make_step(&self, change: &PlayChange, names: &Names) -> Result<Option<Done>> {
        match change {
            PlayChange::Transfer { key, is_dir, into, how } => {
                let key = if *is_dir { names.folder(key) } else { names.deck(key) };
                let into = names.folder(into);
                ensure!(
                    !self.leaves_shared(&key, *is_dir, &into, *how),
                    "others would lose it, so only the player can move it out of a shared collection"
                );
                Ok(self.transfer(&key, *is_dir, &into, *how)?.map(Done::Transferred))
            }
            PlayChange::NewFolder { key } => {
                let key = names.folder(key);
                let path = self.folder_path(&key)?;
                if path.is_dir() {
                    return Ok(None);
                }
                let name = files::base_of(split_key(&key).map_or("", |(_, dir)| dir)).to_owned();
                let parent = folder_of(&key);
                crate::links::create_dir_all(&self.folder_path(&parent)?)?;
                let key = self.new_folder(&parent, &name)?;
                Ok(Some(Done::FolderMade { key, filled: false }))
            }
            PlayChange::RenameFolder { key, name } => {
                let moved = self.rename_folder_of_decks(&names.folder(key), name)?;
                Ok((moved.from != moved.to).then_some(Done::FolderRenamed { from: moved.from, to: moved.to }))
            }
            PlayChange::RemoveFolder { key } => {
                let key = names.folder(key);
                ensure!(self.is_empty_folder(&key)?, "the folder {} isn't empty, so it stays", shown(&key));
                self.folder_gone(&key).map(Some)
            }
            PlayChange::RestoreDeck { id } => {
                let folder = deleted_folder(&self.deleted(id)?);
                let keys = self.restore(id)?.keys;
                ensure!(!keys.is_empty(), "no deck was in it");
                Ok(Some(Done::Restored { keys, folder }))
            }
            _ => bail!("that isn't a step of its own"),
        }
    }

    /// The deck, or folder of them, in the archive as `id`.
    fn deleted(&self, id: &str) -> Result<Entry> {
        let entry = self.deleted_decks().into_iter().find(|entry| entry.id == id);
        entry.context("That deck isn't in the archive any more")
    }

    /// Whether the folder `key` holds no file and no other folder.
    fn is_empty_folder(&self, key: &str) -> Result<bool> {
        ensure!(self.folder_path(key)?.is_dir(), "the folder {} isn't there any more", shown(key));
        Ok(self.files_in(key)?.is_empty() && !self.deck_folders().iter().any(|folder| is_in(folder, key)))
    }

    /// Takes the step `done` back; what that did, which taken back in turn
    /// makes it again.
    pub(super) fn undo_step(&self, done: &Done) -> Result<Done> {
        match done {
            Done::Transferred(done) => match (done.how, done.is_dir) {
                (How::Copy, true) => self.folder_gone(&done.to),
                (How::Copy, false) => {
                    let rel = deck_rel(&done.to);
                    ensure!(self.own_file(&rel)?.is_file(), "{rel} isn't there any more, so there is nothing to undo");
                    self.archive_own(&rel)
                }
                (How::Move, _) => match self.undo_transfer(done)? {
                    Some(done) => Ok(Done::Transferred(done)),
                    None => bail!("it didn't move back"),
                },
            },
            Done::FolderMade { key, filled: true } => self.folder_gone(key),
            Done::FolderMade { key, filled: false } => {
                let there = self.folder_path(key)?.is_dir();
                ensure!(there, "The folder {} isn't there any more", shown(key));
                ensure!(self.is_empty_folder(key)?, "The folder {} isn't empty by now, so it stays", shown(key));
                self.folder_gone(key)
            }
            Done::Restored { keys, folder: None } => {
                let [key] = keys.as_slice() else { bail!("those decks weren't restored as one") };
                self.archive_own(&deck_rel(key))
            }
            Done::Restored { keys, folder: Some(folder) } => {
                let now = self.decks_in(folder, true);
                let same = now.len() == keys.len() && keys.iter().all(|key| now.contains(key));
                ensure!(same, "The folder {} has other decks by now, so it stays", shown(folder));
                self.folder_gone(folder)
            }
            Done::FolderRenamed { from, to } => {
                let name = files::base_of(split_key(from).map_or("", |(_, dir)| dir));
                let moved = self.rename_folder_of_decks(to, name)?;
                Ok(Done::FolderRenamed { from: moved.from, to: moved.to })
            }
            Done::FolderGone { key, entry } => {
                ensure!(!self.folder_path(key)?.exists(), "Another folder {} is there by now", shown(key));
                match entry {
                    Some(entry) => drop(self.restore(entry)?),
                    None => crate::links::create_dir_all(&self.folder_path(key)?)?,
                }
                Ok(Done::FolderMade { key: key.clone(), filled: entry.is_some() })
            }
            _ => bail!("that isn't a step of its own"),
        }
    }

    /// The folder `key` with all that is in it to the archive.
    fn folder_gone(&self, key: &str) -> Result<Done> {
        ensure!(self.folder_path(key)?.is_dir(), "{} isn't there any more", folder_rel(key));
        let entry = self.archive_folder(key)?;
        Ok(Done::FolderGone { key: key.to_owned(), entry })
    }
}
