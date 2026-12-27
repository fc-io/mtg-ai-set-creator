//! The set's recent changes for the model (`docs/agent.md`, "Recent
//! changes"): its last [`COMMITS`] history commits of the past
//! [`DAYS`] days, newest first, each with when, who (the user, another
//! person, or the agent and who asked), the request it came from (the
//! commit's `Prompt` trailer, `card::attribution`) and, per card, the
//! fields it set, before → after; renames, archives and undos say so.
//! A follow-up ("do the same for blue", "and the uncommons too") then
//! finds what was done without the user re-explaining it. Set News reads
//! the same commits (`card::news::load`).
//!
//! A commit never changes, so what it changed is read once per process
//! ([`CACHE`]); the list itself is one `git log`.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use card::history::History;
use card::news::{Change, NewsCommit, Who};

use super::super::review::{FieldChange, field_diff};

/// How many commits the model sees.
pub const COMMITS: usize = 8;
/// How far back, in days.
pub const DAYS: i64 = 7;
/// The files of one commit listed; the rest are counted.
const FILES: usize = 4;
/// A value is cut to this many characters.
const VALUE_CHARS: usize = 120;
/// The part's size at most, in characters.
pub const MAX_CHARS: usize = 4_000;

/// One commit.
#[derive(Clone, Debug, PartialEq)]
pub struct RecentCommit {
    pub id: String,
    /// Seconds since 1970.
    pub time: i64,
    /// Who: "the user", "@anna-b"; for the agent's, who asked.
    pub who: String,
    /// The agent made it.
    pub agent: bool,
    /// What was asked (an agent commit's `Prompt`).
    pub asked: Option<String>,
    /// An Undo of an agent answer ("Undo Agent: …").
    pub undo: bool,
    /// A Redo of one undone ("Redo Agent: …"): the answer stands again.
    pub redo: bool,
    /// The commit's summary line.
    pub message: String,
    pub files: Vec<RecentFile>,
    /// Files changed beyond those listed.
    pub more: usize,
}

/// What a commit did to one file.
#[derive(Clone, Debug, PartialEq)]
pub struct RecentFile {
    /// Relative to the set.
    pub file: String,
    pub change: Change,
    /// The card's (or page's) name, when it has one.
    pub name: Option<String>,
    /// A card's fields, before → after (a change, not a new card).
    pub fields: Vec<FieldChange>,
}

/// A commit's listed files and how many more, by set and commit id.
type Cached = HashMap<(PathBuf, String), (Vec<RecentFile>, usize)>;
static CACHE: LazyLock<Mutex<Cached>> = LazyLock::new(Default::default);

/// The files whose changes are worth telling the model: cards, lore
/// pages, keywords, art styles, the Agent Instructions.
fn listed(file: &str) -> bool {
    let kind = card::news::ItemKind::of(file);
    kind.is_some_and(|kind| kind != card::news::ItemKind::Template) || file == super::notes::NOTES_FILE
}

/// The last [`COMMITS`] commits of the past [`DAYS`] days, newest first,
/// with what each changed. Empty when the history can't be read.
pub fn collect(history: &History) -> Vec<RecentCommit> {
    let since = super::super::threads::now() as i64 - DAYS * 86_400;
    let Ok(commits) = card::news::load(history, since) else { return Vec::new() };
    of_commits(history, &commits)
}

/// [`collect`] from `commits`, the history's commits of the past
/// [`DAYS`] days or more ([`card::news::load`]), newest first.
pub fn of_commits(history: &History, commits: &[NewsCommit]) -> Vec<RecentCommit> {
    let since = super::super::threads::now() as i64 - DAYS * 86_400;
    let commits: Vec<NewsCommit> = card::news::since(commits, since)
        .iter()
        .filter(|commit| commit.files.iter().any(|(_, file)| listed(file)) && !is_import(commit))
        .take(COMMITS)
        .cloned()
        .collect();
    let files = files_of_each(history, &commits);
    commits.into_iter().zip(files).map(|(commit, (files, more))| of_commit(commit, files, more)).collect()
}

