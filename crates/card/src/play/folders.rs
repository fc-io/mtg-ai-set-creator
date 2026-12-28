//! Folders in a collection's `decks/`: only structure for the person, at any
//! depth, as a set's subfolders. A folder goes by its path as a deck does
//! ([`super::deck_key`]): `Modern/Aggro/Red` is `decks/Aggro/Red` of the
//! collection in `Modern`, and `Modern/` its `decks/` itself.
//!
//! What a set's tree does with a folder ([`crate::moves`]) is done here for
//! the library: a move never overwrites, a folder renamed or moved takes
//! its decks with it (their keys change), an archived one is one entry
//! that restores every deck to its place. Each is one step in the history,
//! but a new or empty folder, which no history holds: git keeps files. Only
//! real folders of a collection are ever touched, never a link or what is
//! behind one.

use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, anyhow, bail, ensure};

use super::collections::{COLLECTIONS_DIR, deck_key, deck_rel, is_folder, key_of_rel, split_key};
use super::{How, Library};
use crate::archive::{Archive, Entry};
use crate::decks as files;

/// What a deck or folder that was moved or renamed is called now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moved {
    /// Its key before and now: a deck's, or a folder's.
    pub from: String,
    pub to: String,
}

/// What restoring an archive entry brought back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Restored {
    /// The decks' keys: the one the entry is named after first.
    pub keys: Vec<String>,
    /// The entry's name: the deck's, or "Aggro (2 decks)".
    pub name: String,
}

/// Whether `name` may be a new folder's: one every platform can make, as a
/// collection's own folder.
pub fn is_folder_name(name: &str) -> bool {
    is_folder(name)
}

/// The key of the folder of decks at `rel` (relative to the library, with
/// `/`): `collections/<collection>/decks`, or a folder in it.
pub fn folder_key_of_rel(rel: &str) -> Option<String> {
    let (collection, rest) = rel.strip_prefix(COLLECTIONS_DIR)?.strip_prefix('/')?.split_once('/')?;
    let dir = match rest.strip_prefix(files::DIR)? {
        "" => "",
        dir => dir.strip_prefix('/').filter(|dir| !dir.is_empty())?,
    };
    // As the folder of a deck in it.
    key_of_rel(&deck_rel(&deck_key(collection, &files::in_dir(dir, "Deck"))))?;
    Some(deck_key(collection, dir))
}

/// The folder a key names, relative to the library, with `/`.
pub fn folder_rel(key: &str) -> String {
    let (collection, dir) = split_key(key).unwrap_or((key, ""));
    match dir {
        "" => format!("{COLLECTIONS_DIR}/{collection}/{}", files::DIR),
        dir => format!("{COLLECTIONS_DIR}/{collection}/{}/{dir}", files::DIR),
    }
}

/// The key of the folder a deck or folder is in: `Modern/` for one directly
/// in `decks/`.
pub fn folder_of(key: &str) -> String {
    let (collection, stem) = split_key(key).unwrap_or((key, ""));
    deck_key(collection, files::dir_of(stem))
}

/// The deck `key`'s name with its folder: "Aggro/Burn".
pub fn name_in_folder(key: &str, name: &str) -> String {
    files::in_dir(split_key(key).map_or("", |(_, stem)| files::dir_of(stem)), name)
}

/// Whether the deck or folder `key` is in the folder `folder`, at any depth.
pub fn is_in(key: &str, folder: &str) -> bool {
    key.strip_prefix(folder).is_some_and(|rest| folder.ends_with('/') || rest.starts_with('/'))
}

/// What a folder is called in messages: its path in `decks/`, or `decks`.
pub(super) fn shown(key: &str) -> &str {
    match split_key(key) {
        Some((_, dir)) if !dir.is_empty() => dir,
        _ => files::DIR,
    }
}

impl Library {
    /// Every folder of the collections' decks, as keys, in the sidebar's order.
    pub fn deck_folders(&self) -> Vec<String> {
        fn walk(root: &Path, dir: &str, out: &mut Vec<String>) {
            for dir in files::dirs(root, dir) {
                out.push(dir.clone());
                walk(root, &dir, out);
            }
        }
        let mut out = Vec::new();
        for collection in self.collections().0.list {
            let mut dirs = Vec::new();
            walk(&self.collection_dir(&collection.folder), "", &mut dirs);
            out.extend(dirs.iter().map(|dir| deck_key(&collection.folder, dir)));
        }
        out
    }

