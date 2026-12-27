//! The set's archive: where the app puts what it deletes, so it can be
//! put back. Each deleted file goes to
//! `<set>/.mtg/archive/<id>/files/<its path in the set>`, with an
//! `entry.toml` beside `files/` ([`Entry`]: where it was, when it went,
//! what it was and the card files changed with it). `.mtg/` is hidden from
//! the file tree and left out of the history, exports, art matching and
//! the filter, so archived files are nowhere but in the Archive view.
//!
//! Restoring ([`Archive::plan_restore`], then [`Archive::finish_restore`])
//! puts the file back at its path, or at the next free `name-N` there
//! (the version rule of `art_match`, any dash) when another file has
//! taken it, and undoes the card fix-ups ([`reverse_fixup`]).
//!
//! An entry can hold more files than its own ([`Entry::with`]): a card
//! archived with its art versions and part overrides
//! ([`crate::card_bundle`]) goes and comes back as one.

use std::path::{Path, PathBuf};

use anyhow::{Context as _, bail};
use serde::{Deserialize, Serialize};
use toml_edit::{DocumentMut, Item, Value};

use crate::art_match;
use crate::history::APP_DIR;

/// The archive's folder, under the set's `.mtg/`.
pub const ARCHIVE_DIR: &str = "archive";
/// An entry's description, beside its `files/` folder.
pub const ENTRY_FILE: &str = "entry.toml";
const FILES_DIR: &str = "files";

/// What an archived file was.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Card,
    Art,
    Part,
    Template,
    Export,
    Other,
}

impl Kind {
    /// What the file at `rel` (relative to the set, with `/`) is.
    pub fn of(rel: &str) -> Kind {
        let in_dir = |dir: &str| rel.starts_with(&format!("{dir}/"));
        if crate::folders::strip_cards_dir(rel).is_some() && rel.ends_with(".toml") {
            Kind::Card
        } else if crate::folders::strip_art_dir(rel).is_some() {
            Kind::Art
        } else if in_dir(crate::card_parts::PARTS_DIR) {
            Kind::Part
        } else if in_dir("template") {
            Kind::Template
        } else if in_dir("export") {
            Kind::Export
        } else {
            Kind::Other
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Card => "card",
            Kind::Art => "art",
            Kind::Part => "part override",
            Kind::Template => "template file",
            Kind::Export => "export",
            Kind::Other => "file",
        }
    }
}

/// A file the deletion changed (a card whose `art`, `printed_art` or
/// `[parts]` named the deleted file, or a print run in `print/`), as it was
/// before and after.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fixup {
    /// Relative to the set, with `/`.
    pub file: String,
    pub before: String,
    pub after: String,
}

/// One archived file (`entry.toml`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// The entry's folder name: `<UTC time>-<n>`, sorting by time.
    #[serde(skip)]
    pub id: String,
    /// Where the file was, relative to the set, with `/`.
    pub original: String,
    /// Seconds since the Unix epoch.
    pub deleted_at: i64,
    pub kind: Kind,
    /// The card's name, for a card (or art) file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty", rename = "fixup")]
    pub fixups: Vec<Fixup>,
    /// Other files archived with this one (a card's art and part files),
    /// relative to the set, with `/`; they are restored with it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub with: Vec<String>,
}

impl Entry {
    /// The file's name, as the list shows it.
    pub fn file_name(&self) -> &str {
        self.original.rsplit('/').next().unwrap_or(&self.original)
    }
}

/// What restoring an entry will do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestorePlan {
    pub id: String,
    /// Where the file goes back, relative to the set; the original path
    /// unless another file has taken it.
    pub target: String,
    /// The card files to write afterwards, with their new texts.
    pub fixes: Vec<(String, String)>,
    /// [`Entry::with`]'s files and where each goes back.
    pub with: Vec<(String, String)>,
}

impl RestorePlan {
    pub fn renamed(&self, entry: &Entry) -> bool {
        self.target != entry.original
    }
}

pub struct Archive {
    root: PathBuf,
}

/// `2026-11-21` and `17:59:03` (UTC) for `secs` since the epoch.
fn utc_stamp(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}{month:02}{day:02}-{:02}{:02}{:02}", rem / 3600, rem % 3600 / 60, rem % 60)
}

