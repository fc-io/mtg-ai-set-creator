//! Decks and folders of decks taken from one collection to another, or
//! copied anywhere ([`Library::transfer`]), and taken back
//! ([`Library::undo_transfer`]). A move within one collection is only a
//! rename ([`super::folders`]).
//!
//! - **Never overwrites.** A name taken where it goes gets a number: the
//!   deck Burn becomes "Burn 2", its file with it; the folder Aggro,
//!   "Aggro 2".
//! - **In two places before it is in one.** What moves is written and
//!   committed where it goes, then taken away where it was. Cut short
//!   anywhere, it is in both, never in neither. A step that fails before
//!   anything was taken away takes back what it wrote.
//! - **Comments.** A moved deck takes its flag and its review thread along,
//!   into a shared collection too. A copy starts without a thread, and in
//!   another collection without the flag; beside the deck it keeps the
//!   flag, as [`Library::duplicate_deck`]'s.
//! - **History.** A moved deck's earlier versions go along, but not into a
//!   shared collection ([`super::moved`]). A copy starts anew.
//! - Each is one step in the history of each collection it changes. Taking
//!   one back is another step: nothing is rewritten, so it works in a
//!   shared collection.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, ensure};
use serde::{Deserialize, Serialize};

use super::Library;
use super::collections::{deck_key, deck_rel, deck_stem_for, key_of_rel, split_key};
use super::folders::{Moved, folder_key_of_rel, folder_of, folder_rel, is_in, shown, taken};
use super::repos::place;
use crate::decks as files;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    Move,
    Copy,
}

/// What [`Library::transfer`] did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transferred {
    pub how: How,
    pub is_dir: bool,
    /// The deck's or folder's key where it was, and where it is.
    pub from: String,
    pub to: String,
    /// The deck's name before and now, when another had it.
    pub renamed: Option<(String, String)>,
    /// How many review comments came along.
    pub comments: usize,
    /// The step it is in the history.
    message: String,
}

impl Transferred {
    /// Whether it went to another collection.
    pub fn is_across(&self) -> bool {
        collection_of(&self.from) != collection_of(&self.to)
    }
}

/// Where a transfer goes, and as what.
struct Goal {
    how: How,
    is_dir: bool,
    /// The key it gets.
    to: String,
    /// The name the deck gets, when not its own.
    name: Option<String>,
    message: String,
    /// Whether its earlier versions go along.
    past: bool,
}

fn collection_of(key: &str) -> &str {
    split_key(key).map_or(key, |(collection, _)| collection)
}

/// `path`'s folders that aren't there yet, the innermost last.
fn missing_dirs(path: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> =
        path.ancestors().skip(1).take_while(|dir| !dir.exists()).map(Path::to_path_buf).collect();
    dirs.reverse();
    dirs
}

/// The deck file `text` with another name, and without its flag for `unflag`;
/// everything else as it is written. One that doesn't read stays as it is.
fn rewritten(text: Vec<u8>, name: Option<&str>, unflag: bool) -> Vec<u8> {
    let Ok(read) = std::str::from_utf8(&text) else { return text };
    let mut new = read.to_owned();
    if unflag && let Ok(clear) = crate::flags::clear_text(&new) {
        new = clear;
    }
    if let Some(name) = name
        && let Ok(mut doc) = new.parse::<toml_edit::DocumentMut>()
    {
        crate::face_edit::set_value(doc.as_table_mut(), "name", name);
        new = doc.to_string();
    }
    new.into_bytes()
}

/// A file as it was when it was read, relative to the library.
type Read = (String, Vec<u8>);

/// What a transfer has written so far, to take back when it fails.
#[derive(Default)]
struct Written {
    files: Vec<PathBuf>,
    dirs: Vec<PathBuf>,
}

impl Written {
    fn dir(&mut self, dir: &Path) -> Result<()> {
        self.dirs.extend(missing_dirs(&dir.join("x")));
        crate::links::create_dir_all(dir).with_context(|| format!("Can't make {}", dir.display()))
    }

    /// Writes the new file `path`: whole or not at all, and never over
    /// another.
    fn file(&mut self, path: &Path, bytes: &[u8]) -> Result<()> {
        let dir = path.parent().context("no folder")?;
        self.dir(dir)?;
        ensure!(path.symlink_metadata().is_err(), "{} is there already", path.display());
        crate::project::atomic_write_bytes(path, bytes).with_context(|| format!("Can't write {}", path.display()))?;
        self.files.push(path.to_path_buf());
        Ok(())
    }

