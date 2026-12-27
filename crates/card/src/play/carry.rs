//! The move to a repository per collection. Until then the library's one
//! history kept every collection's files (`collections/<folder>/…`). Opening such
//! a library gives each collection a repository of its own with its past in it
//! ([`Library::carry`]), then the library's history lets go of them
//! ([`Library::separate_collections`]).
//!
//! What a collection's past is ([`Reader`]): every commit that changed a file
//! of it, with its message, author and time (an agent's with who asked and
//! which AI), its files named as in its folder now. A collection keeps its past
//! through the renames of its folder. A deck that came from elsewhere (the
//! old `decks/`, another collection) brings its versions from there, under the
//! name it came in by, so that its History lists them all.
//!
//! Nothing is taken away: the library's history keeps every commit it has
//! and gets one more, [`LET_GO`], from which on the files aren't in it.
//! Those files aren't deleted, and neither is anything in the folder.
//!
//! Cut short anywhere, it goes on at the next opening: a repository is
//! made beside its place and renamed into it once whole, a collection that has
//! one is left as it is, and the library lets go only once every collection
//! has. A collection it can't be made for (git is missing) stays in the
//! library's history, its files as they are, until it can.
//!
//! An older version of the app on the same library records the collections in
//! the library's history again. That is let go of again; what it changed
//! is the next commit of the collection's own.

use std::collections::{BTreeMap, HashMap};
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::{Context as _, Result, bail, ensure};

use super::Library;
use super::collections::{COLLECTIONS_DIR, is_folder};
use super::format::FORMAT_FILE;
use super::layout::{self, OLD_DIR, holds};
use super::repos::{has_own, place as place_now};
use crate::decks as files;
use crate::git::check;
use crate::history::{APP_DIR, History};

/// The message of the library's commit that lets go of the collections.
pub const LET_GO: &str = "Keep each collection's history in its own folder";
const LET_GO_BODY: &str = "The collections and their decks are where they were: collections/<collection>/ has a history of its \
                           own from here on, with this one's versions of it. Nothing was deleted.";

/// [`place_now`] of a file the library's history names, which has the
/// collections in `formats/` until they were called collections.
fn place(rel: &str) -> Option<(&str, &str)> {
    let old = || rel.strip_prefix(OLD_DIR)?.strip_prefix('/')?.split_once('/');
    place_now(rel).or_else(|| old().filter(|(folder, rest)| is_folder(folder) && !rest.is_empty()))
}

/// A file's version: its git mode and blob.
type Blob = (String, String);

/// A commit of the library's history.
#[derive(Debug, Default)]
pub(super) struct Commit {
    /// `Name <email> <time> <zone>`.
    pub(super) author: String,
    pub(super) committer: String,
    pub(super) message: String,
    /// The files gone, and those there now; a renamed one is both.
    gone: Vec<String>,
    pub(super) there: Vec<(String, Blob)>,
    /// Which of `there` came from which of `gone`, as git tells.
    renamed: Vec<(String, String)>,
}

/// One collection's past.
#[derive(Debug, Default)]
struct Past {
    /// Its files as of the last commit read.
    files: BTreeMap<String, Blob>,
    /// By commit: what became of its files (`None`: gone).
    steps: BTreeMap<usize, BTreeMap<String, Option<Blob>>>,
}

impl Past {
    fn set(&mut self, commit: usize, file: &str, blob: Option<Blob>) {
        match &blob {
            Some(blob) => self.files.insert(file.to_owned(), blob.clone()),
            None => self.files.remove(file),
        };
        self.steps.entry(commit).or_default().insert(file.to_owned(), blob);
    }
}

/// The versions a file has had, wherever it was.
type Trail = Vec<(usize, Blob)>;

/// Reads the library's commits, oldest first, telling its collections apart.
#[derive(Debug, Default)]
struct Reader {
    pasts: Vec<Past>,
    /// The collection each folder of `collections/` is, as of the last commit.
    folders: HashMap<String, usize>,
    trails: HashMap<String, Trail>,
}

