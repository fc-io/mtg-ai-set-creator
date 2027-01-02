//! Deck collections: the folders the library's constructed decks are in.
//! Two things are told apart:
//!
//! - A **collection** is the folder: its decks, their review threads, its
//!   own history ([`super::repos`]), what is shared on GitHub. What is
//!   about it is in its `collection.toml`.
//! - Its **format** says which cards its decks may use ([`super::format`]),
//!   in `format.toml`. A collection has one; several may have the same.
//!
//! Each is a folder of `collections/`, named after the collection, with its
//! decks in `decks/<deck>.toml` ([`crate::decks`]):
//!
//! ```toml
//! # collections/SWE + NOR/collection.toml
//! name = "SWE + NOR"
//! ```
//!
//! - The library finds its collections by their `collection.toml`s
//!   ([`Library::collections`]); there is no list of them elsewhere. One
//!   made before that file, with its name in `format.toml`, is read as it
//!   is, and given one ([`super::layout`]).
//! - A new collection is named after its sets ([`auto_name`]: their codes
//!   joined by " + "), unless given a name; renaming it rewrites its
//!   `collection.toml` and renames its folder ([`folder_for`]). One still
//!   called after its sets is named after its new sets when they change.
//! - No two go by one name: a second "SWE + NOR" is called "SWE + NOR 2".
//!   Where files come to have the same name anyway (a shared one opened
//!   from GitHub keeps its name there, for everyone), the later folder is
//!   shown with a number ([`Collection::written`]).
//! - A deck is named by its **key**, `<folder>/<stem>` ([`deck_key`]),
//!   which games keep. The stem is the file's path in the collection's
//!   `decks/` ([`crate::decks`]): `Modern/Burn`, and `Modern/Aggro/Burn`
//!   for the deck in the subfolder `Aggro`. The collection's folder is
//!   always the first part ([`split_key`]), and never has a `/`, so a key
//!   names one deck. A key without a folder is a deck of the old `decks/`
//!   folder, from before there were any ([`super::Library::migrate_constructed`]).
//! - Reading never fails hard: a `collection.toml` that doesn't read lists
//!   its collection by its folder, with why ([`Collection::error`]), and is
//!   never written over until the collection is renamed; fields this
//!   version doesn't know are kept.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail, ensure};
use serde::{Deserialize, Serialize};

use super::format::{FORMAT_FILE, Format, unique};
use super::{Library, sets};
use crate::archive::Archive;
use crate::decks as files;

/// A collection's own file, in its folder.
pub const COLLECTION_FILE: &str = "collection.toml";
/// The folder the collections' folders are in.
pub const COLLECTIONS_DIR: &str = "collections";
/// The longest collection name, in bytes.
pub const MAX_NAME: usize = 120;
/// The longest folder name made from a name, in bytes.
const MAX_FOLDER: usize = 60;
const MAX_COLLECTIONS: usize = 200;

const HEADER: &str = "# A deck collection of Play Mode. Its decks are in decks/ beside this file, and\n# the sets their cards may come from in format.toml.\n";

/// A deck collection: a name, a folder and its format.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Collection {
    /// What it goes by here: its name, numbered where another has it.
    #[serde(default)]
    pub name: String,
    /// Its name in `collection.toml`, where `name` is numbered.
    #[serde(skip)]
    pub written: Option<String>,
    /// Its folder's name in `collections/`: not in the file, it is the file's.
    #[serde(skip)]
    pub folder: String,
    /// The cards its decks may use: its `format.toml`.
    #[serde(skip)]
    pub format: Format,
    /// Why its `collection.toml` doesn't read; it is then named after its
    /// folder.
    #[serde(skip)]
    pub error: Option<String>,
    /// Fields this version doesn't know are kept as they were.
    #[serde(flatten)]
    pub extra: BTreeMap<String, toml::Value>,
}

impl Collection {
    /// Whether it is still named after its sets, numbered or not.
    pub fn named_after_sets(&self) -> bool {
        let auto = auto_name(&self.format.sets);
        let number = self
            .name
            .strip_prefix(&auto)
            .and_then(|rest| if rest.is_empty() { Some("2") } else { rest.strip_prefix(' ') });
        number.and_then(|n| n.parse::<u32>().ok()).is_some_and(|n| n > 1)
    }