    fn take_back(&self) {
        for file in &self.files {
            std::fs::remove_file(file).ok();
        }
        // Only those that are empty again.
        for dir in self.dirs.iter().rev() {
            std::fs::remove_dir(dir).ok();
        }
    }
}

impl Library {
    /// Moves or copies the deck or folder `from` (its key) into the folder
    /// `into` (`Modern/` for a collection's `decks/`), of its collection or
    /// another. `None` when a move leaves it where it is.
    pub fn transfer(&self, from: &str, is_dir: bool, into: &str, how: How) -> Result<Option<Transferred>> {
        let (home, _) = split_key(from).context("Only a collection's decks and folders move.")?;
        let (there, dir) = split_key(into).context("That isn't a folder of decks.")?;
        if how == How::Move && home == there {
            let Some(moved) = self.move_into(from, is_dir, into)? else { return Ok(None) };
            let message = format!("Move {}", self.what(&moved.to, is_dir));
            let Moved { from, to } = moved;
            return Ok(Some(Transferred { how, is_dir, from, to, renamed: None, comments: 0, message }));
        }
        let folder = self.goes_into(from, is_dir, into, how)?;
        let (to, name) = match is_dir {
            true => {
                let own = files::base_of(split_key(from).map_or("", |(_, dir)| dir));
                let free = std::iter::once(own.to_owned()).chain((2..).map(|n| format!("{own} {n}")));
                let free = free.into_iter().find(|name| !taken(&folder, name)).context("no free name")?;
                (deck_key(there, &files::in_dir(dir, &free)), None)
            }
            false => self.free_place(from, there, dir)?,
        };
        let what = self.what(from, is_dir);
        let mut message = match how {
            How::Move => format!("Move {what} to {}", self.place_name(into)),
            How::Copy if home == there => format!("Copy {what} to {}", shown(into)),
            How::Copy => {
                format!("Copy {what} from collection {}", self.collection(home).map_or(home.into(), |c| c.name))
            }
        };
        if let Some(name) = &name {
            message.push_str(&format!(" as {name}"));
        }
        self.carry_over(from, Goal { how, is_dir, to, name, message, past: how == How::Move }).map(Some)
    }

    /// Whether something may go into the folder `into`; its path, made for
    /// a collection's `decks/`.
    fn goes_into(&self, from: &str, is_dir: bool, into: &str, how: How) -> Result<PathBuf> {
        let (there, dir) = split_key(into).context("That isn't a folder of decks.")?;
        self.collection(there)?.reads()?;
        if is_dir {
            ensure!(split_key(from).is_some_and(|(_, dir)| !dir.is_empty()), "decks/ stays where it is");
            let verb = if how == How::Move { "move" } else { "copy" };
            ensure!(into != from && !is_in(into, from), "Can't {verb} {} into itself", shown(from));
        }
        let folder = self.folder_path(into)?;
        if dir.is_empty() {
            crate::links::create_dir_all(&folder)?;
        }
        ensure!(folder.is_dir(), "The folder {} isn't there any more", shown(into));
        Ok(folder)
    }

    /// The key the deck `from` gets in the folder `dir` of the collection
    /// `there`, and the name, when another deck there has its name or file.
    fn free_place(&self, from: &str, there: &str, dir: &str) -> Result<(String, Option<String>)> {
        let root = self.collection_dir(there);
        let own = files::base_of(split_key(from).map_or(from, |(_, stem)| stem));
        let beside: Vec<String> = files::stems_in(&root, dir);
        let names: BTreeSet<String> = beside
            .iter()
            .flat_map(|stem| {
                [files::base_of(stem).to_lowercase(), self.deck_name(&deck_key(there, stem)).to_lowercase()]
            })
            .collect();
        let name = self.deck_name(from);
        if !names.contains(&own.to_lowercase()) && !names.contains(&name.to_lowercase()) {
            return Ok((deck_key(there, &files::in_dir(dir, own)), None));
        }
        let free = (2..).map(|n| format!("{name} {n}")).find(|name| {
            let stem = deck_stem_for(&root, dir, name, None);
            !names.contains(&name.to_lowercase()) && !names.contains(&files::base_of(&stem).to_lowercase())
        });
        let name = free.context("no free name")?;
        Ok((deck_key(there, &deck_stem_for(&root, dir, &name, None)), Some(name)))
    }