/// `2026-11-21` (UTC) for `secs` since the epoch.
pub fn utc_date(secs: i64) -> String {
    let stamp = utc_stamp(secs);
    format!("{}-{}-{}", &stamp[..4], &stamp[4..6], &stamp[6..8])
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|time| time.as_secs() as i64)
        .unwrap_or_default()
}

/// `rel`, or the first `base-N.ext` beside it (N from 2) that no file in
/// its folder (for art, in the art folder or any subfolder of it) has as its key and number (`art_match::art_key`, so
/// `Card – 2.jpg` takes 2 as `Card-2.png` would), when `rel` is taken.
pub fn free_path(root: &Path, rel: &str) -> String {
    if !root.join(rel).exists() {
        return rel.to_string();
    }
    let (folder, file) = match rel.rsplit_once('/') {
        Some((folder, file)) => (format!("{folder}/"), file),
        None => (String::new(), rel),
    };
    let (stem, ext) = match file.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => (stem, format!(".{ext}")),
        _ => (file, String::new()),
    };
    let base = art_match::split_suffix(stem).0;
    let key = art_match::normalize(base);
    // Art versions are numbered over the whole art folder, subfolders too.
    let names: Vec<String> = match crate::folders::strip_art_dir(rel) {
        Some(_) => crate::folders::files_under(&crate::folders::art_dir(root))
            .iter()
            .filter_map(|path| Some(path.file_name()?.to_string_lossy().into_owned()))
            .collect(),
        None => std::fs::read_dir(root.join(&folder))
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect(),
    };
    let taken: Vec<(String, u32)> = names
        .iter()
        .map(|name| art_match::art_key(name.rsplit_once('.').map_or(name.as_str(), |(stem, _)| stem)))
        .collect();
    (2..)
        .find(|n| {
            let candidate = format!("{folder}{base}-{n}{ext}");
            !root.join(&candidate).exists() && !taken.iter().any(|(k, number)| *k == key && number == n)
        })
        .map(|n| format!("{folder}{base}-{n}{ext}"))
        .unwrap_or_else(|| rel.to_string())
}

impl Archive {
    pub fn new(root: &Path) -> Archive {
        Archive { root: root.to_path_buf() }
    }

    /// `<set>/.mtg/archive`.
    pub fn dir(&self) -> PathBuf {
        self.root.join(APP_DIR).join(ARCHIVE_DIR)
    }

    /// The archived file of `entry`.
    pub fn file_path(&self, entry: &Entry) -> PathBuf {
        self.dir().join(&entry.id).join(FILES_DIR).join(&entry.original)
    }

    /// Moves the file at `rel` (relative to the set) into the archive,
    /// with what else the deletion changed.
    pub fn archive(&self, rel: &str, card: Option<String>, fixups: Vec<Fixup>) -> anyhow::Result<Entry> {
        self.archive_with(rel, Vec::new(), card, fixups)
    }