    /// What is wrong with its files, if one doesn't read.
    pub fn problem(&self) -> Option<&str> {
        self.error.as_deref().or(self.format.error.as_deref())
    }

    /// An error when one of its files doesn't read.
    pub(super) fn reads(&self) -> Result<()> {
        let file = if self.error.is_some() { COLLECTION_FILE } else { FORMAT_FILE };
        ensure!(self.problem().is_none(), "The collection {} doesn't read: fix its {file} first.", self.name);
        Ok(())
    }

    /// A `collection.toml`'s text read, for the folder `folder`, without
    /// its format. Never fails: one that doesn't read is the folder's name
    /// with why.
    pub fn parse(text: &str, folder: &str) -> Collection {
        match toml::from_str::<Collection>(text) {
            Ok(mut collection) => {
                collection.folder = folder.to_owned();
                collection.name = clean_name(&collection.name).unwrap_or_else(|_| folder.to_owned());
                collection
            }
            Err(err) => Collection {
                name: folder.to_owned(),
                folder: folder.to_owned(),
                error: Some(format!("{COLLECTION_FILE} doesn't read: {err}")),
                ..Collection::default()
            },
        }
    }

    /// The collection in the folder at `dir`, called `folder`: by its
    /// `collection.toml`, or its `format.toml` with a name from before that.
    /// `None` when it has neither.
    pub fn read(dir: &Path, folder: &str) -> Option<Collection> {
        let text = |file: &str| {
            let file = dir.join(file);
            file.symlink_metadata().is_ok().then(|| sets::read_bounded(&file))
        };
        let (own, format) = (text(COLLECTION_FILE), text(FORMAT_FILE));
        let mut format = match format {
            None if own.is_none() => return None,
            None => Format::default(),
            Some(Ok(text)) => Format::parse(&text),
            Some(Err(err)) => Format { error: Some(format!("{err:#}")), ..Format::default() },
        };
        format.known = super::share::known_sets(dir);
        let named = |name: String| Collection { name, folder: folder.to_owned(), ..Collection::default() };
        let own = match own {
            None => {
                named(format.old_name.as_deref().and_then(|name| clean_name(name).ok()).unwrap_or(folder.to_owned()))
            }
            Some(Ok(text)) => Collection::parse(&text, folder),
            Some(Err(err)) => Collection { error: Some(format!("{err:#}")), ..named(folder.to_owned()) },
        };
        Some(Collection { format, ..own })
    }

    /// Its name for everyone who shares it: the one in its file.
    pub fn written_name(&self) -> &str {
        self.written.as_deref().unwrap_or(&self.name)
    }

    /// Its `collection.toml`.
    pub fn to_toml(&self) -> String {
        let own = Collection { name: self.written_name().to_owned(), ..self.clone() };
        format!("{HEADER}\n{}", toml::to_string_pretty(&own).unwrap_or_default())
    }
}

/// The library's collections, in the order of their names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Collections {
    pub list: Vec<Collection>,
}

impl Collections {
    /// The collection in `folder`.
    pub fn get(&self, folder: &str) -> Option<&Collection> {
        self.list.iter().find(|collection| collection.folder == folder)
    }

    /// The folders taken.
    fn taken(&self, but: Option<&str>) -> Vec<String> {
        let folders = self.list.iter().map(|collection| collection.folder.clone());
        folders.filter(|folder| Some(folder.as_str()) != but).collect()
    }

    /// `name`, numbered when a collection but the one in `but` goes by it,
    /// ignoring case: "SWE + NOR 2".
    pub fn free_name(&self, name: &str, but: Option<&str>) -> String {
        let others = self.list.iter().filter(|collection| Some(collection.folder.as_str()) != but);
        numbered(name, &others.map(|collection| collection.name.as_str()).collect::<Vec<_>>())
    }

