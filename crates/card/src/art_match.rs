//! Matching images to cards by name. A card's name and an image's file
//! stem match when their keys are equal: a trailing version suffix (a dash
//! of any kind, then digits: `Serra Angel – 2`, `serra_angel-2`) is split
//! off, accented letters are folded as in slugs ([`crate::fold`]: `ä` →
//! `a`), `_` counts as a space, everything but ASCII letters and spaces is
//! dropped, spaces are collapsed and trimmed, and case is ignored
//! ([`art_key`], [`name_key`]). Every image in `card art/`, or in a
//! subfolder of it at any depth, whose key is a card's name key is a
//! version of that card's art ([`ArtIndex`]).
//!
//! Before accents were folded they were dropped, so older sets may have
//! art named `Norrbrke.png` for `Norrbärke`: a card matches files with
//! that key too ([`name_keys`], [`ArtIndex::name_versions`]), while new
//! files get the folded name ([`clean_name`]).
//! Rules and decisions: `docs/card-format.md`, "Art versions".

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

use crate::folders::{art_dir, art_dir_name};

/// The dashes a version suffix may start with: hyphen-minus, hyphen,
/// non-breaking hyphen, figure dash, en dash, em dash, horizontal bar,
/// minus sign, small em dash, small hyphen-minus, fullwidth hyphen-minus.
pub const DASHES: [char; 11] = [
    '-', '\u{2010}', '\u{2011}', '\u{2012}', '\u{2013}', '\u{2014}', '\u{2015}', '\u{2212}', '\u{FE58}', '\u{FE63}',
    '\u{FF0D}',
];

/// The file extensions matched art can have.
pub const MATCH_EXTENSIONS: [&str; 5] = ["png", "jpg", "jpeg", "webp", "gif"];

/// `text` split into its base and version suffix: a dash of any kind
/// ([`DASHES`]), optionally with spaces or `_` around it, then ASCII digits
/// at the very end. `Serra Angel – 2` is `("Serra Angel", Some(2))`,
/// `serra_angel-10` `("serra_angel", Some(10))`. Without a dash before the
/// digits, or with nothing before the dash, or with the number 0 (or one
/// too big), there is no suffix: `("Serra Angel 2", None)`.
pub fn split_suffix(text: &str) -> (&str, Option<u32>) {
    let none = (text, None);
    let trimmed = text.trim_end();
    let digits_start = trimmed.char_indices().rev().take_while(|(_, ch)| ch.is_ascii_digit()).last().map(|(ix, _)| ix);
    let Some(digits_start) = digits_start else { return none };
    let Ok(number) = trimmed[digits_start..].parse::<u32>() else { return none };
    if number == 0 {
        return none;
    }
    let before = trimmed[..digits_start].trim_end_matches([' ', '_']);
    let Some(dash) = before.chars().next_back().filter(|ch| DASHES.contains(ch)) else {
        return none;
    };
    let base = before[..before.len() - dash.len_utf8()].trim_end_matches([' ', '_']);
    if normalize(base).is_empty() {
        return none;
    }
    (base, Some(number))
}

/// `text` as a key: accented letters folded ([`crate::fold`]), `_` as a
/// space, every character but ASCII `A`–`Z`, `a`–`z` and space dropped,
/// runs of spaces collapsed, trimmed and lowercased. `Jace, the Mind
/// Sculptor` is `jace the mind sculptor`, `Lim-Dûl's Vault` `limduls
/// vault`, `Æther Vial` `aether vial`.
pub fn normalize(text: &str) -> String {
    dropped_key(&crate::fold::fold(text))
}

/// [`normalize`] without folding: accented letters dropped as any other
/// character (`Norrbärke` → `norrbrke`), the key art had before they were
/// folded. Only for matching such older files ([`name_keys`]).
pub fn dropped_key(text: &str) -> String {
    let mut key = String::with_capacity(text.len());
    for ch in text.chars() {
        let ch = if ch == '_' { ' ' } else { ch };
        if ch == ' ' {
            if !key.is_empty() && !key.ends_with(' ') {
                key.push(' ');
            }
        } else if ch.is_ascii_alphabetic() {
            key.push(ch.to_ascii_lowercase());
        }
    }
    let len = key.trim_end().len();
    key.truncate(len);
    key
}

/// An image stem's key and version (1 without a suffix):
/// `Serra Angel – 2` is `("serra angel", 2)`.
pub fn art_key(stem: &str) -> (String, u32) {
    let (base, number) = split_suffix(stem);
    (normalize(base), number.unwrap_or(1))
}

