//! How a shared set's history stages and commits links. Every command on a
//! shared set's repository pins `core.symlinks=false` (`crate::git::
//! SHARED_PINS`), so git writes no link into the set's folder: a link in
//! the repository is a small text file there holding where it points. But
//! with that setting, git records a regular file at a path the index has as
//! a link as a link still, with the file's bytes as its target: a
//! placeholder rewritten as a page, or a real link the app saved over in an
//! older clone, would go to GitHub as a link to "# Readme\n\nA real page…",
//! and every plain clone of it would break (a long target can't be made:
//! "File name too long").
//!
//! So the history stages and commits with `core.symlinks=true` ([`STAGING`]):
//! a real link is recorded as a link and a file as a file, as git does
//! without the pin. And what would then be taken for a change but isn't, a
//! placeholder holding exactly its link's target, is left out of every
//! staging and commit ([`History::kept`]): it stays the link it
//! stands for. So is a real folder a person put in a link's place: to git
//! that is the link deleted and every file in the folder added, which the
//! next sync would push for everyone; it stays the link in the
//! repository, its files on this computer only, and the sync tells the
//! person (`sync::link_folders`). And so is such a folder once GitHub has
//! a file where the link was: the sync takes their file into the index,
//! marked for git to leave the work tree alone there (skip-worktree), and
//! the folder stays, not uploaded, their file not deleted
//! ([`InPlaceOf::File`]). Anything else in a link's place is the person's
//! change, recorded as what it is: a file (any other bytes, a line end
//! added included: nobody edits a link by typing into a text file), or a
//! link of their own (pointing at a folder or not). `git status` keeps the
//! pin, so an unchanged placeholder reads as no change and an edited one
//! as a change; what changed under a held folder isn't counted
//! ([`held_folders`], [`Held`]).

use std::path::Path;

/// What a shared set's history stages and commits with ([`self`]).
pub(super) const STAGING: [&str; 2] = ["-c", "core.symlinks=true"];

/// How the history and the sync list the index: `<tag> <mode> <oid>
/// <stage>\t<path>` each ([`listed`]).
pub const LISTING: [&str; 4] = ["ls-files", "-s", "-v", "-z"];

/// One entry of [`LISTING`]'s output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Listed<'a> {
    pub mode: &'a str,
    pub oid: &'a str,
    pub path: &'a str,
    /// Git leaves the work tree alone at this path (tag `S`, or `s` when
    /// also assumed unchanged).
    pub skip_worktree: bool,
}

/// The entries of [`LISTING`]'s output.
pub fn listed(out: &str) -> impl Iterator<Item = Listed<'_>> {
    out.split('\0').filter_map(|entry| {
        let (meta, path) = entry.split_once('\t')?;
        let mut parts = meta.split(' ');
        let (tag, mode, oid) = (parts.next()?, parts.next()?, parts.next()?);
        Some(Listed { mode, oid, path, skip_worktree: tag.eq_ignore_ascii_case("S") })
    })
}

/// What the repository has where a person's folder is held back
/// ([`held_folders`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InPlaceOf {
    /// A link (`120000`): the person put the folder in its placeholder's
    /// place.
    Link,
    /// A file, which the sync took in from GitHub where the link was while
    /// the folder was held back: never written here, the index marking the
    /// path for git to leave alone (skip-worktree).
    File,
}

/// Of [`LISTING`]'s output (`out`) for the set at `root`: the paths whose
/// path in the set's folder is a real folder (not a link to one) where the
/// index has a link, or a file the sync took in over such a folder
/// (skip-worktree), and which. Only the index and the disk decide, nothing
/// in `.mtg/`. The one place this is decided: the history's commits and
/// status, and the sync's count, notes and moves (`sync::link_folders`),
/// all ask it.
pub fn held_folders(root: &Path, out: &str) -> Vec<(String, InPlaceOf)> {
    listed(out)
        .filter_map(|entry| {
            let kind = match entry.mode {
                "120000" => InPlaceOf::Link,
                "100644" | "100755" if entry.skip_worktree => InPlaceOf::File,
                _ => return None,
            };
            identity(root, entry.path).is_some().then(|| (entry.path.into(), kind))
        })
        .collect()
}

/// [`held_folders`]' paths.
pub fn folders_in_links_place(root: &Path, out: &str) -> Vec<String> {
    held_folders(root, out).into_iter().map(|(path, _)| path).collect()
}

/// The folders held back in a set ([`held_folders`]), and whether a path
/// git names is one or in one, as the disk finds them: by the index's name,
/// or by any other name the disk takes for the same folder (another letter
/// case where the disk doesn't tell cases apart, another Unicode form on
/// macOS), which git then names as the disk spells it (`Card Art/Wolf.png`
/// beside the link `card art`). Every check of a held path goes through
/// this, so what is held back and what commits, counts and notes leave
/// out agree.
pub struct Held {
    root: std::path::PathBuf,
    folders: Vec<(String, InPlaceOf)>,
    ids: Vec<Option<Identity>>,
    /// Other names already looked up: `<folder>\0<name>`, and whether the
    /// disk takes it for that folder.
    seen: std::cell::RefCell<std::collections::HashMap<String, bool>>,
}

impl Held {
    /// The folders held back in the set at `root`, from [`LISTING`]'s
    /// output `out`.
    pub fn new(root: &Path, out: &str) -> Held {
        let folders = held_folders(root, out);
        let ids = folders.iter().map(|(path, _)| identity(root, path)).collect();
        Held { root: root.to_path_buf(), folders, ids, seen: Default::default() }
    }

    /// None held back.
    pub fn none(root: &Path) -> Held {
        Held { root: root.to_path_buf(), folders: Vec::new(), ids: Vec::new(), seen: Default::default() }
    }

    pub fn is_empty(&self) -> bool {
        self.folders.is_empty()
    }

    /// Each folder by the index's name, and what is in its place.
    pub fn folders(&self) -> &[(String, InPlaceOf)] {
        &self.folders
    }

    /// The folders by the index's names.
    pub fn paths(&self) -> Vec<String> {
        self.folders.iter().map(|(path, _)| path.clone()).collect()
    }

    /// Which of [`Self::folders`] `path` (relative to the set, as git names
    /// it) is or is in, by whatever name the disk takes for it.
    pub fn folder_of(&self, path: &str) -> Option<usize> {
        let path = path.trim_end_matches('/');
        if let Some(at) = self.folders.iter().position(|(folder, _)| within_folder(path, folder)) {
            return Some(at);
        }
        (0..self.folders.len()).find(|&at| self.other_name(path, at).is_some())
    }

    /// Whether `path` is a held folder or in one ([`Self::folder_of`]).
    pub fn contains(&self, path: &str) -> bool {
        self.folder_of(path).is_some()
    }

    /// The name `path` (as git names it) gives folder `at`, when it starts
    /// with another name the disk takes for that folder.
    fn other_name(&self, path: &str, at: usize) -> Option<String> {
        let (folder, _) = &self.folders[at];
        let depth = folder.split('/').count();
        let parts: Vec<&str> = path.trim_end_matches('/').split('/').collect();
        let name = parts.get(..depth)?.join("/");
        if name == *folder || self.ids[at].is_none() {
            return None;
        }
        let key = format!("{folder}\0{name}");
        if let Some(&same) = self.seen.borrow().get(&key) {
            return same.then_some(name);
        }
        let same = identity(&self.root, &name) == self.ids[at];
        self.seen.borrow_mut().insert(key, same);
        same.then_some(name)
    }

    /// The pathspecs that leave the held folders out of `git add` and
    /// `commit`: each by the index's name; by every letter case of it where
    /// the disk doesn't tell those apart there (git's `icase`, which folds
    /// ASCII letters only); and by each other name the paths git names
    /// (`named`, from its status) give it, another Unicode form included.
    pub fn excludes<'a>(&self, named: impl IntoIterator<Item = &'a str>) -> Vec<String> {
        let mut specs = std::collections::BTreeSet::new();
        for (at, (folder, _)) in self.folders.iter().enumerate() {
            specs.insert(format!(":(exclude,literal){folder}"));
            let swapped: String = folder
                .chars()
                .map(|c| if c.is_ascii_lowercase() { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() })
                .collect();
            if swapped != *folder && self.ids[at].is_some() && identity(&self.root, &swapped) == self.ids[at] {
                specs.insert(format!(":(exclude,literal,icase){folder}"));
            }
        }
        for path in named {
            for at in 0..self.folders.len() {
                if let Some(name) = self.other_name(path, at) {
                    specs.insert(format!(":(exclude,literal){name}"));
                }
            }
        }
        specs.into_iter().collect()
    }
}

/// What makes a folder the same folder whatever name reaches it: its
/// device and inode; elsewhere (Windows, whose disks don't tell letter
/// cases apart, nor make Unicode forms one), its path in lower case.
#[cfg(unix)]
type Identity = (u64, u64);
#[cfg(not(unix))]
type Identity = String;

/// The [`Identity`] of the real folder (not a link to one) at `rel` in
/// the set at `root`, reached through no link: a folder on the way there
/// that is a link leads out of the set's tree, where git doesn't look.
fn identity(root: &Path, rel: &str) -> Option<Identity> {
    let mut at = root.to_path_buf();
    let parts: Vec<&str> = rel.split('/').collect();
    for part in &parts[..parts.len().saturating_sub(1)] {
        at.push(part);
        if at.symlink_metadata().is_ok_and(|meta| meta.is_symlink()) {
            return None;
        }
    }
    let path = root.join(rel);
    let meta = path.symlink_metadata().ok().filter(|meta| meta.is_dir())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        Some((meta.dev(), meta.ino()))
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        Some(path.to_string_lossy().to_lowercase())
    }
}

/// How many lines of the app's block in `info/exclude` an opening keeps
/// and looks up at most ([`History::holds_to_keep`]).
const MAX_HOLDS: usize = 20;

/// The first and last line of the app's own block in a shared set's
/// `.git/info/exclude`: folders it holds back with no link left in their
/// place (GitHub removed it, `sync::link_folders`). Git then leaves what
/// isn't tracked in them out of every status and `add`, the app's and the
/// person's own alike, while files of theirs tracked there sync as any.
/// The app touches only the lines between these, and only lines it would
/// write ([`hold_line`]).
const HOLD_START: &str =
    "# Folders Card Set Creator holds back on this computer, not uploaded until nothing of yours is in one at a sync:";