    /// Numbers the names of those whose files have the same one: the one
    /// whose folder is called so keeps it, another gets its folder's number.
    fn tell_apart(&mut self) {
        let mut order: Vec<usize> = (0..self.list.len()).collect();
        order.sort_by_key(|&ix| {
            let collection = &self.list[ix];
            (collection.folder != folder_for(&collection.name, &[]), collection.folder.len(), collection.folder.clone())
        });
        let mut said: Vec<String> = Vec::new();
        for ix in order {
            let name = self.list[ix].name.clone();
            if said.iter().any(|other| other.eq_ignore_ascii_case(&name)) {
                let others = self.list.iter().map(|other| other.name.as_str()).chain(said.iter().map(String::as_str));
                let others: Vec<&str> = others.collect();
                let folder = &self.list[ix].folder;
                let number = folder.strip_prefix(&folder_for(&name, &[])).and_then(|n| n.trim().parse::<u32>().ok());
                let own = number.map(|n| format!("{name} {n}"));
                let shown = own
                    .filter(|own| !others.iter().any(|other| other.eq_ignore_ascii_case(own)))
                    .unwrap_or_else(|| numbered(&name, &others));
                let collection = &mut self.list[ix];
                collection.written = Some(name);
                collection.name = shown;
            }
            said.push(self.list[ix].name.clone());
        }
    }
}

/// `name`, or with the first number that none of `taken` is called by,
/// ignoring case.
fn numbered(name: &str, taken: &[&str]) -> String {
    let free = |name: &String| !taken.iter().any(|other| other.eq_ignore_ascii_case(name));
    std::iter::once(name.to_owned()).chain((2..).map(|n| format!("{name} {n}"))).find(free).unwrap_or_default()
}

/// A collection's name made from its sets' codes: "SWE + NOR"; "No sets".
pub fn auto_name(codes: &[String]) -> String {
    match codes {
        [] => "No sets".to_owned(),
        codes => codes.join(" + "),
    }
}

/// A collection name as given: trimmed, not empty, not overlong.
pub(super) fn clean_name(name: &str) -> Result<String> {
    let name = name.trim();
    ensure!(!name.is_empty(), "A collection needs a name.");
    Ok(name[..name.floor_char_boundary(MAX_NAME)].trim_end().to_owned())
}

/// Whether `folder` may be a collection's folder: one plain name every
/// platform can make.
pub(super) fn is_folder(folder: &str) -> bool {
    !folder.is_empty()
        && folder.len() <= 96
        && !folder.starts_with('.')
        && folder.trim() == folder
        && !folder.ends_with('.')
        && !folder.chars().any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
        && !crate::platform::is_device_name(folder)
}

/// The folder for a collection called `name` ([`plain_name`]).
pub fn folder_for(name: &str, taken: &[String]) -> String {
    plain_name(name, taken, "Collection", " collection")
}

/// A file or folder name made from `name` that every platform can make:
/// what one can't hold on some platform replaced by `-`, at most 60
/// bytes, trimmed (`fallback` when nothing is left, `device` added to a
/// name Windows keeps for a device), and numbered ("SWE 2") when one in
/// `taken` has it, ignoring case.
pub fn plain_name(name: &str, taken: &[String], fallback: &str, device: &str) -> String {
    let mut base: String =
        name.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '-' } else { c }).collect();
    base.truncate(base.floor_char_boundary(MAX_FOLDER));
    let mut base = base.trim().trim_end_matches('.').trim().trim_start_matches('.').trim().to_owned();
    if base.is_empty() {
        base = fallback.to_owned();
    }
    if crate::platform::is_device_name(&base) {
        base.push_str(device);
    }
    let free = |folder: &String| is_folder(folder) && !taken.iter().any(|t| t.eq_ignore_ascii_case(folder));
    std::iter::once(base.clone()).chain((2..).map(|n| format!("{base} {n}"))).find(free).unwrap_or(base)
}

/// The stem of a deck called `name` in the folder `dir` of the decks
/// (`""` for `decks/` itself) of the collection whose folder is `root`: the
/// name as it is ([`plain_name`]), numbered when another deck in that
/// folder has it; `but` is the deck's own stem, when renaming.
pub fn deck_stem_for(root: &Path, dir: &str, name: &str, but: Option<&str>) -> String {
    let taken: Vec<String> = files::stems_in(root, dir)
        .into_iter()
        .filter(|stem| Some(stem.as_str()) != but)
        .map(|stem| files::base_of(&stem).to_owned())
        .collect();
    files::in_dir(dir, &plain_name(name, &taken, "Deck", " deck"))
}