/// [`files_of`] each commit, from the cache or read (all in one go).
fn files_of_each(history: &History, commits: &[NewsCommit]) -> Vec<(Vec<RecentFile>, usize)> {
    let key = |commit: &NewsCommit| (history.root().to_path_buf(), commit.id.clone());
    let cached: Vec<Option<(Vec<RecentFile>, usize)>> =
        commits.iter().map(|commit| CACHE.lock().ok().and_then(|cache| cache.get(&key(commit)).cloned())).collect();
    let wanted: Vec<(String, String)> = commits
        .iter()
        .zip(&cached)
        .filter(|(_, cached)| cached.is_none())
        .flat_map(|(commit, _)| reads(commit).into_iter().flat_map(|(before, after)| [before, after]).flatten())
        .collect();
    let mut texts = history.files_at(&wanted).into_iter().map(|bytes| String::from_utf8(bytes.ok().flatten()?).ok());
    commits
        .iter()
        .zip(cached)
        .map(|(commit, cached)| {
            cached.unwrap_or_else(|| {
                let found = files_of(commit, &mut texts);
                if let Ok(mut cache) = CACHE.lock() {
                    cache.insert(key(commit), found.clone());
                }
                found
            })
        })
        .collect()
}

/// The listed files of `commit` (at most [`FILES`]) with their change.
fn shown_files(commit: &NewsCommit) -> impl Iterator<Item = &(Change, String)> {
    commit.files.iter().filter(|(_, file)| listed(file)).take(FILES)
}

/// A version to read, `(revision, file)`, if there is one.
type Read = Option<(String, String)>;

/// What [`files_of`] reads of each of `commit`'s files: its version
/// before the commit and in it.
fn reads(commit: &NewsCommit) -> Vec<(Read, Read)> {
    let parent = format!("{}^", commit.id);
    let at = |id: &str, file: &str| Some((id.to_string(), file.to_string()));
    shown_files(commit)
        .map(|(change, file)| match change {
            Change::Added => (None, at(&commit.id, file)),
            Change::Deleted => (at(&parent, file), None),
            Change::Renamed { from } => (at(&parent, from), at(&commit.id, file)),
            Change::Modified => (at(&parent, file), at(&commit.id, file)),
        })
        .collect()
}

/// A commit that only adds many files: the set's first snapshot, an
/// import, a copied folder. Nothing a follow-up refers to.
fn is_import(commit: &NewsCommit) -> bool {
    commit.files.len() > IMPORT_FILES && commit.files.iter().all(|(change, _)| *change == Change::Added)
}

/// A commit adding more files than this, and nothing else, is an import.
const IMPORT_FILES: usize = 12;

fn of_commit(commit: NewsCommit, files: Vec<RecentFile>, more: usize) -> RecentCommit {
    let (who, agent, asked) = match &commit.who {
        Who::ViaAgent { by, mark } => {
            let prompt = mark.prompt.trim();
            (asked_by(by), true, (!prompt.is_empty()).then(|| prompt.to_string()))
        }
        Who::Agent => ("the user".into(), true, None),
        Who::You => ("the user".into(), false, None),
        Who::Person(name) => (name.clone(), false, None),
    };
    RecentCommit {
        undo: super::rejected::is_undo(&commit),
        redo: super::rejected::is_redo(&commit),
        id: commit.id,
        time: commit.time,
        who,
        agent,
        asked,
        message: commit.message,
        files,
        more,
    }
}

fn asked_by(by: &Who) -> String {
    match by {
        Who::Person(name) => name.clone(),
        _ => "the user".into(),
    }
}