    /// "deck Burn", "folder Aggro/Red".
    fn what(&self, key: &str, is_dir: bool) -> String {
        if is_dir { format!("folder {}", shown(key)) } else { format!("deck {}", self.deck_name(key)) }
    }

    /// Writes what `from` holds as `goal` says, commits it there, then (a
    /// move) takes it away where it was, and commits that.
    fn carry_over(&self, from: &str, goal: Goal) -> Result<Transferred> {
        let is_dir = goal.is_dir;
        let renamed = goal.name.clone().map(|name| (self.deck_name(from), name));
        let (home, there) = (collection_of(from).to_owned(), collection_of(&goal.to).to_owned());
        let moves = goal.how == How::Move;
        // What goes: files relative to the library, and the folders, empty ones too.
        let (rels, dirs) = match is_dir {
            false => {
                let rel = deck_rel(from);
                ensure!(self.own_file(&rel)?.is_file(), "The deck {} isn't there any more", self.deck_name(from));
                (vec![rel], Vec::new())
            }
            true => {
                let dir = self.folder_path(from)?;
                ensure!(dir.is_dir(), "The folder {} isn't there any more", shown(from));
                (self.files_in(from)?, dirs_in(&dir))
            }
        };
        let old = if is_dir { folder_rel(from) } else { deck_rel(from) };
        let new = if is_dir { folder_rel(&goal.to) } else { deck_rel(&goal.to) };
        let goes_to = |rel: &str| format!("{new}{}", rel.strip_prefix(&old).unwrap_or_default());
        for rel in &rels {
            let fits = key_of_rel(rel).is_none() || key_of_rel(&goes_to(rel)).is_some();
            ensure!(fits, "{} would be too many folders deep", shown(from));
        }
        match is_dir {
            true => {
                ensure!(folder_key_of_rel(&new).is_some(), "{} would be too many folders deep", shown(from));
                self.folder_path(&goal.to)?;
            }
            false => drop(self.own_file(&new)?),
        }
        // As it was before, so that the move alone is its next version.
        if moves {
            self.record_before(&format!("Save {}", self.what(from, is_dir)), &rels);
        }

        let mut written = Written::default();
        let result = self.write_over(&rels, &dirs, &goes_to, &goal, (&home, &there), &mut written);
        let (read, comments) = match result {
            Ok(done) => done,
            Err(err) => {
                if !was_cut(&err) {
                    self.unwrite(&there, &written);
                }
                return Err(err.context(format!("{} stays where it was", first_upper(&self.what(from, is_dir)))));
            }
        };
        if moves {
            let taken = self.take_away(from, is_dir, &read, &goal.message);
            taken.with_context(|| {
                let (a, b) = (self.place_name(&deck_key(&home, "")), self.place_name(&deck_key(&there, "")));
                format!("{} is in {b} now, and still in {a} too", first_upper(&self.what(&goal.to, is_dir)))
            })?;
        }
        let Goal { how, to, message, .. } = goal;
        Ok(Transferred { how, is_dir, from: from.to_owned(), to, renamed, comments, message })
    }