/// A deck's key: `<folder>/<stem>`, the stem its path in the collection's
/// `decks/` (`Aggro/Burn`).
pub fn deck_key(folder: &str, stem: &str) -> String {
    format!("{folder}/{stem}")
}

/// A key's collection folder and stem (`Modern` and `Aggro/Burn`; the stem's
/// own folder is [`files::dir_of`] it); `None` for a key without a folder (a deck of
/// the old `decks/` folder).
pub fn split_key(key: &str) -> Option<(&str, &str)> {
    key.split_once('/')
}

/// The deck file a key names, relative to the library, with `/`.
pub fn deck_rel(key: &str) -> String {
    match split_key(key) {
        Some((folder, stem)) => format!("{COLLECTIONS_DIR}/{folder}/{}/{stem}.toml", files::DIR),
        None => format!("{}/{key}.toml", files::DIR),
    }
}

/// The key of the deck file at `rel` (relative to the library, with `/`):
/// `collections/<folder>/decks/<stem>.toml`, in any subfolder of `decks/`, or
/// an old `decks/<stem>.toml`, in none.
pub fn key_of_rel(rel: &str) -> Option<String> {
    let parts: Vec<&str> = rel.split('/').collect();
    let stem_ok = |file: &str| {
        let stem = file.strip_suffix(".toml")?;
        files::stem_of(Path::new("/"), &Path::new("/").join(files::DIR).join(file)).filter(|s| s == stem)
    };
    match parts[..] {
        [dir, file] if dir == files::DIR => stem_ok(file),
        [top, folder, dir, ref file @ ..] if top == COLLECTIONS_DIR && dir == files::DIR && is_folder(folder) => {
            stem_ok(&file.join("/")).map(|stem| deck_key(folder, &stem))
        }
        _ => None,
    }
}

/// The folder of the collection whose `collection.toml` or `format.toml`
/// `rel` is (relative to the library, with `/`).
pub fn collection_of_rel(rel: &str) -> Option<&str> {
    let (folder, file) = rel.strip_prefix(COLLECTIONS_DIR)?.strip_prefix('/')?.split_once('/')?;
    (is_folder(folder) && [COLLECTION_FILE, FORMAT_FILE].contains(&file)).then_some(folder)
}

/// [`collection_of_rel`] of a `format.toml` alone.
pub fn format_of_rel(rel: &str) -> Option<&str> {
    collection_of_rel(rel).filter(|_| rel.ends_with(FORMAT_FILE))
}

impl Library {
    /// `collections/`.
    pub fn collections_dir(&self) -> PathBuf {
        self.root.join(COLLECTIONS_DIR)
    }

    /// A collection's folder, `collections/<folder>`: its `format.toml`, and its
    /// decks in `decks/`.
    pub fn collection_dir(&self, folder: &str) -> PathBuf {
        self.collections_dir().join(folder)
    }

    /// A collection's `collection.toml`, relative to the library.
    pub fn collection_rel(folder: &str) -> String {
        format!("{COLLECTIONS_DIR}/{folder}/{COLLECTION_FILE}")
    }

    /// Its `format.toml`, relative to the library.
    pub fn format_rel(folder: &str) -> String {
        format!("{COLLECTIONS_DIR}/{folder}/{FORMAT_FILE}")
    }

    /// The collections: every folder of `collections/` with a
    /// `collection.toml` (or, from before it, a `format.toml`), by name.
    pub fn collections(&self) -> (Collections, Vec<String>) {
        let mut collections = Collections::default();
        let mut problems = Vec::new();
        let entries = std::fs::read_dir(self.collections_dir()).into_iter().flatten().flatten();
        for entry in entries {
            let Ok(folder) = entry.file_name().into_string() else { continue };
            if !is_folder(&folder) || !entry.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let Some(collection) = Collection::read(&entry.path(), &folder) else { continue };
            if collections.list.len() >= MAX_COLLECTIONS {
                problems.push(format!("More than {MAX_COLLECTIONS} collections; the rest are left out"));
                break;
            }
            for error in [&collection.error, &collection.format.error].into_iter().flatten() {
                problems.push(format!("{folder}: {error}"));
            }
            collections.list.push(collection);
        }
        collections.tell_apart();
        collections.list.sort_by_key(|collection| (collection.name.to_lowercase(), collection.folder.clone()));
        (collections, problems)
    }

