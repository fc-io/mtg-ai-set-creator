//! The agent's changes the user rejected (`docs/agent.md`, "Rejected
//! changes"): an answer undone (↶ Undo this reply, an "Undo Agent: …"
//! commit), or a field the agent wrote that the user rewrote within
//! [`REWRITE_WINDOW`]. Each is recorded once, as a negative example,
//! in `.mtg/agent/memory.json` ([`FILE`]: on this computer only, as the
//! chats are) with what the agent wrote, what the user kept and the
//! request it came from. The few most relevant go with a request
//! ("Rejected before", [`prompt_section`]).
//!
//! Found from the set's history ([`scan`]), so an Undo, an edit in the
//! card's tab or one from another program all count, and nothing is
//! hooked into the editors. When the same kind of edit repeats
//! ([`REPEATS`] times: the agent's flavor text shortened, say) the panel
//! suggests a rule for the Agent Instructions ([`super::notes`]), which
//! the user adds with one click or dismisses ([`Suggestion`]); nothing is
//! added by itself. Only kinds the app can name do (undone, emptied,
//! shorter, longer): a plain rewording says nothing a rule could.
//!
//! Fields the app rewrites by itself ([`APP_WRITTEN`]) never count: a
//! change to them says nothing about what the user wants.

use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use card::history::History;
use card::news::{Change, NewsCommit, Who};
use serde::{Deserialize, Serialize};

use super::super::review::field_diff;
use super::recent::cut_quoted;

/// The record, relative to the set.
pub const FILE: &str = ".mtg/agent/memory.json";
/// A user's change to a field the agent wrote this soon after counts as
/// rewriting it (an Undo always counts).
pub const REWRITE_WINDOW: i64 = 2 * 3600;
/// How far back the history is read for them, in days.
pub const DAYS: i64 = 14;
/// The kind of edit that repeats this often suggests a rule.
pub const REPEATS: usize = 3;
/// The most kept: the oldest go.
const MAX_KEPT: usize = 100;
/// Commit ids remembered as read.
const MAX_SCANNED: usize = 500;
/// The most a request shows.
pub const SHOWN: usize = 3;

/// Fields the app itself rewrites soon after the agent writes them, so a
/// change to them is never the user's rejection: none is recorded, and
/// those in older records are dropped when read ([`load`]) and never
/// suggest a rule or go with a request. A face's too ("Back: art").
pub const APP_WRITTEN: &[&str] = &[
    // Renumbering (`card::numbering`) moves a new card from the next free
    // number to its sorted place, as a "Renumber cards" commit.
    "collector_number",
    // Paths to files: a generated art version is set as the card's `art`
    // (`workspace/art_jobs.rs`), and moving, renaming or deleting art
    // rewrites them (`card::moves`, `card::rename`, `card::deleted`).
    "art",
    "card_image",
    // Art version and part override numbers: deleting a version or an
    // override takes it out (`card::deleted`); otherwise a click in the
    // art or part picker, not text.
    "printed_art",
    "parts",
];

/// Whether a change to `field` can be the user's rejection: not one of
/// [`APP_WRITTEN`].
pub fn counts(field: &str) -> bool {
    !APP_WRITTEN.contains(&bare(field))
}

/// How the user rejected a change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// The answer was undone.
    Undone,
    /// The user rewrote the field soon after.
    Rewritten,
}

/// One field of an agent's change the user rejected.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rejection {
    /// The user's commit that rejected it.
    pub id: String,
    /// When, seconds since 1970.
    pub time: i64,
    /// The card file, relative to the set.
    pub file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// As `review::field_diff` names it ("flavor_text", "Back: name").
    pub field: String,
    pub kind: Kind,
    /// What the agent wrote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrote: Option<String>,
    /// What the user kept (none: the field removed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept: Option<String>,
    /// The request the agent's change came from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asked: Option<String>,
}

/// `.mtg/agent/memory.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Record {
    #[serde(default)]
    pub rejected: Vec<Rejection>,
    /// The commits already read, newest last.
    #[serde(default)]
    pub scanned: Vec<String>,
    /// Rules suggested and what the user did: "accepted" or "dismissed",
    /// by [`Suggestion::key`]. Never suggested again.
    #[serde(default)]
    pub suggested: BTreeMap<String, String>,
}

/// A rule for the Agent Instructions that a repeated edit suggests.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion {
    /// "flavor_text shorter".
    pub key: String,
    /// Why, to the user: "You shortened the agent's flavor text 3 times."
    pub why: String,
    /// The instruction as saved, to the agent and as plain to the user
    /// who reads it before adding it: "Keep flavor text short: 12 words at
    /// most." Never "the user".
    pub rule: String,
}

