//! Formats: the Play library's constructed formats. A format is a
//! combination of sets the person picks (there are no built-in ones, no
//! rotation): its decks may hold the cards of those sets. Each is a folder
//! of `formats/`, named after the format, holding its `format.toml` (as a
//! set's folder holds `set.toml`) and its decks in `decks/<deck>.toml`
//! ([`crate::decks`]):
//!
//! ```toml
//! # formats/SWE + NOR/format.toml
//! name = "SWE + NOR"
//! sets = ["SWE", "NOR"]
//! ```
//!
//! - The library finds its formats by their `format.toml`s
//!   ([`Library::formats`]); there is no list of them elsewhere.
//! - A new format is named after its sets ([`auto_name`]: their codes
//!   joined by " + "), unless given a name; renaming it rewrites its
//!   `format.toml` and renames its folder ([`folder_for`]). A format still
//!   called after its sets is named after its new sets when they change.
//! - A deck is named by its **key**, `<folder>/<stem>` ([`deck_key`]),
//!   which games keep. The stem is the file's path in the format's
//!   `decks/` ([`crate::decks`]): `Modern/Burn`, and `Modern/Aggro/Burn`
//!   for the deck in the subfolder `Aggro`. The format's folder is always
//!   the first part ([`split_key`]), and never has a `/`, so a key names
//!   one deck. A key without a folder is a deck of the old `decks/`
//!   folder, from before formats ([`super::Library::migrate_constructed`]).
//! - Reading never fails hard: a `format.toml` that doesn't read lists its
//!   format by its folder, without sets, with why ([`Format::error`]), and
//!   is never written over until the format is changed; fields this
//!   version doesn't know are kept.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail, ensure};
use serde::{Deserialize, Serialize};

use super::Library;
use super::decks::shown;
use crate::archive::Archive;
use crate::decks::{self as files, DeckFile, Part};

/// A format's file, in its folder.
pub const FORMAT_FILE: &str = "format.toml";
/// The folder the formats' folders are in.
pub const FORMATS_DIR: &str = "formats";
/// The longest format name, in bytes.
pub const MAX_NAME: usize = 120;
/// The longest folder name made from a name, in bytes.
const MAX_FOLDER: usize = 60;
const MAX_FORMATS: usize = 200;
const MAX_SETS: usize = 100;

const HEADER: &str = "# A constructed format of Play Mode: its name and the codes of the sets its\n# cards come from. Its decks are in decks/ beside this file.\n";

/// A format: a name, its sets, and its folder.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Format {
    #[serde(default)]
    pub name: String,
    /// The codes of its sets ([`super::Sets`]), in the order picked.
    #[serde(default)]
    pub sets: Vec<String>,
    /// Its folder's name in `formats/`: not in the file, it is the file's.
    #[serde(skip)]
    pub folder: String,
    /// Why its `format.toml` doesn't read; it is then named after its
    /// folder, without sets.
    #[serde(skip)]
    pub error: Option<String>,
    /// The sets here a shared one is known to mean ([`super::share`]):
    /// their folders by code.
    #[serde(skip)]
    pub known: BTreeMap<String, PathBuf>,
    /// Fields this version doesn't know are kept as they were.
    #[serde(flatten)]
    pub extra: BTreeMap<String, toml::Value>,
}

impl Format {
    /// Whether a card key (`SWE:shock`) is of one of its sets.
    pub fn allows(&self, key: &str) -> bool {
        files::split_key(key).is_some_and(|(code, _)| self.sets.iter().any(|set| set == code))
    }

    /// Whether it is still named after its sets.
    pub fn named_after_sets(&self) -> bool {
        self.name == auto_name(&self.sets)
    }