    /// Writes a collection's `collection.toml` in its folder (made if need
    /// be), without committing. Its format is [`Self::save_format`]'s.
    pub fn save_collection(&self, collection: &Collection) -> Result<()> {
        self.write_in(&collection.folder, COLLECTION_FILE, &collection.to_toml())
    }

    /// Writes the `format.toml` of the collection in `folder`, without
    /// committing.
    pub fn save_format(&self, folder: &str, format: &Format) -> Result<()> {
        self.write_in(folder, FORMAT_FILE, &format.to_toml())
    }

    fn write_in(&self, folder: &str, file: &str, text: &str) -> Result<()> {
        ensure!(is_folder(folder), "Invalid collection folder: {folder}");
        let dir = self.collection_dir(folder);
        crate::links::create_dir_all(&dir.join(files::DIR)).with_context(|| format!("Can't make {}", dir.display()))?;
        crate::project::atomic_write(&dir.join(file), text)
            .with_context(|| format!("Can't write {COLLECTIONS_DIR}/{folder}/{file}"))
    }

    /// The collection in `folder`.
    pub fn collection(&self, folder: &str) -> Result<Collection> {
        self.collections().0.get(folder).cloned().with_context(|| format!("No collection has the folder {folder}."))
    }

    /// A new collection whose format is the sets with `codes`, called `name`
    /// (else after its sets), numbered when another is; its folder made;
    /// committed as "Create collection …".
    pub fn new_collection(&self, codes: &[String], name: Option<&str>) -> Result<Collection> {
        self.new_collection_with_format(Format::of(codes), name)
    }

    /// Create with the picker’s complete format, including any pending downloads.
    pub fn new_collection_with_format(&self, format: Format, name: Option<&str>) -> Result<Collection> {
        let collection = self.add_with_format(format, name)?;
        let files = Self::own_rels(&collection.folder);
        self.record(&format!("Create collection {}", collection.name), &files);
        Ok(collection)
    }

    /// [`Self::new_collection`] without its commit.
    pub(super) fn add_collection(&self, codes: &[String], name: Option<&str>) -> Result<Collection> {
        self.add_with_format(Format::of(codes), name)
    }

    fn add_with_format(&self, mut format: Format, name: Option<&str>) -> Result<Collection> {
        if format.official.is_some() {
            format.name_magic_sets(&self.sets().0);
        }
        let name = match name.map(str::trim).filter(|name| !name.is_empty()) {
            Some(name) => clean_name(name)?,
            None => auto_name(&format.sets),
        };
        let name = self.collections().0.free_name(&name, None);
        let folder = folder_for(&name, &self.taken_folders(None));
        let collection = Collection { name, folder, format, ..Collection::default() };
        self.save_format(&collection.folder, &collection.format)?;
        self.save_collection(&collection)?;
        Ok(collection)
    }

    /// A collection's own two files, relative to the library.
    pub(super) fn own_rels(folder: &str) -> [String; 2] {
        [Self::collection_rel(folder), Self::format_rel(folder)]
    }

    /// Every folder of `collections/`, a collection's or not.
    pub(super) fn taken_folders(&self, but: Option<&str>) -> Vec<String> {
        let mut taken = self.collections().0.taken(but);
        let dirs = std::fs::read_dir(self.collections_dir()).into_iter().flatten().flatten();
        taken.extend(dirs.filter_map(|entry| entry.file_name().into_string().ok()).filter(|d| Some(d.as_str()) != but));
        taken
    }

    /// Every file of a collection's folder the library records: its own two,
    /// its decks and their review threads, relative to the library.
    fn collection_files(&self, folder: &str) -> Vec<String> {
        let stems = files::stems(&self.collection_dir(folder)).into_iter();
        let decks = stems.map(|stem| deck_rel(&deck_key(folder, &stem)));
        Self::own_rels(folder).into_iter().chain(decks).chain(self.collection_comments(folder)).collect()
    }