    /// Writes and commits everything where it goes. What was read, and how
    /// many comments came along.
    fn write_over(
        &self,
        rels: &[String],
        dirs: &[PathBuf],
        goes_to: &dyn Fn(&str) -> String,
        goal: &Goal,
        (home, there): (&str, &str),
        written: &mut Written,
    ) -> Result<(Vec<Read>, usize)> {
        let unflag = goal.how == How::Copy && home != there;
        let threads = self.threads(&[there]);
        let mut read = Vec::new();
        let mut moves: Vec<(String, String)> = Vec::new();
        if goal.is_dir {
            let dir = self.folder_path(&goal.to)?;
            written.dir(&dir)?;
            for sub in dirs {
                written.dir(&dir.join(sub))?;
            }
        }
        for rel in rels {
            let bytes = std::fs::read(self.root.join(rel)).with_context(|| format!("Can't read {rel}"))?;
            let to = goes_to(rel);
            let text = match key_of_rel(rel) {
                Some(_) => rewritten(bytes.clone(), goal.name.as_deref(), unflag),
                None => bytes.clone(),
            };
            step()?;
            written.file(&self.root.join(&to), &text)?;
            read.push((rel.clone(), bytes));
            moves.push((rel.clone(), to));
        }
        // The threads of the decks there make room, then theirs come in.
        let mut touched: Vec<String> = super::reviews::both(self.follow_threads(threads, &[], &[])).collect();
        let mut comments = 0;
        if goal.how == How::Move {
            for (from, to) in moves.clone() {
                let Some(key) = key_of_rel(&from) else { continue };
                let Some(thread) = super::thread_folder(&self.root, &self.root.join(&to)) else { continue };
                for comment in self.thread_files(&key) {
                    let bytes =
                        std::fs::read(self.root.join(&comment)).with_context(|| format!("Can't read {comment}"))?;
                    let name = comment.rsplit('/').next().unwrap_or_default();
                    let place = format!("{}/{name}", crate::paths::rel(&self.root, &thread));
                    let place = crate::archive::free_path(&self.root, &place);
                    step()?;
                    written.file(&self.root.join(&place), &bytes)?;
                    read.push((comment.clone(), bytes));
                    moves.push((comment, place));
                    comments += 1;
                }
            }
        }
        touched.extend(moves.iter().map(|(_, to)| to.clone()));
        step()?;
        if goal.past {
            let marked = self.mark.as_ref().map(|mark| mark.message(&goal.message));
            self.bring_past_of(marked.as_deref().unwrap_or(&goal.message), &moves);
        }
        let own: Vec<String> = touched.iter().filter_map(|rel| Some(place(rel)?.1.to_owned())).collect();
        if let Err(err) = self.commit_collection(there, Some(&own), Some(&goal.message), self.mark.as_ref()) {
            // With no git on the computer decks are only files, moved as
            // ever and recorded once it comes.
            ensure!(!crate::git_check::check().has_history(), "Couldn't record it in the history: {err:#}");
        }
        step()?;
        Ok((read, comments))
    }

    /// Takes back what a failed transfer wrote in the collection `there`:
    /// nothing of it was committed, or its commit goes with the next one.
    fn unwrite(&self, there: &str, written: &Written) {
        let threads = self.threads(&[there]);
        written.take_back();
        self.follow_threads(threads, &[], &[]);
    }

    /// Takes away what moved, each file as it was `read`, and commits it.
    fn take_away(&self, from: &str, is_dir: bool, read: &[Read], message: &str) -> Result<()> {
        // Saved by another window or app since: what is here is newer.
        for (rel, bytes) in read {
            let now = std::fs::read(self.root.join(rel)).with_context(|| format!("Can't read {rel}"))?;
            ensure!(now == *bytes, "{rel} was changed meanwhile");
        }
        let home = collection_of(from);
        let threads = self.threads(&[home]);
        let mut touched: Vec<String> = Vec::new();
        for (rel, _) in read {
            step()?;
            let path = self.root.join(rel);
            crate::links::remove_file(&path).with_context(|| format!("Can't remove {rel}"))?;
            touched.push(rel.clone());
            if super::deck_of_comment(rel).is_some()
                && let Some(thread) = path.parent()
            {
                self.drop_empty(thread);
            }
        }
        // Left there when it got more files meanwhile.
        if is_dir && self.files_in(from).is_ok_and(|left| left.is_empty()) {
            let dir = self.folder_path(from)?;
            crate::links::remove_dir_all(&dir).with_context(|| format!("Can't remove the folder {}", shown(from)))?;
        }
        touched.extend(super::reviews::both(self.follow_threads(threads, &[], &[])));
        step()?;
        self.record(message, &touched);
        Ok(())
    }