/// What [`scan`] found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scan {
    pub rejected: Vec<Rejection>,
    pub suggestion: Option<Suggestion>,
}

pub fn path(root: &Path) -> PathBuf {
    root.join(FILE)
}

/// The record, without rejections of fields that don't count (recorded
/// before [`APP_WRITTEN`]), so the next save drops them.
pub fn load(root: &Path) -> Record {
    let text = std::fs::read_to_string(path(root)).ok();
    let mut record: Record = text.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
    record.rejected.retain(|rejection| counts(&rejection.field));
    record
}

pub fn save(root: &Path, record: &Record) -> anyhow::Result<()> {
    let path = path(root);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    card::project::atomic_write(&path, &serde_json::to_string_pretty(record)?)?;
    Ok(())
}

/// Reads the history's commits not read yet for rejected changes, records
/// the new ones, and gives them all with the rule a repeat suggests, if
/// any. Runs git: off the main thread.
pub fn scan(history: &History) -> Scan {
    scan_of(history, &commits_of(history))
}

/// The history's commits [`scan`] reads: those of the past [`DAYS`] days
/// ([`card::news::load`]), none when it can't be read.
pub fn commits_of(history: &History) -> Vec<card::news::NewsCommit> {
    let since = super::super::threads::now() as i64 - DAYS * 86_400;
    card::news::load(history, since).unwrap_or_default()
}

/// [`scan`] of `commits` ([`commits_of`]).
pub fn scan_of(history: &History, commits: &[card::news::NewsCommit]) -> Scan {
    let root = history.root().to_path_buf();
    let mut record = load(&root);
    let seen: HashSet<&String> = record.scanned.iter().collect();
    let new: Vec<usize> = (0..commits.len()).filter(|&ix| !seen.contains(&commits[ix].id)).collect();
    if !new.is_empty() {
        let pairs: Vec<Pair> = new.iter().rev().flat_map(|&ix| pairs(commits, ix)).collect();
        record.rejected.extend(rejections(history, commits, &pairs));
        // An Undo taken back rejects nothing any more.
        for &ix in new.iter().filter(|&&ix| is_redo(&commits[ix])) {
            for (_, file) in &commits[ix].files {
                let Some(undo) = undo_of(commits, ix, file) else { continue };
                record.rejected.retain(|rejection| rejection.id != commits[undo].id || rejection.file != *file);
            }
        }
        let over = record.rejected.len().saturating_sub(MAX_KEPT);
        record.rejected.drain(..over);
        record.scanned.extend(new.iter().rev().map(|&ix| commits[ix].id.clone()));
        let over = record.scanned.len().saturating_sub(MAX_SCANNED);
        record.scanned.drain(..over);
        if let Err(err) = save(&root, &record) {
            eprintln!("couldn't save {FILE}: {err:#}");
        }
    }
    let suggestion = suggest(&record);
    Scan { rejected: record.rejected, suggestion }
}

/// ↶ Undo this reply.
pub(super) fn is_undo(commit: &NewsCommit) -> bool {
    commit.message.starts_with("Undo Agent")
}

/// ↷ Redo of an answer undone: it counts as the agent's again, from when
/// the agent made it.
pub(super) fn is_redo(commit: &NewsCommit) -> bool {
    commit.message.starts_with("Redo Agent")
}

/// The commit that changed `file` last before `commits[ix]`.
fn change_before(commits: &[NewsCommit], ix: usize, file: &str) -> Option<usize> {
    let at = commits[ix + 1..].iter().position(|older| older.files.iter().any(|(_, f)| f == file))?;
    Some(ix + 1 + at)
}

/// The Undo of `file` the Redo `commits[ix]` took back.
fn undo_of(commits: &[NewsCommit], ix: usize, file: &str) -> Option<usize> {
    change_before(commits, ix, file).filter(|&undo| is_undo(&commits[undo]))
}

/// The commit whose `file` the user's `commits[ix]` changed: the one before
/// it, or, for a Redo, the one whose Undo that took back.
fn changed_from(commits: &[NewsCommit], ix: usize, file: &str) -> Option<usize> {
    let mut at = change_before(commits, ix, file)?;
    while is_redo(&commits[at]) {
        at = change_before(commits, undo_of(commits, at, file)?, file)?;
    }
    Some(at)
}

/// A card the user's commit `commits[user]` changed after the agent's
/// commit `commits[agent]` changed it last.
struct Pair {
    user: usize,
    agent: usize,
    file: String,
}