    /// Renames the collection (numbered when another goes by the name), and
    /// its folder after it (so its decks' keys change); committed as "Rename
    /// collection A to B". The collection as it is now.
    pub fn rename_collection(&self, folder: &str, name: &str) -> Result<Collection> {
        let name = clean_name(name)?;
        let old = self.collection(folder)?;
        if old.name == name && old.error.is_none() {
            return Ok(old);
        }
        let before = self.collection_files(folder);
        let collection = self.rename_collection_quietly(old.clone(), &name)?;
        let mut touched = before;
        touched.extend(self.collection_files(&collection.folder));
        self.record(&format!("Rename collection {} to {}", old.name, collection.name), &touched);
        Ok(collection)
    }

    /// Renames without committing: the folder follows the name.
    pub(super) fn rename_collection_quietly(&self, mut collection: Collection, name: &str) -> Result<Collection> {
        let name = self.collections().0.free_name(name, Some(&collection.folder));
        let new_folder = folder_for(&name, &self.taken_folders(Some(&collection.folder)));
        // Not under a sync at work in it: its folder follows after
        // ([`Self::follow_name`]).
        if new_folder != collection.folder && !super::busy(&self.collection_dir(&collection.folder)) {
            self.rename_folder(&collection.folder, &new_folder)?;
            collection.folder = new_folder;
        }
        (collection.name, collection.written, collection.error) = (name, None, None);
        self.save_collection(&collection)?;
        Ok(collection)
    }

    /// Gives the collection's format other sets; a collection named after
    /// its sets is named (and its folder renamed) after the new ones.
    /// Committed as "Change the sets of collection …". The collection as it
    /// is now.
    pub fn set_format_sets(&self, folder: &str, codes: &[String]) -> Result<Collection> {
        self.edit_format(folder, codes, |_| {})
    }

    /// Apply the sets and their rules in one file write and one history step.
    pub fn edit_format(&self, folder: &str, codes: &[String], edit: impl FnOnce(&mut Format)) -> Result<Collection> {
        let old = self.collection(folder)?;
        let mut format = old.format.clone();
        edit(&mut format);
        format.sets = unique(codes);
        format.error = None;
        if old.format == format {
            return Ok(old);
        }
        let before = self.collection_files(folder);
        let collection = self.write_format_change(old, format)?;
        let mut touched = before;
        touched.extend(self.collection_files(&collection.folder));
        self.record(&format!("Change the sets of collection {}", collection.name), &touched);
        Ok(collection)
    }

    /// [`Self::set_format_sets`] without its commit.
    pub(super) fn set_format_sets_quietly(&self, folder: &str, codes: &[String]) -> Result<Collection> {
        let old = self.collection(folder)?;
        let codes = unique(codes);
        if old.format.sets == codes && old.format.error.is_none() {
            return Ok(old);
        }
        let mut format = old.format.clone();
        (format.sets, format.error) = (codes, None);
        self.write_format_change(old, format)
    }

    fn write_format_change(&self, old: Collection, format: Format) -> Result<Collection> {
        let folder = &old.folder;
        let mut new = Collection { format, ..old.clone() };
        self.sets_changed(&mut new, &old.format.sets)?;
        // Its name may still be in the file about to be written.
        if !self.root.join(Self::collection_rel(folder)).exists() {
            self.save_collection(&new)?;
        }
        self.save_format(folder, &new.format)?;
        if super::sets_rename(&old, &new.format.sets) {
            let name = new.format.preset().map_or_else(|| auto_name(&new.format.sets), |p| p.name.clone());
            self.rename_collection_quietly(new, &name)
        } else {
            Ok(new)
        }
    }

