//! The review threads of the library's decks ([`crate::reviews`]):
//! `collections/<folder>/reviews/<id>/<stamp>-<login>.md`, in the collection's
//! folder beside its `decks/`, so they go wherever the collection goes. A deck
//! is open for review while it has a `flag` ([`DeckFile::flag`]), as a card.
//!
//! A deck's **id** is a card's ([`crate::card_ids`]): its file's name,
//! `Burn`, while no other deck of the collection in any folder of `decks/` has
//! it (in any case, as disks compare names), else its path there,
//! `aggro/Burn`. So a deck moved between folders keeps its thread where it is.
//!
//! The thread follows its deck: whatever adds, renames, moves or takes away
//! a deck file notes the threads before ([`Library::threads`]) and has them
//! follow after ([`Library::follow_threads`]), the other decks' too when
//! their ids change by it. Archiving takes the deck's into the same entry
//! ([`Library::archive_deck`], [`Library::plan_threads`]). A duplicate
//! starts without one, as a card's does. The files are the library's
//! ([`Library::pending`]), committed as every change to a deck is.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};

use super::Library;
use super::collections::{COLLECTIONS_DIR, collection_of_rel, deck_key, deck_rel, key_of_rel, split_key};
use super::files::{self as disk, Fingerprint, TRIES};
use crate::archive::{self, Archive, RestorePlan};
use crate::card_ids::{CardId, moved_path};
use crate::decks::{self as files, DeckFile};
use crate::reviews::{self, Author, Comment, Kind};

/// The deck whose comment file `rel` is, relative to the library with `/`
/// (`collections/<folder>/reviews/<id>/<comment>.md`): its key, by its id.
pub fn deck_of_comment(rel: &str) -> Option<String> {
    let parts: Vec<&str> = rel.split('/').collect();
    let [COLLECTIONS_DIR, folder, reviews::DIR, id @ .., file] = &parts[..] else { return None };
    let plain = |part: &&str| !part.is_empty() && !part.starts_with('.') && !part.contains('\\');
    let ours = file.ends_with(".md") && !id.is_empty() && id.iter().chain([file]).all(plain);
    (ours && collection_of_rel(&Library::collection_rel(folder)).is_some()).then(|| deck_key(folder, &id.join("/")))
}

/// The folder whose `decks/` the deck at `path` is in: its collection's, in
/// the library at `root` or `root` itself.
fn home_of(root: &Path, path: &Path) -> Option<PathBuf> {
    let rel = crate::paths::try_rel(root, path).filter(|rel| rel.ends_with(".toml"))?;
    match rel.split('/').collect::<Vec<_>>()[..] {
        [COLLECTIONS_DIR, folder, files::DIR, _, ..] => Some(root.join(COLLECTIONS_DIR).join(folder)),
        [files::DIR, _, ..] => Some(root.to_path_buf()),
        _ => None,
    }
}

/// The decks in `home`'s `decks/` with their ids, and those of ones about
/// to be there.
fn deck_ids(home: &Path, coming: &[PathBuf]) -> Vec<CardId> {
    let mut stems = files::stems(home);
    for stem in coming.iter().filter_map(|path| files::stem_of(home, path)) {
        if !stems.contains(&stem) {
            stems.push(stem);
        }
    }
    let mut decks: Vec<CardId> =
        stems.into_iter().map(|rel| CardId { path: files::path(home, &rel), rel, id: String::new() }).collect();
    let mut named: HashMap<String, usize> = HashMap::new();
    for deck in &decks {
        *named.entry(deck.stem().to_lowercase()).or_default() += 1;
    }
    for deck in &mut decks {
        let alone = named[&deck.stem().to_lowercase()] == 1;
        deck.id = if alone { deck.stem().to_owned() } else { deck.rel.clone() };
    }
    decks
}

/// The thread folder of the constructed deck at `path`, in the library at
/// `root` or in the collection at `root`: the one it has, else where its first
/// comment goes, by its id. `None` for another file.
///
/// Another deck of its name that came from elsewhere (a sync) leaves the
/// thread at the bare name both had: it is still the first one's.
pub fn thread_folder(root: &Path, path: &Path) -> Option<PathBuf> {
    let home = home_of(root, path)?;
    thread_of(&home, &deck_ids(&home, &[]), path)
}