const HOLD_END: &str = "# (end of the folders Card Set Creator holds back)";

/// The characters git's ignore patterns read specially, escaped in a
/// [`hold_line`].
const HOLD_SPECIAL: &[char] = &['\\', '*', '?', '[', ']', '!', '#', ' '];

/// `path` (relative to the set) as a line of the app's block: the folder
/// at the set's top (`/card\ art/`), each special character escaped;
/// `None` for a path that isn't a file of the set or that a line can't
/// hold (a control character).
pub fn hold_line(path: &str) -> Option<String> {
    let plain = path.split('/').all(|part| !part.is_empty() && part != "." && part != "..");
    if !super::in_set(path) || !plain || crate::app_dir::is_app_path(path) || path.chars().any(char::is_control) {
        return None;
    }
    let mut line = String::from("/");
    for c in path.chars() {
        if HOLD_SPECIAL.contains(&c) {
            line.push('\\');
        }
        line.push(c);
    }
    line.push('/');
    Some(line)
}

/// A line of the app's block back to its path: `None` for anything
/// [`hold_line`] wouldn't write (a planted pattern).
fn hold_path(line: &str) -> Option<String> {
    let inner = line.strip_prefix('/')?.strip_suffix('/')?;
    let mut path = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => path.push(chars.next().filter(|c| HOLD_SPECIAL.contains(c))?),
            c if HOLD_SPECIAL.contains(&c) => return None,
            c => path.push(c),
        }
    }
    (hold_line(&path).as_deref() == Some(line)).then_some(path)
}

/// The paths of the app's block in `exclude` (the file's text).
pub fn holds_in(exclude: &str) -> Vec<String> {
    let mut lines = exclude.lines().skip_while(|line| *line != HOLD_START).skip(1);
    let mut paths = Vec::new();
    for line in lines.by_ref() {
        if line == HOLD_END {
            break;
        }
        if let Some(path) = hold_path(line)
            && !paths.contains(&path)
        {
            paths.push(path);
        }
    }
    paths
}

/// The app's block for `paths` (none: no block).
pub fn holds_block(paths: &[String]) -> String {
    let lines: Vec<String> = paths.iter().filter_map(|path| hold_line(path)).collect();
    if lines.is_empty() {
        return String::new();
    }
    format!("{HOLD_START}\n{}\n{HOLD_END}\n", lines.join("\n"))
}

/// What `git_dir`'s `info/exclude` holds of the app's block.
pub fn holds_written(git_dir: &Path) -> Vec<String> {
    let exclude = git_dir.join("info/exclude");
    let real = exclude.symlink_metadata().is_ok_and(|meta| meta.is_file());
    if !real {
        return Vec::new();
    }
    std::fs::read_to_string(exclude).map(|text| holds_in(&text)).unwrap_or_default()
}

/// Writes `paths` as the app's block in `git_dir`'s `info/exclude`, the
/// rest of it as the app writes it (`EXCLUDE`), through a new file renamed
/// over it, never through a link there.
pub fn write_holds(git_dir: &Path, paths: &[String]) -> anyhow::Result<()> {
    let info = git_dir.join("info");
    if info.symlink_metadata().is_ok_and(|meta| !meta.is_dir() || meta.is_symlink()) {
        std::fs::remove_file(&info).or_else(|_| std::fs::remove_dir(&info))?;
    }
    std::fs::create_dir_all(&info)?;
    let text = format!("{}{}", super::EXCLUDE, holds_block(paths));
    let exclude = info.join("exclude");
    let current = exclude.symlink_metadata().is_ok_and(|meta| meta.is_file());
    if !current || std::fs::read_to_string(&exclude).ok().as_deref() != Some(text.as_str()) {
        crate::app_dir::write_replacing(&exclude, text.as_bytes())?;
    }
    Ok(())
}

/// The folders the app holds back in the shared set at `root` with no
/// link in their place ([`HOLD_START`]): its block's paths that are
/// folders here, one name for each folder (a block may name one in two
/// spellings, the index's and the disk's).
pub fn holds(root: &Path) -> Vec<String> {
    let mut seen = Vec::new();
    let mut found = Vec::new();
    for path in holds_written(&root.join(".git")) {
        let Some(id) = identity(root, &path) else { continue };
        if !seen.contains(&id) {
            seen.push(id);
            found.push(path);
        }
    }
    found
}

/// Whether the folders at `a` and `b` (relative to `root`) are one folder
/// on disk, whatever their spellings.
pub fn same_folder(root: &Path, a: &str, b: &str) -> bool {
    identity(root, a).is_some_and(|id| identity(root, b) == Some(id))
}

/// Whether `path` (relative to the set, `/` between parts) is `folder` or
/// in it.
pub fn within_folder(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// Whether some entry of `git status --porcelain -z`'s output (`status`)
/// could be in a held folder: deleted in the work tree, a real folder
/// there now (a link's place), or not tracked, in a folder (a file's
/// place: git leaves the path itself alone). Saves the index's listing
/// when none is.
pub fn may_hold_folders(root: &Path, status: &str) -> bool {
    status.split('\0').any(|entry| {
        let path = entry.get(3..).unwrap_or_default();
        (entry.as_bytes().get(1) == Some(&b'D') && root.join(path).symlink_metadata().is_ok_and(|meta| meta.is_dir()))
            || (entry.starts_with("?? ") && path.contains('/'))
    })
}

/// What the history leaves as the repository has it ([`History::kept`]).
pub(super) struct Kept {
    /// Unchanged placeholders: regular files holding exactly their link's
    /// target, the link they stand for; and links whose target can't be
    /// read (a partial clone offline), never taken for a file. Their paths
    /// as git has them, bytes that may not be UTF-8 (on Linux).
    pub(super) placeholders: Vec<Vec<u8>>,
    /// Folders held back, files and all.
    pub(super) held: Held,
}

impl Kept {
    pub(super) fn none(root: &Path) -> Kept {
        Kept { placeholders: Vec::new(), held: Held::none(root) }
    }

    /// Whether `path` (one chosen to commit) is a placeholder kept, or a
    /// held folder or in one.
    pub(super) fn keeps(&self, path: &str) -> bool {
        let path = path.trim_end_matches('/');
        self.placeholders.iter().any(|placeholder| placeholder == path.as_bytes()) || self.held.contains(path)
    }
}

/// The links (`120000`) of [`LISTING`]'s output `out`, read as bytes: their
/// object and path as git has it.
fn link_entries(out: &[u8]) -> impl Iterator<Item = (&str, &[u8])> {
    out.split(|&byte| byte == 0).filter_map(|entry| {
        let tab = entry.iter().position(|&byte| byte == b'\t')?;
        let meta = std::str::from_utf8(&entry[..tab]).ok()?;
        let mut parts = meta.split(' ');
        let (_tag, mode, oid) = (parts.next()?, parts.next()?, parts.next()?);
        (mode == "120000").then_some((oid, &entry[tab + 1..]))
    })
}

/// `path` (as git has it, `/` between parts) in the set's folder at `root`.
fn on_disk(root: &Path, path: &[u8]) -> std::path::PathBuf {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt as _;
        root.join(std::ffi::OsStr::from_bytes(path))
    }
    #[cfg(not(unix))]
    {
        root.join(String::from_utf8_lossy(path).as_ref())
    }
}

/// The files whose marks a history cleared ([`History::clear_marks`]) not
/// yet told: their repository and path.
static CLEARED: std::sync::Mutex<Vec<(std::path::PathBuf, String)>> = std::sync::Mutex::new(Vec::new());

/// The repositories whose index marks this run of the app checked when it
/// first opened their set ([`History::clear_marks_now`]).
static CHECKED: std::sync::Mutex<Vec<std::path::PathBuf>> = std::sync::Mutex::new(Vec::new());

/// Tests only: forgets that the set whose repository is `git_dir` was
/// opened in this run, as a new run of the app would.
#[cfg(test)]
#[cfg(unix)]
pub(crate) fn forget_opened(git_dir: &Path) {
    CHECKED.lock().unwrap_or_else(|e| e.into_inner()).retain(|checked| checked != git_dir);
}

/// An entry of [`LISTING`]'s output read as bytes: its tag (`H`, `S`, a
/// lower-case letter when marked assume-unchanged), mode and path.
fn marked(out: &[u8]) -> impl Iterator<Item = (u8, &str, &[u8])> {
    out.split(|&byte| byte == 0).filter_map(|entry| {
        let tab = entry.iter().position(|&byte| byte == b'\t')?;
        let meta = std::str::from_utf8(&entry[..tab]).ok()?;
        let mut parts = meta.split(' ');
        let (tag, mode) = (parts.next()?.bytes().next()?, parts.next()?);
        Some((tag, mode, &entry[tab + 1..]))
    })
}

/// What a look through a repository's history found at a path
/// ([`had_link`], [`last_mode`]), for this run of the app: a link found
/// stays found (history only grows); anything else holds for the `HEAD`
/// it was asked at.
#[derive(Clone)]
enum Found {
    Link,
    At { head: String, mode: Option<String> },
}

/// What a look was asked about: the repository, the path and whether it
/// was [`had_link`] (else [`last_mode`]).
type FoundKey = (std::path::PathBuf, String, bool);

static FOUND: std::sync::Mutex<Vec<(FoundKey, Found)>> = std::sync::Mutex::new(Vec::new());

/// How a look through the history ended ([`walk`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Walked {
    /// Stopped at the answer sought.
    Found,
    /// Read to the end, git ending well: nothing more there.
    Whole,
    /// git couldn't start, or ended in an error (not stopped here): what
    /// it would have said is unknown.
    Failed,
}