    /// Deletes a collection: its decks and its own files go to the
    /// library's archive (each deck restorable, its collection coming back
    /// with it), committed as "Delete collection …", and its folder, with its
    /// repository, is put aside ([`Self::put_aside`]). A shared one is
    /// deleted here only: its repository gets no commit of it, so nothing
    /// is deleted for the others, and it can be opened from GitHub again.
    pub fn delete_collection(&self, folder: &str) -> Result<()> {
        let collection = self.collection(folder)?;
        let dir = self.collection_dir(folder);
        ensure!(!super::busy(&dir), "{} is syncing: try again once it's done.", collection.name);
        let archive = Archive::new(&self.root);
        let shared = self.is_shared(folder);
        let mut touched = Vec::new();
        let decks = files::stems(&dir).into_iter().map(|stem| {
            let key = deck_key(folder, &stem);
            (deck_rel(&key), self.deck_name(&key))
        });
        let own = Self::own_rels(folder).into_iter().filter(|rel| self.root.join(rel).is_file());
        let own = own.map(|rel| (rel, collection.name.clone()));
        for (rel, name) in decks.chain(own).collect::<Vec<_>>() {
            match shared {
                // Copies: the files stay with its repository.
                true => {
                    let bytes = std::fs::read(self.root.join(&rel)).with_context(|| format!("Can't read {rel}"))?;
                    let comments = key_of_rel(&rel).map(|key| self.thread_files(&key)).unwrap_or_default();
                    let read = |rel: String| Some((std::fs::read_to_string(self.root.join(&rel)).ok()?, rel));
                    let comments: Vec<_> =
                        comments.into_iter().filter_map(read).map(|(text, rel)| (rel, text)).collect();
                    archive.keep_texts(&rel, &String::from_utf8_lossy(&bytes), &comments, Some(name))?;
                }
                // With its review thread.
                false => match key_of_rel(&rel) {
                    Some(key) => touched.extend(self.archive_deck(&key, name)?.1),
                    None => drop(archive.archive(&rel, Some(name), Vec::new())?),
                },
            }
            touched.push(rel);
        }
        if !shared {
            self.record(&format!("Delete collection {}", collection.name), &touched);
        }
        self.put_aside(folder)
    }

    /// The collection a restored deck's folder needs: its own files back
    /// from the archive (the newest kept), else a new one named after the
    /// folder, without sets. The files written, for the commit.
    pub(super) fn ensure_collection(&self, folder: &str) -> Result<Vec<String>> {
        let there = |rel: &String| self.root.join(rel).is_file();
        let [own, format] = Self::own_rels(folder);
        if there(&format) {
            // With its name in it, from before `collection.toml`.
            return Ok(if there(&own) { Vec::new() } else { self.give_file(folder)? });
        }
        let archive = Archive::new(&self.root);
        let mut written = Vec::new();
        for rel in [own, format].into_iter().filter(|rel| !there(rel)) {
            if let Some(entry) = archive.list().into_iter().find(|entry| entry.original == rel) {
                let plan = archive.plan_restore(&entry, |_| None);
                if plan.target == rel {
                    archive.finish_restore(&plan)?;
                    written.push(rel);
                }
            }
        }
        if self.collection(folder).is_err() {
            let new = Collection { name: folder.to_owned(), folder: folder.to_owned(), ..Collection::default() };
            self.save_format(folder, &new.format)?;
            self.save_collection(&new)?;
            written.extend(Self::own_rels(folder));
        }
        written.extend(self.give_file(folder)?);
        // Another has its name since.
        let back = self.collection(folder)?;
        if back.written.is_some() && !self.is_shared(folder) {
            self.save_collection(&Collection { written: None, ..back })?;
            written.push(Self::collection_rel(folder));
        }
        Ok(written)
    }

    /// A collection's decks, in every folder, in the sidebar's order
    /// ([`files::stems`]), each summed up against `pool`
    /// (the collection's cards); their stems are keys ([`deck_key`]).
    pub fn collection_decks(&self, folder: &str, sets: &super::Sets, pool: &super::Pool) -> Vec<super::DeckSummary> {
        let collection = self.collection(folder).ok();
        let format = collection.as_ref().map(|c| &c.format);
        let decks = self.read_decks(folder);
        decks.into_iter().map(|(stem, key, deck)| summed(stem, key, deck, sets, pool, format)).collect()
    }

    /// [`Self::collection_decks`] of `collection`, summed up against only the
    /// cards its decks name of its sets, read now: the same summaries for a
    /// fraction of the reads, and none for a collection without decks.
    pub fn deck_summaries(&self, collection: &Collection, sets: &super::Sets) -> Vec<super::DeckSummary> {
        let decks = self.read_decks(&collection.folder);
        let named = decks.iter().filter_map(|(_, _, deck)| deck.as_ref().ok());
        let keys: std::collections::BTreeSet<String> = named
            .flat_map(|deck| files::Part::ALL.into_iter().flat_map(|part| deck.lines(part).0))
            .map(|line| line.key())
            .collect();
        let cards = match keys.is_empty() {
            true => BTreeMap::new(),
            false => files::pool_of_keys(&sets.roots_of(&collection.format.sets), keys.iter().map(String::as_str)),
        };
        let (pool, format) = (super::Pool::of(cards), Some(&collection.format));
        decks.into_iter().map(|(stem, key, deck)| summed(stem, key, deck, sets, &pool, format)).collect()
    }