    /// A `format.toml`'s text read, for the folder `folder`. Never fails:
    /// one that doesn't read is the folder's name with why.
    pub fn parse(text: &str, folder: &str) -> Format {
        match toml::from_str::<Format>(text) {
            Ok(mut format) => {
                format.folder = folder.to_owned();
                format.name = clean_name(&format.name).unwrap_or_else(|_| folder.to_owned());
                let mut seen = Vec::new();
                format.sets.retain(|code| {
                    super::sets::is_code(code) && !seen.contains(code) && {
                        seen.push(code.clone());
                        true
                    }
                });
                format.sets.truncate(MAX_SETS);
                format
            }
            Err(err) => Format {
                name: folder.to_owned(),
                folder: folder.to_owned(),
                error: Some(format!("{FORMAT_FILE} doesn't read: {err}")),
                ..Format::default()
            },
        }
    }

    pub fn to_toml(&self) -> String {
        format!("{HEADER}\n{}", toml::to_string_pretty(self).unwrap_or_default())
    }
}

/// The library's formats, in the order of their names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Formats {
    pub list: Vec<Format>,
}

impl Formats {
    /// The format in `folder`.
    pub fn get(&self, folder: &str) -> Option<&Format> {
        self.list.iter().find(|format| format.folder == folder)
    }

    /// The folders taken.
    fn taken(&self, but: Option<&str>) -> Vec<String> {
        self.list.iter().map(|format| format.folder.clone()).filter(|folder| Some(folder.as_str()) != but).collect()
    }
}

/// Codes once each, in their order.
fn unique(codes: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for code in codes {
        if !out.contains(code) {
            out.push(code.clone());
        }
    }
    out
}

/// A format's name made from its sets' codes: "SWE + NOR"; "No sets".
pub fn auto_name(codes: &[String]) -> String {
    match codes {
        [] => "No sets".to_owned(),
        codes => codes.join(" + "),
    }
}

/// A format name as given: trimmed, not empty, not overlong.
fn clean_name(name: &str) -> Result<String> {
    let name = name.trim();
    ensure!(!name.is_empty(), "A format needs a name.");
    Ok(name[..name.floor_char_boundary(MAX_NAME)].trim_end().to_owned())
}

/// Whether `folder` may be a format's folder: one plain name every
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

/// The folder for a format called `name` ([`plain_name`]).
pub fn folder_for(name: &str, taken: &[String]) -> String {
    plain_name(name, taken, "Format", " format")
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
/// (`""` for `decks/` itself) of the format whose folder is `root`: the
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

/// A deck's key: `<folder>/<stem>`, the stem its path in the format's
/// `decks/` (`Aggro/Burn`).
pub fn deck_key(folder: &str, stem: &str) -> String {
    format!("{folder}/{stem}")
}

/// A key's format folder and stem (`Modern` and `Aggro/Burn`; the stem's
/// own folder is [`files::dir_of`] it); `None` for a key without a folder (a deck of
/// the old `decks/` folder).
pub fn split_key(key: &str) -> Option<(&str, &str)> {
    key.split_once('/')
}

/// The deck file a key names, relative to the library, with `/`.
pub fn deck_rel(key: &str) -> String {
    match split_key(key) {
        Some((folder, stem)) => format!("{FORMATS_DIR}/{folder}/{}/{stem}.toml", files::DIR),
        None => format!("{}/{key}.toml", files::DIR),
    }
}

/// The key of the deck file at `rel` (relative to the library, with `/`):
/// `formats/<folder>/decks/<stem>.toml`, in any subfolder of `decks/`, or
/// an old `decks/<stem>.toml`, in none.
pub fn key_of_rel(rel: &str) -> Option<String> {
    let parts: Vec<&str> = rel.split('/').collect();
    let stem_ok = |file: &str| {
        let stem = file.strip_suffix(".toml")?;
        files::stem_of(Path::new("/"), &Path::new("/").join(files::DIR).join(file)).filter(|s| s == stem)
    };
    match parts[..] {
        [dir, file] if dir == files::DIR => stem_ok(file),
        [top, folder, dir, ref file @ ..] if top == FORMATS_DIR && dir == files::DIR && is_folder(folder) => {
            stem_ok(&file.join("/")).map(|stem| deck_key(folder, &stem))
        }
        _ => None,
    }
}

/// The format folder whose `format.toml` `rel` is (relative to the
/// library, with `/`).
pub fn format_of_rel(rel: &str) -> Option<&str> {
    let folder = rel.strip_prefix(FORMATS_DIR)?.strip_prefix('/')?.strip_suffix(FORMAT_FILE)?.strip_suffix('/')?;
    is_folder(folder).then_some(folder)
}

/// A legality lint: a card a deck holds that isn't of its format's sets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Illegal {
    pub part: Part,
    /// The card's key, `DAN:shock`.
    pub key: String,
    pub message: String,
}

