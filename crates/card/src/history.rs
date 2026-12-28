//! The set's history: every change to the set folder is committed to a
//! git repository of the app's own, `<set>/.mtg/history.git` (bare, used
//! with `GIT_DIR` and `GIT_WORK_TREE`), never to a repository the folder
//! may sit in (the sample set is inside this one). The git CLI does the
//! work; the user's and the system's git config (hooks, signing, aliases)
//! are left out, so a commit never runs anything else. `.mtg/` and
//! `export/` aren't recorded.
//!
//! A set shared on GitHub (`crates/sync`, `docs/github.md`) keeps its
//! history in a normal `<set>/.git` instead, marked `mtg.sync = true` in
//! its config, so any git tool can use it; its commits carry the name and
//! email in that config (the GitHub account's), not the app's. Files a
//! sync holds back while a conflict waits ([`HELD`]) aren't committed:
//! their version here waits for the person to settle it.
//!
//! A set opened from GitHub is a partial clone (`--filter=blob:none`,
//! [`is_partial`]): old versions of files come from GitHub when first
//! read. Its commands carry the account's token for that
//! ([`set_fetch_env`]); reading an old version offline is an error
//! ([`NOT_DOWNLOADED`]) rather than "not in that version", and reading
//! many ([`History::prefetch`]) fetches them in one go.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex, OnceLock, Weak};

use anyhow::{Context as _, bail};

use crate::attribution::AgentMark;

mod followed;
mod links;
pub use links::{
    Held, InPlaceOf, LISTING, Listed, folders_in_links_place, held_folders, hold_line, holds, holds_written, listed,
    may_hold_folders, same_folder, unnamed_folders_in_links_place, write_holds,
};
pub use links::{had_link, had_links, last_mode};
mod versions;
pub use versions::{FileLogs, FileVersions};
#[path = "history_run.rs"]
mod run;
pub(crate) use run::download;
use run::download_turn;
use run::{AtWork, reads, retry_locked, run_until};
pub use run::{
    FETCH_MOST, FETCH_STALL, FETCH_TOO_LONG, LOCK_WAIT, STALLED, TOO_LONG, cancellable, cancelled, deadline, retrying,
    until, wait_for_lock,
};

/// The app's folder in a set.
pub const APP_DIR: &str = ".mtg";
/// What the history doesn't record (`info/exclude`).
pub const EXCLUDE: &str = ".mtg/\nexport/\n.DS_Store\n*.partial\n";

/// The files a shared set's sync holds back while their conflict waits
/// (`crates/sync`, one path per line): never committed until settled.
pub const HELD: &str = ".mtg/sync/held";

/// The repositories a download started in, one entry per download: for
/// tests to count them.
#[cfg(test)]
pub(crate) static DOWNLOADS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// What reading an old version of a partial clone's file says when it
/// isn't downloaded and GitHub can't be reached.
pub const NOT_DOWNLOADED: &str = "This old version isn't downloaded yet, and GitHub can't be reached.";

/// How many old versions one download asks for: each that finishes is
/// kept, whatever happens to the next.
const FETCH_BATCH: usize = 1000;

/// The histories editors of this process have open, by set folder.
type Shared = Vec<(PathBuf, Weak<Mutex<History>>)>;
static SHARED: Mutex<Shared> = Mutex::new(Vec::new());

/// Registers `history`, an editor's, while it lives: another part of the
/// app committing to its set ([`crate::frozen::pin`]) goes through it,
/// one commit at a time with the editor's own ([`shared`]).
pub fn share(history: &Arc<Mutex<History>>) {
    let root = history.lock().unwrap_or_else(|e| e.into_inner()).root.clone();
    let mut shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    shared.retain(|(_, history)| history.strong_count() > 0);
    shared.push((root, Arc::downgrade(history)));
}

/// The history an editor of this process has open for the set at `root`
/// ([`share`]).
pub fn shared(root: &Path) -> Option<Arc<Mutex<History>>> {
    let shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    let canonical = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let wanted = canonical(root);
    shared.iter().filter(|(at, _)| *at == root || canonical(at) == wanted).find_map(|(_, history)| history.upgrade())
}

/// How many versions of a file [`History::introduced`] reads at most.
pub const INTRODUCED_VERSIONS: usize = 50;

/// Environment variables for git, as name and value.
pub type Env = Vec<(String, String)>;

static FETCH_ENV: OnceLock<fn() -> Env> = OnceLock::new();

/// Sets where a partial clone's git commands get the environment that
/// lets them fetch from GitHub (the account's token, `crates/sync`'s
/// `Auth::env`); the app sets it once, at start. Given only to a command
/// whose `origin` is https on github.com ([`crate::git::token_env`]).
pub fn set_fetch_env(env: fn() -> Env) {
    FETCH_ENV.set(env).ok();
}

/// The environment for fetching from GitHub ([`set_fetch_env`]); empty
/// when unset or signed out.
pub fn fetch_env() -> Env {
    FETCH_ENV.get().map(|env| env()).unwrap_or_default()
}

/// Whether the repository at `git_dir` is a partial clone: some objects
/// (old versions' files) are left on GitHub until read.
pub fn is_partial(git_dir: &Path) -> bool {
    std::fs::read_to_string(git_dir.join("config")).is_ok_and(|config| {
        config.lines().any(|line| {
            line.split_once('=').is_some_and(|(key, value)| {
                key.trim().eq_ignore_ascii_case("promisor") && value.trim().eq_ignore_ascii_case("true")
            })
        })
    })
}

/// Whether a failed read's `stderr` says an object couldn't be fetched
/// from the partial clone's remote (rather than that it isn't there).
fn fetch_failed(stderr: &str) -> bool {
    let stderr = stderr.to_lowercase();
    stderr.contains("promisor remote") || stderr.contains("could not fetch") || stderr.contains("unable to access")
}

/// [`HELD`]'s text for `paths`: one path a line, byte for byte as every
/// version of the app writes it, whenever each reads back exactly so by
/// the reader every version has (`lines()`, empty lines dropped: no line
/// end in a path, none ending in a carriage return, none empty); else
/// each path ended by a NUL. The released app and the Dev app work on the
/// same sets: an older version reading the NUL form finds a NUL in a path
/// it passes to git on the command line, and its commits fail with an
/// error, recording nothing rather than its own version over theirs.
pub fn held_text(paths: &[String]) -> String {
    let lines = paths.iter().all(|path| !path.is_empty() && !path.contains('\n') && !path.ends_with('\r'));
    let end = if lines { '\n' } else { '\0' };
    paths.iter().map(|path| format!("{path}{end}")).collect()
}

/// The files held back in the set at `root` ([`HELD`], [`held_text`]: one
/// a line, or each ended by a NUL when a name needs it): only paths of files in
/// the set, the list being a file in the set's folder that a ZIP of one
/// can bring (a path outside, `../x`, would make every commit's exclusion
/// an error to git; `.` would empty every commit). A name may hold any
/// character a file's can, a tab or a line end too.
pub fn held(root: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(root.join(HELD)) else { return Vec::new() };
    let paths: Vec<&str> = if text.contains('\0') { text.split('\0').collect() } else { text.lines().collect() };
    paths
        .into_iter()
        .filter(|path| {
            in_set(path)
                && !crate::app_dir::is_app_path(path)
                && path.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
        })
        .map(String::from)
        .collect()
}

/// One commit that touched a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    /// Seconds since the Unix epoch.
    pub time: i64,
    pub message: String,
    /// Who made the change: [`Author::Agent`] for an agent reply.
    pub author: Author,
    /// Who made it as News and History say it: "You", "@anna-b", "You
    /// via Agent (Codex gpt-5.2-codex · high)" ([`crate::news::Who`]).
    pub who: crate::news::Who,
}

/// The lock file `err` (a git command's) says is in the way: git's
/// "Unable to create '<file>': File exists", for `index.lock`, a ref's
/// `.lock` or `config.lock`.
pub fn lock_in_the_way(err: &anyhow::Error) -> Option<PathBuf> {
    let text = format!("{err:#}");
    let start = text.find("Unable to create '")? + "Unable to create '".len();
    let end = start + text[start..].find("': File exists")?;
    Some(PathBuf::from(&text[start..end]))
}

/// How the editor's note about a lock in the way starts ([`blocked_notice`]).
pub const BLOCKED: &str = "The set's history isn't recording changes";

/// The note for a history whose commits keep failing on `lock`
/// ([`History::blocked_by`]): what is in the way, and what to do.
pub fn blocked_notice(lock: &Path) -> String {
    format!(
        "{BLOCKED}: {} is in the way. If no other git is working on this set, delete that file.",
        lock.display() // slash-ok: a file on this computer, to find and delete
    )
}