/// Reads `command` (a git command on the repository, its arguments yet to
/// be given) running `git log --full-history --raw -z` for exactly `paths`
/// from `head`, as it comes: each change at one of them (its path, old and
/// new mode) to `stop`, which ends the reading (and the git) once it says
/// so. How it
/// ended: an answer found, the whole history read, or git failing.
fn walk(
    mut command: std::process::Command,
    head: &str,
    paths: &[&str],
    mut stop: impl FnMut(&str, &str, &str) -> bool,
) -> Walked {
    use std::io::BufRead as _;
    // Every merge's side, not git's simplified history, which follows one
    // parent where a merge matches it at the path and can miss a link; all
    // `paths` in one run.
    let args = ["log", "--full-history", "--format=", "--raw", "-z", "--no-abbrev", "--no-renames", head, "--"];
    command.args(args).args(paths.iter().map(|path| format!(":(literal){path}")));
    command.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped());
    command.stderr(std::process::Stdio::null());
    let Ok(mut child) = command.spawn() else { return Walked::Failed };
    let mut stopped = false;
    let mut read_well = true;
    if let Some(out) = child.stdout.take() {
        let mut out = std::io::BufReader::new(out);
        let mut meta: Option<String> = None;
        let mut field = Vec::new();
        // `:<old mode> <new mode> <old> <new> <status>\0<path>\0` each.
        loop {
            match out.read_until(0, &mut field) {
                Ok(0) => break,
                Ok(_) => {}
                Err(_) => {
                    read_well = false;
                    break;
                }
            }
            let text = String::from_utf8_lossy(field.strip_suffix(&[0]).unwrap_or(&field)).into_owned();
            field.clear();
            let text = text.trim_start_matches('\n');
            match meta.take() {
                None if text.starts_with(':') => meta = Some(text.to_string()),
                None => {}
                Some(meta) => {
                    let mut modes = meta.trim_start_matches(':').split(' ');
                    let (old, new) = (modes.next().unwrap_or_default(), modes.next().unwrap_or_default());
                    if paths.contains(&text) && stop(text, old, new) {
                        stopped = true;
                        break;
                    }
                }
            }
        }
    }
    // Found: the rest of the history isn't read (a look through a large
    // history without a commit-graph takes a second or more).
    if stopped {
        child.kill().ok();
        child.wait().ok();
        return Walked::Found;
    }
    let ended_well = child.wait().is_ok_and(|status| status.success());
    if read_well && ended_well { Walked::Whole } else { Walked::Failed }
}

/// The answer remembered for `key`, if it still holds at `head`.
fn remembered(key: &FoundKey, head: &str) -> Option<Found> {
    let found = FOUND.lock().unwrap_or_else(|e| e.into_inner());
    let (_, at) = found.iter().find(|(k, _)| k == key)?;
    match at {
        Found::Link => Some(Found::Link),
        Found::At { head: was, .. } if was == head => Some(at.clone()),
        Found::At { .. } => None,
    }
}

fn remember(key: FoundKey, at: Found) {
    let mut found = FOUND.lock().unwrap_or_else(|e| e.into_inner());
    found.retain(|(k, _)| *k != key);
    found.push((key, at));
}

/// Whether the history of the repository at `git_dir` from `head` has had
/// a link at exactly `path`, by `command` (making a git command on it,
/// only when the answer isn't remembered): `Some(true)` read up to the
/// first, `Some(false)` when the whole history was read and had none,
/// `None` when git couldn't say (it couldn't start, or ended in an error).
/// Remembered for the run ([`Found`]) only when known.
pub fn had_link(
    git_dir: &Path,
    head: &str,
    path: &str,
    command: impl FnOnce() -> std::process::Command,
) -> Option<bool> {
    let key = (git_dir.to_path_buf(), path.to_string(), true);
    if let Some(found) = remembered(&key, head) {
        return Some(matches!(found, Found::Link));
    }
    let walked = walk(command(), head, &[path], |_, old, new| old == "120000" || new == "120000");
    let found = match walked {
        Walked::Found => true,
        Walked::Whole => false,
        Walked::Failed => return None,
    };
    remember(key, if found { Found::Link } else { Found::At { head: head.to_string(), mode: None } });
    Some(found)
}

/// [`had_link`] for each of `paths`, those not remembered looked up in one
/// look through the history, ended once each has been found.
pub fn had_links(
    git_dir: &Path,
    head: &str,
    paths: &[String],
    command: impl FnOnce() -> std::process::Command,
) -> Vec<Option<bool>> {
    let key = |path: &str| (git_dir.to_path_buf(), path.to_string(), true);
    let mut answers: Vec<Option<bool>> =
        paths.iter().map(|path| remembered(&key(path), head).map(|found| matches!(found, Found::Link))).collect();
    let asked: Vec<&str> =
        paths.iter().zip(&answers).filter(|(_, answer)| answer.is_none()).map(|(path, _)| path.as_str()).collect();
    if asked.is_empty() {
        return answers;
    }
    let mut linked: Vec<String> = Vec::new();
    let walked = walk(command(), head, &asked, |path, old, new| {
        if (old == "120000" || new == "120000") && !linked.iter().any(|found| found == path) {
            linked.push(path.to_string());
        }
        linked.len() == asked.len()
    });
    for (path, answer) in paths.iter().zip(&mut answers) {
        if answer.is_some() {
            continue;
        }
        *answer = match (linked.contains(path), walked) {
            (true, _) => Some(true),
            (false, Walked::Whole) => Some(false),
            // Failed (or stopped, which only happens once all were found):
            // unknown.
            (false, _) => None,
        };
        if let Some(found) = *answer {
            remember(key(path), if found { Found::Link } else { Found::At { head: head.to_string(), mode: None } });
        }
    }
    answers
}

/// The mode the history from `head` last had at exactly `path` (a link's
/// `120000`, a file's) before its newest change there, or since; `None`
/// when nothing was ever there, or git couldn't say (not remembered). Read up to that change, and remembered
/// for the run at that `head`.
pub fn last_mode(
    git_dir: &Path,
    head: &str,
    path: &str,
    command: impl FnOnce() -> std::process::Command,
) -> Option<String> {
    let key = (git_dir.to_path_buf(), path.to_string(), false);
    if let Some(Found::At { mode, .. }) = remembered(&key, head) {
        return mode;
    }
    let mut mode = None;
    let walked = walk(command(), head, &[path], |_, old, new| {
        let was = if old != "000000" { old } else { new };
        mode = Some(was.to_string());
        true
    });
    // Unknown when git couldn't say: not remembered.
    if walked != Walked::Failed {
        remember(key, Found::At { head: head.to_string(), mode: mode.clone() });
    }
    mode
}

/// The links (`120000`) of [`LISTING`]'s output `out` whose path isn't
/// UTF-8 (on Linux, any bytes make a name) and is a real folder in the set
/// at `root`, reached through no link: held back too, but by their raw
/// names only, since nothing else here can name them: left out of every
/// commit ([`History::kept`]), and the sync stops rather than move past
/// one (`sync::held`). In doubt, held.
pub fn unnamed_folders_in_links_place(root: &Path, out: &[u8]) -> Vec<Vec<u8>> {
    marked(out)
        .filter(|(_, mode, path)| *mode == "120000" && std::str::from_utf8(path).is_err())
        .filter(|(_, _, path)| raw_dir(root, path))
        .map(|(_, _, path)| path.to_vec())
        .collect()
}

/// Whether `path` (raw bytes, relative to `root`) is a real folder reached
/// through no link.
#[cfg(unix)]
fn raw_dir(root: &Path, path: &[u8]) -> bool {
    use std::os::unix::ffi::OsStrExt as _;
    let mut at = root.to_path_buf();
    let parts: Vec<&[u8]> = path.split(|&byte| byte == b'/').collect();
    for part in &parts[..parts.len().saturating_sub(1)] {
        at.push(std::ffi::OsStr::from_bytes(part));
        if at.symlink_metadata().is_ok_and(|meta| meta.is_symlink()) {
            return false;
        }
    }
    root.join(std::ffi::OsStr::from_bytes(path)).symlink_metadata().is_ok_and(|meta| meta.is_dir())
}

/// Elsewhere no name of a folder can fail to be text.
#[cfg(not(unix))]
fn raw_dir(_root: &Path, _path: &[u8]) -> bool {
    false
}

/// What is at `path` (relative to `root`) when no folder on the way there
/// is a link: a folder, nothing, or something else; `None` past a link,
/// or for a path that isn't UTF-8.
fn place(root: &Path, path: &[u8]) -> Option<Option<bool>> {
    let path = std::str::from_utf8(path).ok()?;
    let mut at = root.to_path_buf();
    let parts: Vec<&str> = path.split('/').collect();
    for part in &parts[..parts.len().saturating_sub(1)] {
        at.push(part);
        if at.symlink_metadata().is_ok_and(|meta| meta.is_symlink()) {
            return None;
        }
    }
    Some(root.join(path).symlink_metadata().ok().map(|meta| meta.is_dir()))
}

impl super::History {
    /// What the history leaves as it is in the repository: unchanged
    /// placeholders and held folders ([`Kept`]). Left out of every staging
    /// and commit, by pathspec ([`Self::kept_excludes`]: a folder's files
    /// too). A link whose target can't be read is kept too, and a failure
    /// to read them fails the commit: rather than record a placeholder as
    /// a file, replacing the link for everyone. None outside a shared set,
    /// whose history writes no placeholder and holds nothing back.
    pub(super) fn kept(&self) -> anyhow::Result<Kept> {
        if !self.shared {
            // Nothing kept; marks the app didn't set cleared all the same.
            let listing = self.run(&LISTING)?;
            if listing.status.success() {
                self.clear_marks(&listing.stdout)?;
            }
            return Ok(Kept::none(&self.root));
        }
        let list = || -> anyhow::Result<std::process::Output> {
            let listing = self.run(&LISTING)?;
            if !listing.status.success() {
                anyhow::bail!("git ls-files failed: {}", String::from_utf8_lossy(&listing.stderr).trim());
            }
            Ok(listing)
        };
        let mut listing = list()?;
        // Marks the app didn't set, cleared before anything is staged.
        if self.clear_marks(&listing.stdout)? {
            listing = list()?;
        }
        let held = Held::new(&self.root, &String::from_utf8_lossy(&listing.stdout));
        // A folder in a link's place whose name isn't text: left out by its
        // raw name, as a placeholder is.
        let unnamed = unnamed_folders_in_links_place(&self.root, &listing.stdout);
        let files: Vec<(&str, &[u8])> =
            link_entries(&listing.stdout).filter(|(_, path)| is_regular_file(&on_disk(&self.root, path))).collect();
        if files.is_empty() {
            return Ok(Kept { placeholders: unnamed, held });
        }
        let ids: String = files.iter().map(|(oid, _)| format!("{oid}\n")).collect();
        // What is here only: in a partial clone, a target not downloaded
        // is fetched from GitHub otherwise, and with GitHub out of reach
        // git dies ("could not fetch … from promisor remote") and every
        // commit fails offline. Not here, it is kept as the link.
        let read =
            self.run_input_env(&["cat-file", "--batch"], Some(ids.into_bytes()), &[("GIT_NO_LAZY_FETCH", "1")])?;
        if !read.status.success() {
            anyhow::bail!(
                "couldn't read where the set's links point, so nothing was recorded: git cat-file failed: {}",
                String::from_utf8_lossy(&read.stderr).trim()
            );
        }
        let targets = parse_batch(&read.stdout);
        let placeholders = files
            .into_iter()
            .filter(|(oid, path)| match targets.get(*oid) {
                Some(target) => std::fs::read(on_disk(&self.root, path)).ok().as_deref() == Some(target.as_slice()),
                // Not here to compare (missing, offline): kept as the link.
                None => true,
            })
            .map(|(_, path)| path.to_vec())
            .chain(unnamed)
            .collect();
        Ok(Kept { placeholders, held })
    }