    /// The decks in the collection's folders, in the sidebar's order: each
    /// stem, key and file as read.
    fn read_decks(&self, folder: &str) -> Vec<(String, String, Result<files::DeckFile>)> {
        let stems = files::stems(&self.collection_dir(folder)).into_iter();
        stems
            .map(|stem| {
                let key = deck_key(folder, &stem);
                let deck = self.deck(&key);
                (stem, key, deck)
            })
            .collect()
    }

    /// Every collection's decks, collection by collection, each summed up
    /// against the cards it names of its collection's sets (read now, those
    /// alone: [`Self::deck_summaries`]): Home's list and a game's seats.
    pub fn all_decks(&self, sets: &super::Sets) -> Vec<(Collection, super::DeckSummary)> {
        let (collections, _) = self.collections();
        let mut out = Vec::new();
        for collection in collections.list {
            for deck in self.deck_summaries(&collection, sets) {
                out.push((collection.clone(), deck));
            }
        }
        out
    }

    /// Every collection's decks, collection by collection: for a game's seats.
    pub fn all_deck_keys(&self) -> Vec<(Collection, String)> {
        let (collections, _) = self.collections();
        collections
            .list
            .into_iter()
            .flat_map(|collection| {
                let stems = files::stems(&self.collection_dir(&collection.folder));
                stems.into_iter().map(move |stem| (collection.clone(), deck_key(&collection.folder, &stem)))
            })
            .collect()
    }

    /// The key a game's deck goes by now: a key as is; a stem from before
    /// collections, the deck of that stem the move to collections put in a collection.
    pub fn resolve_deck_key(&self, key: &str) -> Option<String> {
        if split_key(key).is_some() {
            return Some(key.to_owned());
        }
        let keys: Vec<String> = self.all_deck_keys().into_iter().map(|(_, key)| key).collect();
        let named = |is: &dyn Fn(&str) -> bool| keys.iter().find(|k| split_key(k).is_some_and(|(_, stem)| is(stem)));
        // Where the move put it, else the folder it was moved into since.
        named(&|stem| stem == key).or_else(|| named(&|stem| files::base_of(stem) == key)).cloned()
    }

    /// Moves a deck and its review thread to another collection, into its
    /// `decks/` itself ([`Self::transfer`]). Its new key.
    pub fn move_deck(&self, key: &str, to: &str) -> Result<String> {
        self.collection(to)?;
        if split_key(key).is_some_and(|(folder, _)| folder == to) {
            return Ok(key.to_owned());
        }
        let done = self.transfer(key, false, &deck_key(to, ""), super::How::Move)?;
        Ok(done.map_or_else(|| key.to_owned(), |done| done.to))
    }

    /// Where a key's deck file lives: the folder whose `decks/` holds it,
    /// and its stem.
    pub(super) fn deck_place(&self, key: &str) -> Result<(PathBuf, String)> {
        match split_key(key) {
            Some((folder, stem)) => {
                if !is_folder(folder) {
                    bail!("Invalid deck: {key}");
                }
                Ok((self.collection_dir(folder), stem.to_owned()))
            }
            None => Ok((self.root.clone(), key.to_owned())),
        }
    }
}

/// The summary of the deck `key` as read, against `pool`: why it doesn't
/// read, when it doesn't.
fn summed(
    stem: String,
    key: String,
    deck: Result<files::DeckFile>,
    sets: &super::Sets,
    pool: &super::Pool,
    format: Option<&Format>,
) -> super::DeckSummary {
    match deck {
        Ok(deck) => super::DeckSummary::in_format(&key, &deck, sets, pool, format),
        Err(err) => super::DeckSummary {
            name: files::base_of(&stem).to_owned(),
            stem: key,
            error: Some(format!("{err:#}")),
            ..Default::default()
        },
    }
}

/// `path` as a key, when it is a deck file of the library at `root`.
pub fn key_of_path(root: &Path, path: &Path) -> Option<String> {
    let rel = crate::paths::try_rel(root, path)?;
    key_of_rel(&rel)
}