/// Why a change since the last version is left out of a commit though it
/// is there ([`History::unrecorded`]): what Restore and Undo must then
/// not write over.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unrecorded {
    /// Someone is merging or rebasing by hand in a shared set's
    /// repository: no version is recorded until they finish.
    Merging,
    /// A sync conflict holds this file back ([`HELD`]) until it is settled.
    Held(String),
    /// This file changed again while it was recorded.
    Changed(String),
}

impl std::fmt::Display for Unrecorded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Unrecorded::Merging => write!(f, "a merge or rebase is in progress in this set's repository"),
            Unrecorded::Held(file) => write!(f, "a sync conflict holds {file} back"),
            Unrecorded::Changed(file) => write!(f, "{file} changed while it was recorded"),
        }
    }
}

/// Each history whose last commits failed on a lock in the way: its
/// repository, the lock, when the lock was last written (the same file
/// while that holds), and how many failed on it in a row.
static BLOCKED_BY: Mutex<Vec<Blocked>> = Mutex::new(Vec::new());

type Blocked = (PathBuf, PathBuf, Option<std::time::SystemTime>, u32);

/// Whether `path`, as git names a file of a version, is one in the set's
/// folder. A history its author wrote by hand (a set from a ZIP brings
/// its own) can hold folders named `..`, which git lists
/// (`card/../../x.toml`) but never checks out: such a path would reach
/// outside the set wherever it is joined to the set's folder (the History
/// timeline and Set News open it, the agent reads recent cards by it). So
/// every list of files the history reads from git leaves those out, as
/// well as what is a `..` or an absolute path on Windows (`a\..\b`,
/// `C:x`, names of dots and spaces only, which Windows takes for `..`).
pub fn in_set(path: &str) -> bool {
    let drive = path.as_bytes().get(1) == Some(&b':') && path.as_bytes()[0].is_ascii_alphabetic();
    !drive && !path.contains('\0') && path.split(['/', '\\']).all(|part| !part.trim_end_matches(['.', ' ']).is_empty())
}

/// How a command that takes them there is given its pathspecs on stdin
/// (`add`, `commit`), with `--pathspec-file-nul`: as many as there are.
const PATHSPECS_FROM_STDIN: &str = "--pathspec-from-file=-";

/// `specs`, each ended by a NUL, for [`PATHSPECS_FROM_STDIN`].
fn nul_separated<S: AsRef<[u8]>>(specs: impl IntoIterator<Item = S>) -> Vec<u8> {
    specs.into_iter().flat_map(|spec| spec.as_ref().iter().copied().chain([0]).collect::<Vec<u8>>()).collect()
}

/// Whether `path` (as git names it, relative to the set) is one of
/// `files`, or inside one of them as a folder.
fn within(path: &str, files: &[String]) -> bool {
    files.iter().any(|file| {
        let file = file.trim_end_matches('/');
        path.strip_prefix(file).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    })
}

/// When the lock file at `lock` was last written: another time, another
/// file (a lock that came and went, as each git's does).
fn written(lock: &Path) -> Option<std::time::SystemTime> {
    lock.symlink_metadata().and_then(|meta| meta.modified()).ok()
}

/// Who made a commit: the agent, or you (edits, restores, deletions).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Author {
    You,
    Agent,
}

impl Author {
    pub fn label(self) -> &'static str {
        match self {
            Author::You => "you",
            Author::Agent => "agent",
        }
    }
}

/// The author name agent commits carried before they recorded who asked
/// and which AI ([`crate::attribution`]); still read.
pub(crate) const AGENT_NAME: &str = "Agent";

/// Who made a commit and when ([`History::introduced`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    /// The author's time, Unix seconds.
    pub time: i64,
    pub name: String,
    pub email: String,
}

/// A commit in the set's log, with the files it changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    pub entry: Entry,
    /// Each file's status (`A`, `M`, `D`, …) and path, relative to the set.
    pub files: Vec<(char, String)>,
}

/// How long after the last change a burst of edits is committed.
pub const IDLE_DELAY: std::time::Duration = std::time::Duration::from_secs(5);
/// The longest edits wait while changes keep coming, so a long burst of
/// typing still leaves versions behind.
pub const MAX_WAIT: std::time::Duration = std::time::Duration::from_secs(60);

/// When the pending edits are due to be committed, coalescing a burst
/// into one commit: [`IDLE_DELAY`] after the `last` change, but no later
/// than [`MAX_WAIT`] after the `first` change not yet committed.
pub fn commit_due(first: std::time::Instant, last: std::time::Instant) -> std::time::Instant {
    (last + IDLE_DELAY).min(first + MAX_WAIT).max(last)
}

#[derive(Clone)]
pub struct History {
    root: PathBuf,
    git_dir: PathBuf,
    /// The set's own `.git`, shared on GitHub ([`is_shared`]).
    shared: bool,
    /// A partial clone ([`is_partial`]).
    partial: bool,
    /// A partial clone's `origin` as its downloads reach it
    /// ([`crate::git::origin_url`]): whether they may carry the token.
    origin: Option<String>,
}

/// Whether the set at `root` is shared: its `.git` is marked
/// `mtg.sync = true` (written by `crates/sync` when it shares or clones).
/// Never a `.git` that is a link (to another set's repository, say).
pub fn is_shared(root: &Path) -> bool {
    let dot_git = root.join(".git");
    if !dot_git.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
        return false;
    }
    let Ok(config) = std::fs::read_to_string(dot_git.join("config")) else { return false };
    let mut in_mtg = false;
    for line in config.lines().map(str::trim) {
        if line.starts_with('[') {
            in_mtg = line.trim_start_matches('[').trim_end_matches(']').trim().eq_ignore_ascii_case("mtg");
        } else if in_mtg
            && let Some((key, value)) = line.split_once('=')
            && key.trim().eq_ignore_ascii_case("sync")
            && value.trim() == "true"
        {
            return true;
        }
    }
    false
}

