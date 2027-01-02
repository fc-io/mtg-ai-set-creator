//! The names of a set's content folders, in one place: `card/` (one
//! TOML file per card), `card art/` (illustrations) and `lore/` (Markdown
//! about the set's world, [`crate::lore`]) and `art styles/` (one TOML
//! file per style generated art can be drawn in, [`crate::art_styles`]) and
//! `keywords/` (one TOML file per keyword, [`crate::keywords::files`]). Sets made before
//! the rename use `cards/` and `art/`; they keep working. A set's folder is
//! the new name if that exists, else the legacy name if that exists, else
//! the new name (what a new set gets).

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

/// The card files' folder in a new set.
pub const CARDS_DIR: &str = "card";
/// The illustrations' folder in a new set.
pub const ART_DIR: &str = "card art";
/// The set's lore pages (Markdown), [`crate::lore`].
pub const LORE_DIR: &str = "lore";
/// The creature-type pages' folder inside `lore/`: each page there is
/// about a creature type ([`crate::lore::by_type`]).
pub const CREATURE_TYPES_DIR: &str = "creature types";
/// The set's art styles, one TOML file per style ([`crate::art_styles`]).
pub const ART_STYLES_DIR: &str = "art styles";
/// The set's keywords, one TOML file per keyword ([`crate::keywords::files`]).
pub const KEYWORDS_DIR: &str = "keywords";
/// The card files' folder in sets made before the rename.
pub const LEGACY_CARDS_DIR: &str = "cards";
/// The illustrations' folder in sets made before the rename.
pub const LEGACY_ART_DIR: &str = "art";

fn resolve(root: &Path, new: &'static str, legacy: &'static str) -> &'static str {
    if !root.join(new).is_dir() && root.join(legacy).is_dir() { legacy } else { new }
}

/// The name of the set's card folder: `card`, or `cards` in an older set.
pub fn cards_dir_name(root: &Path) -> &'static str {
    resolve(root, CARDS_DIR, LEGACY_CARDS_DIR)
}

/// The name of the set's art folder: `card art`, or `art` in an older set.
pub fn art_dir_name(root: &Path) -> &'static str {
    resolve(root, ART_DIR, LEGACY_ART_DIR)
}

/// `<root>/card` (or `<root>/cards` in an older set).
pub fn cards_dir(root: &Path) -> PathBuf {
    root.join(cards_dir_name(root))
}

/// `<root>/card art` (or `<root>/art` in an older set).
pub fn art_dir(root: &Path) -> PathBuf {
    root.join(art_dir_name(root))
}

/// How deep the content folders' subfolders are read.
const MAX_DEPTH: usize = 16;

/// Whether a file or folder name is hidden (starts with a dot).
fn hidden(name: &OsStr) -> bool {
    name.to_string_lossy().starts_with('.')
}

/// Every file under `dir`, in subfolders at any depth too, leaving out
/// hidden files and folders; sorted by path. Every content folder (`card/`,
/// `card art/`, `print runs/`, …) is read this way.
pub fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    walk(dir, 0, &mut out, false);
    out.sort();
    out
}

/// The folders under `dir` at any depth (not `dir`), hidden ones left out,
/// sorted by path.
pub fn dirs_under(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    walk(dir, 0, &mut out, true);
    out.sort();
    out
}

/// A file or folder under a folder, as its listing says (no `stat`, but
/// for a link: whether it leads to a folder).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub path: PathBuf,
    /// A folder, or a link to one (which is followed).
    pub is_dir: bool,
    /// A link itself.
    pub is_link: bool,
    /// Its inode on Unix, the listing's (a link's own); 0 elsewhere.
    pub ino: u64,
}