    /// Takes a transfer back: what moved goes where it was, under its old
    /// name, with what was changed in it and said of it since; a copy goes
    /// to the archive. A step of its own in the history. The deck's or
    /// folder's key now, `None` for a copy.
    ///
    /// Its versions made meanwhile stay in the history of the collection it
    /// leaves again; its own collection has the earlier ones.
    pub fn undo_transfer(&self, done: &Transferred) -> Result<Option<Transferred>> {
        let gone = match done.is_dir {
            true => !self.folder_path(&done.to)?.is_dir(),
            false => !self.own_file(&deck_rel(&done.to))?.is_file(),
        };
        ensure!(!gone, "{} isn't where it went any more", first_upper(&self.what(&done.to, done.is_dir)));
        if done.how == How::Copy {
            match done.is_dir {
                true => drop(self.archive_folder(&done.to)?),
                false => drop(self.delete_deck(&done.to)?),
            }
            return Ok(None);
        }
        let (home, _) = split_key(&done.from).context("Its collection isn't there any more.")?;
        ensure!(self.collection(home).is_ok(), "The collection it was in isn't there any more.");
        let there = match done.is_dir {
            true => self.folder_path(&done.from)?.exists(),
            false => self.own_file(&deck_rel(&done.from))?.exists(),
        };
        ensure!(!there, "Another {} has its place by now", if done.is_dir { "folder" } else { "deck" });
        // Taken back in turn, it is made again.
        let message = match done.message.strip_prefix("Undo ") {
            Some(message) => format!("Redo {message}"),
            None => format!("Undo {}", done.message.strip_prefix("Redo ").unwrap_or(&done.message)),
        };
        if !done.is_across() {
            crate::links::create_dir_all(&self.folder_path(&folder_of(&done.from))?)?;
            let moved = match done.is_dir {
                true => self.move_folder_files(&done.to, &done.from, &message)?,
                false => {
                    let moves = self.move_deck_files(&done.to, &done.from)?;
                    self.record_move(&message, &moves);
                    Moved { from: done.to.clone(), to: done.from.clone() }
                }
            };
            let Moved { from, to } = moved;
            return Ok(Some(Transferred { from, to, message, comments: 0, ..done.clone() }));
        }
        // Its name again, unless it has got another since.
        let name =
            done.renamed.as_ref().filter(|(_, new)| self.deck_name(&done.to) == *new).map(|(old, _)| old.clone());
        let goal = Goal { how: How::Move, is_dir: done.is_dir, to: done.from.clone(), name, message, past: false };
        self.carry_over(&done.to, goal).map(Some)
    }

    /// The deck or folder `key`'s decks, by key.
    pub fn decks_in(&self, key: &str, is_dir: bool) -> Vec<String> {
        match is_dir {
            false => vec![key.to_owned()],
            true => {
                let decks = files::stems(&self.collection_dir(collection_of(key))).into_iter();
                decks.map(|stem| deck_key(collection_of(key), &stem)).filter(|deck| is_in(deck, key)).collect()
            }
        }
    }

    /// The sets the decks of `key` name, in any section, that the format of
    /// the collection `folder` doesn't have.
    pub fn sets_missing_for(&self, key: &str, is_dir: bool, folder: &str) -> Vec<String> {
        let Ok(collection) = self.collection(folder) else { return Vec::new() };
        let decks = self.decks_in(key, is_dir).into_iter().filter_map(|deck| self.deck(&deck).ok());
        let codes: BTreeSet<String> = decks
            .flat_map(|deck| files::Part::ALL.map(|part| deck.lines(part).0))
            .flatten()
            .filter_map(|line| line.set)
            .collect();
        codes.into_iter().filter(|code| !collection.format.sets.contains(code)).collect()
    }
}

/// The folders in `dir`, at any depth, relative to it.
fn dirs_in(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut waiting = vec![dir.to_path_buf()];
    while let Some(at) = waiting.pop() {
        for entry in std::fs::read_dir(&at).into_iter().flatten().flatten() {
            let hidden = entry.file_name().to_string_lossy().starts_with('.');
            if !hidden && entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                out.extend(entry.path().strip_prefix(dir).ok().map(Path::to_path_buf));
                waiting.push(entry.path());
            }
        }
    }
    out
}

fn first_upper(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// Between two steps of a transfer: where a test stops it.
#[cfg(not(test))]
fn step() -> Result<()> {
    Ok(())
}

#[cfg(not(test))]
fn was_cut(_: &anyhow::Error) -> bool {
    false
}

#[cfg(test)]
pub(super) use stopped::{STOP, step, was_cut};

#[cfg(test)]
mod stopped {
    use std::cell::Cell;

    const GONE: &str = "the app is gone (a test)";

    thread_local! {
        /// The steps until a transfer stops, and whether as if the app was
        /// gone (else as if the step failed).
        pub(in crate::play) static STOP: Cell<Option<(usize, bool)>> = const { Cell::new(None) };
    }

    pub(in crate::play) fn step() -> anyhow::Result<()> {
        if let Some((left, gone)) = STOP.get() {
            STOP.set(left.checked_sub(1).map(|left| (left, gone)));
            anyhow::ensure!(left > 0, "{}", if gone { GONE } else { "a step failed (a test)" });
        }
        Ok(())
    }

    pub(in crate::play) fn was_cut(err: &anyhow::Error) -> bool {
        err.chain().any(|cause| cause.to_string() == GONE)
    }
}