    /// Moves `rel` and the files `with` it into one entry: all of them, or
    /// (when one can't move) none.
    pub fn archive_with(
        &self,
        rel: &str,
        with: Vec<String>,
        card: Option<String>,
        fixups: Vec<Fixup>,
    ) -> anyhow::Result<Entry> {
        let from = self.root.join(rel);
        if !from.is_file() {
            bail!("{rel} isn't a file");
        }
        let with: Vec<String> = with.into_iter().filter(|file| file != rel && self.root.join(file).is_file()).collect();
        let deleted_at = now();
        let (id, entry_dir) = self.new_entry_dir(deleted_at)?;
        let entry = Entry { id, original: rel.to_string(), deleted_at, kind: Kind::of(rel), card, fixups, with };
        let files_dir = entry_dir.join(FILES_DIR);
        if let Err(err) = std::fs::create_dir_all(&files_dir) {
            std::fs::remove_dir_all(&entry_dir).ok();
            return Err(err.into());
        }
        let text = toml::to_string(&entry)?;
        std::fs::write(self.dir().join(&entry.id).join(ENTRY_FILE), text)?;
        let mut moved: Vec<&str> = Vec::new();
        for file in std::iter::once(rel).chain(entry.with.iter().map(String::as_str)) {
            let to = files_dir.join(file);
            let result = to
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| crate::links::rename(&self.root.join(file), &to));
            if let Err(err) = result {
                // Put back what went, so nothing is half archived.
                for done in moved {
                    crate::links::rename(&files_dir.join(done), &self.root.join(done)).ok();
                }
                // The entry's folder is this call's own ([`Self::new_entry_dir`]).
                std::fs::remove_dir_all(&entry_dir).ok();
                return Err(err).with_context(|| format!("couldn't move {file} into the archive"));
            }
            moved.push(file);
        }
        Ok(entry)
    }

    /// Keeps `text` in the archive as the file `rel` (relative to the
    /// set), as if it had been there and was deleted: for what couldn't be
    /// written at `rel` itself. Restoring it puts it at `rel`, or beside a
    /// file there. Its entry file is written last, so an entry half
    /// written is never listed; a failed one leaves nothing.
    pub fn keep_text(&self, rel: &str, text: &str, card: Option<String>) -> anyhow::Result<Entry> {
        self.keep_texts(rel, text, &[], card)
    }

    /// [`Self::keep_text`] with other files (path and text) in its entry.
    pub fn keep_texts(
        &self,
        rel: &str,
        text: &str,
        with: &[(String, String)],
        card: Option<String>,
    ) -> anyhow::Result<Entry> {
        let deleted_at = now();
        let (id, dir) = self.new_entry_dir(deleted_at)?;
        let entry = Entry {
            id,
            original: rel.to_string(),
            deleted_at,
            kind: Kind::of(rel),
            card,
            fixups: Vec::new(),
            with: with.iter().map(|(rel, _)| rel.clone()).collect(),
        };
        let result = (|| -> anyhow::Result<()> {
            for (rel, text) in std::iter::once((rel, text)).chain(with.iter().map(|(r, t)| (r.as_str(), t.as_str()))) {
                let file = dir.join(FILES_DIR).join(rel);
                std::fs::create_dir_all(file.parent().context("no folder")?)?;
                std::fs::write(&file, text)?;
            }
            std::fs::write(dir.join(ENTRY_FILE), toml::to_string(&entry)?)?;
            Ok(())
        })();
        if let Err(err) = result {
            // The entry's folder is this call's own ([`Self::new_entry_dir`]).
            std::fs::remove_dir_all(&dir).ok();
            return Err(err).with_context(|| format!("couldn't keep {rel} in the archive"));
        }
        Ok(entry)
    }

    /// A new entry's id and folder, made here for `deleted_at`: the first
    /// `<stamp>-<n>` with nothing at its name (made with `create_dir`, which
    /// fails for anything there, another entry made that second by a
    /// background job too), so the folder is this call's own, and only it is
    /// ever removed when the entry can't be finished.
    fn new_entry_dir(&self, deleted_at: i64) -> anyhow::Result<(String, PathBuf)> {
        let stamp = utc_stamp(deleted_at);
        std::fs::create_dir_all(self.dir())?;
        for n in 1.. {
            let id = format!("{stamp}-{n}");
            let dir = self.dir().join(&id);
            match std::fs::create_dir(&dir) {
                Ok(()) => return Ok((id, dir)),
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(err) => return Err(err).context("couldn't make the archive entry's folder"),
            }
        }
        unreachable!("some number is free")
    }

    /// Every entry, newest first.
    pub fn list(&self) -> Vec<Entry> {
        let mut entries: Vec<Entry> = std::fs::read_dir(self.dir())
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter_map(|dir| self.entry(&dir.file_name().to_string_lossy()))
            .collect();
        entries.sort_by(|a, b| b.deleted_at.cmp(&a.deleted_at).then_with(|| b.id.cmp(&a.id)));
        entries
    }

    /// The entry `id`, if it is there with its file.
    pub fn entry(&self, id: &str) -> Option<Entry> {
        let text = std::fs::read_to_string(self.dir().join(id).join(ENTRY_FILE)).ok()?;
        let mut entry: Entry = toml::from_str(&text).ok()?;
        entry.id = id.to_string();
        self.file_path(&entry).is_file().then_some(entry)
    }

    /// What restoring `entry` will do; `current(file)` is a set file's text
    /// as it is now (a tab's, which may not be written yet), `None` if gone.
    pub fn plan_restore(&self, entry: &Entry, current: impl Fn(&str) -> Option<String>) -> RestorePlan {
        // An image named with the wrong extension goes back with the right one.
        let original = match crate::image_file::real_file_extension(&self.file_path(entry)) {
            Some(ext) if art_match::has_art_extension(Path::new(&entry.original)) => {
                crate::image_file::with_extension(&entry.original, ext)
            }
            _ => entry.original.clone(),
        };
        let target = free_path(&self.root, &original);
        let rename = (target != entry.original).then(|| Rename::new(&entry.original, &target));
        let fixes = entry
            .fixups
            .iter()
            .filter_map(|fixup| {
                // A card restored under another name isn't put back into print runs.
                if rename.is_some() && entry.kind == Kind::Card {
                    return None;
                }
                let now = current(&fixup.file)?;
                let text = reverse_fixup(&now, fixup, rename.as_ref())?;
                (text != now).then(|| (fixup.file.clone(), text))
            })
            .collect();
        // The files with it go back beside it, each at a free path; a card
        // restored under a new name keeps finding its art by its own name.
        let with = entry.with.iter().map(|file| (file.clone(), free_path(&self.root, file))).collect();
        RestorePlan { id: entry.id.clone(), target, fixes, with }
    }

    /// Moves the file back to the plan's target and drops the entry. The
    /// caller writes the plan's fixes.
    pub fn finish_restore(&self, plan: &RestorePlan) -> anyhow::Result<PathBuf> {
        let entry = self.entry(&plan.id).context("that entry isn't in the archive any more")?;
        let to = self.root.join(&plan.target);
        if to.exists() {
            bail!("{} exists", plan.target);
        }
        if let Some(parent) = to.parent() {
            crate::links::create_dir_all(parent)?;
        }
        crate::links::rename(&self.file_path(&entry), &to)?;
        let files_dir = self.dir().join(&entry.id).join(FILES_DIR);
        for (file, target) in &plan.with {
            let to = self.root.join(target);
            if to.exists() || !files_dir.join(file).is_file() {
                continue;
            }
            if let Some(parent) = to.parent() {
                crate::links::create_dir_all(parent)?;
            }
            crate::links::rename(&files_dir.join(file), &to)?;
        }
        std::fs::remove_dir_all(self.dir().join(&entry.id))?;
        Ok(to)
    }

    /// The `entry.toml` of entry `id` as written, for [`Self::unrestore`].
    pub fn entry_text(&self, id: &str) -> Option<String> {
        std::fs::read_to_string(self.dir().join(id).join(ENTRY_FILE)).ok()
    }

    /// Undoes a restore: puts entry `id` back as it was, `entry_text` its
    /// `entry.toml` from before (fix-ups and all), moving each restored
    /// file back, `(path in the archive, where it was restored to)`, both
    /// relative to the set. A file no longer there is passed over.
    pub fn unrestore(&self, id: &str, entry_text: &str, moved: &[(String, String)]) -> anyhow::Result<()> {
        let entry_dir = self.dir().join(id);
        if entry_dir.exists() {
            bail!("the archive already has {id}");
        }
        let files_dir = entry_dir.join(FILES_DIR);
        std::fs::create_dir_all(&files_dir)?;
        std::fs::write(entry_dir.join(ENTRY_FILE), entry_text)?;
        for (archived, restored) in moved {
            let from = self.root.join(restored);
            if !from.is_file() {
                continue;
            }
            let to = files_dir.join(archived);
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent)?;
            }
            crate::links::rename(&from, &to)
                .with_context(|| format!("couldn't move {restored} back into the archive"))?;
        }
        Ok(())
    }

    /// The entry's folder, for deleting it for good (to the Trash).
    pub fn entry_dir(&self, id: &str) -> PathBuf {
        self.dir().join(id)
    }
}