thread_local! {
    static RUNS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many git commands histories have run on this thread: for tests
/// that guard how many a read takes.
pub fn git_runs_on_this_thread() -> usize {
    RUNS.with(std::cell::Cell::get)
}

/// The name commits of a shared set carry when its config has none. Kept
/// as it was before the app's rename: sets' histories hold it, and their
/// configs say it, so it's how the app knows its own commits.
pub const DEFAULT_NAME: &str = "MTG AI Set Creator";
pub const DEFAULT_EMAIL: &str = "history@mtg-ai-set-creator.invalid";

impl History {
    /// The history of the set at `root`, created if it doesn't exist.
    pub fn open(root: &Path) -> anyhow::Result<History> {
        // Never a `.mtg` that is a link (`crate::app_dir`).
        crate::app_dir::unlink(root)?;
        if is_shared(root) {
            let git_dir = root.join(".git");
            // Nothing its config or folder could make git do
            // (`crate::git_safety`).
            crate::git_safety::check_shared(&git_dir)?;
            let partial = is_partial(&git_dir);
            let origin = partial.then(|| crate::git::origin_url(&git_dir)).flatten();
            let history = History { root: root.to_path_buf(), git_dir, shared: true, partial, origin };
            if history.git(&["config", "user.name"]).is_err() {
                history.git(&["config", "user.name", DEFAULT_NAME])?;
                history.git(&["config", "user.email", DEFAULT_EMAIL])?;
            }
            history.write_exclude()?;
            history.clear_marks_now();
            return Ok(history);
        }
        // Nor a link where git writes in its own repository: that folder
        // alone, not the rest of `.mtg`, which taking the set's lock
        // clears once as the set opens (`crate::app_dir`).
        crate::app_dir::clear_links_in(root, "history.git")?;
        let git_dir = root.join(APP_DIR).join("history.git");
        let history = History { root: root.to_path_buf(), git_dir, shared: false, partial: false, origin: None };
        if !history.git_dir.join("HEAD").exists() {
            std::fs::create_dir_all(&history.git_dir)?;
            let output = crate::platform::command(crate::git_check::program())
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env_remove("GIT_DIR")
                .env_remove("GIT_WORK_TREE")
                .args(["init", "-q", "--bare", "--initial-branch=main"])
                .arg(&history.git_dir)
                .output()
                .with_context(crate::git_check::not_started)?;
            if !output.status.success() {
                bail!("git init failed: {}", String::from_utf8_lossy(&output.stderr).trim());
            }
        }
        // The app's own again, whatever a folder from elsewhere brought
        // (`crate::git_safety`).
        crate::git_safety::clean_history(&history.git_dir)?;
        history.write_exclude()?;
        history.clear_marks_now();
        Ok(history)
    }

    /// The history of the set at `root` to read from, never made: as
    /// [`Self::open`], but what that writes on the way (the commits' name
    /// in a shared set's config, `info/exclude`, a linked `.mtg` removed)
    /// is written only if it can be, so a set in a folder this user can't
    /// write still reads. An unshared set whose `.mtg` isn't a folder of
    /// its own has no history to read.
    pub fn open_existing(root: &Path) -> anyhow::Result<History> {
        crate::app_dir::unlink(root).ok();
        if is_shared(root) {
            let git_dir = root.join(".git");
            crate::git_safety::check_shared(&git_dir)?;
            let partial = is_partial(&git_dir);
            let origin = partial.then(|| crate::git::origin_url(&git_dir)).flatten();
            let history = History { root: root.to_path_buf(), git_dir, shared: true, partial, origin };
            if history.git(&["config", "user.name"]).is_err() {
                history.git(&["config", "user.name", DEFAULT_NAME]).ok();
                history.git(&["config", "user.email", DEFAULT_EMAIL]).ok();
            }
            history.write_exclude().ok();
            return Ok(history);
        }
        crate::app_dir::clear_links_in(root, "history.git").ok();
        let app = root.join(APP_DIR);
        let git_dir = app.join("history.git");
        let real = app.symlink_metadata().is_ok_and(|meta| meta.is_dir() && !meta.is_symlink());
        if !real || !git_dir.join("HEAD").is_file() {
            bail!("this set has no history");
        }
        // Read only once it is the app's own again: what can't be made so
        // (a folder this user can't write) isn't read.
        crate::git_safety::clean_history(&git_dir).context("this set's history holds settings the app won't use")?;
        let history = History { root: root.to_path_buf(), git_dir, shared: false, partial: false, origin: None };
        history.write_exclude().ok();
        Ok(history)
    }

    /// Writes `info/exclude` ([`EXCLUDE`]) through a new file renamed over
    /// it, never through a link there; in a shared set, with the folders
    /// the app holds back kept, those it can stand behind
    /// ([`Self::holds_to_keep`]).
    fn write_exclude(&self) -> anyhow::Result<()> {
        let holds = if self.shared { self.holds_to_keep() } else { Vec::new() };
        links::write_holds(&self.git_dir, &holds)
    }

    /// Whether this is a shared set's `.git` ([`is_shared`]).
    pub fn is_shared(&self) -> bool {
        self.shared
    }

    /// Whether old versions may have to come from GitHub ([`is_partial`]).
    pub fn is_partial(&self) -> bool {
        self.partial
    }

    /// The set's folder.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// A git command on this history: its repository and work tree, its
    /// author, and a partial clone's fetch settings.
    pub(crate) fn command(&self) -> Command {
        RUNS.with(|runs| runs.set(runs.get() + 1));
        let mut command = crate::git::command();
        command.env("GIT_DIR", &self.git_dir).env("GIT_WORK_TREE", &self.root).current_dir(&self.root);
        // A read takes no lock (`git status` would hold `index.lock` while
        // it looks), so ending one at its deadline can leave none behind
        // (`run::run_until`), nor block another git meanwhile.
        command.env("GIT_OPTIONAL_LOCKS", "0");
        // A shared set's commits carry its config's name (the GitHub
        // account's); the app's own history, the app's.
        if !self.shared {
            command.args(["-c", &format!("user.name={DEFAULT_NAME}"), "-c", &format!("user.email={DEFAULT_EMAIL}")]);
        } else {
            // No housekeeping under the set's own settings (`crate::git`).
            crate::git::pin_shared(&mut command);
        }
        // An old version's file is fetched as `crates/sync` fetches: the
        // token where `origin` is https on github.com (the one rule,
        // `crate::git::token_env`), no prompts, no waiting forever on a
        // dead connection.
        if self.partial {
            let urls: Vec<&str> = self.origin.iter().map(String::as_str).collect();
            command.envs(crate::git::token_env(&urls, fetch_env())).env("GIT_TERMINAL_PROMPT", "0").args([
                "-c",
                "credential.helper=",
                "-c",
                "http.lowSpeedLimit=1",
                "-c",
                "http.lowSpeedTime=60",
            ]);
        }
        command
    }

    fn run(&self, args: &[&str]) -> anyhow::Result<Output> {
        self.run_input(args, None)
    }

    /// [`Self::run`] with `input` on git's stdin: the files (or ids) a
    /// command is given, as many as there are, never on its command line,
    /// which holds 32,767 characters at most on Windows.
    fn run_input(&self, args: &[&str], input: Option<Vec<u8>>) -> anyhow::Result<Output> {
        self.run_input_env(args, input, &[])
    }

    /// [`Self::run_input`] with `env` set for git too.
    fn run_input_env(&self, args: &[&str], input: Option<Vec<u8>>, env: &[(&str, &str)]) -> anyhow::Result<Output> {
        let mut command = self.command();
        command.envs(env.iter().copied());
        let stdin = if input.is_some() { Stdio::piped() } else { Stdio::null() };
        command.args(args).stdin(stdin);
        #[cfg(test)]
        note_command_line(&command);
        // A write's locks are this app's while it runs, and while it is
        // left to end ([`run::run_until`]): never named as in the way.
        let at_work = if reads(args) { AtWork::none() } else { self.at_work() };
        match (deadline(), input) {
            (None, None) => command.output().with_context(crate::git_check::not_started),
            (None, Some(input)) => {
                let mut child = command
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn()
                    .with_context(crate::git_check::not_started)?;
                run::feed(&mut child, input);
                child.wait_with_output().with_context(crate::git_check::not_started)
            }
            (Some(deadline), input) => run_until(command, args, deadline, at_work, input),
        }
    }

    /// [`Self::git`] with `input` on git's stdin ([`Self::run_input`]).
    fn git_input(&self, args: &[&str], input: Vec<u8>) -> anyhow::Result<String> {
        crate::git::check(self.run_input(args, Some(input))?, args.first().unwrap_or(&""))
    }

    /// Marks a git of this app at work writing in this history's
    /// repository until the result is dropped: a lock there is then a
    /// running git's ([`Self::blocked_by`]).
    pub(crate) fn at_work(&self) -> AtWork {
        AtWork::new(&self.git_dir)
    }

    /// The commit the history began with; `None` before there is one, or
    /// when the repository doesn't hold its beginning (a shallow clone).
    /// Two histories that were merged began twice: the older, so every
    /// copy of them says the same.
    pub fn first_commit(&self) -> anyhow::Result<Option<String>> {
        if self.git_dir.join("shallow").exists() || self.git(&["rev-parse", "-q", "--verify", "HEAD"]).is_err() {
            return Ok(None);
        }
        let out = self.git(&["rev-list", "--max-parents=0", "--timestamp", "HEAD"])?;
        let began = out.lines().filter_map(|line| {
            let (time, id) = line.split_once(' ')?;
            Some((time.parse::<i64>().ok()?, id.to_owned()))
        });
        Ok(began.min().map(|(_, id)| id))
    }

    /// Runs git; its stdout, or an error with its stderr.
    pub(crate) fn git(&self, args: &[&str]) -> anyhow::Result<String> {
        crate::git::check(self.run(args)?, args.first().unwrap_or(&""))
    }

    /// The repositories in the set's folder its index records (submodules,
    /// `160000` entries), relative to the set.
    fn gitlinks(&self) -> anyhow::Result<Vec<String>> {
        let out = self.git(&["ls-files", "-s", "-z"])?;
        // `<mode> <oid> <stage>\t<path>`.
        let links = out.split('\0').filter_map(|entry| entry.strip_prefix("160000 ")?.split_once('\t'));
        Ok(links.map(|(_, path)| path.to_string()).collect())
    }

    /// The files that changed since the last commit, relative to the set.
    pub fn changed_files(&self) -> anyhow::Result<Vec<String>> {
        // Never a look inside a repository in the set's folder, which
        // runs git under that one's config (`crate::git_safety`).
        let out = self.git(&["status", "--porcelain", "-z", "--untracked-files=all", "--ignore-submodules=all"])?;
        let held = self.held();
        // Nor a held folder, or its files, by any name (`links`).
        let folders = self.held_folders_in(&out)?;
        let mut files = Vec::new();
        let mut entries = out.split('\0').filter(|entry| !entry.is_empty());
        while let Some(entry) = entries.next() {
            let (status, path) = entry.split_at(entry.len().min(3));
            if !held.iter().any(|file| file == path) && in_set(path) && !folders.contains(path) {
                files.push(path.to_string());
            }
            // A rename is followed by its old name.
            if status.starts_with('R') {
                entries.next();
            }
        }
        Ok(files)
    }

    /// Commits everything that changed with `message`; the commit's id, or
    /// `None` when nothing changed.
    pub fn commit(&self, message: &str) -> anyhow::Result<Option<String>> {
        self.commit_as(message, None)
    }

    /// [`Self::commit`] as `author`: an agent change without a mark
    /// records an unknown AI ([`Self::commit_as`]).
    pub fn commit_by(&self, message: &str, author: Author) -> anyhow::Result<Option<String>> {
        let unknown = AgentMark::default();
        self.commit_as(message, (author == Author::Agent).then_some(&unknown))
    }

    /// [`Self::commit`], an agent change when `agent` says who asked and
    /// which AI: its trailers under `message` ([`crate::attribution`]),
    /// by the same author as the person's own edits.
    /// Fails at once while another git process holds `index.lock`,
    /// unless asked to wait ([`wait_for_lock`]).
    pub fn commit_as(&self, message: &str, agent: Option<&AgentMark>) -> anyhow::Result<Option<String>> {
        self.noting_locks(retry_locked(|| self.commit_as_once(message, agent)))
    }

    fn commit_as_once(&self, message: &str, agent: Option<&AgentMark>) -> anyhow::Result<Option<String>> {
        // Someone is merging or rebasing by hand in a shared set: their
        // half-done files aren't a version to record.
        if self.merging() {
            return Ok(None);
        }
        let mut exclude: Vec<String> = self.held().iter().map(|file| format!(":(exclude,literal){file}")).collect();
        // Nor a repository in the set's folder already recorded (a
        // submodule, `card art/.git`): `add` would run git in it, under
        // its own config (`crate::git_safety`).
        exclude.extend(self.gitlinks()?.iter().map(|path| format!(":(exclude,literal){path}")));
        // A file is a file, a link a link; an unchanged placeholder stays
        // the link it stands for, and so does a folder in a link's place,
        // its files left out by every name (`links`).
        let kept = self.kept_excludes(&self.kept()?)?;
        // Not `.mtg/`, even where the repository tracks it (`crate::app_dir`).
        let specs = std::iter::once(".")
            .chain(crate::app_dir::PATHSPECS)
            .chain(exclude.iter().map(String::as_str))
            .map(str::as_bytes)
            .chain(kept.iter().map(Vec::as_slice));
        let add = self.staging(&["add", "-A", PATHSPECS_FROM_STDIN, "--pathspec-file-nul"]);
        self.git_input(&add, nul_separated(specs))?;
        let staged = self.run(&["diff", "--cached", "--quiet"])?;
        let has_head = self.run(&["rev-parse", "-q", "--verify", "HEAD"])?.status.success();
        if staged.status.success() && has_head {
            return Ok(None);
        }
        let message = match agent {
            Some(mark) => mark.message(message),
            None => message.to_string(),
        };
        self.git(&["commit", "-q", "--allow-empty", "--no-verify", "-m", &message])?;
        Ok(Some(self.git(&["rev-parse", "HEAD"])?.trim().to_string()))
    }

    /// Notes whether a commit's `result` failed on a lock in the way
    /// ([`Self::blocked_by`]); `result` as it was.
    fn noting_locks<T>(&self, result: anyhow::Result<T>) -> anyhow::Result<T> {
        let mut blocked = BLOCKED_BY.lock().unwrap_or_else(|e| e.into_inner());
        let at = blocked.iter().position(|(git_dir, ..)| *git_dir == self.git_dir);
        match (&result, at) {
            (Ok(_), Some(at)) => {
                blocked.swap_remove(at);
            }
            (Err(err), at) => {
                if let Some(lock) = lock_in_the_way(err) {
                    let when = written(&lock);
                    match at {
                        Some(at) if blocked[at].1 == lock && blocked[at].2 == when => blocked[at].3 += 1,
                        Some(at) => blocked[at] = (self.git_dir.clone(), lock, when, 1),
                        None => blocked.push((self.git_dir.clone(), lock, when, 1)),
                    }
                }
            }
            _ => {}
        }
        result
    }

    /// The lock file the history's last commits failed on, two or more
    /// in a row, while it is still there, the same file: left by a git
    /// that crashed or was killed (the app's own never are,
    /// `run::run_until`), or another git working on the set for that long
    /// (a terminal's `git commit` waiting in its editor). Never while a git
    /// of this app is writing in the repository ([`Self::at_work`]): its
    /// lock is a running git's, which removes it as it ends. The app never
    /// removes one: it can't tell a stale lock from a running git's. Shown
    /// to the person ([`blocked_notice`]).
    pub fn blocked_by(&self) -> Option<PathBuf> {
        if run::at_work(&self.git_dir) {
            return None;
        }
        let blocked = BLOCKED_BY.lock().unwrap_or_else(|e| e.into_inner());
        let (_, lock, when, count) = blocked.iter().find(|(git_dir, ..)| *git_dir == self.git_dir)?;
        (*count >= 2 && when.is_some() && written(lock) == *when).then(|| lock.clone())
    }

    /// The email of a shared set's commits (the GitHub account's), whose
    /// changes are "You" ([`crate::news::Who::of`]); none in the app's own
    /// history, where every commit is.
    pub fn me(&self) -> Option<String> {
        if !self.shared {
            return None;
        }
        self.git(&["config", "user.email"]).ok().map(|email| email.trim().to_string()).filter(|e| !e.is_empty())
    }

    /// The held-back files ([`HELD`]); none outside a shared set.
    fn held(&self) -> Vec<String> {
        if self.shared { held(&self.root) } else { Vec::new() }
    }

    /// Whether someone is merging or rebasing by hand in a shared set:
    /// their half-done files aren't a version to record.
    fn merging(&self) -> bool {
        self.shared && ["MERGE_HEAD", "rebase-merge", "rebase-apply"].iter().any(|f| self.git_dir.join(f).exists())
    }

    /// Whether any of `files` (relative to the set) still differs from the
    /// last version, and why a commit left it out: asked after a commit,
    /// by what is about to write over them (Restore, Undo), which must
    /// not then. `None` when none of them differs: recorded, or unchanged.
    pub fn unrecorded(&self, files: &[String]) -> anyhow::Result<Option<Unrecorded>> {
        if files.is_empty() {
            return Ok(None);
        }
        // All that changed, then those of `files` (git status takes no
        // list of files but on its command line).
        let out = self.git(&["status", "--porcelain", "-z", "--untracked-files=all", "--ignore-submodules=all"])?;
        let mut changed = Vec::new();
        let mut entries = out.split('\0').filter(|entry| !entry.is_empty());
        while let Some(entry) = entries.next() {
            let (status, path) = entry.split_at(entry.len().min(3));
            changed.push(path.to_string());
            // A rename is followed by its old name.
            if status.starts_with('R') {
                changed.extend(entries.next().map(String::from));
            }
        }
        changed.retain(|path| within(path, files));
        let Some(first) = changed.first() else { return Ok(None) };
        if self.merging() {
            return Ok(Some(Unrecorded::Merging));
        }
        let held = self.held();
        Ok(Some(match changed.iter().find(|file| held.contains(file)) {
            Some(file) => Unrecorded::Held(file.clone()),
            None => Unrecorded::Changed(first.clone()),
        }))
    }

    /// `args` as this history stages and commits: with `core.symlinks=true`
    /// in a shared set (`links`).
    fn staging<'a>(&self, args: &[&'a str]) -> Vec<&'a str> {
        let staging: &[&'a str] = if self.shared { &links::STAGING } else { &[] };
        staging.iter().chain(args).copied().collect()
    }

    fn has_head(&self) -> anyhow::Result<bool> {
        Ok(self.run(&["rev-parse", "-q", "--verify", "HEAD"])?.status.success())
    }

    /// `git log` with `args`, its output, or empty when there are no
    /// commits yet.
    pub(crate) fn log_output(&self, args: &[&str]) -> anyhow::Result<String> {
        match self.git(args) {
            Ok(out) => Ok(out),
            Err(_) if !self.has_head()? => Ok(String::new()),
            Err(err) => Err(err),
        }
    }

    /// The commits that changed `file` (relative to the set), newest
    /// first: `limit` of them after the newest `skip`.
    pub fn file_log(&self, file: &str, skip: usize, limit: usize) -> anyhow::Result<Vec<Entry>> {
        self.file_log_as(file, skip, limit, self.me().as_deref())
    }

    /// [`Self::file_log`] with [`Self::me`] asked already.
    fn file_log_as(&self, file: &str, skip: usize, limit: usize, me: Option<&str>) -> anyhow::Result<Vec<Entry>> {
        let (skip, limit) = (format!("--skip={skip}"), format!("-n{limit}"));
        let format = format!("--format=%x1e{}", &LOG_FORMAT["--format=".len()..]);
        let out = self.log_output(&["log", &skip, &limit, &format, "--", file])?;
        Ok(out.split('\u{1e}').filter_map(|record| parse_entry(record.trim_end_matches('\n'), me)).collect())
    }

    /// [`Self::file_log`] (from the newest, `limit` each) of each of
    /// `files`, in their order. The app's own history, which has no
    /// merges, is read in one `git log` of all of them; a shared set's
    /// (merges, whose sides git picks per path) and names git would read
    /// as a pattern take a `git log` each, at the same time.
    pub fn file_logs(&self, files: &[String], limit: usize) -> Vec<anyhow::Result<Vec<Entry>>> {
        let pattern = |file: &String| file.contains(['*', '?', '[', '\\', '\n']) || file.starts_with(':');
        if !self.shared
            && files.len() > 1
            && !files.iter().any(pattern)
            && let Ok(logs) = self.joint_file_logs(files, limit)
        {
            return logs.into_iter().map(Ok).collect();
        }
        std::thread::scope(|scope| {
            let logs: Vec<_> = files.iter().map(|file| scope.spawn(move || self.file_log(file, 0, limit))).collect();
            logs.into_iter().map(|log| log.join().unwrap_or_else(|_| bail!("git log failed"))).collect()
        })
    }

    /// [`Self::file_logs`] in one `git log`, for a history without merges.
    fn joint_file_logs(&self, files: &[String], limit: usize) -> anyhow::Result<Vec<Vec<Entry>>> {
        let format = format!("--format=%x1e{}%x1f", &LOG_FORMAT["--format=".len()..]);
        // The files on stdin, a line each after `--`.
        anyhow::ensure!(!files.iter().any(|file| file.contains('\n')), "a file name with a line break");
        let input: String =
            std::iter::once("--").chain(files.iter().map(String::as_str)).map(|line| format!("{line}\n")).collect();
        let args = ["log", "--stdin", &format, "--name-only", "--no-renames", "-z"];
        let out = match self.git_input(&args, input.into_bytes()) {
            Ok(out) => out,
            Err(_) if !self.has_head()? => String::new(),
            Err(err) => return Err(err),
        };
        let mut logs: Vec<Vec<Entry>> = vec![Vec::new(); files.len()];
        for chunk in out.split('\u{1e}') {
            let Some((header, names)) = chunk.rsplit_once('\u{1f}') else { continue };
            let Some(entry) = parse_entry(header.trim_end_matches('\n'), None) else { continue };
            let names: Vec<&str> = names.split('\0').map(str::trim).filter(|name| !name.is_empty()).collect();
            // As git matches a path: the file, or what's in it as a folder.
            let changed = |file: &str| {
                let file = file.trim_end_matches('/');
                names
                    .iter()
                    .any(|name| name.strip_prefix(file).is_some_and(|rest| rest.is_empty() || rest.starts_with('/')))
            };
            for (file, log) in files.iter().zip(&mut logs) {
                if log.len() < limit && changed(file) {
                    log.push(entry.clone());
                }
            }
        }
        Ok(logs)
    }

    /// How many commits changed `file` (relative to the set): its versions,
    /// for the History tab's label. One `git rev-list --count`.
    pub fn file_count(&self, file: &str) -> anyhow::Result<usize> {
        let out = self.log_output(&["rev-list", "--count", "HEAD", "--", file])?;
        Ok(out.trim().parse().unwrap_or(0))
    }

    /// The files of `files` (relative to the set) that changed since the
    /// last commit: not yet a version.
    pub fn uncommitted(&self, files: &[String]) -> anyhow::Result<std::collections::HashSet<String>> {
        let changed = self.changed_files()?;
        Ok(files.iter().filter(|file| changed.contains(file)).cloned().collect())
    }

    /// The set's commits, newest first (`limit` after the newest `skip`),
    /// each with the files it changed.
    pub fn log(&self, skip: usize, limit: usize) -> anyhow::Result<Vec<Commit>> {
        let (skip, limit) = (format!("--skip={skip}"), format!("-n{limit}"));
        let format = format!("--format=%x1e{}%x1f", &LOG_FORMAT["--format=".len()..]);
        let out = self.log_output(&["log", &skip, &limit, &format, "--name-status", "--no-renames", "-z"])?;
        Ok(parse_log(&out, self.me().as_deref()))
    }

    /// Commits `files` (relative to the set) alone with `message`, other
    /// changes left for the next commit; the commit's id, or `None` when
    /// they didn't change.
    pub fn commit_files(&self, message: &str, files: &[String]) -> anyhow::Result<Option<String>> {
        self.commit_files_as(message, files, None)
    }

    /// [`Self::commit_files`], an agent change when `agent` is given
    /// ([`Self::commit_as`]): `generate-art`'s images.
    /// Fails at once while another git process holds `index.lock`,
    /// unless asked to wait ([`wait_for_lock`]).
    pub fn commit_files_as(
        &self,
        message: &str,
        files: &[String],
        agent: Option<&AgentMark>,
    ) -> anyhow::Result<Option<String>> {
        self.noting_locks(retry_locked(|| self.commit_files_once(message, files, agent)))
    }

    fn commit_files_once(
        &self,
        message: &str,
        files: &[String],
        agent: Option<&AgentMark>,
    ) -> anyhow::Result<Option<String>> {
        let held = self.held();
        // A file is a file, a link a link; an unchanged placeholder stays
        // the link it stands for, and so does a folder in a link's place,
        // its files left out (`links`).
        let kept = if self.merging() { links::Kept::none(&self.root) } else { self.kept()? };
        let chosen: Vec<String> = files
            .iter()
            .filter(|file| !held.contains(file) && !crate::app_dir::is_app_path(file) && !kept.keeps(file))
            .cloned()
            .collect();
        if chosen.is_empty() || self.merging() {
            return Ok(None);
        }
        // The files on stdin, as many as there are.
        let specs: Vec<Vec<u8>> = chosen
            .iter()
            .map(|file| format!(":(literal){file}").into_bytes())
            .chain(self.kept_excludes(&kept)?)
            .collect();
        let specs = || nul_separated(&specs);
        self.git_input(&self.staging(&["add", "-A", PATHSPECS_FROM_STDIN, "--pathspec-file-nul"]), specs())?;
        // What is staged against the last version, of these files (git
        // diff takes no list of files but on its command line).
        if self.has_head()? {
            let staged = self.git(&["diff", "--cached", "--name-only", "-z", "--no-renames", "HEAD", "--"])?;
            if !staged.split('\0').any(|path| !path.is_empty() && within(path, &chosen)) {
                return Ok(None);
            }
        }
        let message = match agent {
            Some(mark) => mark.message(message),
            None => message.to_string(),
        };
        // `commit <paths>` reads them from the set's folder again.
        let commit = ["commit", "-q", "--no-verify", "-m", &message, PATHSPECS_FROM_STDIN, "--pathspec-file-nul"];
        self.git_input(&self.staging(&commit), specs())?;
        Ok(Some(self.git(&["rev-parse", "HEAD"])?.trim().to_string()))
    }

    /// The newest commit that put `needle` into `file` (relative to the
    /// set): of its last [`INTRODUCED_VERSIONS`] versions, newest first,
    /// the oldest of the newest run of versions that have `needle` (the
    /// oldest read, if all have it). `None` if none has it (not
    /// committed yet). Bounded rather than `git log -S`, which in a
    /// partial clone would download every version of the file one by one;
    /// these are fetched in one go ([`Self::prefetch`]).
    pub fn introduced(&self, file: &str, needle: &str) -> anyhow::Result<Option<Origin>> {
        let format = "--format=%H%x1f%at%x1f%an%x1f%ae";
        let limit = format!("-n{INTRODUCED_VERSIONS}");
        let out = self.log_output(&["log", &limit, format, "--", file])?;
        let versions: Vec<Vec<&str>> = out.lines().map(|line| line.split('\u{1f}').collect()).collect();
        let ids: Vec<String> = versions.iter().filter_map(|parts| parts.first().map(|id| id.to_string())).collect();
        self.prefetch(file, &ids)?;
        let mut found = None;
        for parts in &versions {
            let [id, time, name, email] = parts[..] else { continue };
            let has = self.file_at(id, file)?.is_some_and(|bytes| String::from_utf8_lossy(&bytes).contains(needle));
            if !has {
                if found.is_some() {
                    break;
                }
                continue;
            }
            found = Some(Origin { time: time.parse().unwrap_or_default(), name: name.into(), email: email.into() });
        }
        Ok(found)
    }

    /// Downloads `file` (relative to the set) as the commits `ids` have
    /// it, those versions not here yet, in one fetch: in a partial clone
    /// ([`is_partial`]) only; elsewhere everything is here already.
    /// [`NOT_DOWNLOADED`] when it can't.
    pub fn prefetch(&self, file: &str, ids: &[String]) -> anyhow::Result<()> {
        if !self.partial || ids.is_empty() {
            return Ok(());
        }
        // Which blobs: the versions' ids, from the commits' trees (which
        // a partial clone has); a merge's against its first parent.
        let mut args = vec!["log", "--no-walk=unsorted", "--raw", "--no-abbrev", "--no-renames"];
        args.extend(["--diff-merges=first-parent", "--format="]);
        args.extend(ids.iter().map(String::as_str));
        args.extend(["--", file]);
        let wanted: Vec<String> = self
            .git(&args)?
            .lines()
            .filter(|line| line.starts_with(':'))
            .filter_map(|line| line.split_whitespace().nth(3))
            .filter(|oid| oid.bytes().any(|byte| byte != b'0'))
            .map(String::from)
            .collect();
        // Which of those aren't here.
        let missing: Vec<String> = self
            .batch_check(&wanted.iter().map(|oid| format!("{oid}\n")).collect::<String>())?
            .lines()
            .filter_map(|line| line.strip_suffix(" missing"))
            .filter(|oid| oid.len() >= 40)
            .map(String::from)
            .collect();
        self.fetch_objects(&missing)
    }

    /// Downloads everything a partial clone left on GitHub: every version
    /// of every file is here then. Nothing to do elsewhere.
    pub fn fetch_all(&self) -> anyhow::Result<()> {
        if !self.partial {
            return Ok(());
        }
        let out = self.git(&["rev-list", "--objects", "--all", "--missing=print"])?;
        let missing: Vec<String> = out.lines().filter_map(|line| line.strip_prefix('?')).map(String::from).collect();
        self.fetch_objects(&missing)
    }

    /// Downloads the objects `missing` (ids [`Self::batch_check`] found
    /// missing) from GitHub, [`FETCH_BATCH`] at a time, their ids on the
    /// fetch's stdin (any number of them: a command line has a limit), each
    /// download ended when it makes no progress for [`FETCH_STALL`]
    /// ([`download`]): [`STALLED`] when GitHub sent some of it, else
    /// [`NOT_DOWNLOADED`] when it can't. The batches done stay downloaded.
    /// One download per repository at a time in the app ([`download_turn`]):
    /// a later one waits its turn, then fetches only what is still missing.
    pub(crate) fn fetch_objects(&self, missing: &[String]) -> anyhow::Result<()> {
        if missing.is_empty() {
            return Ok(());
        }
        let _turn = download_turn(&self.git_dir)?;
        let check: String = missing.iter().map(|id| format!("{id}\n")).collect();
        let missing: Vec<String> = self
            .batch_check(&check)?
            .lines()
            .filter_map(|line| line.strip_suffix(" missing"))
            .map(String::from)
            .collect();
        for batch in missing.chunks(FETCH_BATCH) {
            #[cfg(test)]
            DOWNLOADS.lock().unwrap().push(self.git_dir.clone());
            let mut command = self.command();
            command.args([
                "-c",
                "fetch.negotiationAlgorithm=noop",
                // No maintenance after: it would run on the download's
                // staging folder (`run::download`), and may detach and
                // outlive it.
                "-c",
                "gc.auto=0",
                "-c",
                "maintenance.auto=false",
                "fetch",
                "--progress",
                "--no-tags",
                "--no-write-fetch-head",
                "--recurse-submodules=no",
                "--filter=blob:none",
                "--stdin",
                "origin",
            ]);
            let input: String = batch.iter().map(|id| format!("{id}\n")).collect();
            download(command, input, &self.git_dir, FETCH_STALL)?;
        }
        Ok(())
    }

    /// `git cat-file --batch-check` of `input` (one object a line), never
    /// fetching: each line's object id, or `<what> missing`.
    pub(crate) fn batch_check(&self, input: &str) -> anyhow::Result<String> {
        use std::io::Write as _;
        let mut child = self
            .command()
            .env("GIT_NO_LAZY_FETCH", "1")
            .args(["cat-file", "--batch-check=%(objectname)"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .with_context(crate::git_check::not_started)?;
        let mut stdin = child.stdin.take().context("no stdin")?;
        let input = input.to_string();
        let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
        let output = child.wait_with_output()?;
        writer.join().ok();
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    /// [`Self::file_at`] of each `(id, file)` (`id` may be a revision such
    /// as `<id>^`), in their order: read in one `git cat-file --batch`.
    /// In a partial clone, for a name that can't be asked for that way (or
    /// isn't a file there), or when that can't run, one [`Self::file_at`]
    /// each.
    pub fn files_at(&self, wanted: &[(String, String)]) -> Vec<anyhow::Result<Option<Vec<u8>>>> {
        let batchable = |(id, file): &(String, String)| !id.contains(['\n', ':']) && !file.contains('\n');
        let asked: Vec<usize> = (0..wanted.len()).filter(|&ix| !self.partial && batchable(&wanted[ix])).collect();
        let mut found: Vec<Option<Option<Vec<u8>>>> = vec![None; wanted.len()];
        if !asked.is_empty() {
            let input: String = asked.iter().map(|&ix| format!("{}:{}\n", wanted[ix].0, wanted[ix].1)).collect();
            if let Ok(out) = self.cat_file_batch(input) {
                let mut rest = out.as_slice();
                for &ix in &asked {
                    let Some(end) = rest.iter().position(|&byte| byte == b'\n') else { break };
                    let header = String::from_utf8_lossy(&rest[..end]).into_owned();
                    rest = &rest[end + 1..];
                    let mut parts = header.rsplitn(3, ' ');
                    let (size, kind) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
                    match size.parse::<usize>() {
                        // "<object> <type> <size>", the contents and a newline.
                        Ok(size) if rest.len() > size => {
                            if kind == "blob" {
                                found[ix] = Some(Some(rest[..size].to_vec()));
                            }
                            rest = &rest[size + 1..];
                        }
                        Ok(_) => break,
                        // "<what was asked> missing" (or "ambiguous").
                        Err(_) if size == "missing" => found[ix] = Some(None),
                        Err(_) => {}
                    }
                }
            }
        }
        found
            .into_iter()
            .zip(wanted)
            .map(|(found, (id, file))| match found {
                Some(found) => Ok(found),
                None => self.file_at(id, file),
            })
            .collect()
    }

    /// `git cat-file --batch` of `input` (an object a line): its output.
    fn cat_file_batch(&self, input: String) -> anyhow::Result<Vec<u8>> {
        use std::io::Write as _;
        let mut child = self
            .command()
            .args(["cat-file", "--batch"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .with_context(crate::git_check::not_started)?;
        let mut stdin = child.stdin.take().context("no stdin")?;
        let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
        let output = child.wait_with_output()?;
        writer.join().ok();
        Ok(output.stdout)
    }

    /// `file` (relative to the set) as commit `id` had it; `None` if it
    /// didn't exist there. In a partial clone, an old version not
    /// downloaded yet comes from GitHub now; [`NOT_DOWNLOADED`] when it
    /// can't.
    pub fn file_at(&self, id: &str, file: &str) -> anyhow::Result<Option<Vec<u8>>> {
        // `--`: a revision, never read as a path (a missing version of
        // `card/[x].toml` would show an empty diff, not fail).
        let output = self.run(&["show", &format!("{id}:{file}"), "--"])?;
        if !output.status.success() && self.partial && fetch_failed(&String::from_utf8_lossy(&output.stderr)) {
            bail!(NOT_DOWNLOADED);
        }
        Ok(output.status.success().then_some(output.stdout))
    }
}

/// A commit's id, time, author, trailers ([`crate::attribution`]) and
/// subject.
const LOG_FORMAT: &str = "--format=%H%x1f%ct%x1f%an%x1f%ae%x1f%(trailers:only,unfold,separator=%x1d)%x1f%s";

/// One `LOG_FORMAT` record, `me` being the set's own email ([`History::me`]).
fn parse_entry(record: &str, me: Option<&str>) -> Option<Entry> {
    let mut parts = record.splitn(6, '\u{1f}');
    let id = parts.next()?.trim().to_string();
    let time = parts.next()?.parse().ok()?;
    let (name, email, trailers) = (parts.next()?, parts.next()?, parts.next()?);
    let who = crate::news::Who::of_commit(name, email, me, trailers);
    Some(Entry {
        id,
        time,
        author: if who.is_agent() { Author::Agent } else { Author::You },
        who,
        message: parts.next().unwrap_or_default().to_string(),
    })
}

/// `git log --name-status -z` with `%x1e` + `LOG_FORMAT` + `%x1f`: each
/// commit starts with `\x1e`, its fields end in `\x1f`, then its files
/// follow as `status\0path\0` pairs.
fn parse_log(out: &str, me: Option<&str>) -> Vec<Commit> {
    out.split('\u{1e}')
        .filter_map(|chunk| {
            let (header, files) = chunk.rsplit_once('\u{1f}')?;
            let entry = parse_entry(header, me)?;
            let mut fields = files.split('\0').map(|field| field.trim()).filter(|field| !field.is_empty());
            let mut commit = Commit { entry, files: Vec::new() };
            while let (Some(status), Some(path)) = (fields.next(), fields.next()) {
                if in_set(path) {
                    commit.files.push((status.chars().next().unwrap_or('M'), path.to_string()));
                }
            }
            Some(commit)
        })
        .collect()
}

/// [`describe`] for the set at `root`, except a change to review comments
/// only, which is "Comment on card/x.toml" ([`crate::reviews::describe_commit`]).
pub fn describe_changes(root: &Path, verb: &str, files: &[String]) -> String {
    crate::reviews::describe_commit(root, files).unwrap_or_else(|| describe(verb, files))
}

/// A commit message for changes to `files`: "Edit card/x.toml", "Edit
/// card/x.toml, card/y.toml", "Edit 5 files".
pub fn describe(verb: &str, files: &[String]) -> String {
    match files {
        [] => verb.to_string(),
        [one] => format!("{verb} {one}"),
        [a, b] => format!("{verb} {a}, {b}"),
        more => format!("{verb} {} files", more.len()),
    }
}

#[cfg(test)]
#[path = "history_lock_tests.rs"]
mod lock_tests;

#[cfg(test)]
thread_local! {
    /// The longest command line this thread's git commands had, in
    /// characters: for tests, against Windows' 32,767.
    static LONGEST_COMMAND: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Notes `command`'s command line ([`LONGEST_COMMAND`]).
#[cfg(test)]
fn note_command_line(command: &std::process::Command) {
    let length = command.get_args().map(|arg| arg.len() + 1).sum::<usize>() + "git".len();
    LONGEST_COMMAND.with(|longest| longest.set(longest.get().max(length)));
}

#[cfg(test)]
#[path = "history_paths_tests.rs"]
mod paths_tests;

/// The held list is written as the released app writes and reads it
/// whenever it can be, and in the NUL form only for a name that needs it.
#[cfg(test)]
mod held_text_tests {
    use super::*;

    /// `held` as v0.1.8-beta.17 has it, verbatim but for its name.
    fn released_held(root: &Path) -> Vec<String> {
        std::fs::read_to_string(root.join(HELD))
            .map(|text| text.lines().filter(|line| !line.is_empty()).map(String::from).collect())
            .unwrap_or_default()
    }

    #[test]
    fn the_held_list_is_written_as_the_released_app_reads_it() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".mtg/sync")).unwrap();
        let write = |paths: &[String]| std::fs::write(dir.path().join(HELD), held_text(paths)).unwrap();
        // Ordinary names, a tab and a carriage return inside one included:
        // byte for byte the old form, read back the same by both readers.
        let ordinary = vec!["card/serra_angel.toml".to_string(), "lore/a\tb.md".into(), "art/x\ry.png".into()];
        write(&ordinary);
        let text = std::fs::read_to_string(dir.path().join(HELD)).unwrap();
        assert_eq!(text, "card/serra_angel.toml\nlore/a\tb.md\nart/x\ry.png\n");
        assert_eq!(released_held(dir.path()), ordinary);
        assert_eq!(held(dir.path()), ordinary);
        assert_eq!(held_text(&[]), "", "nothing held: empty, as before");
        // A line end in a name, or one ending in a carriage return: the NUL
        // form, read back exactly.
        let odd = vec!["lore/two\nlines.md".to_string(), "lore/end\r".into(), "card/b.toml".into()];
        write(&odd);
        assert_eq!(held(dir.path()), odd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A history whose files were added, changed, deleted, made again,
    /// renamed, emptied and given bytes that aren't text; some names have a
    /// space, an accent or a character git reads as a pattern.
    fn busy_history(root: &Path) -> History {
        let write = |file: &str, bytes: &[u8]| {
            let path = root.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        };
        let history = History::open(root).unwrap();
        write("set.toml", b"name = \"S\"\n");
        write("card/a.toml", b"name = \"A\"\n");
        write("card/red/ash hound \u{e9}.toml", b"name = \"Ash\"\n");
        write("card/[x].toml", b"name = \"X\"\n");
        history.commit("Snapshot").unwrap();
        for step in 0..30 {
            match step % 6 {
                0 => write("card/a.toml", format!("name = \"A{step}\"\n").as_bytes()),
                1 => write("card/red/ash hound \u{e9}.toml", format!("name = \"Ash{step}\"\n").as_bytes()),
                2 => write("card/b.toml", b""),
                3 => std::fs::remove_file(root.join("card/b.toml")).unwrap(),
                4 => write("card/bin.toml", &[0, 159, 146, 150, b'\n', 10, 0, step]),
                _ => {
                    let (from, to) = if step % 12 == 5 { ("a", "c") } else { ("c", "a") };
                    std::fs::rename(root.join(format!("card/{from}.toml")), root.join(format!("card/{to}.toml")))
                        .unwrap();
                }
            }
            history.commit(&format!("Step {step}")).unwrap();
        }
        history
    }

    const BUSY_FILES: [&str; 8] = [
        "card/a.toml",
        "card/red/ash hound \u{e9}.toml",
        "card/b.toml",
        "card/c.toml",
        "card/bin.toml",
        "card/never.toml",
        "set.toml",
        "card",
    ];

    #[test]
    fn the_logs_of_many_files_are_each_ones_log() {
        let dir = tempfile::tempdir().unwrap();
        let history = busy_history(dir.path());
        let files: Vec<String> = BUSY_FILES.iter().map(|file| file.to_string()).collect();
        let ids = |log: &[Entry]| log.iter().map(|entry| entry.id.clone()).collect::<Vec<_>>();
        for limit in [1, 3, 20, 100] {
            let logs: Vec<_> = history.file_logs(&files, limit).into_iter().map(Result::unwrap).collect();
            assert_eq!(logs.len(), files.len());
            for (file, log) in files.iter().zip(&logs) {
                let one = history.file_log(file, 0, limit).unwrap();
                assert_eq!(ids(log), ids(&one), "{file}, {limit}");
                assert_eq!(log, &one, "{file}");
            }
        }
        // A name git would read as a pattern is still that file alone.
        let patterned = ["card/[x].toml".to_string(), "card/a.toml".to_string()];
        let logs = history.file_logs(&patterned, 20);
        assert_eq!(ids(logs[0].as_ref().unwrap()), ids(&history.file_log("card/[x].toml", 0, 20).unwrap()));
        assert!(history.file_logs(&[], 20).is_empty());
    }

    #[test]
    fn many_files_at_versions_are_each_one_read() {
        let dir = tempfile::tempdir().unwrap();
        let history = busy_history(dir.path());
        let commits: Vec<String> = history.log(0, 100).unwrap().into_iter().map(|c| c.entry.id).collect();
        let mut wanted = Vec::new();
        for id in commits.iter().step_by(4) {
            for file in BUSY_FILES.iter().chain(&["card/[x].toml", "card/red", "nope/"]) {
                wanted.push((id.clone(), file.to_string()));
                wanted.push((format!("{id}^"), file.to_string()));
            }
        }
        wanted.push(("0000000000000000000000000000000000000000".into(), "card/a.toml".into()));
        wanted.push(("HEAD".into(), "card/a.toml".into()));
        let found: Vec<_> = history.files_at(&wanted).into_iter().map(Result::unwrap).collect();
        assert_eq!(found.len(), wanted.len());
        let mut read = 0;
        for ((id, file), found) in wanted.iter().zip(&found) {
            assert_eq!(found, &history.file_at(id, file).unwrap(), "{id}:{file}");
            read += usize::from(found.is_some());
        }
        assert!(read > 40, "{read}");
        assert!(found.iter().flatten().any(|bytes| bytes.is_empty()), "an empty file");
        assert!(found.iter().flatten().any(|bytes| bytes.contains(&0)), "bytes that aren't text");
        assert!(history.files_at(&[]).is_empty());
        // Before the first commit, a name git could read as a pattern isn't there either.
        let first = commits.last().unwrap();
        assert_eq!(history.file_at(&format!("{first}^"), "card/[x].toml").unwrap(), None);
        assert_eq!(history.file_at(first, "card/[x].toml").unwrap().unwrap(), b"name = \"X\"\n");
    }

    #[test]
    fn a_shared_sets_logs_with_a_merge_are_each_files_own() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let git = |args: &[&str]| {
            let out = crate::git::command()
                .current_dir(root)
                .args(["-c", "user.name=T", "-c", "user.email=t@example.invalid"])
                .args(args)
                .output()
                .unwrap();
            assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
        };
        git(&["init", "-q", "--initial-branch=main"]);
        git(&["config", "mtg.sync", "true"]);
        assert!(is_shared(root));
        let history = busy_history(root);
        assert!(history.is_shared());
        git(&["checkout", "-q", "-b", "side", "HEAD~4"]);
        std::fs::write(root.join("card/red/ash hound \u{e9}.toml"), "name = \"Side\"\n").unwrap();
        std::fs::write(root.join("set.toml"), "name = \"Side\"\n").unwrap();
        git(&["commit", "-q", "-am", "Side"]);
        git(&["checkout", "-q", "main"]);
        git(&["merge", "-q", "--no-ff", "-X", "ours", "-m", "Merge", "side"]);
        let files: Vec<String> = BUSY_FILES.iter().map(|file| file.to_string()).collect();
        for (file, log) in files.iter().zip(history.file_logs(&files, 20)) {
            assert_eq!(log.unwrap(), history.file_log(file, 0, 20).unwrap(), "{file}");
        }
        let head: Vec<(String, String)> = files.iter().map(|file| ("HEAD^2".to_string(), file.clone())).collect();
        for ((id, file), found) in head.iter().zip(history.files_at(&head)) {
            assert_eq!(found.unwrap(), history.file_at(id, file).unwrap(), "{file}");
        }
    }

    #[test]
    fn records_changes_in_its_own_repository() {
        let outer = tempfile::tempdir().unwrap();
        // The set sits inside another repository, which must not change.
        Command::new("git").args(["init", "-q"]).current_dir(outer.path()).output().unwrap();
        let root = outer.path().join("set");
        std::fs::create_dir_all(root.join("cards")).unwrap();
        std::fs::create_dir_all(root.join("export")).unwrap();
        std::fs::write(root.join("cards/a.toml"), "name = \"A\"\n").unwrap();
        std::fs::write(root.join("export/x.xml"), "x").unwrap();

        let history = History::open(&root).unwrap();
        assert_eq!(history.changed_files().unwrap(), ["cards/a.toml"]);
        let first = history.commit("Snapshot").unwrap().expect("a first commit");
        assert_eq!(history.commit("Nothing").unwrap(), None);

        std::fs::write(root.join("cards/a.toml"), "name = \"A2\"\n").unwrap();
        std::fs::write(root.join("cards/b.toml"), "name = \"B\"\n").unwrap();
        let changed = history.changed_files().unwrap();
        assert_eq!(changed, ["cards/a.toml", "cards/b.toml"]);
        assert_eq!(describe("Edit", &changed), "Edit cards/a.toml, cards/b.toml");
        history.commit(&describe("Edit", &changed)).unwrap().unwrap();

        let log = history.file_log("cards/a.toml", 0, 20).unwrap();
        assert_eq!(log.len(), 2);
        // The History tab's count, and what isn't a version yet.
        assert_eq!(history.file_count("cards/a.toml").unwrap(), 2);
        assert_eq!(history.file_count("cards/b.toml").unwrap(), 1);
        assert_eq!(history.file_count("cards/none.toml").unwrap(), 0);
        std::fs::write(root.join("cards/b.toml"), "name = \"B2\"\n").unwrap();
        let files = ["cards/a.toml".to_string(), "cards/b.toml".to_string()];
        assert_eq!(history.uncommitted(&files).unwrap(), ["cards/b.toml".to_string()].into());
        history.commit("Edit b").unwrap().unwrap();
        assert!(history.uncommitted(&files).unwrap().is_empty());
        assert_eq!(history.file_count("cards/b.toml").unwrap(), 2);
        assert_eq!(log[0].message, "Edit cards/a.toml, cards/b.toml");
        assert_eq!(log[1].id, first);
        assert_eq!(history.file_at(&first, "cards/a.toml").unwrap().unwrap(), b"name = \"A\"\n");
        assert_eq!(history.file_at(&first, "cards/b.toml").unwrap(), None);
        assert_eq!(history.file_at(&first, "export/x.xml").unwrap(), None, "export/ isn't recorded");

        let outer_log = Command::new("git").args(["log", "--oneline"]).current_dir(outer.path()).output().unwrap();
        assert!(!outer_log.status.success() || outer_log.stdout.is_empty(), "the outer repository has no commits");
    }

    #[test]
    fn logs_commits_with_their_files_and_authors() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("cards")).unwrap();
        std::fs::write(root.join("set.toml"), "name = \"S\"\n").unwrap();
        let history = History::open(root).unwrap();
        history.commit("Snapshot").unwrap();
        std::fs::write(root.join("cards/a.toml"), "name = \"A\"\n").unwrap();
        history.commit_by("Agent: created cards/a.toml", Author::Agent).unwrap();
        std::fs::remove_file(root.join("set.toml")).unwrap();
        std::fs::write(root.join("cards/a.toml"), "name = \"A2\"\n").unwrap();
        history.commit("Edit").unwrap();

        let log = history.log(0, 10).unwrap();
        // A commit's message, author and files with their status letters.
        type Summary<'a> = (&'a str, Author, Vec<(char, &'a str)>);
        let summary: Vec<Summary> = log
            .iter()
            .map(|c| {
                (c.entry.message.as_str(), c.entry.author, c.files.iter().map(|(s, f)| (*s, f.as_str())).collect())
            })
            .collect();
        assert_eq!(
            summary,
            [
                ("Edit", Author::You, vec![('M', "cards/a.toml"), ('D', "set.toml")]),
                ("Agent: created cards/a.toml", Author::Agent, vec![('A', "cards/a.toml")]),
                ("Snapshot", Author::You, vec![('A', "set.toml")]),
            ]
        );
        // Paging.
        assert_eq!(history.log(1, 1).unwrap()[0].entry.message, "Agent: created cards/a.toml");
        assert_eq!(log[1].entry.who.label(), "You via Agent (Agent)", "an agent change without a mark");
        let page = history.file_log("cards/a.toml", 1, 5).unwrap();
        assert_eq!(page.len(), 1);
        assert_eq!(page[0].author, Author::Agent);
    }

    #[test]
    fn an_agent_change_records_who_asked_and_which_ai() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let history = History::open(root).unwrap();
        std::fs::write(root.join("set.toml"), "name = \"S\"\n").unwrap();
        history.commit("Snapshot").unwrap();
        // An agent change from before marks: by "Agent", no trailers.
        std::fs::write(root.join("set.toml"), "name = \"S2\"\n").unwrap();
        history.git(&["add", "-A"]).unwrap();
        history.git(&["commit", "-q", "-m", "Agent: updated set.toml", "--author=Agent <agent@x.invalid>"]).unwrap();
        std::fs::write(root.join("set.toml"), "name = \"S3\"\n").unwrap();
        let mark = AgentMark::new("codex", "gpt-5.2-codex", "Fredrik Carlsson <1+fc@users.noreply.github.com>")
            .with_reasoning("high")
            .with_prompt("Rename the set");
        history.commit_as("Agent: updated set.toml", Some(&mark)).unwrap().unwrap();

        // In the commit itself: the person's author and the trailers.
        let raw = history.git(&["log", "-1", "--format=%an <%ae>%n%B"]).unwrap();
        assert_eq!(
            raw.trim_end(),
            format!(
                "{DEFAULT_NAME} <{DEFAULT_EMAIL}>\nAgent: updated set.toml\n\nAgent: codex\nModel: gpt-5.2-codex\n\
                     Reasoning: high\nRequested-by: Fredrik Carlsson <1+fc@users.noreply.github.com>\n\
                     Prompt: Rename the set"
            )
        );
        let log = history.file_log("set.toml", 0, 10).unwrap();
        assert_eq!(log[0].message, "Agent: updated set.toml");
        assert_eq!(log[0].author, Author::Agent);
        assert_eq!(log[0].who.label(), "You via Agent (Codex gpt-5.2-codex · high)");
        assert_eq!(log[1].who, crate::news::Who::Agent, "the old one still says Agent");
        assert_eq!(log[1].author, Author::Agent);
        assert_eq!(log[2].who, crate::news::Who::You);
    }

    #[test]
    fn restoring_a_version_is_a_new_entry() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let history = History::open(root).unwrap();
        for rules in ["Flying", "Vigilance", "Trample"] {
            std::fs::write(root.join("set.toml"), format!("rules = \"{rules}\"\n")).unwrap();
            history.commit(&format!("Edit {rules}")).unwrap();
        }
        let log = history.file_log("set.toml", 0, 10).unwrap();
        let oldest = &log[2];
        let text = history.file_at(&oldest.id, "set.toml").unwrap().unwrap();
        std::fs::write(root.join("set.toml"), &text).unwrap();
        history.commit("Restore set.toml").unwrap().unwrap();
        let log = history.file_log("set.toml", 0, 10).unwrap();
        assert_eq!(log.len(), 4, "the older versions stay");
        assert_eq!(history.file_count("set.toml").unwrap(), 4);
        assert_eq!(log[0].message, "Restore set.toml");
        assert_eq!(history.file_at(&log[0].id, "set.toml").unwrap().unwrap(), b"rules = \"Flying\"\n");
    }

    #[test]
    fn coalesces_bursts() {
        let start = std::time::Instant::now();
        let s = std::time::Duration::from_secs;
        // One change: due IDLE_DELAY later.
        assert_eq!(commit_due(start, start), start + IDLE_DELAY);
        // Changes keep coming: each pushes it back…
        assert_eq!(commit_due(start, start + s(3)), start + s(3) + IDLE_DELAY);
        // …but never past MAX_WAIT after the first.
        assert_eq!(commit_due(start, start + s(58)), start + MAX_WAIT);
        assert_eq!(commit_due(start, start + s(90)), start + s(90));
    }

    #[test]
    fn describes_changes() {
        assert_eq!(describe("Edit", &["cards/a.toml".into()]), "Edit cards/a.toml");
        let many: Vec<String> = (0..5).map(|i| format!("cards/{i}.toml")).collect();
        assert_eq!(describe("Edit", &many), "Edit 5 files");
    }
}