/// The cards of `deck` (in every section) that `format`'s sets don't have:
/// a card of another set, or a line without a set code. `names` gives a
/// card's name by key, where known.
pub fn legality(deck: &DeckFile, format: &Format, names: impl Fn(&str) -> Option<String>) -> Vec<Illegal> {
    let mut out = Vec::new();
    for part in Part::ALL {
        for line in deck.lines(part).0 {
            let key = line.key();
            // One with only a name is hinted at as that ([`files::HintKind`]).
            if format.allows(&key) || files::name_of(&key).is_some() {
                continue;
            }
            let card = names(&key).map_or_else(|| key.clone(), |name| format!("{name} ({key})"));
            let why = match &line.set {
                Some(code) => format!("{code} isn't one of its sets ({})", format.sets.join(", ")),
                None => "the line names no set".to_owned(),
            };
            let message = format!("{card} in {} isn't legal in {}: {why}.", part.title(), format.name);
            out.push(Illegal { part, key, message });
        }
    }
    out
}

impl Library {
    /// `formats/`.
    pub fn formats_dir(&self) -> PathBuf {
        self.root.join(FORMATS_DIR)
    }

    /// A format's folder, `formats/<folder>`: its `format.toml`, and its
    /// decks in `decks/`.
    pub fn format_dir(&self, folder: &str) -> PathBuf {
        self.formats_dir().join(folder)
    }

    /// A format's `format.toml`, relative to the library.
    pub fn format_rel(folder: &str) -> String {
        format!("{FORMATS_DIR}/{folder}/{FORMAT_FILE}")
    }

    /// The formats: every folder of `formats/` with a `format.toml`, by name.
    pub fn formats(&self) -> (Formats, Vec<String>) {
        let mut formats = Formats::default();
        let mut problems = Vec::new();
        let entries = std::fs::read_dir(self.formats_dir()).into_iter().flatten().flatten();
        for entry in entries {
            let Ok(folder) = entry.file_name().into_string() else { continue };
            if !is_folder(&folder) || !entry.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let file = entry.path().join(FORMAT_FILE);
            if file.symlink_metadata().is_err() {
                continue;
            }
            if formats.list.len() >= MAX_FORMATS {
                problems.push(format!("More than {MAX_FORMATS} formats; the rest are left out"));
                break;
            }
            let mut format = match super::sets::read_bounded(&file) {
                Ok(text) => Format::parse(&text, &folder),
                Err(err) => Format {
                    name: folder.clone(),
                    folder: folder.clone(),
                    error: Some(format!("{err:#}")),
                    ..Format::default()
                },
            };
            format.known = super::share::known_sets(&entry.path());
            if let Some(error) = &format.error {
                problems.push(format!("{folder}: {error}"));
            }
            formats.list.push(format);
        }
        formats.list.sort_by_key(|format| (format.name.to_lowercase(), format.folder.clone()));
        (formats, problems)
    }

    /// Writes a format's `format.toml` in its folder (made if need be),
    /// without committing.
    pub fn save_format(&self, format: &Format) -> Result<()> {
        ensure!(is_folder(&format.folder), "Invalid format folder: {}", format.folder);
        let dir = self.format_dir(&format.folder);
        crate::links::create_dir_all(&dir.join(files::DIR)).with_context(|| format!("Can't make {}", dir.display()))?;
        crate::project::atomic_write(&dir.join(FORMAT_FILE), &format.to_toml())
            .with_context(|| format!("Can't write {}", Self::format_rel(&format.folder)))
    }