/// The restored file's new path, and its new version number when it is
/// an art or part version.
pub struct Rename {
    from: String,
    to: String,
    from_number: u32,
    to_number: u32,
}

impl Rename {
    pub fn new(from: &str, to: &str) -> Rename {
        let number = |rel: &str| {
            let file = rel.rsplit('/').next().unwrap_or(rel);
            let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
            art_match::art_key(stem).1
        };
        Rename { from: from.into(), to: to.into(), from_number: number(from), to_number: number(to) }
    }
}

fn set_value(doc: &mut DocumentMut, key: &str, value: Option<Value>) {
    match value {
        Some(value) => match doc.get_mut(key) {
            Some(Item::Value(old)) => {
                let decor = old.decor().clone();
                *old = value;
                *old.decor_mut() = decor;
            }
            _ => doc[key] = Item::Value(value),
        },
        None => {
            doc.remove(key);
        }
    }
}

fn numbers(doc: &DocumentMut) -> Vec<i64> {
    doc.get("printed_art")
        .and_then(Item::as_array)
        .map(|array| array.iter().filter_map(Value::as_integer).collect())
        .unwrap_or_default()
}

fn part(doc: &DocumentMut, part: &str) -> Option<i64> {
    doc.get("parts")?.as_table_like()?.get(part)?.as_integer()
}

