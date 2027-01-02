//! What a shared collection needs beside its repository
//! (`crates/sync` shares and syncs it, as a set):
//!
//! - Putting one opened from GitHub into the library ([`Library::incoming`],
//!   [`Library::take_in`]): downloaded beside the collections, looked at, then
//!   given a folder of its own name, numbered when another has it; never
//!   over anything.
//! - Which sets it means. A deck names a card `SWE:shock`, by the code this
//!   computer knows its set by, and another computer may have no such set,
//!   or another set under that code. A code alone can't tell. So a shared
//!   collection says what its sets are called (`[set_names]` in its
//!   `format.toml`; no addresses), and each computer remembers which set of
//!   its own is that one (`.mtg/known-sets.toml`, which is never shared):
//!   the sharer's are, and one of the same name is. A set of another name
//!   under the code is used, as there is no other, and said
//!   ([`Collection::set_hints`]). Two different sets of the same code and the
//!   same name can't be told apart.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use anyhow::{Context as _, Result, bail};

use super::collections::{COLLECTION_FILE, folder_for};
use super::format::FORMAT_FILE;
use super::repos::has_own;
use super::{Collection, Format, KnownSet, Library, Sets};
use crate::decks::{DeckFile, Part};
use crate::history::APP_DIR;
use crate::project::SET_FILE;

/// The table of `format.toml` with its sets' names by code.
const NAMES: &str = "set_names";
/// The table with those that are real Magic sets: their codes at Scryfall,
/// by their codes here. They are never uploaded
/// ([`crate::magic_set::check_shareable`]); whoever opens the collection can
/// add them from Scryfall too.
const MAGIC: &str = "magic_sets";
/// In a collection's `.mtg/`: the sets here it means, by code.
const KNOWN: &str = "known-sets.toml";
/// Where collections download to, in the library's `.mtg/`.
const INCOMING: &str = "incoming";

/// The sets a collection is known to mean here: each code's folder.
pub(super) fn known_sets(collection_dir: &Path) -> BTreeMap<String, PathBuf> {
    let file = collection_dir.join(APP_DIR).join(KNOWN);
    super::sets::read_bounded(&file).ok().and_then(|text| toml::from_str(&text).ok()).unwrap_or_default()
}

impl Format {
    /// What the format says its set `code` is called, where it was shared.
    pub fn set_name(&self, code: &str) -> Option<&str> {
        let name = self.extra.get(NAMES)?.get(code)?.as_str()?.trim();
        (!name.is_empty()).then_some(name)
    }

    /// "Swedish Tales (SWE)", or the code alone.
    pub fn set_label(&self, code: &str) -> String {
        self.set_name(code).map_or_else(|| code.to_owned(), |name| format!("{name} ({code})"))
    }

    /// Writes down what its sets are called: those of `sets`, for each code
    /// with no name yet. Whether anything changed.
    fn name_sets(&mut self, sets: &Sets) -> bool {
        let before = self.extra.get(NAMES).cloned();
        let mut names = before.as_ref().and_then(|names| names.as_table().cloned()).unwrap_or_default();
        names.retain(|code, _| self.sets.iter().any(|set| set == code));
        for code in &self.sets {
            if let Some(set) = sets.get(code).filter(|set| !set.name.trim().is_empty())
                && !names.contains_key(code)
            {
                names.insert(code.clone(), toml::Value::String(set.name.trim().to_owned()));
            }
        }
        let names = (!names.is_empty()).then_some(toml::Value::Table(names));
        match &names {
            Some(names) => self.extra.insert(NAMES.to_owned(), names.clone()),
            None => self.extra.remove(NAMES),
        };
        before != names
    }

    /// The code at Scryfall of its set `code`, where that is a real Magic
    /// set.
    pub fn magic_set(&self, code: &str) -> Option<&str> {
        self.extra.get(MAGIC)?.get(code)?.as_str()
    }

    /// Lists the Magic set `scryfall`, called `name`, as its set `code`,
    /// before it is on this computer.
    pub fn expect_magic_set(&mut self, code: &str, scryfall: &str, name: &str) {
        for (table, value) in [(MAGIC, scryfall), (NAMES, name)] {
            let entry = self.extra.entry(table.to_owned()).or_insert_with(|| toml::Table::new().into());
            if let Some(table) = entry.as_table_mut() {
                table.insert(code.to_owned(), toml::Value::String(value.to_owned()));
            }
        }
    }