    /// The format in `folder`.
    pub fn format(&self, folder: &str) -> Result<Format> {
        self.formats().0.get(folder).cloned().with_context(|| format!("No format has the folder {folder}."))
    }

    /// A new format of the sets with `codes`, called `name` (else after
    /// its sets), with its folder made; committed as "Create format …".
    pub fn new_format(&self, codes: &[String], name: Option<&str>) -> Result<Format> {
        let format = self.add_format(codes, name)?;
        self.record(&format!("Create format {}", format.name), &[Self::format_rel(&format.folder)]);
        Ok(format)
    }

    /// [`Self::new_format`] without its commit.
    pub(super) fn add_format(&self, codes: &[String], name: Option<&str>) -> Result<Format> {
        let codes = unique(codes);
        let name = match name.map(str::trim).filter(|name| !name.is_empty()) {
            Some(name) => clean_name(name)?,
            None => auto_name(&codes),
        };
        let folder = folder_for(&name, &self.taken_folders(None));
        let format = Format { name, folder, sets: codes, ..Format::default() };
        self.save_format(&format)?;
        Ok(format)
    }

    /// Every folder of `formats/`, a format's or not.
    pub(super) fn taken_folders(&self, but: Option<&str>) -> Vec<String> {
        let mut taken = self.formats().0.taken(but);
        let dirs = std::fs::read_dir(self.formats_dir()).into_iter().flatten().flatten();
        taken.extend(dirs.filter_map(|entry| entry.file_name().into_string().ok()).filter(|d| Some(d.as_str()) != but));
        taken
    }

    /// Every file of a format's folder the library records: its
    /// `format.toml`, its decks and their review threads, relative to the
    /// library.
    fn format_files(&self, folder: &str) -> Vec<String> {
        let decks = files::stems(&self.format_dir(folder)).into_iter().map(|stem| deck_rel(&deck_key(folder, &stem)));
        std::iter::once(Self::format_rel(folder)).chain(decks).chain(self.format_comments(folder)).collect()
    }

    /// Renames the format, and its folder after it (so its decks' keys
    /// change); committed as "Rename format A to B". The format as it is
    /// now.
    pub fn rename_format(&self, folder: &str, name: &str) -> Result<Format> {
        let name = clean_name(name)?;
        let old = self.format(folder)?;
        if old.name == name && old.error.is_none() {
            return Ok(old);
        }
        let before = self.format_files(folder);
        let format = self.rename_format_quietly(old.clone(), &name)?;
        let mut touched = before;
        touched.extend(self.format_files(&format.folder));
        self.record(&format!("Rename format {} to {}", old.name, format.name), &touched);
        Ok(format)
    }

    /// Renames without committing: the folder follows the name.
    fn rename_format_quietly(&self, mut format: Format, name: &str) -> Result<Format> {
        let new_folder = folder_for(name, &self.taken_folders(Some(&format.folder)));
        // Not under a sync at work in it: its folder follows after
        // ([`Self::follow_name`]).
        if new_folder != format.folder && !super::busy(&self.format_dir(&format.folder)) {
            self.rename_folder(&format.folder, &new_folder)?;
            format.folder = new_folder;
        }
        format.name = name.to_owned();
        format.error = None;
        self.save_format(&format)?;
        Ok(format)
    }

    /// Gives the format other sets; a format named after its sets is
    /// named (and its folder renamed) after the new ones. Committed as
    /// "Change the sets of format …". The format as it is now.
    pub fn set_format_sets(&self, folder: &str, codes: &[String]) -> Result<Format> {
        let old = self.format(folder)?;
        if old.sets == unique(codes) && old.error.is_none() {
            return Ok(old);
        }
        let before = self.format_files(folder);
        let format = self.set_format_sets_quietly(folder, codes)?;
        let mut touched = before;
        touched.extend(self.format_files(&format.folder));
        self.record(&format!("Change the sets of format {}", format.name), &touched);
        Ok(format)
    }