/// A card name's key. A version suffix on the name is dropped as on a
/// file stem, so `Serra Angel - 2` names the same card as `Serra Angel`.
pub fn name_key(name: &str) -> String {
    normalize(split_suffix(name).0)
}

/// The keys whose art is the card's named `name`: its [`name_key`], and
/// the key it had before accents were folded ([`dropped_key`]) when that
/// differs and isn't empty, so `Norrbärke` matches both `Norrbarke.png`
/// and an older `Norrbrke.png`.
pub fn name_keys(name: &str) -> Vec<String> {
    let base = split_suffix(name).0;
    let key = normalize(base);
    let dropped = dropped_key(base);
    if dropped.is_empty() || dropped == key { vec![key] } else { vec![key, dropped] }
}

/// `name` with accented letters folded ([`crate::fold`]) and only ASCII
/// letters and single spaces, case kept: the base of new art files when
/// the card's slug doesn't match its name (`Jace, the Mind Sculptor` →
/// `Jace the Mind Sculptor`, `Norrbärke, 1` → `Norrbarke`).
pub fn clean_name(name: &str) -> String {
    let mut clean = String::new();
    for ch in crate::fold::fold(name).chars() {
        if ch == ' ' || ch == '_' {
            if !clean.is_empty() && !clean.ends_with(' ') {
                clean.push(' ');
            }
        } else if ch.is_ascii_alphabetic() {
            clean.push(ch);
        }
    }
    clean.trim_end().to_string()
}

/// One image in `card art/`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArtFile {
    pub key: String,
    pub number: u32,
    /// Relative to the project folder, with `/`: `card art/serra_angel-2.png`.
    pub path: String,
}

/// The images directly in a project's `card art/` folder (not its
/// subfolders), by key, then number, then path.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ArtIndex {
    pub files: Vec<ArtFile>,
}

/// Whether `path` has an extension art can have.
pub fn has_art_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| MATCH_EXTENSIONS.contains(&ext.to_lowercase().as_str()))
}

impl ArtIndex {
    /// Reads the set's art folder (`root/card art/`, or `root/art/`), its
    /// subfolders at any depth too: art in `card art/red/` matches as well.
    pub fn scan(root: &Path) -> ArtIndex {
        let folder = art_dir_name(root);
        Self::from_files(root, folder, crate::folders::files_under(&root.join(folder)))
    }

    /// Reads `root/folder/` (`folder` relative, `""` for the project's),
    /// without its subfolders.
    pub fn scan_folder(root: &Path, folder: &str) -> ArtIndex {
        let Ok(entries) = std::fs::read_dir(root.join(folder)) else {
            return ArtIndex::default();
        };
        Self::from_files(root, folder, entries.filter_map(Result::ok).map(|entry| entry.path()).collect())
    }

    fn from_files(root: &Path, folder: &str, paths: Vec<PathBuf>) -> ArtIndex {
        #[cfg(test)]
        SCANS.with(|scans| scans.set(scans.get() + 1));
        let base = root.join(folder);
        let mut files: Vec<ArtFile> = paths
            .into_iter()
            .filter(|path| has_art_extension(path) && path.is_file())
            .filter_map(|path| {
                let file = path.file_name()?.to_str()?;
                if file.starts_with('.') {
                    return None;
                }
                let (key, number) = art_key(path.file_stem()?.to_str()?);
                let rel = crate::paths::try_rel(&base, &path)?;
                let path = if folder.is_empty() { rel } else { format!("{folder}/{rel}") };
                Some(ArtFile { key, number, path })
            })
            .filter(|file| !file.key.is_empty())
            .collect();
        files.sort_by(|a, b| (&a.key, a.number, &a.path).cmp(&(&b.key, b.number, &b.path)));
        ArtIndex { files }
    }

    /// The index of the set's art folder, read again only when the folder
    /// or one of its subfolders changed (their modification times,
    /// [`crate::folders::tree_stamp`]): cheap enough to call on every render.
    pub fn cached(root: &Path) -> Arc<ArtIndex> {
        static CACHE: OnceLock<Mutex<HashMap<PathBuf, (SystemTime, Arc<ArtIndex>)>>> = OnceLock::new();
        let dir = art_dir(root);
        let Some(modified) = crate::folders::tree_stamp(&dir) else {
            return Arc::new(ArtIndex::default());
        };
        let cache = CACHE.get_or_init(Default::default);
        if let Some((stamp, index)) = cache.lock().unwrap().get(&dir)
            && *stamp == modified
        {
            return index.clone();
        }
        let index = Arc::new(Self::scan(root));
        cache.lock().unwrap().insert(dir, (modified, index.clone()));
        index
    }