/// The text of `fixup.file` (now `current`) with the fix-up undone: its
/// `before` when the file is still as the deletion left it, else field by
/// field where still valid (`art` back if it is still what the deletion
/// set, the version's number back in `printed_art`, a `[parts]` entry
/// back if unchanged since). With `rename`, the restored file's new path
/// and number go in instead of the old. `None` when nothing applies.
pub fn reverse_fixup(current: &str, fixup: &Fixup, rename: Option<&Rename>) -> Option<String> {
    if current == fixup.after && rename.is_none() {
        return Some(fixup.before.clone());
    }
    let before: DocumentMut = fixup.before.parse().ok()?;
    let after: DocumentMut = fixup.after.parse().ok()?;
    let mut doc: DocumentMut = if current == fixup.after { before.clone() } else { current.parse().ok()? };
    let exact = current == fixup.after;
    let map_number = |n: i64| match rename {
        Some(rename) if n == i64::from(rename.from_number) => i64::from(rename.to_number),
        _ => n,
    };
    let art = |doc: &DocumentMut| doc.get("art").and_then(Item::as_str).map(str::to_string);
    if exact || (art(&doc) == art(&after) && art(&before) != art(&after)) {
        let value = art(&before).map(|art| match rename {
            Some(rename) if art == rename.from => rename.to.clone(),
            _ => art,
        });
        if value != art(&doc) || !exact {
            set_value(&mut doc, "art", value.map(Value::from));
        }
    }
    let removed: Vec<i64> = numbers(&before).into_iter().filter(|n| !numbers(&after).contains(n)).collect();
    if !removed.is_empty() || rename.is_some() {
        let mut now = numbers(&doc);
        let mut changed = false;
        if exact && rename.is_some() {
            for n in now.iter_mut() {
                let mapped = map_number(*n);
                changed |= mapped != *n;
                *n = mapped;
            }
        }
        for n in removed.into_iter().map(map_number) {
            if !now.contains(&n) {
                now.push(n);
                changed = true;
            }
        }
        if changed {
            now.sort_unstable();
            now.dedup();
            let mut array = toml_edit::Array::new();
            for n in now {
                array.push(n);
            }
            set_value(&mut doc, "printed_art", Some(Value::Array(array)));
        }
    }
    let part_keys: Vec<String> = before
        .get("parts")
        .and_then(Item::as_table_like)
        .map(|table| table.iter().map(|(key, _)| key.to_string()).collect())
        .unwrap_or_default();
    for key in part_keys {
        let was = part(&before, &key);
        if was == part(&after, &key) || (!exact && part(&doc, &key) != part(&after, &key)) {
            continue;
        }
        let value = was.map(map_number);
        if value == part(&doc, &key) {
            continue;
        }
        if doc.get("parts").and_then(Item::as_table_like).is_none() {
            doc["parts"] = toml_edit::table();
        }
        if let Some(table) = doc["parts"].as_table_like_mut()
            && let Some(value) = value
        {
            table.insert(&key, toml_edit::value(value));
        }
    }
    Some(doc.to_string())
}

#[cfg(test)]
#[path = "archive_tests.rs"]
mod tests;