    /// [`Self::set_format_sets`] without its commit.
    pub(super) fn set_format_sets_quietly(&self, folder: &str, codes: &[String]) -> Result<Format> {
        let old = self.format(folder)?;
        let codes = unique(codes);
        if old.sets == codes && old.error.is_none() {
            return Ok(old);
        }
        let mut format = Format { sets: codes.clone(), error: None, ..old.clone() };
        self.sets_changed(&mut format, &old.sets)?;
        match super::sets_rename(&old, &codes) {
            true => format = self.rename_format_quietly(format, &auto_name(&codes))?,
            false => self.save_format(&format)?,
        }
        Ok(format)
    }

    /// Deletes a format: its decks and its `format.toml` go to the
    /// library's archive (each deck restorable, its format coming back
    /// with it), committed as "Delete format …", and its folder, with its
    /// repository, is put aside ([`Self::put_aside`]). A shared one is
    /// deleted here only: its repository gets no commit of it, so nothing
    /// is deleted for the others, and it can be opened from GitHub again.
    pub fn delete_format(&self, folder: &str) -> Result<()> {
        let format = self.format(folder)?;
        let dir = self.format_dir(folder);
        ensure!(!super::busy(&dir), "{} is syncing: try again once it's done.", format.name);
        let archive = Archive::new(&self.root);
        let shared = self.is_shared(folder);
        let mut touched = Vec::new();
        let decks = files::stems(&dir).into_iter().map(|stem| {
            let key = deck_key(folder, &stem);
            (deck_rel(&key), self.deck_name(&key))
        });
        let format_file = (Self::format_rel(folder), format.name.clone());
        for (rel, name) in decks.chain([format_file]).collect::<Vec<_>>() {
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
            self.record(&format!("Delete format {}", format.name), &touched);
        }
        self.put_aside(folder)
    }

    /// The format a restored deck's folder needs: its `format.toml` back
    /// from the archive (the newest kept), else a new one named after the
    /// folder, without sets. The files written, for the commit.
    pub(super) fn ensure_format(&self, folder: &str) -> Result<Vec<String>> {
        let rel = Self::format_rel(folder);
        if self.root.join(&rel).is_file() {
            return Ok(Vec::new());
        }
        let archive = Archive::new(&self.root);
        if let Some(entry) = archive.list().into_iter().find(|entry| entry.original == rel) {
            let plan = archive.plan_restore(&entry, |_| None);
            if plan.target == rel {
                archive.finish_restore(&plan)?;
                return Ok(vec![rel]);
            }
        }
        self.save_format(&Format { name: folder.to_owned(), folder: folder.to_owned(), ..Format::default() })?;
        Ok(vec![rel])
    }

    /// A format's decks, in every folder, in the sidebar's order
    /// ([`files::stems`]), each summed up against `pool`
    /// (the format's cards); their stems are keys ([`deck_key`]).
    pub fn format_decks(&self, folder: &str, sets: &super::Sets, pool: &super::Pool) -> Vec<super::DeckSummary> {
        let format = self.format(folder).ok();
        files::stems(&self.format_dir(folder))
            .into_iter()
            .map(|stem| {
                let key = deck_key(folder, &stem);
                match self.deck(&key) {
                    Ok(deck) => super::DeckSummary::in_format(&key, &deck, sets, pool, format.as_ref()),
                    Err(err) => super::DeckSummary {
                        name: files::base_of(&stem).to_owned(),
                        stem: key,
                        error: Some(format!("{err:#}")),
                        ..Default::default()
                    },
                }
            })
            .collect()
    }