    /// The pathspecs that leave `kept` out of `git add` and `commit`: a
    /// held folder by every name git may give it, read from its status
    /// ([`Held::excludes`]).
    pub(super) fn kept_excludes(&self, kept: &Kept) -> anyhow::Result<Vec<Vec<u8>>> {
        let mut specs: Vec<Vec<u8>> =
            kept.placeholders.iter().map(|path| [&b":(exclude,literal)"[..], path].concat()).collect();
        if !kept.held.is_empty() {
            let out = self.git(&["status", "--porcelain", "-z", "--untracked-files=all", "--ignore-submodules=all"])?;
            let entries = crate::git_status::parse(&out);
            let named =
                entries.iter().flat_map(|entry| std::iter::once(entry.path.as_str()).chain(entry.from.as_deref()));
            specs.extend(kept.held.excludes(named).into_iter().map(String::into_bytes));
        }
        Ok(specs)
    }

    /// Clears the index marks the app didn't set, which a set's folder can
    /// bring (a ZIP of one with its `.git`), and which make edits silently
    /// never recorded: assume-unchanged on any entry (git then doesn't
    /// look at the file), and skip-worktree but where the sync set it
    /// itself ([`Self::own_mark`]) or git's own sparse checkout keeps a
    /// file out of the folder. What it cleared is logged; whether it
    /// cleared anything. `out` is [`LISTING`]'s output.
    pub(super) fn clear_marks(&self, out: &[u8]) -> anyhow::Result<bool> {
        let sparse = std::cell::OnceCell::new();
        let sparse = || {
            *sparse.get_or_init(|| {
                self.git(&["config", "--bool", "core.sparseCheckout"]).is_ok_and(|value| value.trim() == "true")
            })
        };
        let (mut assumed, mut skipped) = (Vec::new(), Vec::new());
        for (tag, mode, path) in marked(out) {
            if tag.is_ascii_lowercase() {
                assumed.push(path);
            }
            if tag.eq_ignore_ascii_case(&b'S') && !self.own_mark(mode, path, &sparse) {
                skipped.push(path);
            }
        }
        for (flag, paths) in [("--no-assume-unchanged", &assumed), ("--no-skip-worktree", &skipped)] {
            if paths.is_empty() {
                continue;
            }
            let input: Vec<u8> = paths.iter().flat_map(|path| path.iter().copied().chain([0])).collect();
            let out = self.run_input(&["update-index", flag, "-z", "--stdin"], Some(input))?;
            if !out.status.success() {
                anyhow::bail!("git update-index failed: {}", String::from_utf8_lossy(&out.stderr).trim());
            }
            // To tell the person, once each ([`Self::take_marks_cleared`]).
            {
                let mut cleared = CLEARED.lock().unwrap_or_else(|e| e.into_inner());
                for path in paths.iter() {
                    let path = String::from_utf8_lossy(path).into_owned();
                    let entry = (self.git_dir.clone(), path);
                    if !cleared.contains(&entry) {
                        cleared.push(entry);
                    }
                }
            }
            let names: Vec<String> =
                paths.iter().take(5).map(|path| String::from_utf8_lossy(path).into_owned()).collect();
            eprintln!(
                "mtg-ai-set-creator: cleared {flag} marks the app didn't set in {} on {} file(s): {}{}",
                self.root.display(),
                paths.len(),
                names.join(", "),
                if paths.len() > 5 { ", …" } else { "" }
            );
        }
        Ok(!assumed.is_empty() || !skipped.is_empty())
    }

    /// Whether a skip-worktree mark at `path` (mode `mode`) is one to keep:
    /// in git's own sparse checkout (`sparse`), on a file not in the folder;
    /// and in a shared set, any mark on a file entry with a real folder at
    /// its path, where the sync sets its own, on GitHub's file in place of a
    /// held folder ([`InPlaceOf::File`]): kept without asking the history,
    /// since one wrongly cleared uploads a folder the person was told stays
    /// here, and one wrongly kept only keeps a folder here, named in the
    /// status. With nothing at its path (the held folder moved out, until
    /// the sync writes the file back; or a file the person deleted under a
    /// mark of their own), kept only where the path had a link (every
    /// merge's side read, [`had_link`]) or git can't say. A mark on a file
    /// that is there, or on anything but a file, is cleared.
    fn own_mark(&self, mode: &str, path: &[u8], sparse: &dyn Fn() -> bool) -> bool {
        let Some(at) = place(&self.root, path) else { return false };
        // The sparse-checkout setting read only for a file not there.
        if at.is_none() && sparse() {
            return true;
        }
        if !self.shared || !matches!(mode, "100644" | "100755") || at == Some(false) {
            return false;
        }
        // Nothing there: the sync's own mark once the held folder was moved
        // out (its file to be written back) only where that path had a link,
        // the only place the sync marks; a mark the person set on a file
        // they then deleted is cleared, the deletion theirs. In doubt (git
        // can't say), kept.
        at.is_some() || std::str::from_utf8(path).map_or(true, |path| self.had_link(path) != Some(false))
    }

    /// [`Self::clear_marks`] on the index as it is now, the first time
    /// this run of the app opens the set (marks a folder brings come with
    /// it; a shared set's commits check again each time); logged, never
    /// failing (a set opens all the same).
    pub(super) fn clear_marks_now(&self) {
        {
            let mut checked = CHECKED.lock().unwrap_or_else(|e| e.into_inner());
            if checked.contains(&self.git_dir) {
                return;
            }
            checked.push(self.git_dir.clone());
        }
        let cleared = self.run(&LISTING).and_then(|out| {
            if !out.status.success() {
                anyhow::bail!("git ls-files failed: {}", String::from_utf8_lossy(&out.stderr).trim());
            }
            self.clear_marks(&out.stdout)
        });
        if let Err(err) = cleared {
            eprintln!("mtg-ai-set-creator: couldn't check the index marks in {}: {err:#}", self.root.display());
        }
    }

    /// The lines of the app's block in `info/exclude` to keep when the set
    /// opens: those whose path has had a link in the history (where the
    /// sync writes one: a held folder whose link, or GitHub's file over it,
    /// went), and those naming the same folder as one of them (the disk's
    /// spelling beside the index's). A line from elsewhere naming a folder
    /// that never had a link (`/card/`, which would leave every new card
    /// out of every commit, the history's included) is dropped, logged.
    pub(super) fn holds_to_keep(&self) -> Vec<String> {
        let written = holds_written(&self.git_dir);
        if written.is_empty() {
            return written;
        }
        // In doubt, held: a line goes only when git has read the whole
        // history and found no link there. With no `HEAD` to read from, or
        // git failing (it couldn't start, or ended in an error), every line
        // stays, not remembered, asked again at the next opening.
        let Ok(head) = self.git(&["rev-parse", "-q", "--verify", "HEAD"]) else {
            eprintln!(
                "mtg-ai-set-creator: kept the app's own block in {}'s info/exclude as it is: no HEAD to look through",
                self.root.display()
            );
            return written;
        };
        let head = head.trim();
        // No real set holds back more folders than this: lines past it
        // (planted, each costing a look through the history at every
        // opening) go.
        let mut written = written;
        if written.len() > MAX_HOLDS {
            let past = written.split_off(MAX_HOLDS);
            eprintln!(
                "mtg-ai-set-creator: dropped {} line(s) past the first {MAX_HOLDS} of the app's own block in {}'s \
                 info/exclude",
                past.len(),
                self.root.display()
            );
        }
        let answers = had_links(&self.git_dir, head, &written, || self.command());
        let unknown: Vec<&String> = written.iter().zip(&answers).filter(|(_, a)| a.is_none()).map(|(p, _)| p).collect();
        if !unknown.is_empty() {
            eprintln!(
                "mtg-ai-set-creator: kept {} line(s) of the app's own block in {}'s info/exclude that git couldn't \
                 look up: {}",
                unknown.len(),
                self.root.display(),
                unknown.iter().map(|path| path.as_str()).collect::<Vec<_>>().join(", ")
            );
        }
        let linked: Vec<&String> =
            written.iter().zip(&answers).filter(|(_, answer)| **answer != Some(false)).map(|(path, _)| path).collect();
        let (kept, dropped): (Vec<String>, Vec<String>) = written
            .iter()
            .cloned()
            .partition(|path| linked.iter().any(|linked| *linked == path || same_folder(&self.root, linked, path)));
        if !dropped.is_empty() {
            eprintln!(
                "mtg-ai-set-creator: dropped {} line(s) from the app's own block in {}'s info/exclude that held \
                 back a folder with no link in its history: {}",
                dropped.len(),
                self.root.display(),
                dropped.join(", ")
            );
        }
        kept
    }

    /// [`Self::clear_marks`] on the index as it is now, whenever asked: by
    /// a sync before it looks for what changed, which a mark hides from it.
    pub fn clear_marks_before_commit(&self) -> anyhow::Result<()> {
        let out = self.run(&LISTING)?;
        if !out.status.success() {
            anyhow::bail!("git ls-files failed: {}", String::from_utf8_lossy(&out.stderr).trim());
        }
        self.clear_marks(&out.stdout).map(drop)
    }

    /// The files whose marks (assume-unchanged, skip-worktree) this history
    /// cleared since this was last asked, to tell the person: a mark they
    /// set with their own Git keeps the file's changes out of every
    /// commit, and the app records every file of a set. Asking forgets them.
    pub fn take_marks_cleared(&self) -> Vec<String> {
        let mut cleared = CLEARED.lock().unwrap_or_else(|e| e.into_inner());
        let mine: Vec<String> =
            cleared.iter().filter(|(git_dir, _)| *git_dir == self.git_dir).map(|(_, path)| path.clone()).collect();
        cleared.retain(|(git_dir, _)| *git_dir != self.git_dir);
        mine
    }