/// Every file and folder under `dir` as [`files_under`] and [`dirs_under`]
/// walk them (hidden ones left out, links to folders followed), with what
/// the listings say of each; sorted by path.
pub fn entries_under(dir: &Path) -> Vec<Entry> {
    fn into(dir: &Path, depth: usize, out: &mut Vec<Entry>) {
        if depth > MAX_DEPTH {
            return;
        }
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if hidden(&entry.file_name()) {
                continue;
            }
            let path = entry.path();
            let kind = entry.file_type().ok();
            let is_link = kind.is_none_or(|kind| kind.is_symlink());
            let is_dir = match kind {
                Some(kind) if !kind.is_symlink() => kind.is_dir(),
                _ => path.is_dir(),
            };
            #[cfg(unix)]
            let ino = std::os::unix::fs::DirEntryExt::ino(&entry);
            #[cfg(not(unix))]
            let ino = 0;
            out.push(Entry { path: path.clone(), is_dir, is_link, ino });
            if is_dir {
                into(&path, depth + 1, out);
            }
        }
    }
    let mut out = Vec::new();
    into(dir, 0, &mut out);
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>, dirs: bool) {
    if depth > MAX_DEPTH {
        return;
    }
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if hidden(&entry.file_name()) {
            continue;
        }
        let path = entry.path();
        // The entry's type costs no stat; only a symlink is followed.
        let is_dir = match entry.file_type() {
            Ok(kind) if !kind.is_symlink() => kind.is_dir(),
            _ => path.is_dir(),
        };
        if is_dir {
            if dirs {
                out.push(path.clone());
            }
            walk(&path, depth + 1, out, dirs);
        } else if !dirs {
            out.push(path);
        }
    }
}

/// The latest modification time of `dir` and its subfolders: changes when a
/// file is added, removed or renamed anywhere under it. `None` if `dir`
/// isn't there.
pub fn tree_stamp(dir: &Path) -> Option<std::time::SystemTime> {
    let modified = |dir: &Path| std::fs::metadata(dir).and_then(|meta| meta.modified()).ok();
    let mut stamp = modified(dir)?;
    for sub in dirs_under(dir) {
        if let Some(time) = modified(&sub) {
            stamp = stamp.max(time);
        }
    }
    Some(stamp)
}

/// How long after a read its folders' times can't yet tell a change from
/// none, by the times' own grain: whole seconds (FAT keeps 2 s, HFS+ and
/// some network shares 1 s; FAT may round up), and finer (Windows stamps a
/// change with its clock's last tick, up to 15.6 ms old; exFAT keeps
/// 10 ms), each with room ([`TreeStamps`]).
pub(crate) const COARSE_WINDOW: std::time::Duration = std::time::Duration::from_millis(2100);
pub(crate) const FINE_WINDOW: std::time::Duration = std::time::Duration::from_millis(100);

/// This computer's monotonic clock, as the stamps use it; tests can pin it
/// and move it ahead ([`test_clock`]).
pub(crate) fn mono_now() -> std::time::Instant {
    #[cfg(test)]
    let now = test_clock::MONO.with(std::cell::Cell::get).unwrap_or_else(std::time::Instant::now)
        + test_clock::AHEAD.with(std::cell::Cell::get);
    #[cfg(not(test))]
    let now = std::time::Instant::now();
    now
}

/// [`mono_now`] to read on other threads: this thread's clock (in tests
/// pinned and moved ahead as on this thread when it was taken).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Clock {
    #[cfg(test)]
    pinned: Option<std::time::Instant>,
    #[cfg(test)]
    ahead: std::time::Duration,
    /// Tests only: how much later than it says what it times happens
    /// ([`crate::play::Pool`]'s reads).
    #[cfg(test)]
    pub(crate) late: std::time::Duration,
}

impl Clock {
    pub(crate) fn here() -> Clock {
        Clock {
            #[cfg(test)]
            pinned: test_clock::MONO.with(std::cell::Cell::get),
            #[cfg(test)]
            ahead: test_clock::AHEAD.with(std::cell::Cell::get),
            #[cfg(test)]
            late: std::time::Duration::ZERO,
        }
    }

    /// Tests only: this clock, with what it times `late` that much later.
    #[cfg(test)]
    pub(crate) fn late(self, late: std::time::Duration) -> Clock {
        Clock { late, ..self }
    }

    pub(crate) fn now(&self) -> std::time::Instant {
        #[cfg(test)]
        let now = self.pinned.unwrap_or_else(std::time::Instant::now) + self.ahead;
        #[cfg(not(test))]
        let now = std::time::Instant::now();
        now
    }
}