fn thread_of(home: &Path, decks: &[CardId], path: &Path) -> Option<PathBuf> {
    let deck = decks.iter().find(|deck| deck.path == path)?;
    let same = |other: &&CardId| other.stem().eq_ignore_ascii_case(deck.stem());
    let first = decks.iter().find(same).is_some_and(|first| first.path == path)
        && !decks.iter().any(|other| other.rel.eq_ignore_ascii_case(deck.stem()));
    let known = [deck.id.as_str(), deck.rel.as_str()].into_iter().chain(first.then(|| deck.stem()));
    let has = known.map(|id| reviews::thread_dir(home, id)).find(|dir| !reviews::comment_files(dir).is_empty());
    Some(has.unwrap_or_else(|| reviews::thread_dir(home, &deck.id)))
}

/// Where the decks of some collections have their threads: each deck's file
/// and its thread's folder.
pub(super) struct Threads(Vec<(PathBuf, PathBuf)>);

/// The files of `moves`, where they were and where they are.
pub(super) fn both(moves: Vec<(String, String)>) -> impl Iterator<Item = String> {
    moves.into_iter().flat_map(|(from, to)| [from, to])
}

impl DeckFile {
    /// Takes a note out of the flag (`flag = "note"`, the agent's way to
    /// say what to look at), for the thread; the deck stays flagged.
    pub(super) fn take_flag_note(&mut self) -> Option<String> {
        let note = self.flag.as_mut().map(std::mem::take)?;
        Some(note.trim().to_owned()).filter(|note| !note.is_empty())
    }
}

impl Library {
    /// The deck's comments, oldest first.
    pub fn deck_thread(&self, key: &str) -> Vec<Comment> {
        reviews::thread_of(&self.root, &self.root.join(deck_rel(key)))
    }

    /// The key of the deck that [`deck_of_comment`] names by its id: where
    /// it is in its collection's folders; as it is when no deck has the id.
    pub(super) fn deck_by_id(&self, key: &str) -> String {
        let Some((folder, id)) = split_key(key) else { return key.to_owned() };
        let decks = deck_ids(&self.collection_dir(folder), &[]);
        let named = decks.iter().find(|deck| deck.id == id || deck.rel == id);
        named
            .or_else(|| decks.iter().find(|deck| deck.stem() == id))
            .map_or(key.to_owned(), |d| deck_key(folder, &d.rel))
    }

    /// Its comment files, relative to the library.
    pub(super) fn thread_files(&self, key: &str) -> Vec<String> {
        self.deck_thread(key).into_iter().map(|comment| comment.file).collect()
    }

    /// Every comment file of a collection, its decks' or not.
    pub(super) fn collection_comments(&self, folder: &str) -> Vec<String> {
        crate::folders::files_under(&reviews::dir(&self.collection_dir(folder)))
            .iter()
            .map(|path| crate::paths::rel(&self.root, path))
            .filter(|rel| deck_of_comment(rel).is_some())
            .collect()
    }

    /// Flags the deck for review, or clears its flag: only that line of
    /// its file changes, uncommitted. Whether it did.
    pub fn flag_deck(&self, key: &str, on: bool) -> Result<bool> {
        let (root, stem) = self.deck_place(key)?;
        let file = files::path(&root, &stem);
        for _ in 0..TRIES {
            let seen = Fingerprint::of(&file, super::decks::MAX_BYTES);
            if self.deck(key)?.is_flagged() == on {
                return Ok(false);
            }
            let text = std::fs::read_to_string(&file).with_context(|| format!("Can't read {}", deck_rel(key)))?;
            let new = if on { crate::flags::flag_text(&text)? } else { crate::flags::clear_text(&text)? };
            DeckFile::parse(&new)?;
            if disk::replace_if_unchanged(&file, seen, super::decks::MAX_BYTES, &new)? {
                return Ok(true);
            }
        }
        bail!("{} kept changing while it was saved (another app?); try again", deck_rel(key))
    }