    /// Every file with `key`, duplicates included.
    pub fn with_key(&self, key: &str) -> &[ArtFile] {
        let start = self.files.partition_point(|file| file.key.as_str() < key);
        let end = self.files.partition_point(|file| file.key.as_str() <= key);
        &self.files[start..end]
    }

    /// The versions of `key`: one file per number, the first by path when
    /// several have the same number.
    pub fn versions(&self, key: &str) -> Vec<&ArtFile> {
        first_per_number(self.with_key(key).iter())
    }

    /// Numbers of `key` that more than one file claims, with the files.
    pub fn duplicates(&self, key: &str) -> Vec<(u32, Vec<&str>)> {
        claimed_twice(self.with_key(key).iter())
    }

    /// Every file matching the card named `name`, by any of its
    /// [`name_keys`] (an older `Norrbrke.png` too), by number, then path.
    pub fn with_name(&self, name: &str) -> Vec<&ArtFile> {
        let mut files: Vec<&ArtFile> = name_keys(name).iter().flat_map(|key| self.with_key(key)).collect();
        files.sort_by(|a, b| (a.number, &a.path).cmp(&(b.number, &b.path)));
        files
    }

    /// [`Self::versions`] of the card named `name` ([`Self::with_name`]).
    pub fn name_versions(&self, name: &str) -> Vec<&ArtFile> {
        first_per_number(self.with_name(name).into_iter())
    }

    /// [`Self::duplicates`] of the card named `name` ([`Self::with_name`]).
    pub fn name_duplicates(&self, name: &str) -> Vec<(u32, Vec<&str>)> {
        claimed_twice(self.with_name(name).into_iter())
    }
}

/// `files` (by number) with one per number, the first.
fn first_per_number<'a>(files: impl Iterator<Item = &'a ArtFile>) -> Vec<&'a ArtFile> {
    let mut versions: Vec<&ArtFile> = Vec::new();
    for file in files {
        if versions.last().is_none_or(|last| last.number != file.number) {
            versions.push(file);
        }
    }
    versions
}

/// The numbers more than one of `files` (by number) has, with their paths.
fn claimed_twice<'a>(files: impl Iterator<Item = &'a ArtFile>) -> Vec<(u32, Vec<&'a str>)> {
    let mut found: Vec<(u32, Vec<&str>)> = Vec::new();
    for file in files {
        match found.last_mut() {
            Some((number, paths)) if *number == file.number => paths.push(&file.path),
            _ => found.push((file.number, vec![&file.path])),
        }
    }
    found.retain(|(_, paths)| paths.len() > 1);
    found
}

/// The art folders one pass over many cards looks in, each read at most
/// once: the set's art folder for matching by name ([`ArtIndex::cached`])
/// and each folder a card's `art` names ([`ArtIndex::scan_folder`]), read
/// when first asked for. The `*_in` functions of [`crate::art_versions`]
/// take one, so a pass over the set (its print runs' cards, its lints)
/// reads `card art/` once rather than for every card. Make one per pass:
/// it doesn't see files that come after it read their folder.
#[derive(Debug)]
pub struct ArtFolders {
    root: PathBuf,
    names: OnceLock<Arc<ArtIndex>>,
    folders: Mutex<HashMap<String, Arc<ArtIndex>>>,
}

impl ArtFolders {
    /// For the set at `root`; nothing is read yet.
    pub fn new(root: &Path) -> ArtFolders {
        ArtFolders { root: root.to_path_buf(), names: OnceLock::new(), folders: Mutex::default() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The set's art folder, to match cards by name ([`ArtIndex::cached`]).
    pub fn names(&self) -> &ArtIndex {
        self.names.get_or_init(|| ArtIndex::cached(&self.root))
    }

    /// `root/folder/` ([`ArtIndex::scan_folder`]), read the first time;
    /// the set's art folder (and any subfolder of it) is [`Self::names`]'s
    /// index, which is kept between passes while the folder doesn't change.
    pub fn folder(&self, folder: &str) -> Arc<ArtIndex> {
        let art = art_dir_name(&self.root);
        if folder == art || folder.strip_prefix(art).is_some_and(|rest| rest.starts_with('/')) {
            return self.names.get_or_init(|| ArtIndex::cached(&self.root)).clone();
        }
        if let Some(index) = self.folders.lock().unwrap().get(folder) {
            return index.clone();
        }
        let index = Arc::new(ArtIndex::scan_folder(&self.root, folder));
        self.folders.lock().unwrap().insert(folder.to_string(), index.clone());
        index
    }
}

#[cfg(test)]
thread_local! {
    /// How many folders [`ArtIndex::scan_folder`] has read on this thread.
    pub(crate) static SCANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
#[path = "art_match_tests.rs"]
mod tests;