/// Tests only: the clock the stamps read, and how many listings their
/// checks made, for this thread.
#[cfg(test)]
pub(crate) mod test_clock {
    use std::cell::Cell;
    #[cfg(unix)]
    use std::path::Path;
    #[cfg(unix)]
    use std::time::SystemTime;
    use std::time::{Duration, Instant};

    /// Pins this thread's monotonic clock where it is now (until [`ahead`]).
    pub(crate) fn pin() {
        MONO.with(|at| at.set(Some(Instant::now())));
        AHEAD.with(|at| at.set(Duration::ZERO));
    }

    /// Moves this thread's monotonic clock `by` ahead.
    pub(crate) fn ahead(by: Duration) {
        AHEAD.with(|at| at.set(at.get() + by));
    }

    /// The listings checks made on this thread so far.
    #[cfg(unix)]
    pub(crate) fn listings() -> usize {
        LISTINGS.with(Cell::get)
    }

    /// Sets the modification time of `dir` and of every folder under it to
    /// `time`: as a change made in the same tick as the last leaves them.
    #[cfg(unix)]
    pub(crate) fn set_folder_times(dir: &Path, time: SystemTime) {
        for folder in std::iter::once(dir.to_path_buf()).chain(super::dirs_under(dir)) {
            std::fs::File::open(&folder).unwrap().set_modified(time).unwrap();
        }
    }

    thread_local! {
        /// The monotonic clock, pinned (time stands still for the stamps).
        pub(crate) static MONO: Cell<Option<std::time::Instant>> = const { Cell::new(None) };
        /// Added to the monotonic clock.
        pub(crate) static AHEAD: Cell<Duration> = const { Cell::new(Duration::ZERO) };
        /// Listings a check of unchanged times made ([`super::TreeStamps::still`]).
        pub(crate) static LISTINGS: Cell<usize> = const { Cell::new(0) };
    }
}

/// How long after a read of `times` a change could leave them as they
/// are, by their grain ([`COARSE_WINDOW`], [`FINE_WINDOW`]): the coarse
/// window when any time is on a whole second, as each of a FAT or HFS+
/// disk's is, and a folder linked in from one is (the walk follows links),
/// beside a fine-grained disk's. On a fine disk a time falls on a whole
/// second about once in a billion, or after an unzip or a `touch`, and
/// then costs a longer window once.
pub(crate) fn window(times: &[SystemTime]) -> std::time::Duration {
    if times.iter().any(|time| whole_second(*time)) { COARSE_WINDOW } else { FINE_WINDOW }
}

/// Whether `time` is on a whole second: a disk whose times have that grain.
fn whole_second(time: SystemTime) -> bool {
    match time.duration_since(std::time::UNIX_EPOCH) {
        Ok(since) => since.subsec_nanos() == 0,
        Err(before) => before.duration().subsec_nanos() == 0,
    }
}

/// The names under `dir` (not hidden ones, at any depth to [`MAX_DEPTH`],
/// a link to a folder followed as [`files_under`] follows it), each with
/// whether it is a folder, as one fingerprint; and, when `stamps` is given,
/// each folder's modification time into it, `dir`'s first, each folder
/// `stat`ed before it is listed. `None` if `dir` isn't there (when stamped).
fn scan(dir: &Path, mut stamps: Option<&mut Vec<(PathBuf, SystemTime)>>) -> Option<u64> {
    use std::hash::{Hash as _, Hasher as _};
    fn into(
        root: &Path,
        dir: &Path,
        depth: usize,
        names: &mut Vec<(Vec<u8>, bool)>,
        stamps: &mut Option<&mut Vec<(PathBuf, SystemTime)>>,
    ) {
        if depth > MAX_DEPTH {
            return;
        }
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if hidden(&entry.file_name()) {
                continue;
            }
            let path = entry.path();
            let is_dir = match entry.file_type() {
                Ok(kind) if !kind.is_symlink() => kind.is_dir(),
                _ => path.is_dir(),
            };
            let rel = path.strip_prefix(root).unwrap_or(&path).as_os_str().as_encoded_bytes().to_vec();
            names.push((rel, is_dir));
            if is_dir {
                if let Some(stamps) = stamps.as_deref_mut()
                    && let Some(time) = TreeStamps::modified(&path)
                {
                    stamps.push((path.clone(), time));
                }
                into(root, &path, depth + 1, names, stamps);
            }
        }
    }
    if let Some(stamps) = stamps.as_deref_mut() {
        stamps.push((dir.to_path_buf(), TreeStamps::modified(dir)?));
    }
    let mut names = Vec::new();
    into(dir, dir, 0, &mut names, &mut stamps);
    names.sort();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    names.hash(&mut hasher);
    Some(hasher.finish())
}