    /// The agent's note on the deck, as a card's
    /// ([`reviews::AGENT_AUTHOR`]); its file, relative to the library.
    pub(super) fn agent_note(&self, key: &str, note: &str) -> Result<String> {
        let author = Author { login: None, name: Some(reviews::AGENT_AUTHOR.into()) };
        let path = self.root.join(deck_rel(key));
        reviews::write(&self.root, &path, &author, note, archive::now(), Kind::Comment)
            .map(|file| crate::paths::rel(&self.root, &file))
    }

    /// The path of `rel`, a comment on a deck of a collection of this library;
    /// an error for any other and for one that leads through a link.
    pub(super) fn comment_file(&self, rel: &str) -> Result<PathBuf> {
        let own = deck_of_comment(rel).is_some() && !rel.split('/').any(|part| part == "..");
        anyhow::ensure!(own, "{rel} isn't a comment on a deck");
        let mut path = self.root.clone();
        for part in rel.split('/') {
            path.push(part);
            let link = path.symlink_metadata().is_ok_and(|meta| meta.file_type().is_symlink());
            anyhow::ensure!(!link, "{rel} is behind a link, so it isn't the Play library's own file");
        }
        Ok(path)
    }

    /// The threads of the collections' (their folders') decks, before a change
    /// to which decks there are.
    pub(super) fn threads(&self, folders: &[&str]) -> Threads {
        let mut out = Vec::new();
        for home in folders.iter().map(|folder| self.collection_dir(folder)).filter(|home| reviews::dir(home).is_dir())
        {
            let decks = deck_ids(&home, &[]);
            for deck in &decks {
                let folder = thread_of(&home, &decks, &deck.path);
                out.extend(
                    folder.filter(|dir| !reviews::comment_files(dir).is_empty()).map(|f| (deck.path.clone(), f)),
                );
            }
        }
        out.dedup();
        Threads(out)
    }

    /// Has the `threads` follow their decks after `moves` (deck files or
    /// folders of them, `(from, to)`), or to the ids they have beside a
    /// deck that came or went, or is `coming` (its file); the comment files moved,
    /// from and to, relative to the library. One whose new place has a
    /// thread stays where it is.
    pub(super) fn follow_threads(
        &self,
        threads: Threads,
        moves: &[(PathBuf, PathBuf)],
        coming: &[PathBuf],
    ) -> Vec<(String, String)> {
        let mut ids: HashMap<PathBuf, Vec<CardId>> = HashMap::new();
        let mut waiting: Vec<(PathBuf, PathBuf)> = Vec::new();
        for (deck, folder) in threads.0 {
            let now = moved_path(&deck, moves);
            let Some(home) = home_of(&self.root, &now) else { continue };
            let decks = ids.entry(home.clone()).or_insert_with(|| deck_ids(&home, coming));
            if let Some(deck) = decks.iter().find(|deck| deck.path == now) {
                waiting.push((folder, reviews::thread_dir(&home, &deck.id)));
            }
        }
        let mut moved = Vec::new();
        // One may wait for another to leave its place.
        loop {
            let before = waiting.len();
            waiting.retain(|(from, to)| {
                let files = reviews::comment_files(from);
                if !reviews::move_thread(from, to) {
                    return from != to;
                }
                self.drop_empty(from);
                let rel = |path: &Path| crate::paths::rel(&self.root, path);
                let names = files.iter().filter_map(|file| Some((file, file.file_name()?)));
                moved.extend(names.map(|(file, name)| (rel(file), rel(&to.join(name)))));
                false
            });
            if waiting.len() == before {
                return moved;
            }
        }
    }

    /// Removes a thread's folder, and those it is in up to its collection's,
    /// once empty.
    pub(super) fn drop_empty(&self, thread: &Path) {
        for dir in thread.ancestors().take_while(|dir| dir.starts_with(self.collections_dir())) {
            let done = dir.file_name().is_some_and(|name| name == reviews::DIR);
            if (dir.exists() && crate::links::remove_dir(dir).is_err()) || done {
                break;
            }
        }
    }