    /// Writes down which of its sets are Magic's. One that isn't here stays
    /// as it was written.
    pub(super) fn name_magic_sets(&mut self, sets: &Sets) {
        let mut magic = self.extra.get(MAGIC).and_then(|sets| sets.as_table().cloned()).unwrap_or_default();
        magic.retain(|code, _| self.sets.iter().any(|set| set == code));
        for code in &self.sets {
            let Some(set) = sets.get(code).filter(|set| !set.is_missing()) else { continue };
            let meta = crate::project::load_set(&set.path).unwrap_or_default();
            match crate::magic_set::scryfall_code(&meta) {
                Some(scryfall) => {
                    magic.insert(code.clone(), toml::Value::String(scryfall.to_owned()));
                }
                None => {
                    magic.remove(code);
                }
            }
        }
        match magic.is_empty() {
            true => self.extra.remove(MAGIC),
            false => self.extra.insert(MAGIC.to_owned(), toml::Value::Table(magic)),
        };
    }

    /// Whether `set`, known here by the code, is the one the format means:
    /// it doesn't say, or it is of that name, or is known to be.
    fn means(&self, set: &KnownSet) -> bool {
        self.set_name(&set.code).is_none_or(|name| name.eq_ignore_ascii_case(set.name.trim()))
            || self.known.get(&set.code) == Some(&set.path)
    }

    /// What there is to say of the sets `deck` names: each code whose cards
    /// can't be read, or that is another set here than the format's, with a
    /// hint.
    pub fn set_hints(&self, deck: &DeckFile, sets: &Sets) -> Vec<(String, String)> {
        let mut hints = super::decks::set_hints(deck, sets);
        for (code, hint) in &mut hints {
            if let (Some(name), None) = (self.set_name(code), sets.get(code)) {
                *hint = format!("The set {name} ({code}) isn't on this computer. {}", super::decks::stay(deck, code));
            }
        }
        let mut codes: Vec<String> =
            Part::ALL.into_iter().flat_map(|part| deck.lines(part).0).filter_map(|line| line.set).collect();
        codes.sort();
        codes.dedup();
        for code in codes {
            if let (Some(set), Some(name)) = (sets.get(&code), self.set_name(&code))
                && !self.means(set)
                && !hints.iter().any(|(said, _)| *said == code)
            {
                let here = if set.name.trim().is_empty() { "another set" } else { set.name.trim() };
                let hint = format!(
                    "{code} is {here} on this computer, and {name} in this format: its cards may not be the ones \
                     meant. If it is the same set, take it off in Edit Format's Sets… and pick it again."
                );
                hints.push((code, hint));
            }
        }
        hints
    }

    /// The sets `deck` names that aren't on this computer, as the format
    /// calls them.
    pub fn missing_sets(&self, deck: &DeckFile, sets: &Sets) -> Vec<String> {
        let gone = super::decks::set_hints(deck, sets).into_iter();
        gone.map(|(code, _)| match sets.get(&code) {
            Some(set) => set.label(),
            None => self.set_label(&code),
        })
        .collect()
    }
}

impl Library {
    /// Makes the set at `path` one of those Play Mode knows; the code it
    /// goes by here.
    pub fn know_set(&self, path: &Path, name: &str, code: &str) -> Result<String> {
        let candidate = super::Candidate { path: path.to_path_buf(), name: name.to_owned(), code: code.to_owned() };
        let (sets, ..) = self.register(&[candidate])?;
        code_of(&sets, path)
    }

    /// [`Self::know_set`], its commit left to [`Self::commit_sets`]: for the
    /// sets of an import, committed together.
    pub fn know_set_uncommitted(&self, path: &Path, name: &str, code: &str) -> Result<String> {
        let candidate = super::Candidate { path: path.to_path_buf(), name: name.to_owned(), code: code.to_owned() };
        let (sets, ..) = self.register_uncommitted(&[candidate])?;
        code_of(&sets, path)
    }

    /// Says of the collection's sets `coming`, which are being downloaded, what
    /// they are: each code with its code at Scryfall and its name.
    pub fn expect_magic_sets(&self, folder: &str, coming: &[(String, String, String)]) -> Result<()> {
        let mut format = self.collection(folder)?.format;
        for (code, scryfall, name) in coming {
            format.expect_magic_set(code, scryfall, name);
        }
        self.save_format(folder, &format)
    }

    /// Before a collection is shared: its `format.toml` says what its sets are
    /// called, and they are known to be the ones here.
    pub fn name_sets(&self, folder: &str) -> Result<()> {
        let mut collection = self.collection(folder)?;
        collection.reads()?;
        let (sets, _) = self.sets();
        let format = &mut collection.format;
        let before = format.clone();
        format.name_magic_sets(&sets);
        if format.name_sets(&sets) || *format != before {
            self.save_format(folder, format)?;
        }
        self.know_sets(folder, &format.sets, &sets)
    }

    /// After a shared collection's format was given other sets: their names
    /// too, those picked anew known to be the ones here.
    pub(super) fn sets_changed(&self, collection: &mut Collection, before: &[String]) -> Result<()> {
        let format = &mut collection.format;
        format.name_magic_sets(&self.sets().0);
        if format.extra.contains_key(NAMES) || self.is_shared(&collection.folder) {
            let (sets, _) = self.sets();
            format.name_sets(&sets);
            let new: Vec<String> = format.sets.iter().filter(|code| !before.contains(code)).cloned().collect();
            self.know_sets(&collection.folder, &new, &sets)?;
        }
        Ok(())
    }