impl Reader {
    /// Takes in the commit numbered `at`.
    fn read(&mut self, at: usize, commit: &Commit) {
        // A collection's folder renamed: its format.toml went from one to the
        // other. Then every file of it did, whichever git paired it with.
        let mut moved: HashMap<&str, &str> = HashMap::new();
        for (from, to) in &commit.renamed {
            if let (Some((old, FORMAT_FILE)), Some((new, FORMAT_FILE))) = (place(from), place(to))
                && old != new
            {
                moved.insert(new, old);
            }
        }
        let came_from = |to: &str| -> Option<String> {
            if let Some((folder, rest)) = place(to)
                && let Some(old) = moved.get(folder)
            {
                let from = commit.gone.iter().find(|file| place(file) == Some((old, rest)));
                if let Some(from) = from {
                    return Some(from.clone());
                }
            }
            commit.renamed.iter().find(|(_, new)| new == to).map(|(old, _)| old.clone())
        };
        let mut folders = std::mem::take(&mut self.folders);
        let ids: Vec<(&str, Option<usize>)> =
            moved.iter().map(|(new, old)| (*new, folders.get(*old).copied())).collect();
        for old in moved.values() {
            folders.remove(*old);
        }
        folders.extend(ids.into_iter().filter_map(|(new, id)| Some((new.to_owned(), id?))));
        self.folders = folders;

        let mut left: HashMap<&str, Trail> =
            commit.gone.iter().map(|file| (file.as_str(), self.trails.remove(file).unwrap_or_default())).collect();
        for file in &commit.gone {
            if let Some((folder, rest)) = place(file) {
                // Of the folder's collection as it is now called, unless it is
                // there under the new name.
                let now = moved.iter().find(|(_, old)| **old == folder).map_or(folder, |(new, _)| *new);
                let still = commit.there.iter().any(|(to, _)| place(to) == Some((now, rest)));
                if !still && let Some(&id) = self.folders.get(now) {
                    self.pasts[id].set(at, rest, None);
                }
            }
        }
        for (file, blob) in &commit.there {
            let from = came_from(file);
            let mut trail = match &from {
                Some(from) => left.remove(from.as_str()).unwrap_or_default(),
                None => self.trails.remove(file).unwrap_or_default(),
            };
            if let Some((folder, rest)) = place(file) {
                let id = *self.folders.entry(folder.to_owned()).or_insert_with(|| {
                    self.pasts.push(Past::default());
                    self.pasts.len() - 1
                });
                let past = &mut self.pasts[id];
                // In from elsewhere: its versions from there, under the
                // name it came in by, if no other file had that here.
                let elsewhere = from.as_deref().is_some_and(|from| {
                    place(from).is_none_or(|(old, _)| old != folder && moved.get(folder) != Some(&old))
                });
                if elsewhere && !past.steps.values().any(|step| step.contains_key(rest)) {
                    for (then, blob) in &trail {
                        past.steps.entry(*then).or_default().insert(rest.to_owned(), Some(blob.clone()));
                    }
                }
                past.set(at, rest, Some(blob.clone()));
            }
            trail.push((at, blob.clone()));
            self.trails.insert(file.clone(), trail);
        }
        // A collection deleted: its folder's next one is another.
        self.folders.retain(|_, id| !self.pasts[*id].files.is_empty());
    }
}