    /// The path of the folder `key`, a real one of a collection of this library.
    pub fn folder_path(&self, key: &str) -> Result<PathBuf> {
        let rel = folder_rel(key);
        ensure!(folder_key_of_rel(&rel).is_some(), "{} isn't a folder of decks", shown(key));
        let mut path = self.root.clone();
        for part in rel.split('/') {
            path.push(part);
            let link = path.symlink_metadata().is_ok_and(|meta| meta.file_type().is_symlink());
            ensure!(!link, "{rel} is behind a link, so it isn't the Play library's own folder");
        }
        Ok(path)
    }

    /// Makes a folder called `name` in the folder `parent` ("New Folder 2"
    /// when that is taken); its key. No step in the history, which holds
    /// the decks in it once there are any.
    pub fn new_folder(&self, parent: &str, name: &str) -> Result<String> {
        let dir = self.folder_path(parent)?;
        let path = crate::moves::free_folder(&dir, name);
        let made = path.file_name().unwrap_or_default().to_string_lossy();
        ensure!(is_folder(&made), "“{made}” isn't a folder name");
        let key = self.folder_in(parent, &made)?;
        crate::links::create_dir_all(&path).with_context(|| format!("Couldn't make the folder {made}"))?;
        Ok(key)
    }

    /// The key of `name` in the folder `parent`.
    fn folder_in(&self, parent: &str, name: &str) -> Result<String> {
        let (collection, dir) = split_key(parent).context("That isn't a folder of decks.")?;
        let key = deck_key(collection, &files::in_dir(dir, name));
        ensure!(folder_key_of_rel(&folder_rel(&key)).is_some(), "{name} would be too many folders deep");
        Ok(key)
    }

    /// The key the folder `key` gets when renamed to `name`, or why it
    /// can't be: a name no platform refuses, that nothing beside it has.
    pub fn folder_renamed(&self, key: &str, name: &str) -> Result<String> {
        let name = name.trim();
        ensure!(!name.is_empty(), "A name can't be empty");
        ensure!(is_folder(name), "“{name}” isn't a folder name");
        let (_, dir) = split_key(key).filter(|(_, dir)| !dir.is_empty()).context("decks/ keeps its name")?;
        let to = self.folder_in(&folder_of(key), name)?;
        let own = files::base_of(dir);
        let beside = self.folder_path(&folder_of(key))?;
        // Its own name in another case is taken too, as in a set: on a disk
        // that ignores case, git wouldn't see the rename.
        ensure!(name == own || !taken(&beside, name), "{name} already exists");
        Ok(to)
    }

    /// Renames the folder `key`, its decks with it; committed as "Rename
    /// folder Aggro to Fast".
    pub fn rename_folder_of_decks(&self, key: &str, name: &str) -> Result<Moved> {
        let to = self.folder_renamed(key, name)?;
        self.move_folder_files(key, &to, &format!("Rename folder {} to {}", shown(key), shown(&to)))
    }

    /// Where the deck or folder `from` goes when dropped on the folder
    /// `into`, by the rules of a set's tree ([`crate::moves::destination`]),
    /// `None` for its own folder. An error when it can't go there: a name
    /// taken (never overwritten), a folder into itself.
    fn destination(&self, from: &str, is_dir: bool, into: &str) -> Result<Option<String>> {
        let source = match is_dir {
            true => self.folder_path(from)?,
            false => self.own_file(&deck_rel(from))?,
        };
        ensure!(!is_dir || split_key(from).is_some_and(|(_, dir)| !dir.is_empty()), "decks/ stays where it is");
        let (collection, _) = split_key(into).context("That isn't a folder of decks.")?;
        let target = self.collection(collection)?;
        target.reads()?;
        let dir = self.folder_path(into)?;
        // A collection's decks/ is there with its first deck.
        if shown(into) == files::DIR {
            crate::links::create_dir_all(&dir)?;
        }
        let to = match crate::moves::destination(&self.root, &source, &dir) {
            Ok(to) => to,
            Err(why) if why.is_empty() => return Ok(None),
            Err(why) => bail!(why),
        };
        let name = to.file_name().unwrap_or_default().to_string_lossy().into_owned();
        ensure!(!taken(&dir, &name), "{} already has a {name}", shown(into));
        self.folder_in(into, if is_dir { &name } else { name.strip_suffix(".toml").unwrap_or(&name) }).map(Some)
    }