    /// Whether this history from `HEAD` has had a link at exactly `path`
    /// ([`had_link`]); no when it has no commit yet, `None` when git
    /// couldn't say.
    pub fn had_link(&self, path: &str) -> Option<bool> {
        let Ok(head) = self.git(&["rev-parse", "-q", "--verify", "HEAD"]) else { return Some(false) };
        had_link(&self.git_dir, head.trim(), path, || self.command())
    }

    /// The folders a person put in a link's place in this shared set, held
    /// back ([`held_folders`]); none outside a shared set.
    pub fn folders_in_links_place(&self) -> anyhow::Result<Vec<String>> {
        if !self.shared {
            return Ok(Vec::new());
        }
        Ok(folders_in_links_place(&self.root, &self.git(&LISTING)?))
    }

    /// The folders held back, if `status` (`git status --porcelain -z`)
    /// shows any could be: what to leave out of what changed.
    pub(super) fn held_folders_in(&self, status: &str) -> anyhow::Result<Held> {
        if !self.shared || !may_hold_folders(&self.root, status) {
            return Ok(Held::none(&self.root));
        }
        Ok(Held::new(&self.root, &self.git(&LISTING)?))
    }
}

/// Whether `path` is a regular file, not a link to one.
fn is_regular_file(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|meta| meta.is_file())
}

/// The blobs of `git cat-file --batch`'s output, by id.
fn parse_batch(mut out: &[u8]) -> std::collections::HashMap<String, Vec<u8>> {
    let mut found = std::collections::HashMap::new();
    // "<oid> <type> <size>\n<bytes>\n" each, or "<oid> missing\n".
    while let Some(end) = out.iter().position(|&byte| byte == b'\n') {
        let header = String::from_utf8_lossy(&out[..end]).into_owned();
        out = &out[end + 1..];
        let mut parts = header.split(' ');
        let (Some(oid), Some(kind), Some(size)) = (parts.next(), parts.next(), parts.next()) else { continue };
        let Ok(size) = size.parse::<usize>() else { break };
        let Some(bytes) = out.get(..size) else { break };
        if kind == "blob" {
            found.insert(oid.to_string(), bytes.to_vec());
        }
        out = out.get(size + 1..).unwrap_or_default();
    }
    found
}

#[cfg(all(test, unix))]
mod tests {
    use crate::history::History;
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::path::Path;

    /// A shared set whose history records `lore/readme.md` and
    /// `lore/same.md` as links to `world.md`, both then turned into the
    /// placeholders a pinned checkout writes.
    fn set_with_placeholders(dir: &Path) -> History {
        let root = dir.join("set");
        fs::create_dir_all(root.join("lore")).unwrap();
        fs::write(root.join("set.toml"), "name = \"A\"\n").unwrap();
        fs::write(root.join("lore/world.md"), "# World\n").unwrap();
        for args in [&["init", "-q", "--initial-branch=main"][..], &["config", "mtg.sync", "true"]] {
            let output = crate::git::command().current_dir(&root).args(args).output().unwrap();
            assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        }
        for name in ["readme.md", "same.md"] {
            symlink("world.md", root.join("lore").join(name)).unwrap();
        }
        let history = History::open(&root).unwrap();
        history.commit("Links").unwrap().unwrap();
        for name in ["readme.md", "same.md"] {
            fs::remove_file(root.join("lore").join(name)).unwrap();
            fs::write(root.join("lore").join(name), "world.md").unwrap();
        }
        history
    }

    fn mode(history: &History, path: &str) -> String {
        let out = history.git(&["ls-tree", "HEAD", "--", path]).unwrap();
        out.split(' ').next().unwrap_or_default().to_string()
    }

    /// Through the history's own commits (every edit's, and one file's):
    /// an unchanged placeholder is no change and stays a link; a rewritten
    /// one is committed as a file; neither commit records a link holding a
    /// file's bytes.
    #[test]
    fn a_rewritten_placeholder_is_committed_as_a_file_and_an_unchanged_one_as_its_link() {
        let dir = tempfile::tempdir().unwrap();
        let history = set_with_placeholders(dir.path());
        let root = history.root().to_path_buf();
        assert_eq!(history.changed_files().unwrap(), Vec::<String>::new(), "placeholders are no change");
        assert_eq!(history.commit("Nothing").unwrap(), None);
        assert_eq!(history.commit_files("Nothing", &["lore/same.md".into()]).unwrap(), None);
        assert_eq!(history.commit_files("Nothing", &["lore".into()]).unwrap(), None);
        fs::write(root.join("lore/readme.md"), "# Readme\n\nA real page.\n").unwrap();
        assert_eq!(history.changed_files().unwrap(), ["lore/readme.md"]);
        history.commit_files("Edit", &["lore".into()]).unwrap().unwrap();
        assert_eq!(mode(&history, "lore/readme.md"), "100644");
        assert_eq!(mode(&history, "lore/same.md"), "120000");
        fs::write(root.join("lore/same.md"), "a\0b").unwrap();
        history.commit("Edit").unwrap().unwrap();
        assert_eq!(mode(&history, "lore/same.md"), "100644");
        assert_eq!(history.git(&["show", "HEAD:lore/same.md"]).unwrap(), "a\0b");
        assert_eq!(history.changed_files().unwrap(), Vec::<String>::new());
    }

    /// A real folder in a link's place (`lore/same.md`) is left out of every
    /// commit, files and all, whatever is chosen, and isn't a change; the
    /// link stays in the repository. A link of the person's own to a folder
    /// is no such case: recorded as their link. The folder gone and the
    /// placeholder back: nothing left of it.
    #[test]
    fn a_folder_in_a_links_place_is_left_out_of_every_commit() {
        let dir = tempfile::tempdir().unwrap();
        let history = set_with_placeholders(dir.path());
        let root = history.root().to_path_buf();
        fs::remove_file(root.join("lore/same.md")).unwrap();
        fs::create_dir_all(root.join("lore/same.md/old")).unwrap();
        fs::write(root.join("lore/same.md/x.md"), "x").unwrap();
        fs::write(root.join("lore/same.md/old/y.md"), "y").unwrap();
        assert_eq!(history.changed_files().unwrap(), Vec::<String>::new(), "no change waiting to go up");
        assert_eq!(history.folders_in_links_place().unwrap(), ["lore/same.md"]);
        assert_eq!(history.commit("Nothing").unwrap(), None);
        for chosen in ["lore/same.md", "lore/same.md/", "lore/same.md/x.md", "lore/same.md/old", "lore", "."] {
            assert_eq!(history.commit_files("Nothing", &[chosen.into()]).unwrap(), None, "{chosen}");
        }
        fs::write(root.join("lore/world.md"), "# World, edited\n").unwrap();
        history.commit_files("Edit", &["lore".into()]).unwrap().unwrap();
        let committed = history.git(&["show", "--name-only", "--format=", "HEAD"]).unwrap();
        assert_eq!(committed.trim(), "lore/world.md");
        assert_eq!(mode(&history, "lore/same.md"), "120000");
        assert_eq!(history.git(&["ls-tree", "-r", "--name-only", "HEAD", "--", "lore/same.md/"]).unwrap(), "");
        // A link of the person's own to a folder: their change.
        let elsewhere = dir.path().join("elsewhere");
        fs::create_dir_all(&elsewhere).unwrap();
        fs::remove_file(root.join("lore/readme.md")).unwrap();
        symlink(&elsewhere, root.join("lore/readme.md")).unwrap();
        assert_eq!(history.folders_in_links_place().unwrap(), ["lore/same.md"]);
        assert_eq!(history.changed_files().unwrap(), ["lore/readme.md"]);
        history.commit("Link").unwrap().unwrap();
        assert_eq!(mode(&history, "lore/readme.md"), "120000");
        assert_eq!(history.git(&["show", "HEAD:lore/readme.md"]).unwrap(), elsewhere.to_string_lossy());
        // The folder gone, the placeholder back.
        fs::remove_dir_all(root.join("lore/same.md")).unwrap();
        fs::write(root.join("lore/same.md"), "world.md").unwrap();
        assert_eq!(history.folders_in_links_place().unwrap(), Vec::<String>::new());
        assert_eq!(history.changed_files().unwrap(), Vec::<String>::new());
        assert_eq!(history.commit("Nothing").unwrap(), None);
    }