    /// Remembers the sets here with `codes` as the ones the collection means.
    fn know_sets(&self, folder: &str, codes: &[String], sets: &Sets) -> Result<()> {
        let dir = self.collection_dir(folder);
        let mut known = known_sets(&dir);
        let before = known.clone();
        for set in codes.iter().filter_map(|code| sets.get(code)) {
            known.insert(set.code.clone(), set.path.clone());
        }
        if known != before {
            let file = crate::app_dir::real_dir(&dir, "")?.join(KNOWN);
            crate::app_dir::write_replacing(&file, toml::to_string(&known)?.as_bytes())?;
        }
        Ok(())
    }

    /// Remembers, for each shared collection, the sets here that are of the
    /// name it says: they stay the ones it means when renamed later.
    pub fn recognize_sets(&self, sets: &Sets) {
        for Collection { folder, name, format, .. } in self.collections().0.list {
            let new = |code: &&String| {
                format.set_name(code).is_some()
                    && !format.known.contains_key(*code)
                    && sets.get(code).is_some_and(|set| format.means(set))
            };
            let codes: Vec<String> = format.sets.iter().filter(new).cloned().collect();
            if !codes.is_empty()
                && let Err(err) = self.know_sets(&folder, &codes, sets)
            {
                eprintln!("mtg-ai-set-creator: Play library: the sets of {name}: {err:#}");
            }
        }
    }

    /// A folder, not there yet, to download a collection into: on the disk the
    /// collections are on, out of their sight.
    pub fn incoming(&self) -> Result<PathBuf> {
        let dir = crate::app_dir::real_dir(&self.root, INCOMING)?;
        // Downloads that were cut short long ago.
        for entry in std::fs::read_dir(&dir)?.flatten() {
            let age = entry.metadata().and_then(|meta| meta.modified()).ok();
            let age = age.and_then(|at| SystemTime::now().duration_since(at).ok());
            if age.is_some_and(|age| age > Duration::from_secs(24 * 3600)) {
                std::fs::remove_dir_all(entry.path()).ok();
            }
        }
        let place = |n: u32| dir.join(format!("{}-{n}", std::process::id()));
        (0..).map(place).find(|place| !place.exists()).context("no place to download to")
    }

    /// Puts the collection downloaded to `from` ([`Self::incoming`]) among
    /// the collections, in a folder after its name, numbered when that is
    /// taken (nothing is ever written over): it goes by the number here and
    /// by its name for everyone else ([`Collection::written`]). One shared
    /// before `collection.toml` gets its own, as a commit of its own. Its
    /// folder.
    pub fn take_in(&self, from: &Path, repository: &str) -> Result<String> {
        let plain = |file: &str| from.join(file).symlink_metadata().is_ok_and(|meta| meta.is_file());
        if !plain(COLLECTION_FILE) && !plain(FORMAT_FILE) {
            if from.join(SET_FILE).is_file() {
                bail!("{repository} holds a set, not a deck collection: open it in an editor window.");
            }
            bail!("{repository} has no {COLLECTION_FILE}, so it isn't a deck collection.");
        }
        let called = repository.rsplit('/').next().unwrap_or(repository);
        let name = Collection::read(from, called).map_or_else(|| called.to_owned(), |collection| collection.name);
        let name = self.collections().0.free_name(&name, None);
        let folder = folder_for(&name, &self.taken_folders(None));
        std::fs::rename(from, self.collection_dir(&folder))
            .with_context(|| format!("Can't put the collection in {folder}"))?;
        self.give_file_and_commit(&folder);
        Ok(folder)
    }

    /// The collection here that syncs with the repository at `url`.
    pub fn collection_from(&self, url: &str) -> Option<String> {
        self.collections().0.list.into_iter().map(|collection| collection.folder).find(|folder| {
            let dir = self.collection_dir(folder);
            let origin = (has_own(&dir) && self.is_shared(folder)).then(|| crate::git::origin_url(&dir.join(".git")));
            let same = |origin: &str| {
                crate::git_safety::same_repository(origin, url)
                    || origin.trim_end_matches('/') == url.trim_end_matches('/')
            };
            origin.flatten().is_some_and(|origin| same(&origin))
        })
    }
}

/// The code the set at `path` goes by among `sets`.
fn code_of(sets: &Sets, path: &Path) -> Result<String> {
    let at = crate::platform::canonical_or_same(path);
    let known = sets.list().iter().find(|set| crate::platform::canonical_or_same(&set.path) == at);
    Ok(known.context("Play Mode can't use that set.")?.code.clone())
}