    /// Renames the deck's file from the key `from` to `to`, its thread
    /// following; every file moved, from and to, relative to the library.
    pub(super) fn move_deck_files(&self, from: &str, to: &str) -> Result<Vec<(String, String)>> {
        let ((old_root, old), (new_root, new)) = (self.deck_place(from)?, self.deck_place(to)?);
        let (old, new) = (files::path(&old_root, &old), files::path(&new_root, &new));
        let folder = |key| split_key(key).map(|(folder, _)| folder);
        let mut folders: Vec<&str> = [folder(from), folder(to)].into_iter().flatten().collect();
        folders.dedup();
        let threads = self.threads(&folders);
        std::fs::rename(&old, &new)?;
        let mut moves = vec![(deck_rel(from), deck_rel(to))];
        moves.extend(self.follow_threads(threads, &[(old, new)], &[]));
        Ok(moves)
    }

    /// Moves the deck's file and its comments into the archive, as one
    /// entry called `name`; the entry, and the files that changed.
    pub(super) fn archive_deck(&self, key: &str, name: String) -> Result<(archive::Entry, Vec<String>)> {
        let rel = deck_rel(key);
        let threads = self.threads(&split_key(key).map(|(folder, _)| folder).into_iter().collect::<Vec<_>>());
        let thread = reviews::folder_of(&self.root, &self.root.join(&rel));
        let entry = Archive::new(&self.root).archive_with(&rel, self.thread_files(key), Some(name), Vec::new())?;
        if let Some(thread) = thread {
            self.drop_empty(&thread);
        }
        let mut files: Vec<String> = std::iter::once(rel).chain(entry.with.iter().cloned()).collect();
        files.extend(both(self.follow_threads(threads, &[], &[])));
        Ok((entry, files))
    }

    /// Puts an archived deck back with its comments ([`Self::plan_threads`]);
    /// its file, and every file that changed, relative to the library.
    pub(super) fn restore_entry(&self, archive: &Archive, entry: &archive::Entry) -> Result<(String, Vec<String>)> {
        if let Some((folder, _)) = super::place(&entry.original) {
            self.bring_back(folder);
        }
        let mut plan = archive.plan_restore(entry, |_| None);
        let mut touched = self.plan_threads(entry, &mut plan);
        archive.finish_restore(&plan)?;
        touched.push(plan.target.clone());
        touched.extend(plan.with.into_iter().map(|(_, target)| target));
        Ok((plan.target, touched))
    }

    /// Plans the comments of an archived deck, or of a folder's, back to
    /// the thread of the deck as `plan` names it now, so one restored
    /// beside another of its old name never joins that deck's thread. The
    /// other decks' threads make room at once: the files moved for it.
    pub(super) fn plan_threads(&self, entry: &archive::Entry, plan: &mut RestorePlan) -> Vec<String> {
        let files = std::iter::once((&entry.original, &plan.target)).chain(plan.with.iter().map(|(f, t)| (f, t)));
        // Each deck's key when it went, and its file now.
        let decks: Vec<(String, PathBuf)> =
            files.filter_map(|(file, target)| Some((key_of_rel(file)?, self.root.join(target)))).collect();
        let coming: Vec<PathBuf> = decks.iter().map(|(_, path)| path.clone()).collect();
        let targets: Vec<String> =
            coming.iter().filter_map(|path| key_of_rel(&crate::paths::rel(&self.root, path))).collect();
        let mut folders: Vec<&str> = targets.iter().filter_map(|key| Some(split_key(key)?.0)).collect();
        folders.sort();
        folders.dedup();
        let touched = both(self.follow_threads(self.threads(&folders), &[], &coming)).collect();
        for (file, target) in &mut plan.with {
            let (Some(thread), Some((_, name))) = (deck_of_comment(file), file.rsplit_once('/')) else { continue };
            // By its path, else by the bare name only one had.
            let named = |(key, _): &&(String, PathBuf)| {
                let parts = (split_key(key), split_key(&thread));
                matches!(parts, (Some((a, stem)), Some((b, id))) if a == b && files::base_of(stem) == id)
            };
            let deck = decks.iter().find(|(key, _)| *key == thread).or_else(|| decks.iter().find(named));
            let place = deck.and_then(|(_, path)| {
                let home = home_of(&self.root, path)?;
                let id = deck_ids(&home, &coming).into_iter().find(|deck| deck.path == *path)?.id;
                Some(crate::paths::rel(&self.root, &reviews::thread_dir(&home, &id)))
            });
            if let Some(place) = place {
                *target = archive::free_path(&self.root, &format!("{place}/{name}"));
            }
        }
        touched
    }
}