/// The cards the user's commit `commits[ix]` changed whose last change
/// before was the agent's within [`REWRITE_WINDOW`] (any time, for an
/// Undo).
fn pairs(commits: &[NewsCommit], ix: usize) -> Vec<Pair> {
    let commit = &commits[ix];
    if commit.who.is_agent() {
        return Vec::new();
    }
    let undo = is_undo(commit);
    let mut out = Vec::new();
    for (change, file) in &commit.files {
        if !matches!(change, Change::Modified) || card::news::ItemKind::of(file) != Some(card::news::ItemKind::Card) {
            continue;
        }
        // The card's change before this one.
        let Some(older) = changed_from(commits, ix, file) else { continue };
        let agent = &commits[older];
        if !agent.who.is_agent() || (!undo && commit.time - agent.time > REWRITE_WINDOW) {
            continue;
        }
        out.push(Pair { user: ix, agent: older, file: file.clone() });
    }
    out
}

/// What the user rejected of the agent's changes in `pairs`: the fields
/// the agent's commit had set that the user's changed. Their versions are
/// read in one go (`History::files_at`).
fn rejections(history: &History, commits: &[NewsCommit], pairs: &[Pair]) -> Vec<Rejection> {
    let wanted: Vec<(String, String)> = pairs
        .iter()
        .flat_map(|pair| {
            let (agent, user) = (&commits[pair.agent].id, &commits[pair.user].id);
            [
                (agent.clone(), pair.file.clone()),
                (user.clone(), pair.file.clone()),
                (format!("{agent}^"), pair.file.clone()),
            ]
        })
        .collect();
    let mut texts = history.files_at(&wanted).into_iter().map(|bytes| String::from_utf8(bytes.ok().flatten()?).ok());
    let mut out = Vec::new();
    for pair in pairs {
        let (wrote, kept, before) = (texts.next().flatten(), texts.next().flatten(), texts.next().flatten());
        let (commit, agent, file) = (&commits[pair.user], &commits[pair.agent], &pair.file);
        let undo = is_undo(commit);
        let (Some(wrote), Some(kept)) = (wrote, kept) else { continue };
        let before = before.unwrap_or_default();
        let agent_fields: HashSet<String> = field_diff(&before, &wrote).into_iter().map(|f| f.field).collect();
        let asked = match &agent.who {
            Who::ViaAgent { mark, .. } if !mark.prompt.trim().is_empty() => Some(mark.prompt.trim().to_string()),
            _ => None,
        };
        let name = kept.parse::<toml::Table>().ok().and_then(|t| t.get("name")?.as_str().map(str::to_string));
        let rejected = field_diff(&wrote, &kept).into_iter().filter(|field| agent_fields.contains(&field.field));
        for field in rejected.filter(|field| counts(&field.field)) {
            out.push(Rejection {
                id: commit.id.clone(),
                time: commit.time,
                file: file.clone(),
                name: name.clone(),
                field: field.field,
                kind: if undo { Kind::Undone } else { Kind::Rewritten },
                wrote: field.before,
                kept: field.after,
                asked: asked.clone(),
            });
        }
    }
    out
}

/// The field without a face's name: "Back: flavor_text" → "flavor_text".
fn bare(field: &str) -> &str {
    field.rsplit(": ").next().unwrap_or(field)
}

fn words(text: Option<&str>) -> usize {
    text.map_or(0, |text| text.split_whitespace().count())
}

/// What kind of edit a rejection was, for spotting repeats.
pub fn category(rejection: &Rejection) -> &'static str {
    let (wrote, kept) = (words(rejection.wrote.as_deref()), words(rejection.kept.as_deref()));
    match rejection.kind {
        Kind::Undone => "undone",
        Kind::Rewritten if kept == 0 => "removed",
        Kind::Rewritten if kept * 4 <= wrote * 3 => "shorter",
        Kind::Rewritten if kept * 3 >= wrote * 4 => "longer",
        Kind::Rewritten => "reworded",
    }
}

/// "flavor text", "rules text", "art prompts".
pub fn label(field: &str) -> String {
    match field {
        "flavor_text" => "flavor text".into(),
        "rules_text" => "rules text".into(),
        "art_prompt" => "art prompts".into(),
        "name" => "card names".into(),
        "type_line" => "type lines".into(),
        "mana_cost" => "mana costs".into(),
        "lang" => "translations".into(),
        other => other.replace('_', " "),
    }
}