    /// Every format's decks, format by format, each summed up against its
    /// format's cards (read now, without a stamp): Home's list and a
    /// game's seats.
    pub fn all_decks(&self, sets: &super::Sets) -> Vec<(Format, super::DeckSummary)> {
        let (formats, _) = self.formats();
        let mut out = Vec::new();
        for format in formats.list {
            let pool = super::Pool::load_unstamped(sets, &format.sets);
            for deck in self.format_decks(&format.folder, sets, &pool) {
                out.push((format.clone(), deck));
            }
        }
        out
    }

    /// Every format's decks, format by format: for a game's seats.
    pub fn all_deck_keys(&self) -> Vec<(Format, String)> {
        let (formats, _) = self.formats();
        formats
            .list
            .into_iter()
            .flat_map(|format| {
                let stems = files::stems(&self.format_dir(&format.folder));
                stems.into_iter().map(move |stem| (format.clone(), deck_key(&format.folder, &stem)))
            })
            .collect()
    }

    /// The key a game's deck goes by now: a key as is; a stem from before
    /// formats, the deck of that stem the move to formats put in a format.
    pub fn resolve_deck_key(&self, key: &str) -> Option<String> {
        if split_key(key).is_some() {
            return Some(key.to_owned());
        }
        let keys: Vec<String> = self.all_deck_keys().into_iter().map(|(_, key)| key).collect();
        let named = |is: &dyn Fn(&str) -> bool| keys.iter().find(|k| split_key(k).is_some_and(|(_, stem)| is(stem)));
        // Where the move put it, else the folder it was moved into since.
        named(&|stem| stem == key).or_else(|| named(&|stem| files::base_of(stem) == key)).cloned()
    }

    /// Moves a deck and its review thread to another format, into its
    /// `decks/` itself (as its file name there, or a free one); committed as "Move deck … to format …". Its new key.
    pub fn move_deck(&self, key: &str, to: &str) -> Result<String> {
        let (_, stem) = self.deck_place(key)?;
        let target = self.format(to)?;
        ensure!(target.error.is_none(), "The format {} doesn't read: fix its {FORMAT_FILE} first.", target.name);
        if split_key(key).is_some_and(|(folder, _)| folder == to) {
            return Ok(key.to_owned());
        }
        let deck = self.deck(key)?;
        let to_root = self.format_dir(to);
        let base = files::base_of(&stem);
        let new_stem = if files::top_stems(&to_root).iter().any(|s| s.eq_ignore_ascii_case(base)) {
            deck_stem_for(&to_root, "", &shown(&deck, &stem), None)
        } else {
            base.to_owned()
        };
        let new_key = deck_key(to, &new_stem);
        crate::links::create_dir_all(&to_root.join(files::DIR))?;
        ensure!(!files::path(&to_root, &new_stem).exists(), "{} is already there.", deck_rel(&new_key));
        // As it was before, so that the move alone is its next version.
        self.record(&format!("Save deck {}", shown(&deck, &stem)), &[deck_rel(key)]);
        let moves = self.move_deck_files(key, &new_key).with_context(|| format!("Can't move {}", deck_rel(key)))?;
        self.record_move(&format!("Move deck {} to format {}", shown(&deck, &stem), target.name), &moves);
        Ok(new_key)
    }

    /// Where a key's deck file lives: the folder whose `decks/` holds it,
    /// and its stem.
    pub(super) fn deck_place(&self, key: &str) -> Result<(PathBuf, String)> {
        match split_key(key) {
            Some((folder, stem)) => {
                if !is_folder(folder) {
                    bail!("Invalid deck: {key}");
                }
                Ok((self.format_dir(folder), stem.to_owned()))
            }
            None => Ok((self.root.clone(), key.to_owned())),
        }
    }
}

/// `path` as a key, when it is a deck file of the library at `root`.
pub fn key_of_path(root: &Path, path: &Path) -> Option<String> {
    let rel = crate::paths::try_rel(root, path)?;
    key_of_rel(&rel)
}