    /// The app's own history of an unshared set (no `.git`) records a
    /// folder in a link's place as it always did: nothing is held back.
    #[test]
    fn an_unshared_history_records_a_folder_in_a_links_place_as_ever() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("set");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("set.toml"), "name = \"A\"\n").unwrap();
        symlink(dir.path(), root.join("card art")).unwrap();
        let history = History::open(&root).unwrap();
        history.commit("Link").unwrap().unwrap();
        assert_eq!(mode(&history, "card art"), "120000");
        fs::remove_file(root.join("card art")).unwrap();
        fs::create_dir(root.join("card art")).unwrap();
        fs::write(root.join("card art/Wolf.png"), "wolf").unwrap();
        assert_eq!(history.folders_in_links_place().unwrap(), Vec::<String>::new());
        assert!(history.changed_files().unwrap().contains(&"card art/Wolf.png".to_string()));
        history.commit("Folder").unwrap().unwrap();
        assert_eq!(
            history.git(&["ls-tree", "-r", "--name-only", "HEAD", "--", "card art"]).unwrap(),
            "card art/Wolf.png\n"
        );
    }

    /// A folder where the index has a file the sync marked for git to
    /// leave alone (skip-worktree: GitHub's file, taken in over a folder
    /// held back) is held back too, through every commit; a folder a
    /// person put in place of an ordinary tracked file is their change,
    /// recorded as ever.
    #[test]
    fn a_folder_over_a_file_is_held_back_only_where_the_sync_left_it() {
        let dir = tempfile::tempdir().unwrap();
        let history = set_with_placeholders(dir.path());
        let root = history.root().to_path_buf();
        // `lore/theirs.md` a link once, a file since (GitHub's, where the
        // folder was held back): where the sync marks one.
        symlink("world.md", root.join("lore/theirs.md")).unwrap();
        history.commit("A link").unwrap().unwrap();
        fs::remove_file(root.join("lore/theirs.md")).unwrap();
        fs::write(root.join("lore/theirs.md"), "# Theirs\n").unwrap();
        fs::write(root.join("lore/mine.md"), "# Mine\n").unwrap();
        history.commit("Pages").unwrap().unwrap();
        history.git(&["update-index", "--skip-worktree", "--", "lore/theirs.md"]).unwrap();
        for name in ["theirs.md", "mine.md"] {
            fs::remove_file(root.join("lore").join(name)).unwrap();
            fs::create_dir(root.join("lore").join(name)).unwrap();
            fs::write(root.join("lore").join(name).join("x.png"), "x").unwrap();
        }
        assert_eq!(history.folders_in_links_place().unwrap(), ["lore/theirs.md"]);
        let mut changed = history.changed_files().unwrap();
        changed.sort();
        assert_eq!(changed, ["lore/mine.md", "lore/mine.md/x.png"]);
        assert_eq!(history.commit_files("Nothing", &["lore/theirs.md".into()]).unwrap(), None);
        history.commit("Mine").unwrap().unwrap();
        assert_eq!(mode(&history, "lore/theirs.md"), "100644");
        assert_eq!(history.git(&["show", "HEAD:lore/theirs.md"]).unwrap(), "# Theirs\n");
        let all = history.git(&["ls-tree", "-r", "--name-only", "HEAD", "--", "lore"]).unwrap();
        assert!(all.contains("lore/mine.md/x.png\n") && !all.contains("lore/theirs.md/"), "{all}");
        assert_eq!(history.changed_files().unwrap(), Vec::<String>::new());
    }

    /// Whether the disk at `dir` takes `other` for `name`: makes a file
    /// named after `name`, looks for it by `other`, removes it.
    fn disk_takes(dir: &Path, name: &str, other: &str) -> bool {
        let probe = dir.join(format!("probe {name}"));
        fs::write(&probe, "probe").unwrap();
        let same = dir.join(format!("probe {other}")).symlink_metadata().is_ok();
        fs::remove_file(probe).unwrap();
        same
    }

    /// A folder whose name differs from the link's only in letter case
    /// (ASCII, or not: git's own `icase` folds ASCII only) or in Unicode
    /// form, on a disk that takes it for the link's path: held back as the
    /// disk finds it, by every commit and in what changed, whatever name
    /// git gives its files, and with `core.precomposeunicode` off as a set
    /// from elsewhere may have it. Nothing on a disk that tells the names
    /// apart: there the folder is simply another folder.
    #[test]
    fn a_folder_by_another_name_the_disk_takes_for_the_links_is_held_back() {
        let dir = tempfile::tempdir().unwrap();
        let history = set_with_placeholders(dir.path());
        let root = history.root().to_path_buf();
        let (nfc, nfd) = ("\u{c5}sa", "A\u{30a}sa");
        let cases = [("same.md", "Same.md"), ("\u{f6}ga", "\u{d6}GA"), (nfc, nfd)];
        let cases: Vec<_> =
            cases.into_iter().filter(|(link, folder)| disk_takes(&root.join("lore"), link, folder)).collect();
        if cases.is_empty() {
            eprintln!("this disk tells these names apart: nothing to check");
            return;
        }
        for (link, _) in &cases {
            if *link != "same.md" {
                symlink("world.md", root.join("lore").join(link)).unwrap();
            }
        }
        history.commit("Links").unwrap();
        history.git(&["config", "core.precomposeunicode", "false"]).unwrap();
        for (link, folder) in &cases {
            fs::remove_file(root.join("lore").join(link)).unwrap();
            fs::create_dir(root.join("lore").join(folder)).unwrap();
            fs::write(root.join("lore").join(folder).join("x.md"), "x").unwrap();
        }
        let mut held = history.folders_in_links_place().unwrap();
        held.sort();
        let mut want: Vec<String> = cases.iter().map(|(link, _)| format!("lore/{link}")).collect();
        want.sort();
        assert_eq!(held, want);
        assert_eq!(history.changed_files().unwrap(), Vec::<String>::new(), "nothing waits to go up");
        assert_eq!(history.commit("Nothing").unwrap(), None);
        for (_, folder) in &cases {
            let chosen = [format!("lore/{folder}/x.md"), format!("lore/{folder}"), "lore".to_string()];
            assert_eq!(history.commit_files("Nothing", &chosen).unwrap(), None, "{folder}");
        }
        fs::write(root.join("lore/world.md"), "# World, edited\n").unwrap();
        history.commit("Edit").unwrap().unwrap();
        let committed = history.git(&["show", "--name-only", "--format=", "HEAD"]).unwrap();
        assert_eq!(committed.trim(), "lore/world.md");
        for (link, _) in &cases {
            assert_eq!(mode(&history, &format!("lore/{link}")), "120000", "{link}");
        }
    }

    /// The loose object file of what `rev` has at `path`.
    fn loose_object(history: &History, rev: &str, path: &str) -> std::path::PathBuf {
        let oid = history.git(&["rev-parse", &format!("{rev}:{path}")]).unwrap().trim().to_string();
        history.root().join(".git/objects").join(&oid[..2]).join(&oid[2..])
    }

    /// A link whose target isn't here to compare (its object missing, as
    /// in a partial clone offline, or unreadable) is kept as the link,
    /// never recorded as the file its placeholder is; and a target git
    /// dies reading fails the commit, recording nothing.
    #[test]
    fn a_link_whose_target_cant_be_read_is_never_recorded_as_a_file() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::tempdir().unwrap();
        let history = set_with_placeholders(dir.path());
        let root = history.root().to_path_buf();
        let object = loose_object(&history, "HEAD", "lore/readme.md");
        let bytes = fs::read(&object).unwrap();
        let head = history.git(&["rev-parse", "HEAD"]).unwrap();
        fs::remove_file(&object).unwrap();
        fs::write(root.join("lore/world.md"), "# World, edited\n").unwrap();
        // Git won't build a tree naming a missing object outside a partial
        // clone: refused, or recorded with the links kept; never as files.
        let _ = history.commit("Edit");
        assert_eq!(mode(&history, "lore/readme.md"), "120000");
        assert_eq!(mode(&history, "lore/same.md"), "120000");
        let staged = history.git(&["ls-files", "-s", "--", "lore/readme.md", "lore/same.md"]).unwrap();
        assert!(staged.lines().all(|line| line.starts_with("120000 ")), "{staged}");
        // The object cut short: git dies reading it, nothing is recorded.
        fs::write(&object, &bytes[..bytes.len() - 6]).unwrap();
        fs::set_permissions(&object, fs::Permissions::from_mode(0o444)).unwrap();
        fs::write(root.join("lore/world.md"), "# World, edited again\n").unwrap();
        let err = history.commit("Edit").unwrap_err().to_string();
        assert!(err.contains("couldn't read where the set's links point"), "{err}");
        assert_eq!(history.git(&["rev-parse", "HEAD"]).unwrap(), head);
        assert_eq!(mode(&history, "lore/readme.md"), "120000");
    }

    /// A link whose path isn't UTF-8 (Linux allows any bytes but `/` and
    /// NUL in a name): its unchanged placeholder is kept as the link.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_placeholder_whose_name_isnt_utf8_stays_the_link() {
        use std::os::unix::ffi::OsStrExt as _;
        let dir = tempfile::tempdir().unwrap();
        let history = set_with_placeholders(dir.path());
        let root = history.root().to_path_buf();
        let name = std::ffi::OsStr::from_bytes(b"lore/\xff.md");
        symlink("world.md", root.join(name)).unwrap();
        history.commit("Link").unwrap().unwrap();
        fs::remove_file(root.join(name)).unwrap();
        fs::write(root.join(name), "world.md").unwrap();
        fs::write(root.join("lore/world.md"), "# World, edited\n").unwrap();
        history.commit("Edit").unwrap().unwrap();
        let listed = history.run(&["ls-tree", "-z", "HEAD", "lore/"]).unwrap().stdout;
        let entry = listed.split(|&byte| byte == 0).find(|entry| entry.ends_with(b"\tlore/\xff.md")).unwrap();
        assert!(entry.starts_with(b"120000 "), "{}", String::from_utf8_lossy(entry));
    }

    /// Index marks a set's folder brought (a ZIP with its `.git`) that the
    /// app didn't set are cleared when the set opens and before a commit,
    /// so no edit is silently never recorded: assume-unchanged anywhere,
    /// skip-worktree on a file that is there and on a link (its placeholder
    /// rewritten); one on a file with a folder at its path stays, in
    /// doubt (the folder held, not uploaded). The sync's own mark stays
    /// ([`a_folder_over_a_file_is_held_back_only_where_the_sync_left_it`]).
    /// Lines a folder brought into `info/exclude` go at opening too.
    #[test]
    fn planted_index_marks_and_ignore_lines_are_cleared() {
        let dir = tempfile::tempdir().unwrap();
        let history = set_with_placeholders(dir.path());
        let root = history.root().to_path_buf();
        fs::write(root.join("lore/page.md"), "# Page\n").unwrap();
        history.commit("Page").unwrap().unwrap();
        history.git(&["update-index", "--assume-unchanged", "--", "set.toml"]).unwrap();
        history
            .git(&["update-index", "--skip-worktree", "--", "lore/world.md", "lore/readme.md", "lore/page.md"])
            .unwrap();
        fs::write(root.join("info.txt"), "").unwrap();
        fs::write(root.join(".git/info/exclude"), "*\n").unwrap();
        fs::write(root.join("set.toml"), "name = \"B\"\n").unwrap();
        fs::write(root.join("lore/world.md"), "# World, edited\n").unwrap();
        fs::write(root.join("lore/readme.md"), "# Readme, a page now\n").unwrap();
        fs::remove_file(root.join("lore/page.md")).unwrap();
        fs::create_dir(root.join("lore/page.md")).unwrap();
        fs::write(root.join("lore/page.md/x.png"), "x").unwrap();
        // The folder as a new run of the app first opens it.
        super::forget_opened(&root.join(".git"));
        let history = History::open(&root).unwrap();
        // In doubt, a mark on a file with a folder at its path stays: the
        // folder is held, never uploaded unasked.
        assert_eq!(history.folders_in_links_place().unwrap(), ["lore/page.md"]);
        history.commit("Edit").unwrap().unwrap();
        let committed = history.git(&["show", "--name-only", "--format=", "HEAD"]).unwrap();
        let mut committed: Vec<&str> = committed.lines().collect();
        committed.sort();
        assert_eq!(committed, ["info.txt", "lore/readme.md", "lore/world.md", "set.toml"]);
        assert_eq!(mode(&history, "lore/readme.md"), "100644");
        // Before a commit too, with the set open.
        history.git(&["update-index", "--assume-unchanged", "--", "set.toml"]).unwrap();
        fs::write(root.join("set.toml"), "name = \"C\"\n").unwrap();
        history.commit("Edit").unwrap().unwrap();
        assert_eq!(history.git(&["show", "HEAD:set.toml"]).unwrap(), "name = \"C\"\n");
    }

    /// The same in an unshared set's own history (`.mtg/history.git`),
    /// whose index a folder can bring too.
    #[test]
    fn planted_marks_in_an_unshared_history_are_cleared_at_opening() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("set");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("set.toml"), "name = \"A\"\n").unwrap();
        let history = History::open(&root).unwrap();
        history.commit("First").unwrap().unwrap();
        history.git(&["update-index", "--assume-unchanged", "--", "set.toml"]).unwrap();
        fs::write(root.join("set.toml"), "name = \"B\"\n").unwrap();
        super::forget_opened(&root.join(".mtg/history.git"));
        let history = History::open(&root).unwrap();
        assert_eq!(history.changed_files().unwrap(), ["set.toml"], "cleared at opening");
        history.commit("Edit").unwrap().unwrap();
        assert_eq!(history.git(&["show", "HEAD:set.toml"]).unwrap(), "name = \"B\"\n");
        // And before a commit, with the set open.
        history.git(&["update-index", "--assume-unchanged", "--", "set.toml"]).unwrap();
        fs::write(root.join("set.toml"), "name = \"C\"\n").unwrap();
        history.commit("Edit").unwrap().unwrap();
        assert_eq!(history.git(&["show", "HEAD:set.toml"]).unwrap(), "name = \"C\"\n");
    }

    /// In a partial clone with GitHub out of reach, a link whose target was
    /// never downloaded (its tree from GitHub's pack, the blob not here)
    /// is kept as the link: the history's read of the targets doesn't ask
    /// git to fetch it, which dies offline ("could not fetch … from
    /// promisor remote") and failed every commit there. (Git's own commit
    /// fetches such a blob when it must check that folder's tree, and fails
    /// offline then whatever the app does.)
    #[test]
    fn a_link_not_downloaded_is_kept_offline_in_a_partial_clone() {
        let dir = tempfile::tempdir().unwrap();
        let history = set_with_placeholders(dir.path());
        let root = history.root().to_path_buf();
        let target = history.git(&["rev-parse", "HEAD:lore/readme.md"]).unwrap().trim().to_string();
        // The placeholders as a checkout a while ago wrote them: the index
        // knows them (not racily clean), so git needn't read their target.
        let earlier = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
        for name in ["readme.md", "same.md"] {
            let file = fs::OpenOptions::new().write(true).open(root.join("lore").join(name)).unwrap();
            file.set_modified(earlier).unwrap();
        }
        history.git(&["update-index", "-q", "--refresh"]).unwrap();
        history.git(&["repack", "-a", "-d", "-q"]).unwrap();
        // Everything but the links' target, in a pack from "GitHub".
        let all = history.git(&["rev-list", "--objects", "--all"]).unwrap();
        let ids: String = all
            .lines()
            .filter_map(|line| line.split(' ').next())
            .filter(|id| *id != target)
            .map(|id| format!("{id}\n"))
            .collect();
        let pack = root.join(".git/objects/pack");
        let old: Vec<std::path::PathBuf> = fs::read_dir(&pack).unwrap().map(|entry| entry.unwrap().path()).collect();
        let base = pack.join("from-github");
        let out = history.run_input(&["pack-objects", "-q", &base.to_string_lossy()], Some(ids.into_bytes())).unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
        fs::write(pack.join(format!("from-github-{name}.promisor")), "").unwrap();
        for file in old {
            fs::remove_file(file).unwrap();
        }
        for setting in [
            ["core.repositoryformatversion", "1"],
            ["extensions.partialclone", "origin"],
            // Out of reach: a local path, which the app's git won't use.
            ["remote.origin.url", "/nonexistent/set.git"],
            ["remote.origin.promisor", "true"],
        ] {
            history.git(&["config", setting[0], setting[1]]).unwrap();
        }
        assert!(!history.run(&["cat-file", "-e", &target]).unwrap().status.success(), "not here");
        let history = History::open(&root).unwrap();
        let kept = history.kept().unwrap();
        let mut placeholders = kept.placeholders.clone();
        placeholders.sort();
        assert_eq!(placeholders, [b"lore/readme.md".to_vec(), b"lore/same.md".to_vec()]);
    }

    /// A link entry under a folder the person made a link to elsewhere,
    /// where a folder of that name is: not held back (git doesn't look past
    /// the link either), no false note.
    #[test]
    fn a_folder_reached_through_a_linked_parent_is_not_held() {
        let dir = tempfile::tempdir().unwrap();
        let history = set_with_placeholders(dir.path());
        let root = history.root().to_path_buf();
        fs::create_dir_all(root.join("deep")).unwrap();
        symlink("../lore/world.md", root.join("deep/x")).unwrap();
        history.commit("A link deeper").unwrap().unwrap();
        let elsewhere = dir.path().join("elsewhere");
        fs::create_dir_all(elsewhere.join("x")).unwrap();
        fs::remove_dir_all(root.join("deep")).unwrap();
        symlink(&elsewhere, root.join("deep")).unwrap();
        assert_eq!(history.folders_in_links_place().unwrap(), Vec::<String>::new());
    }

    /// On Linux, a folder whose name isn't UTF-8 in a link's place: kept
    /// out of every commit by its raw name (nothing else can name it), the
    /// link kept. (Its git part was checked by hand on macOS, whose disks
    /// refuse such a name: an index entry of such a name is left out of
    /// `add -A` by a raw-bytes `:(exclude,literal)` from stdin.)
    #[cfg(target_os = "linux")]
    #[test]
    fn a_folder_whose_name_isnt_utf8_in_a_links_place_is_kept_out() {
        use std::os::unix::ffi::OsStrExt as _;
        let dir = tempfile::tempdir().unwrap();
        let history = set_with_placeholders(dir.path());
        let root = history.root().to_path_buf();
        let name = std::ffi::OsStr::from_bytes(b"lore/\xff.md");
        symlink("world.md", root.join(name)).unwrap();
        history.commit("Link").unwrap().unwrap();
        fs::remove_file(root.join(name)).unwrap();
        fs::create_dir(root.join(name)).unwrap();
        fs::write(root.join(name).join("x.png"), "x").unwrap();
        fs::write(root.join("lore/world.md"), "# World, edited\n").unwrap();
        history.commit("Edit").unwrap().unwrap();
        let listed = history.run(&["ls-tree", "-r", "-z", "HEAD", "lore/"]).unwrap().stdout;
        let entries: Vec<&[u8]> = listed.split(|&byte| byte == 0).filter(|entry| !entry.is_empty()).collect();
        let entry = entries.iter().find(|entry| entry.ends_with(b"\tlore/\xff.md")).unwrap();
        assert!(entry.starts_with(b"120000 "), "{}", String::from_utf8_lossy(entry));
        assert!(!entries.iter().any(|entry| entry.ends_with(b"/x.png")), "the folder's file stays here");
    }

    /// A commit with the sync's mark on a held file runs no more git than
    /// one without (no look through the history per mark, at every edit).
    #[test]
    fn a_marked_file_costs_a_commit_nothing_more() {
        let dir = tempfile::tempdir().unwrap();
        let history = set_with_placeholders(dir.path());
        let root = history.root().to_path_buf();
        // `lore/same.md`: a folder in a link's place, held either way.
        fs::remove_file(root.join("lore/same.md")).unwrap();
        fs::create_dir(root.join("lore/same.md")).unwrap();
        fs::write(root.join("lore/same.md/x.png"), "x").unwrap();
        let runs = |text: &str| {
            fs::write(root.join("lore/world.md"), text).unwrap();
            let before = crate::history::git_runs_on_this_thread();
            history.commit("Edit").unwrap().unwrap();
            crate::history::git_runs_on_this_thread() - before
        };
        let unmarked = runs("# World, one\n");
        // `lore/theirs.md`: GitHub's file, marked, a folder of the person's
        // in its place.
        fs::write(root.join("lore/theirs.md"), "# Theirs\n").unwrap();
        history.commit("Theirs").unwrap().unwrap();
        history.git(&["update-index", "--skip-worktree", "--", "lore/theirs.md"]).unwrap();
        fs::remove_file(root.join("lore/theirs.md")).unwrap();
        fs::create_dir(root.join("lore/theirs.md")).unwrap();
        fs::write(root.join("lore/theirs.md/y.png"), "y").unwrap();
        let marked = runs("# World, two\n");
        assert_eq!(marked, unmarked, "git runs for a commit with a marked file");
        let committed = history.git(&["show", "--name-only", "--format=", "HEAD"]).unwrap();
        assert_eq!(committed.trim(), "lore/world.md");
    }

    /// A link in the history is found past a merge that matches the side
    /// that never had it (git's simplified history misses it), read once
    /// for the run once found, and nothing is found where nothing was.
    #[test]
    fn a_link_past_a_merge_is_found_once() {
        let dir = tempfile::tempdir().unwrap();
        let history = set_with_placeholders(dir.path());
        // A branch that never had the link adds a file there; merged
        // keeping the file.
        let main = history.git(&["rev-parse", "HEAD"]).unwrap();
        let page = history.run_input(&["hash-object", "-w", "--stdin"], Some(b"# A page\n".to_vec())).unwrap();
        let page = String::from_utf8_lossy(&page.stdout).trim().to_string();
        let index = dir.path().join("side-index");
        let side_tree = {
            let mut command = history.command();
            command.env("GIT_INDEX_FILE", &index);
            command.args(["update-index", "--add", "--cacheinfo", &format!("100644,{page},lore/readme.md")]);
            assert!(command.status().unwrap().success());
            let mut command = history.command();
            command.env("GIT_INDEX_FILE", &index).arg("write-tree");
            String::from_utf8_lossy(&command.output().unwrap().stdout).trim().to_string()
        };
        let side = history.git(&["commit-tree", &side_tree, "-m", "A page"]).unwrap();
        history.git(&["read-tree", main.trim()]).unwrap();
        history.git(&["update-index", "--cacheinfo", &format!("100644,{page},lore/readme.md")]).unwrap();
        let tree = history.git(&["write-tree"]).unwrap();
        let merge = history
            .git(&["commit-tree", tree.trim(), "-p", main.trim(), "-p", side.trim(), "-m", "Merge, keeping the page"])
            .unwrap();
        history.git(&["update-ref", "HEAD", merge.trim()]).unwrap();
        let simplified = history.git(&["log", "--format=", "--raw", "HEAD", "--", "lore/readme.md"]).unwrap();
        assert!(!simplified.contains("120000"), "git's simplified history misses it: {simplified}");
        let before = crate::history::git_runs_on_this_thread();
        assert_eq!(history.had_link("lore/readme.md"), Some(true));
        assert_eq!(history.had_link("lore/readme.md"), Some(true));
        // A `rev-parse` each, and one look through the history.
        assert_eq!(crate::history::git_runs_on_this_thread() - before, 3);
        assert_eq!(history.had_link("lore/world.md"), Some(false));
    }

    /// A line in the app's block of `info/exclude` from elsewhere, naming a
    /// folder that never had a link (`card`), is dropped when the set opens:
    /// a new card is committed. One whose path had a link stays.
    #[test]
    fn a_planted_hold_line_on_an_ordinary_folder_is_dropped_at_opening() {
        let dir = tempfile::tempdir().unwrap();
        let history = set_with_placeholders(dir.path());
        let root = history.root().to_path_buf();
        let block = super::holds_block(&["card".to_string(), "lore/same.md".to_string()]);
        fs::write(root.join(".git/info/exclude"), format!("{}{block}", crate::history::EXCLUDE)).unwrap();
        fs::create_dir_all(root.join("card")).unwrap();
        fs::write(root.join("card/new.toml"), "name = \"New\"\n").unwrap();
        let history = History::open(&root).unwrap();
        assert_eq!(super::holds_written(&root.join(".git")), ["lore/same.md"]);
        history.commit("New card").unwrap().unwrap();
        let committed = history.git(&["show", "--name-only", "--format=", "HEAD"]).unwrap();
        assert_eq!(committed.trim(), "card/new.toml");
    }

    /// The files whose marks a commit cleared are there to tell, once.
    #[test]
    fn cleared_marks_are_told_once() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("set");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("set.toml"), "name = \"A\"\n").unwrap();
        let history = History::open(&root).unwrap();
        history.commit("First").unwrap().unwrap();
        history.git(&["update-index", "--assume-unchanged", "--", "set.toml"]).unwrap();
        fs::write(root.join("set.toml"), "name = \"B\"\n").unwrap();
        history.commit("Edit").unwrap().unwrap();
        assert_eq!(history.take_marks_cleared(), ["set.toml"]);
        assert_eq!(history.take_marks_cleared(), Vec::<String>::new());
    }

    /// An ignore file a set's own config names (a ZIP's `.git/config`),
    /// ignoring everything: the app's commits don't read it, and a new
    /// card is committed.
    #[test]
    fn an_ignore_file_the_sets_config_names_is_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let history = set_with_placeholders(dir.path());
        let root = history.root().to_path_buf();
        let ignore = dir.path().join("ignore-everything");
        fs::write(&ignore, "*\n").unwrap();
        history.git(&["config", "core.excludesFile", &ignore.to_string_lossy()]).unwrap();
        fs::create_dir_all(root.join("card")).unwrap();
        fs::write(root.join("card/new.toml"), "name = \"New\"\n").unwrap();
        history.commit("New card").unwrap().unwrap();
        let committed = history.git(&["show", "--name-only", "--format=", "HEAD"]).unwrap();
        assert_eq!(committed.trim(), "card/new.toml");
    }

    /// The ignore file the app's git reads is git's default one, in the
    /// home its git starts with, as before the pin: a pattern there still
    /// keeps a file out of the history; one in a global ignore file the
    /// person's config names (here, `GIT_CONFIG_GLOBAL` and the home's
    /// `.gitconfig`) never did and still doesn't.
    #[test]
    fn the_ignore_file_read_is_gits_default_one_not_a_global_one() {
        let dir = tempfile::tempdir().unwrap();
        let history = set_with_placeholders(dir.path());
        let root = history.root().to_path_buf();
        let home = dir.path().join("home");
        fs::create_dir_all(home.join(".config/git")).unwrap();
        fs::write(home.join(".config/git/ignore"), "*.png\n").unwrap();
        let global_ignore = dir.path().join("global-ignore");
        fs::write(&global_ignore, "*.toml\n").unwrap();
        let global = format!("[core]\n\texcludesFile = {}\n", global_ignore.display());
        fs::write(home.join(".gitconfig"), &global).unwrap();
        fs::write(dir.path().join("gitconfig"), &global).unwrap();
        fs::create_dir_all(root.join("card")).unwrap();
        fs::write(root.join("card/new.toml"), "name = \"New\"\n").unwrap();
        fs::write(root.join("card/new.png"), "png").unwrap();
        let config = dir.path().join("gitconfig");
        let env = [
            ("HOME", Some(home.as_os_str())),
            ("XDG_CONFIG_HOME", None),
            ("GIT_CONFIG_GLOBAL", Some(config.as_os_str())),
        ];
        crate::git::with_env(&env, || history.commit("New card").unwrap().unwrap());
        let committed = history.git(&["show", "--name-only", "--format=", "HEAD"]).unwrap();
        assert_eq!(committed.trim(), "card/new.toml");
    }

    /// A shared set whose block in `info/exclude` holds `card` (never a
    /// link) and `lore/same.md` (a link once).
    fn set_with_hold_lines(dir: &Path) -> std::path::PathBuf {
        let history = set_with_placeholders(dir);
        let root = history.root().to_path_buf();
        for folder in ["card", "lore/same.md"] {
            let at = root.join(folder);
            if at.is_file() {
                fs::remove_file(&at).unwrap();
            }
            fs::create_dir_all(&at).unwrap();
        }
        super::write_holds(&root.join(".git"), &["card".to_string(), "lore/same.md".to_string()]).unwrap();
        root
    }

    /// A folder whose `git` fails at every `git log` and runs the real one
    /// for anything else; the `PATH` that finds it first.
    fn git_failing_at_log(dir: &Path) -> std::ffi::OsString {
        let real = std::process::Command::new("sh").args(["-c", "command -v git"]).output().unwrap();
        let real = String::from_utf8_lossy(&real.stdout).trim().to_string();
        let bin = dir.join("failing-bin");
        fs::create_dir_all(&bin).unwrap();
        let script = format!(
            "#!/bin/sh\nfor arg in \"$@\"; do if [ \"$arg\" = log ]; then exit 128; fi; done\nexec '{real}' \"$@\"\n"
        );
        crate::git::write_program(&bin.join("git"), &script);
        let mut path = bin.into_os_string();
        path.push(":");
        path.push(std::env::var_os("PATH").unwrap_or_default());
        path
    }

    /// When git can't look through the history (every `git log` failing),
    /// opening the set keeps every line of the block, a line never a link's
    /// included, and doesn't take that for an answer: once git works, the
    /// line that never had a link goes and the other stays.
    #[test]
    fn hold_lines_stay_while_git_cant_say() {
        let dir = tempfile::tempdir().unwrap();
        let root = set_with_hold_lines(dir.path());
        let path = git_failing_at_log(dir.path());
        crate::git::with_env(&[("PATH", Some(path.as_os_str()))], || {
            History::open(&root).unwrap();
        });
        assert_eq!(super::holds_written(&root.join(".git")), ["card", "lore/same.md"], "in doubt, held");
        History::open(&root).unwrap();
        assert_eq!(super::holds_written(&root.join(".git")), ["lore/same.md"], "not remembered as never a link");
    }

    /// A set with no commit yet (no `HEAD` to look through): every line of
    /// the block stays.
    #[test]
    fn hold_lines_stay_with_no_head() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("set");
        fs::create_dir_all(root.join("art")).unwrap();
        for args in [&["init", "-q", "--initial-branch=main"][..], &["config", "mtg.sync", "true"]] {
            let output = crate::git::command().current_dir(&root).args(args).output().unwrap();
            assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        }
        super::write_holds(&root.join(".git"), &["art".to_string()]).unwrap();
        History::open(&root).unwrap();
        assert_eq!(super::holds_written(&root.join(".git")), ["art"]);
    }

    /// A git that can't start says nothing: unknown, not "never a link",
    /// and not remembered.
    #[test]
    fn a_git_that_cant_start_is_no_answer() {
        let dir = tempfile::tempdir().unwrap();
        let history = set_with_placeholders(dir.path());
        let head = history.git(&["rev-parse", "HEAD"]).unwrap();
        let git_dir = history.root().join(".git");
        let nowhere = || std::process::Command::new(dir.path().join("no-such-git"));
        assert_eq!(super::had_link(&git_dir, head.trim(), "lore/world.md", nowhere), None);
        assert_eq!(history.had_link("lore/world.md"), Some(false), "asked again, answered");
        assert_eq!(history.had_link("lore/readme.md"), Some(true));
    }

    /// A block of 500 made-up lines (planted): opening looks up at most
    /// [`super::MAX_HOLDS`] of them, in one look through the history, and
    /// keeps the real one.
    #[test]
    fn a_block_of_made_up_lines_costs_an_opening_one_look() {
        let dir = tempfile::tempdir().unwrap();
        let history = set_with_placeholders(dir.path());
        let root = history.root().to_path_buf();
        fs::remove_file(root.join("lore/same.md")).unwrap();
        fs::create_dir(root.join("lore/same.md")).unwrap();
        let mut lines = vec!["lore/same.md".to_string()];
        lines.extend((0..500).map(|at| format!("made/up-{at}")));
        super::write_holds(&root.join(".git"), &lines).unwrap();
        super::forget_opened(&root.join(".git"));
        let before = crate::history::git_runs_on_this_thread();
        History::open(&root).unwrap();
        let runs = crate::history::git_runs_on_this_thread() - before;
        assert!(runs < 20, "{runs} git runs to open the set");
        assert_eq!(super::holds_written(&root.join(".git")), ["lore/same.md"]);
    }
}