/// The rule the first kind of edit made [`REPEATS`] times suggests, of
/// those not suggested before (fields that [`counts`]). A plain rewording
/// ("reworded": neither undone, emptied, shorter nor longer) suggests
/// none: the app can't tell what changed, so it has no rule to offer.
pub fn suggest(record: &Record) -> Option<Suggestion> {
    let mut groups: BTreeMap<String, Vec<&Rejection>> = BTreeMap::new();
    let named = record.rejected.iter().filter(|rejection| category(rejection) != "reworded");
    for rejection in named.filter(|rejection| counts(&rejection.field)) {
        let key = format!("{} {}", bare(&rejection.field), category(rejection));
        groups.entry(key).or_default().push(rejection);
    }
    let (key, group) = groups
        .into_iter()
        .filter(|(key, group)| group.len() >= REPEATS && !record.suggested.contains_key(key))
        .max_by_key(|(_, group)| (group.len(), group.iter().map(|r| r.time).max()))?;
    let field = bare(&group[0].field).to_string();
    let label = label(&field);
    let n = group.len();
    let kept_words: Vec<usize> = group.iter().map(|r| words(r.kept.as_deref())).collect();
    let (why, rule) = match category(group[0]) {
        "undone" => (
            format!("You undid the agent's changes to {label} {n} times."),
            format!("Don't change {label} unless asked."),
        ),
        "removed" => {
            (format!("You removed the agent's {label} {n} times."), format!("Leave {label} empty unless asked."))
        }
        "shorter" => (
            format!("You shortened the agent's {label} {n} times."),
            format!("Keep {label} short: {} words at most.", kept_words.iter().max().copied().unwrap_or(1).max(1)),
        ),
        "longer" => (
            format!("You lengthened the agent's {label} {n} times."),
            format!("Write fuller {label}: at least {} words.", kept_words.iter().min().copied().unwrap_or(1).max(1)),
        ),
        // "reworded" never gets here.
        _ => return None,
    };
    Some(Suggestion { key, why, rule })
}

/// Records what the user did with suggestion `key`.
pub fn decide(root: &Path, key: &str, accepted: bool) -> anyhow::Result<()> {
    let mut record = load(root);
    record.suggested.insert(key.to_string(), if accepted { "accepted" } else { "dismissed" }.into());
    save(root, &record)
}

/// The few rejections most relevant to a request about the cards `files`
/// (relative to the set) with `message`: those of these cards, then
/// those of a field the message names, then the newest; at most
/// [`SHOWN`], only relevant ones or of the past day, and only fields
/// that [`counts`].
pub fn relevant<'a>(rejected: &'a [Rejection], files: &[String], message: &str, now: i64) -> Vec<&'a Rejection> {
    let message = message.to_lowercase();
    let named = |field: &str| {
        let label = label(bare(field));
        let word = label.split_whitespace().next().unwrap_or_default().trim_end_matches('s').to_string();
        !word.is_empty() && message.contains(&word)
    };
    let mut scored: Vec<(i64, &Rejection)> = rejected
        .iter()
        .filter(|r| counts(&r.field))
        .map(|r| {
            let score = i64::from(files.contains(&r.file)) * 10 + i64::from(named(&r.field)) * 5;
            (score, r)
        })
        .filter(|(score, r)| *score > 0 || now - r.time < 86_400)
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.time.cmp(&a.1.time)));
    let mut out: Vec<&Rejection> = Vec::new();
    for (_, r) in scored {
        // One per card field: the newest.
        if out.len() < SHOWN && !out.iter().any(|seen| seen.file == r.file && seen.field == r.field) {
            out.push(r);
        }
    }
    out
}

/// The part with `shown`; empty for none. AI prompt: agent-rejected
pub fn prompt_section(shown: &[&Rejection]) -> String {
    if shown.is_empty() {
        return String::new();
    }
    let mut out = String::from(
        "\n# Rejected before (your changes the user undid or rewrote soon after: don't make them again; follow \
         what the user kept)\n",
    );
    for r in shown {
        let card = match &r.name {
            Some(name) => format!("{name} ({})", r.file),
            None => r.file.clone(),
        };
        let asked = r.asked.as_ref().map(|asked| format!(", asked {}", cut_quoted(asked, 120))).unwrap_or_default();
        let wrote = r.wrote.as_deref().map_or("(none)".into(), |text| cut_quoted(text, 200));
        let kept = match (r.kind, &r.kept) {
            (Kind::Undone, Some(kept)) => format!("the user undid it, back to {}", cut_quoted(kept, 200)),
            (Kind::Undone, None) => "the user undid it".to_string(),
            (_, Some(kept)) => format!("the user kept {}", cut_quoted(kept, 200)),
            (_, None) => "the user removed it".to_string(),
        };
        let _ = writeln!(out, "- {card} {}{asked}: you wrote {wrote}; {kept}", r.field);
    }
    out
}