    /// Moves the deck or folder `from` into the folder `into`: of its
    /// collection as [`Self::destination`] lets it, one step in the history;
    /// of another as [`Self::transfer`] does. `None` when it is there already.
    pub fn move_into(&self, from: &str, is_dir: bool, into: &str) -> Result<Option<Moved>> {
        if split_key(from).map(|(home, _)| home) != split_key(into).map(|(there, _)| there) {
            let done = self.transfer(from, is_dir, into, How::Move)?;
            return Ok(done.map(|done| Moved { from: done.from, to: done.to }));
        }
        let Some(to) = self.destination(from, is_dir, into)? else { return Ok(None) };
        let place = shown(into);
        if is_dir {
            return self.move_folder_files(from, &to, &format!("Move folder {} to {place}", shown(from))).map(Some);
        }
        let message = format!("Move deck {} to {place}", self.deck_name(from));
        self.own_file(&deck_rel(from))?;
        self.own_file(&deck_rel(&to))?;
        // As it was before, so that the move alone is its next version.
        self.record_before(&format!("Save deck {}", self.deck_name(from)), &[deck_rel(from)]);
        let moves = self.move_deck_files(from, &to).with_context(|| format!("Can't move {}", deck_rel(from)))?;
        self.record_move(&message, &moves);
        Ok(Some(Moved { from: from.to_owned(), to }))
    }

    /// What the folder `into` is called in the message of what goes there
    /// from another collection.
    pub(super) fn place_name(&self, into: &str) -> String {
        let folder = split_key(into).map_or(into, |(folder, _)| folder);
        let name = self.collection(folder).map_or_else(|_| folder.to_owned(), |collection| collection.name);
        match shown(into) {
            files::DIR => format!("collection {name}"),
            dir => format!("{dir} in collection {name}"),
        }
    }

    /// Renames the folder `from` to `to` on disk, in its collection, committed
    /// as `message`.
    pub(super) fn move_folder_files(&self, from: &str, to: &str, message: &str) -> Result<Moved> {
        let (old, new) = (self.folder_path(from)?, self.folder_path(to)?);
        ensure!(old.is_dir(), "The folder {} isn't there any more", shown(from));
        if from != to {
            // Every deck still fits under the new name.
            let fits = |rel: &String| {
                key_of_rel(rel).is_none_or(|key| key_of_rel(&deck_rel(&rekey(&key, from, to))).is_some())
            };
            let before = self.files_in(from)?;
            ensure!(before.iter().all(fits), "{} would be too many folders deep", shown(from));
            self.record_before(&format!("Save the decks in {}", shown(from)), &before);
            let mut collections: Vec<&str> = [from, to].iter().filter_map(|key| Some(split_key(key)?.0)).collect();
            collections.dedup();
            let threads = self.threads(&collections);
            crate::links::rename(&old, &new).with_context(|| format!("Can't move the folder {}", shown(from)))?;
            let follow = self.follow_threads(threads, &[(old, new)], &[]);
            let (old, new) = (folder_rel(from), folder_rel(to));
            let moved = |rel: String| Some((rel.clone(), format!("{new}{}", rel.strip_prefix(&old)?)));
            let moves: Vec<(String, String)> = before.into_iter().filter_map(moved).chain(follow).collect();
            self.record_move(message, &moves);
        }
        Ok(Moved { from: from.to_owned(), to: to.to_owned() })
    }

    /// Every file in the folder `key`, at any depth, relative to the
    /// library; hidden ones aside. An error when something in it is a link,
    /// which could lead out of the library.
    pub fn files_in(&self, key: &str) -> Result<Vec<String>> {
        fn walk(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
            for entry in std::fs::read_dir(dir)? {
                let entry = entry?;
                if entry.file_name().to_string_lossy().starts_with('.') {
                    continue;
                }
                let kind = entry.file_type()?;
                ensure!(
                    !kind.is_symlink(),
                    "{} is a link, so its folder stays where it is",
                    entry.file_name().to_string_lossy()
                );
                if kind.is_dir() { walk(&entry.path(), out)? } else { out.push(entry.path()) }
            }
            Ok(())
        }
        let mut out = Vec::new();
        walk(&self.folder_path(key)?, &mut out)?;
        out.sort();
        Ok(out.iter().map(|path| crate::paths::rel(&self.root, path)).collect())
    }