/// The listed files of `commit` (at most [`FILES`]) and how many more,
/// their versions the next of `texts` as [`reads`] asks for them.
fn files_of(commit: &NewsCommit, texts: &mut impl Iterator<Item = Option<String>>) -> (Vec<RecentFile>, usize) {
    let more = commit.files.iter().filter(|(_, file)| listed(file)).count().saturating_sub(FILES);
    let files = shown_files(commit)
        .zip(reads(commit))
        .map(|((change, file), (before, after))| {
            let is_card = card::news::ItemKind::of(file) == Some(card::news::ItemKind::Card);
            let before = before.and_then(|_| texts.next().flatten());
            let after = after.and_then(|_| texts.next().flatten());
            let name = after.as_deref().or(before.as_deref()).and_then(|text| name_of(file, text));
            let fields = match (change, &before, &after) {
                (Change::Modified | Change::Renamed { .. }, Some(before), Some(after)) if is_card => {
                    field_diff(before, after)
                }
                _ => Vec::new(),
            };
            RecentFile { file: file.clone(), change: change.clone(), name, fields }
        })
        .collect();
    (files, more)
}

/// A card's name, or a Markdown page's title.
fn name_of(file: &str, text: &str) -> Option<String> {
    if file.ends_with(".md") {
        return text.lines().find_map(|line| line.strip_prefix("# ")).map(|title| title.trim().to_string());
    }
    let table: toml::Table = text.parse().ok()?;
    table.get("name").and_then(toml::Value::as_str).map(str::to_string)
}

/// The part for `commits` (`now`: seconds since 1970; 0 leaves the times
/// out, for the session's hash); empty when there are none.
/// AI prompt: agent-recent-changes
pub fn prompt_section(commits: &[RecentCommit], now: i64) -> String {
    if commits.is_empty() {
        return String::new();
    }
    let mut out = String::from(
        "\n# Recent changes (the set's history, newest first: when, who, the request each came from, and what it \
         changed, before → after; a follow-up such as \"do the same for blue\" means the latest of these)\n",
    );
    for commit in commits {
        let block = commit_lines(commit, now);
        if out.len() + block.len() > MAX_CHARS {
            let _ = writeln!(out, "- … older changes left out");
            break;
        }
        out.push_str(&block);
    }
    out
}

fn commit_lines(commit: &RecentCommit, now: i64) -> String {
    let when = if now > 0 {
        format!("{}, ", super::super::threads::ago(commit.time.max(0) as u64, now as u64))
    } else {
        String::new()
    };
    let who = match (commit.agent, &commit.asked) {
        (true, Some(asked)) => format!("your answer to {} (asked by {})", cut_quoted(asked, 200), commit.who),
        (true, None) => "your answer".to_string(),
        (false, _) if commit.undo => format!("{} undid your answer ({})", commit.who, commit.message),
        (false, _) if commit.redo => {
            format!("{} took that undo back, so your answer stands again ({})", commit.who, commit.message)
        }
        (false, _) => commit.who.clone(),
    };
    let mut out = format!("- {when}{who}:\n");
    for file in &commit.files {
        let name = file.name.as_ref().map(|name| format!(" ({name})")).unwrap_or_default();
        let what = match &file.change {
            Change::Added => "new".to_string(),
            Change::Deleted => "archived".to_string(),
            Change::Renamed { from } => format!("renamed from {from}"),
            Change::Modified => String::new(),
        };
        let fields: Vec<String> = file
            .fields
            .iter()
            .map(|field| format!("{}: {} → {}", field.field, value(&field.before), value(&field.after)))
            .collect();
        let detail = match (what.is_empty(), fields.is_empty()) {
            (true, true) => "changed".to_string(),
            (true, false) => fields.join("; "),
            (false, true) => what,
            (false, false) => format!("{what}; {}", fields.join("; ")),
        };
        let _ = writeln!(out, "  - {}{name}: {detail}", file.file);
    }
    if commit.more > 0 {
        let _ = writeln!(out, "  - and {} more files", commit.more);
    }
    out
}

/// A value as the model reads it: quoted, cut; "(none)" for no value.
fn value(value: &Option<String>) -> String {
    match value {
        Some(text) => cut_quoted(text, VALUE_CHARS),
        None => "(none)".into(),
    }
}

/// `text` cut at `chars` characters (with "…"), quoted as JSON.
pub(super) fn cut_quoted(text: &str, chars: usize) -> String {
    let mut cut: String = text.chars().take(chars).collect();
    if cut.len() < text.len() {
        cut.push('…');
    }
    serde_json::to_string(&cut).unwrap_or_default()
}