/// The modification time of `dir` and of each folder under it when it was
/// read. A file added, removed or renamed anywhere under `dir` changes one
/// of them, and so does a folder made, removed or renamed (in its parent),
/// so checking these folders alone, without listing them again, is the
/// same as comparing [`tree_stamp`]s, but for one case: a disk stamps a
/// change with a time of some grain (Windows with its clock's last tick,
/// exFAT to 10 ms, HFS+ to 1 s, FAT to 2 s), so a change made in the same
/// grain as the newest change before the read leaves every time as it was.
/// As git does for its index's "racy" entries, every read also keeps the
/// names under the folder ([`scan`], in the walk that reads the times),
/// and until a check made at least [`COARSE_WINDOW`] or [`FINE_WINDOW`]
/// (by the times' own grain) after the read, by this computer's monotonic
/// clock, finds the times and the names as they were, unchanged times are
/// checked against the names again (a listing, never the caller's read).
/// What holds then, whatever the disk's clock or this computer's wall
/// clock say (a share's server ahead or behind, a clock set wrong or
/// jumping): a change in the same grain as the newest change before the
/// read is made within one grain of that change, so within the window
/// after the read, and is caught by a names check; a change after it has a
/// later time on the disk's own clock (as long as that clock runs forward
/// and its grain is no coarser than the window's). So from that check on,
/// a check is a `stat` per folder again.
struct TreeStamps {
    folders: Vec<(PathBuf, SystemTime)>,
    /// The names under the folder when read.
    names: u64,
    /// Until when (this computer's monotonic clock) a change could leave
    /// the times as they were.
    until: std::time::Instant,
    /// Set once a check after `until` found the names as they were.
    settled: std::sync::atomic::AtomicBool,
}

impl TreeStamps {
    fn modified(dir: &Path) -> Option<SystemTime> {
        std::fs::metadata(dir).and_then(|meta| meta.modified()).ok()
    }

    /// `dir` and every folder under it now; `None` if `dir` isn't there.
    fn read(dir: &Path) -> Option<Self> {
        let mut folders = Vec::new();
        let names = scan(dir, Some(&mut folders))?;
        let times: Vec<SystemTime> = folders.iter().map(|(_, time)| *time).collect();
        let until = mono_now() + window(&times);
        Some(TreeStamps { folders, names, until, settled: std::sync::atomic::AtomicBool::new(false) })
    }

    /// Whether every folder is still there with the same time (a `stat`
    /// of each folder, no listing), and, until the read is settled, the
    /// same names under it (a listing).
    fn still(&self) -> bool {
        use std::sync::atomic::Ordering::Relaxed;
        if !self.folders.iter().all(|(dir, time)| Self::modified(dir) == Some(*time)) {
            return false;
        }
        if self.settled.load(Relaxed) {
            return true;
        }
        // Taken before the listing: a change after it can't leave the times
        // as they were once it is past the window.
        let now = mono_now();
        #[cfg(test)]
        test_clock::LISTINGS.with(|listings| listings.set(listings.get() + 1));
        let same = scan(&self.folders[0].0, None) == Some(self.names);
        if same && now >= self.until {
            self.settled.store(true, Relaxed);
        }
        same
    }
}

/// What was read from folders, per folder, kept while the folder's
/// [`tree_stamp`] is the same: an index of file names (the set's art, its
/// part overrides) that is cheap enough to ask for on every render (a hit
/// `stat`s the folder and its subfolders, [`TreeStamps`]; for a short while
/// after a read, at first use or after a change, it lists them too). Hold
/// one in a `static`.
pub struct StampedCache<T> {
    entries: Mutex<BTreeMap<PathBuf, Stamped<T>>>,
}