/// `path` as `git fast-import` takes any name.
pub(super) fn quoted(path: &str) -> String {
    let mut out = String::from("\"");
    for c in path.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `past` as `git fast-import` takes it.
fn stream(past: &Past, commits: &[Commit]) -> Vec<u8> {
    let mut out = Vec::new();
    for (at, step) in &past.steps {
        let commit = &commits[*at];
        out.extend(
            format!("commit refs/heads/main\nauthor {}\ncommitter {}\n", commit.author, commit.committer).bytes(),
        );
        out.extend(format!("data {}\n{}\n", commit.message.len(), commit.message).bytes());
        for (file, blob) in step {
            let line = match blob {
                Some((mode, id)) => format!("M {mode} {id} {}\n", quoted(file)),
                None => format!("D {}\n", quoted(file)),
            };
            out.extend(line.bytes());
        }
        out.push(b'\n');
    }
    out.extend(b"done\n");
    out
}

/// Runs git in the repository at `git_dir`, `input` on its stdin.
pub(super) fn git(git_dir: &Path, args: &[&str], input: &[u8]) -> Result<String> {
    let mut command: Command = crate::git::command();
    command.env("GIT_DIR", git_dir).env_remove("GIT_WORK_TREE").current_dir(git_dir).args(args);
    let child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
    let mut child = child.with_context(crate::git_check::not_started)?;
    let mut stdin = child.stdin.take().context("no stdin")?;
    let input = input.to_vec();
    // A git that ends early says why itself.
    let writer = std::thread::spawn(move || stdin.write_all(&input).ok());
    let output = child.wait_with_output()?;
    writer.join().ok();
    check(output, args.first().unwrap_or(&""))
}

/// The commits of `history` that changed decks or collections, oldest first.
fn commits(history: &History) -> Result<Vec<Commit>> {
    log(history, &["-M", "HEAD", "--", files::DIR, OLD_DIR, COLLECTIONS_DIR])
}

/// The commits `git log` with `args` lists, oldest first, each with what it
/// changed.
pub(super) fn log(history: &History, args: &[&str]) -> Result<Vec<Commit>> {
    let format = "--format=%x1e%an <%ae> %ad%x1f%cn <%ce> %cd%x1f%B%x1f";
    let all = [
        &["-c", "diff.renameLimit=0", "log", "--reverse", "--topo-order", "--raw", "--no-abbrev", "-z", "--date=raw"],
        &[format][..],
        args,
    ];
    history.log_output(&all.concat())?.split('\u{1e}').skip(1).map(read_commit).collect()
}

fn read_commit(record: &str) -> Result<Commit> {
    let (header, changes) = record.rsplit_once('\u{1f}').context("an odd commit")?;
    let mut parts = header.splitn(3, '\u{1f}');
    let mut next = || parts.next().map(str::to_owned).context("an odd commit");
    let mut commit = Commit { author: next()?, committer: next()?, message: next()?, ..Default::default() };
    let mut fields = changes.split('\0').map(|field| field.trim_start_matches('\n')).filter(|field| !field.is_empty());
    while let Some(field) = fields.next() {
        // `:<old mode> <mode> <old id> <id> <status>`, then the names.
        let info: Vec<&str> = field.trim_start_matches(':').split(' ').collect();
        let [_, mode, _, id, status] = info[..] else { bail!("an odd change: {field}") };
        let blob = (mode.to_owned(), id.to_owned());
        let name = fields.next().context("a change without a name")?.to_owned();
        match status.chars().next() {
            Some('R') => {
                let to = fields.next().context("a rename without a name")?.to_owned();
                commit.gone.push(name.clone());
                commit.there.push((to.clone(), blob));
                commit.renamed.push((name, to));
            }
            Some('D') => commit.gone.push(name),
            _ => commit.there.push((name, blob)),
        }
    }
    Ok(commit)
}

impl Library {
    /// Gives the collection in `folder`, which has no repository, one with its
    /// past from the library's history; nothing when that has none of it
    /// (a new collection: its first commit makes one).
    pub(super) fn carry(&self, folder: &str) -> Result<()> {
        let history = self.history()?;
        let dir = self.collection_dir(folder);
        let called = layout::called(&dir);
        let rel = match &called {
            Some(old) => format!("{OLD_DIR}/{old}"),
            None => format!("{COLLECTIONS_DIR}/{folder}"),
        };
        if !holds(&history, &[&rel])? {
            return Ok(());
        }
        let commits = commits(&history)?;
        let mut reader = Reader::default();
        for (at, commit) in commits.iter().enumerate() {
            reader.read(at, commit);
        }
        let past = reader.folders.get(called.as_deref().unwrap_or(folder)).map(|&id| &reader.pasts[id]);
        let past = past.with_context(|| format!("{rel} isn't in the library's history as expected"))?;
        crate::app_dir::unlink(&dir)?;
        let app = crate::app_dir::real_dir(&dir, "")?;
        let new = app.join(format!("history.git.new-{}", std::process::id()));
        std::fs::remove_dir_all(&new).ok();
        let made = self.write_past(past, &commits, &new);
        let target = app.join("history.git");
        let placed = made.and_then(|()| {
            // What a history made without a first commit left.
            if target.is_dir() && !has_own(&dir) {
                std::fs::rename(&target, app.join(format!("history.git.unfinished-{}", std::process::id())))?;
            }
            std::fs::rename(&new, &target).context("couldn't put it in its place")
        });
        if placed.is_err() {
            std::fs::remove_dir_all(&new).ok();
            // Another app did it meanwhile.
            if has_own(&dir) {
                return Ok(());
            }
        }
        placed?;
        layout::forget_called(&dir);
        Ok(())
    }

    /// A bare repository at `to` with `past` as its history.
    fn write_past(&self, past: &Past, commits: &[Commit], to: &Path) -> Result<()> {
        std::fs::create_dir_all(to)?;
        git(to, &["init", "-q", "--bare", "--initial-branch=main"], b"")?;
        // The files' versions are the library's objects: read from there,
        // then packed here with the rest.
        let objects = self.root.join(APP_DIR).join("history.git").join("objects");
        let info = to.join("objects").join("info");
        std::fs::create_dir_all(&info)?;
        let borrowed = info.join("alternates");
        // slash-ok: a folder on this computer, for git
        std::fs::write(&borrowed, format!("{}\n", crate::platform::canonical_or_same(&objects).display()))?;
        git(to, &["fast-import", "--quiet", "--done"], &stream(past, commits))?;
        let pack = to.join("objects").join("pack").join("pack");
        let pack = pack.to_str().context("the library's folder has a name git can't be given")?;
        git(to, &["pack-objects", "--quiet", "--revs", pack], b"refs/heads/main\n")?;
        std::fs::remove_file(&borrowed)?;
        // Whole on its own, and as the library's last version has it.
        git(to, &["rev-list", "--objects", "--quiet", "refs/heads/main"], b"")?;
        let tree = git(to, &["ls-tree", "-r", "-z", "refs/heads/main"], b"")?;
        let there: BTreeMap<String, Blob> = tree
            .split('\0')
            .filter_map(|line| {
                let (info, file) = line.split_once('\t')?;
                let mut info = info.split(' ');
                Some((file.to_owned(), (info.next()?.to_owned(), info.nth(1)?.to_owned())))
            })
            .collect();
        ensure!(there == past.files, "its files came out otherwise than the library has them");
        // A bare repository has no index: the last version's.
        git(to, &["read-tree", "refs/heads/main"], b"").map(drop)
    }

    /// Gives every collection a repository of its own ([`self`](super::carry)),
    /// then lets the library's history go of the collections. Nothing to do on
    /// a library that has done it; whether it did something.
    pub fn separate_collections(&self) -> Result<bool> {
        let history = self.history()?;
        if !holds(&history, &[OLD_DIR, COLLECTIONS_DIR])? {
            return Ok(false);
        }
        let folders = self.collection_folders();
        let left: Vec<&String> = folders.iter().filter(|folder| !has_own(&self.collection_dir(folder))).collect();
        if !left.is_empty() {
            // What waits, first: a folder renamed or a deck moved meanwhile
            // is told by its commit.
            let waiting: Vec<String> = history
                .changed_files()?
                .into_iter()
                .filter(|file| {
                    // One moved from formats/ has what it holds now for its next
                    // version, once it has its own.
                    let elsewhere = |dir: &Path| has_own(dir) || layout::called(dir).is_some();
                    place_now(file).is_some_and(|(folder, _)| !elsewhere(&self.collection_dir(folder)))
                        && self.is_collection_file(file)
                })
                .collect();
            if !waiting.is_empty() {
                let _one = super::commit_lock();
                let message = self.describe(&waiting);
                history.commit_files(&message, &waiting)?;
            }
            for folder in left {
                self.collection_history(folder)?;
            }
        }
        let _one = super::commit_lock();
        history.git(&["rm", "-r", "-q", "--cached", "--ignore-unmatch", "--", OLD_DIR, COLLECTIONS_DIR])?;
        history.git(&["commit", "-q", "--no-verify", "-m", LET_GO, "-m", LET_GO_BODY])?;
        Ok(true)
    }
}