    /// Moves the folder `key` into the library's archive, its files and its
    /// decks' review threads as one
    /// entry called "Aggro (2 decks)" ([`Self::restore`] brings them all
    /// back), committed as "Archive folder Aggro"; an empty one is only
    /// removed. The entry's id, if it made one.
    pub fn archive_folder(&self, key: &str) -> Result<Option<String>> {
        ensure!(split_key(key).is_some_and(|(_, dir)| !dir.is_empty()), "decks/ stays where it is");
        let dir = self.folder_path(key)?;
        let mut rels = self.files_in(key)?;
        // Named after a deck, as the archive lists decks.
        rels.sort_by_key(|rel| key_of_rel(rel).is_none());
        let keys: Vec<String> = rels.iter().filter_map(|rel| key_of_rel(rel)).collect();
        let decks = keys.len();
        rels.extend(keys.iter().flat_map(|key| self.thread_files(key)));
        let threads = self.threads(&split_key(key).map(|(collection, _)| collection).into_iter().collect::<Vec<_>>());
        let mut id = None;
        if let Some((first, rest)) = rels.split_first() {
            let count = if decks == 1 { "1 deck".to_owned() } else { format!("{decks} decks") };
            let name = format!("{} ({count})", shown(key));
            id = Some(Archive::new(&self.root).archive_with(first, rest.to_vec(), Some(name), Vec::new())?.id);
        }
        // Nothing is left in it but hidden files (`.DS_Store`).
        ensure!(self.files_in(key)?.is_empty(), "The folder {} got more files meanwhile", shown(key));
        crate::links::remove_dir_all(&dir).with_context(|| format!("Can't remove the folder {}", shown(key)))?;
        for comment in rels.iter().filter(|rel| super::deck_of_comment(rel).is_some()) {
            self.drop_empty(self.root.join(comment).parent().unwrap_or(&dir));
        }
        rels.extend(super::reviews::both(self.follow_threads(threads, &[], &[])));
        self.record(&format!("Archive folder {}", shown(key)), &rels);
        Ok(id)
    }

    /// Puts an archive entry back: a deck, or a folder's files, each at its
    /// place, or beside another that took it (`Burn-2`); committed.
    pub fn restore(&self, id: &str) -> Result<Restored> {
        let archive = Archive::new(&self.root);
        let entry = Some(id)
            .filter(|id| super::decks::plain_id(id))
            .and_then(|id| archive.entry(id))
            .filter(is_deck_entry)
            .context("That deck isn't among the deleted ones.")?;
        if let Some((collection, _)) = super::place(&entry.original) {
            // Its collection, deleted since, with its earlier versions.
            self.bring_back(collection);
        }
        let mut plan = archive.plan_restore(&entry, |_| None);
        let moved = self.plan_threads(&entry, &mut plan);
        let targets: Vec<String> =
            std::iter::once(&plan.target).chain(plan.with.iter().map(|(_, target)| target)).cloned().collect();
        for target in &targets {
            // Never out of the library, whatever the entry says.
            ensure!(crate::paths::is_inside(target), "{target} isn't a file of the Play library");
            if let Some(folder) = target.rsplit_once('/').and_then(|(folder, _)| folder_key_of_rel(folder)) {
                self.folder_path(&folder)?;
            }
        }
        let collection =
            targets[0].strip_prefix(COLLECTIONS_DIR).and_then(|rest| rest.strip_prefix('/')?.split('/').next());
        archive.finish_restore(&plan)?;
        let keys: Vec<String> = targets.iter().filter_map(|target| key_of_rel(target)).collect();
        let mut touched = targets.clone();
        touched.extend(moved);
        if let Some(collection) = collection {
            // Its collection, deleted since: back too.
            touched.extend(self.ensure_collection(collection)?);
        }
        // A folder's entry is called after the folder, a deck's as the deck.
        let deck = keys.first().map(|key| self.deck_name(key));
        let name = entry.card.clone().or_else(|| deck.clone()).unwrap_or_else(|| entry.file_name().to_owned());
        let what = if deck.as_ref() == Some(&name) { "deck" } else { "folder" };
        self.record(&format!("Restore {what} {name}"), &touched);
        if let Some(key) = keys.first().filter(|key| split_key(key).is_none()) {
            // An old deck: into a collection, as the move to collections does.
            if let Ok(Some(moved)) = self.migrate_constructed() {
                let key = moved.keys.get(key).cloned().ok_or_else(|| anyhow!("The restored deck went missing."))?;
                return Ok(Restored { keys: vec![key], name });
            }
        }
        Ok(Restored { keys, name })
    }
}

/// `key`, in the folder `from` or it, as it is once `from` is `to`.
pub fn rekey(key: &str, from: &str, to: &str) -> String {
    match key.strip_prefix(from).filter(|rest| rest.is_empty() || rest.starts_with('/')) {
        Some(rest) => format!("{to}{rest}"),
        None => key.to_owned(),
    }
}

/// Whether an archive entry is a deck's or a folder of decks'.
pub fn is_deck_entry(entry: &Entry) -> bool {
    let folder = entry.original.rsplit_once('/').and_then(|(folder, _)| folder_key_of_rel(folder));
    key_of_rel(&entry.original).is_some() || folder.is_some()
}

/// Whether something in the folder at `dir` is called `name`, whatever its
/// case, as a disk that ignores case would find it.
pub(super) fn taken(dir: &Path, name: &str) -> bool {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| entry.file_name().to_string_lossy().to_lowercase() == name.to_lowercase())
}