/// A folder's value with the stamps it was read at.
type Stamped<T> = (Arc<TreeStamps>, Arc<T>);

impl<T> StampedCache<T> {
    pub const fn new() -> Self {
        StampedCache { entries: Mutex::new(BTreeMap::new()) }
    }

    /// What `read` gives for `dir`, read again only when a file was added,
    /// removed or renamed under it since; `None` if `dir` isn't there.
    pub fn get(&self, dir: &Path, read: impl FnOnce() -> T) -> Option<Arc<T>> {
        let lock = || self.entries.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        // Checked outside the lock, so threads asking at once don't queue.
        let seen = lock().get(dir).cloned();
        if let Some((stamps, value)) = seen
            && stamps.still()
        {
            return Some(value);
        }
        // Stamped before reading: a change while reading is read next time.
        let stamps = Arc::new(TreeStamps::read(dir)?);
        let value = Arc::new(read());
        lock().insert(dir.to_path_buf(), (stamps, value.clone()));
        Some(value)
    }
}

impl<T> Default for StampedCache<T> {
    fn default() -> Self {
        Self::new()
    }
}

/// `path` relative to `dir`, `/`-separated and without its extension:
/// `card/red/bolt.toml` in `card/` is `red/bolt`.
pub fn rel_id(dir: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(dir).ok()?.with_extension("");
    let parts: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// The folder of a set's content folder that `path` is in, at any depth
/// below it: the nearest ancestor whose name `is_dir` accepts, with no
/// hidden folder between it and `path`, that isn't itself inside another
/// content folder or the set's hidden `.mtg/`. Works on relative paths
/// (`card/red/bolt.toml`) as well, without looking at the disk; for an
/// absolute path a folder between with a `set.toml` (the set's root) stops
/// the search, so a set kept in a folder called `card` isn't all cards,
/// and a set inside another's `.mtg/` (a snapshot, [`crate::frozen`]) has
/// content of its own.
pub fn content_ancestor(path: &Path, is_dir: impl Fn(&OsStr) -> bool) -> Option<&Path> {
    let mut between_hidden = false;
    for (depth, dir) in path.ancestors().skip(1).enumerate() {
        let name = dir.file_name()?;
        if depth > MAX_DEPTH {
            return None;
        }
        if dir.is_absolute() && dir.join(crate::project::SET_FILE).is_file() {
            return None;
        }
        if is_dir(name) && !between_hidden {
            let parent = dir.parent().and_then(Path::file_name);
            let nested = parent.is_some_and(is_content_dir_name);
            let in_app_dir = dir
                .ancestors()
                .take_while(|a| !(a.is_absolute() && a.join(crate::project::SET_FILE).is_file()))
                .any(|a| a.file_name().is_some_and(|n| n == crate::history::APP_DIR));
            if !nested && !in_app_dir {
                return Some(dir);
            }
        }
        between_hidden |= hidden(name);
    }
    None
}

/// Whether `name` is one of a set's content folders' names.
fn is_content_dir_name(name: &OsStr) -> bool {
    is_cards_dir_name(name)
        || is_art_dir_name(name)
        || [LORE_DIR, ART_STYLES_DIR, KEYWORDS_DIR, "print runs", "boosters", "template"].iter().any(|dir| name == *dir)
}

/// `<root>/lore`.
pub fn lore_dir(root: &Path) -> PathBuf {
    root.join(LORE_DIR)
}

/// `<root>/lore/creature types`.
pub fn creature_types_dir(root: &Path) -> PathBuf {
    lore_dir(root).join(CREATURE_TYPES_DIR)
}

/// `<root>/art styles`.
pub fn art_styles_dir(root: &Path) -> PathBuf {
    root.join(ART_STYLES_DIR)
}

/// `<root>/keywords`.
pub fn keywords_dir(root: &Path) -> PathBuf {
    root.join(KEYWORDS_DIR)
}

/// Whether a folder called `name` holds card files (`card` or `cards`).
pub fn is_cards_dir_name(name: &OsStr) -> bool {
    name == CARDS_DIR || name == LEGACY_CARDS_DIR
}

/// Whether a folder called `name` holds art (`card art` or `art`).
pub fn is_art_dir_name(name: &OsStr) -> bool {
    name == ART_DIR || name == LEGACY_ART_DIR
}

/// `rel` (a `/`-separated path from the set's root) without its leading
/// card folder, if it starts with one: `card/bolt.toml` → `bolt.toml`.
pub fn strip_cards_dir(rel: &str) -> Option<&str> {
    [CARDS_DIR, LEGACY_CARDS_DIR].iter().find_map(|dir| rel.strip_prefix(dir)?.strip_prefix('/'))
}

/// `rel` without its leading art folder: `card art/bolt.png` → `bolt.png`.
pub fn strip_art_dir(rel: &str) -> Option<&str> {
    [ART_DIR, LEGACY_ART_DIR].iter().find_map(|dir| rel.strip_prefix(dir)?.strip_prefix('/'))
}

/// A set still using a legacy folder name where the new one is free.
pub fn has_legacy_folders(root: &Path) -> bool {
    !legacy_renames(root).is_empty()
}

/// The `(from, to)` folder renames that move a set to the new names:
/// `cards` → `card` and `art` → `card art`, each only if the legacy folder
/// exists and the new one doesn't.
pub fn legacy_renames(root: &Path) -> Vec<(&'static str, &'static str)> {
    [(LEGACY_CARDS_DIR, CARDS_DIR), (LEGACY_ART_DIR, ART_DIR)]
        .into_iter()
        .filter(|(from, to)| root.join(from).is_dir() && !root.join(to).exists())
        .collect()
}

/// Renames a set's legacy folders to the new names and points every card's
/// art paths (`art = "art/…"`, faces' too, `card_image`) at the new art
/// folder. Returns the renames done.
pub fn rename_legacy_folders(root: &Path) -> std::io::Result<Vec<(&'static str, &'static str)>> {
    let renames = legacy_renames(root);
    for (from, to) in &renames {
        crate::links::rename(&root.join(from), &root.join(to))?;
    }
    if renames.iter().any(|(from, _)| *from == LEGACY_ART_DIR) {
        for path in crate::project::card_files(root) {
            let text = std::fs::read_to_string(&path)?;
            let moved = repoint_art_paths(&text);
            if moved != text {
                crate::project::atomic_write(&path, &moved)?;
            }
        }
    }
    Ok(renames)
}

/// `text` (a card file) with every `art` and `card_image` path (faces'
/// too) starting `art/` changed to start `card art/`, everything else
/// (comments, order) as it was.
pub fn repoint_art_paths(text: &str) -> String {
    let Ok(mut doc) = text.parse::<toml_edit::DocumentMut>() else { return text.to_string() };
    fn walk(table: &mut dyn toml_edit::TableLike) {
        for (key, item) in table.iter_mut() {
            let is_path = key == "art" || key == "card_image";
            match item {
                toml_edit::Item::Value(value) if is_path => fix(value),
                toml_edit::Item::Value(toml_edit::Value::InlineTable(table)) => walk(table),
                toml_edit::Item::Value(toml_edit::Value::Array(array)) => {
                    array.iter_mut().filter_map(toml_edit::Value::as_inline_table_mut).for_each(|table| walk(table))
                }
                toml_edit::Item::Table(table) => walk(table),
                toml_edit::Item::ArrayOfTables(tables) => tables.iter_mut().for_each(|table| walk(table)),
                _ => {}
            }
        }
    }
    fn fix(value: &mut toml_edit::Value) {
        if let toml_edit::Value::String(string) = value
            && let Some(rest) = string.value().strip_prefix(&format!("{LEGACY_ART_DIR}/"))
        {
            let decor = string.decor().clone();
            *string = toml_edit::Formatted::new(format!("{ART_DIR}/{rest}"));
            *string.decor_mut() = decor;
        }
    }
    walk(doc.as_table_mut());
    doc.to_string()
}

#[cfg(test)]
#[path = "folders_stamped_tests.rs"]
mod stamped_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_set_gets_the_new_names() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(cards_dir_name(dir.path()), "card");
        assert_eq!(art_dir_name(dir.path()), "card art");
        assert_eq!(cards_dir(dir.path()), dir.path().join("card"));
        assert!(!has_legacy_folders(dir.path()));
    }

    #[test]
    fn an_older_set_keeps_its_folders() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("cards")).unwrap();
        std::fs::create_dir(dir.path().join("art")).unwrap();
        assert_eq!(cards_dir_name(dir.path()), "cards");
        assert_eq!(art_dir(dir.path()), dir.path().join("art"));
        assert!(has_legacy_folders(dir.path()));
        std::fs::write(dir.path().join("cards/bolt.toml"), "name = \"Bolt\"\n").unwrap();
        assert_eq!(crate::project::card_files(dir.path()), [dir.path().join("cards/bolt.toml")]);
        assert!(crate::project::is_card_file(&dir.path().join("cards/bolt.toml")));
        assert!(crate::project::new_card_path(dir.path(), "Shock").ends_with("cards/shock.toml"));
        // The new name wins when both exist.
        std::fs::create_dir(dir.path().join("card art")).unwrap();
        assert_eq!(art_dir_name(dir.path()), "card art");
        assert_eq!(legacy_renames(dir.path()), [("cards", "card")]);
    }

    #[test]
    fn walks_subfolders_skipping_hidden_ones() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for folder in ["a/b", ".hidden", "c"] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        for file in ["top.png", "a/one.png", "a/b/two.png", ".hidden/no.png", "a/.no.png"] {
            std::fs::write(root.join(file), "").unwrap();
        }
        assert_eq!(files_under(root), [root.join("a/b/two.png"), root.join("a/one.png"), root.join("top.png")]);
        assert_eq!(dirs_under(root), [root.join("a"), root.join("a/b"), root.join("c")]);
        assert!(tree_stamp(root).is_some() && tree_stamp(&root.join("gone")).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn walks_into_symlinked_folders() {
        let dir = tempfile::tempdir().unwrap();
        let (root, elsewhere) = (dir.path().join("art"), dir.path().join("elsewhere"));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&elsewhere).unwrap();
        std::fs::write(elsewhere.join("one.png"), "").unwrap();
        std::os::unix::fs::symlink(&elsewhere, root.join("linked")).unwrap();
        std::os::unix::fs::symlink(elsewhere.join("one.png"), root.join("file.png")).unwrap();
        assert_eq!(files_under(&root), [root.join("file.png"), root.join("linked/one.png")]);
        assert_eq!(dirs_under(&root), [root.join("linked")]);
    }

    #[test]
    fn strips_either_folder() {
        assert_eq!(strip_cards_dir("card/bolt.toml"), Some("bolt.toml"));
        assert_eq!(strip_cards_dir("cards/bolt.toml"), Some("bolt.toml"));
        assert_eq!(strip_cards_dir("cardsx/bolt.toml"), None);
        assert_eq!(strip_art_dir("card art/bolt.png"), Some("bolt.png"));
        assert_eq!(strip_art_dir("art/bolt.png"), Some("bolt.png"));
        assert_eq!(strip_art_dir("artwork/bolt.png"), None);
        assert!(is_cards_dir_name(OsStr::new("cards")) && is_art_dir_name(OsStr::new("card art")));
    }

    #[test]
    fn renames_legacy_folders_and_repoints_art() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("cards")).unwrap();
        std::fs::create_dir_all(root.join("art")).unwrap();
        std::fs::write(root.join("art/bolt.png"), "").unwrap();
        let text = "name = \"Bolt\"\nart = \"art/bolt.png\" # v1\nart_prompt = \"art/ is not a path here\"\n\n[[faces]]\nname = \"Back\"\nart = \"art/back.png\"\n";
        std::fs::write(root.join("cards/bolt.toml"), text).unwrap();
        assert_eq!(rename_legacy_folders(root).unwrap(), [("cards", "card"), ("art", "card art")]);
        assert!(root.join("card art/bolt.png").is_file() && !root.join("art").exists());
        let moved = std::fs::read_to_string(root.join("card/bolt.toml")).unwrap();
        assert_eq!(
            moved,
            "name = \"Bolt\"\nart = \"card art/bolt.png\" # v1\nart_prompt = \"art/ is not a path here\"\n\n[[faces]]\nname = \"Back\"\nart = \"card art/back.png\"\n"
        );
        assert!(rename_legacy_folders(root).unwrap().is_empty());
    }
}
