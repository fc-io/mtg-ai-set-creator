//! `read_history`: what changed in a card, a page, a deck, a whole set or a
//! collection, when, by whom and what an agent was asked, each version with
//! what it changed, for "who changed the cost and why?" and before a
//! `restore_version`. The saves of one answer (a deck changed, then moved)
//! are told as one. Reads the history as it is; makes none.

use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Context as _, bail};
use card::history::{Commit, Entry, FileLogs, FileVersions, History};
use card::news::Who;
use card::play::{Library, deck_rel, split_key};
use serde_json::{Value, json};

use super::For;
use super::calls::str_arg;
use super::server::MakeTool;
use crate::agent::play::PlayContext;

/// The versions or saves told, and the most asked for.
const DEFAULT: usize = 10;
const MOST: usize = 40;
/// The files a save names.
const FILES: usize = 6;
/// The changes a version lists.
const CHANGES: usize = 14;
/// Saves of the same request within this many seconds are one answer's.
const ONE_ANSWER: i64 = 15 * 60;
/// The characters of a version's id.
pub(crate) const ID: usize = 10;

pub(crate) fn short(id: &str) -> &str {
    &id[..id.len().min(ID)]
}

/// "Dec 24, 2026 at 10:03", on the person's clock.
pub(crate) fn at(time: i64) -> String {
    let at = chrono::DateTime::from_timestamp(time, 0).unwrap_or_default().with_timezone(&chrono::Local);
    at.format("%a %b %-d, %Y at %H:%M").to_string()
}

/// "Dec 24, 2026", on the person's clock.
pub(crate) fn day(time: i64) -> String {
    let at = chrono::DateTime::from_timestamp(time, 0).unwrap_or_default().with_timezone(&chrono::Local);
    at.format("%b %-d, %Y").to_string()
}

/// Whether two saves, the newer first, are of one answer of an agent's.
fn same_answer(new: &Entry, old: &Entry) -> bool {
    match (&new.who, &old.who) {
        (Who::ViaAgent { mark, .. }, Who::ViaAgent { mark: other, .. }) => {
            new.who == old.who && !mark.prompt.is_empty() && mark == other && new.time - old.time < ONE_ANSWER
        }
        _ => false,
    }
}

/// "You via Agent (Codex …), asked “Make it blue”".
fn who(entry: &Entry) -> String {
    let asked = match &entry.who {
        Who::ViaAgent { mark, .. } if !mark.prompt.is_empty() => format!(", asked “{}”", mark.prompt),
        _ => String::new(),
    };
    format!("{}{asked}", entry.who.label())
}

/// [`versions`] for a person: a line a change, numbered from the first, the
/// saves of one answer as one; no file, key or version's id.
fn shown(title: &str, count: usize, entries: &[(Entry, Vec<String>)]) -> String {
    let mut out = format!("**{title}: {}**\n\n", crate::ui::count(count, "version", "versions"));
    let mut number = count;
    for run in entries.chunk_by(|(new, _), (old, _)| same_answer(new, old)) {
        let first = &run[run.len() - 1].0;
        let by = match &first.who {
            Who::ViaAgent { by, mark } if !mark.prompt.is_empty() => {
                format!("{}, by the agent: “{}”", by.label(), mark.prompt)
            }
            Who::ViaAgent { by, .. } => format!("{}, by the agent", by.label()),
            who => who.label(),
        };
        let numbers =
            if run.len() == 1 { number.to_string() } else { format!("{}–{number}", number + 1 - run.len()) };
        number = number.saturating_sub(run.len());
        let _ = writeln!(out, "- **Version {numbers}**, {}. {by}", at(first.time));
        let changes: Vec<String> = run.iter().rev().flat_map(|(_, changes)| changes.clone()).collect();
        for change in changes.iter().take(CHANGES) {
            let _ = writeln!(out, "  - {}", change.replace('_', " "));
        }
        if changes.len() > CHANGES {
            let _ = writeln!(out, "  - and {} more", changes.len() - CHANGES);
        }
        if changes.is_empty() {
            out.push_str("  - Moved or renamed\n");
        }
    }
    if number > 0 {
        let _ = writeln!(out, "\nAnd {number} older.");
    }
    out
}

/// `entries`, newest first, each with what `line` says of it, the saves of
/// one answer under a line of their own.
fn told<T>(entries: &[(Entry, T)], line: impl Fn(&Entry, &T) -> String) -> String {
    let mut out = String::new();
    for run in entries.chunk_by(|(new, _), (old, _)| same_answer(new, old)) {
        let first = &run[run.len() - 1].0;
        let _ = match run.len() {
            1 => writeln!(out, "- {}, {}", at(first.time), who(first)),
            n => writeln!(out, "- {}, {}, one answer in {n} saves:", at(first.time), who(first)),
        };
        for (entry, more) in run {
            let _ = writeln!(out, "  - version {}: {}{}", short(&entry.id), entry.message, line(entry, more));
        }
    }
    out
}

/// The most versions looked through for one asked for.
const ALL: usize = 2_000;

fn log_of(history: &History, file: &str, limit: usize) -> FileVersions {
    let mut found = history.file_versions(&mut FileLogs::default(), &[(file.to_owned(), limit)]);
    found.pop().unwrap_or_default()
}

/// The versions of `file` in `history`, each with what it changed by `changes`.
fn versions(
    history: &History,
    file: &str,
    title: &str,
    limit: usize,
    changes: &dyn Fn(&str, &str) -> Vec<String>,
    reader: For,
) -> anyhow::Result<String> {
    let found = log_of(history, file, limit + 1);
    if found.log.is_empty() {
        return Ok(format!("{title} has no saved versions yet."));
    }
    let texts: Vec<Option<String>> = found
        .log
        .iter()
        .map(|entry| history.version_at(&entry.id, file).ok().flatten())
        .map(|bytes| bytes.map(|bytes| String::from_utf8_lossy(&bytes).into_owned()))
        .collect();
    let changed = |ix: usize| {
        let (Some(new), old) = (&texts[ix], texts.get(ix + 1)) else { return vec!["it was deleted".to_owned()] };
        match old {
            Some(Some(old)) => changes(old, new),
            Some(None) => vec!["it came back".into()],
            None if found.log.len() <= limit => vec!["the first version".into()],
            None => Vec::new(),
        }
    };
    let entries: Vec<(Entry, Vec<String>)> =
        found.log.iter().take(limit).enumerate().map(|(ix, entry)| (entry.clone(), changed(ix))).collect();
    if reader == For::Person {
        return Ok(shown(title, found.count, &entries));
    }
    let mut out = format!("# The history of {title}: {} versions, newest first\n", found.count);
    if let Some(note) = moved_note(history, file) {
        out.push_str(&note);
    }
    out.push_str(&told(&entries, |_, changes| {
        let more = changes.len().saturating_sub(CHANGES);
        let mut line = changes[..changes.len().min(CHANGES)].join("; ");
        if more > 0 {
            let _ = write!(line, "; and {more} more");
        }
        if line.is_empty() { String::new() } else { format!(" ({line})") }
    }));
    if found.count > entries.len() {
        let _ = writeln!(out, "… and {} older (a larger limit shows more)", found.count - entries.len());
    }
    Ok(out)
}

/// What is typed and not in the history yet.
fn moved_note(history: &History, file: &str) -> Option<String> {
    let waits = history.uncommitted(&[file.to_owned()]).ok()?.contains(file);
    waits.then(|| "It has changes since that aren't saved in the history yet.\n".to_owned())
}

/// The last saves of `history`, whatever they changed.
fn saves(
    history: &History,
    title: &str,
    limit: usize,
    reader: For,
    name: &dyn Fn(&str) -> Option<String>,
) -> anyhow::Result<String> {
    let log = history.log(0, limit)?;
    if log.is_empty() {
        return Ok(format!("{title} has no history yet."));
    }
    let entries: Vec<(Entry, Vec<(char, String)>)> =
        log.into_iter().map(|Commit { entry, files }| (entry, files)).collect();
    if reader == For::Person {
        let mut out = format!("**The last changes to {title}**\n\n");
        for run in entries.chunk_by(|(new, _), (old, _)| same_answer(new, old)) {
            let first = &run[run.len() - 1].0;
            let mut names: Vec<String> = Vec::new();
            for (_, file) in run.iter().flat_map(|(_, files)| files) {
                if let Some(name) = name(file).filter(|name| !names.contains(name)) {
                    names.push(name);
                }
            }
            let what = if names.is_empty() { "other files".to_owned() } else { super::some_of(&names, FILES) };
            let asked = match &first.who {
                Who::ViaAgent { mark, .. } if !mark.prompt.is_empty() => format!(", by the agent: “{}”", mark.prompt),
                Who::ViaAgent { .. } => ", by the agent".to_owned(),
                _ => String::new(),
            };
            let who = match &first.who {
                Who::ViaAgent { by, .. } => by.label(),
                who => who.label(),
            };
            let _ = writeln!(out, "- {}. {who}{asked}\n  - {what}", at(first.time));
        }
        return Ok(out);
    }
    let list = told(&entries, |_, files| {
        let names: Vec<String> = files.iter().take(FILES).map(|(status, file)| format!("{status} {file}")).collect();
        let more = files.len().saturating_sub(FILES);
        let more = if more > 0 { format!(" and {more} more") } else { String::new() };
        if names.is_empty() { String::new() } else { format!(" ({}{more})", names.join(", ")) }
    });
    Ok(format!("# The last changes to {title}, newest first (A added, M changed, D gone, R renamed)\n{list}"))
}

fn limit(args: &Value) -> usize {
    args.get("limit").and_then(Value::as_u64).map_or(DEFAULT, |n| n as usize).clamp(1, MOST)
}

/// Of the set at `root`: `file`, relative to it, or everything.
pub(super) fn set(root: &Path, file: Option<(String, String)>, args: &Value, reader: For) -> anyhow::Result<String> {
    let history = History::open_existing(root).context("the set has no history yet")?;
    let Some((file, title)) = file else {
        let name = |file: &str| crate::agent::archiving::name_of(root, file);
        return saves(&history, "the set", limit(args), reader, &name);
    };
    let changes = |old: &str, new: &str| match file.ends_with(".toml") {
        true => crate::agent::actions::field_changes(old, new),
        false => crate::agent::lore::line_changes(old, new),
    };
    versions(&history, &file, &title, limit(args), &changes, reader)
}

/// The history the deck `key` is in, and its file there.
pub(crate) fn of_deck(library: &Library, key: &str) -> anyhow::Result<(History, String)> {
    let (folder, _) = split_key(key).with_context(|| format!("{key} isn't in a collection"))?;
    let home = library.collection_dir(folder);
    let path = library.root().join(deck_rel(key));
    let file = card::paths::try_rel(&home, &path).context("the deck isn't in its collection")?;
    Ok((History::open_existing(&home).context("the collection has no history yet")?, file))
}

/// Of the Play library: a deck, or the open (or named) collection.
pub(super) fn library(root: &Path, folder: Option<&str>, args: &Value, reader: For) -> anyhow::Result<String> {
    let library = Library::at(root);
    let play = PlayContext::of_library(&library, folder)?;
    if let Some(name) = str_arg(args, "of") {
        let key = crate::agent::play::reading::key_of(&play, name)?;
        let (history, file) = of_deck(&library, &key)?;
        let title = play.key_name(&key);
        if reader == For::Person {
            let pool = crate::agent::play::reading::drawn(&play, &key)?.pool;
            let changes = |old: &str, new: &str| crate::agent::play::written::changed_in(old, new, &pool);
            return versions(&history, &file, &title, limit(args), &changes, reader);
        }
        return versions(&history, &file, &title, limit(args), &crate::agent::play::written::changed, reader);
    }
    let named = str_arg(args, "collection");
    let wanted = |own: &&card::play::Collection| match named {
        Some(name) => own.name.eq_ignore_ascii_case(name) || own.folder == name,
        None => folder.is_none_or(|folder| own.folder == folder),
    };
    let found: Vec<&card::play::Collection> = play.collections.iter().filter(wanted).collect();
    match (found.as_slice(), named) {
        ([], Some(name)) => bail!("there is no collection {name}"),
        ([], None) => bail!("there is no collection yet"),
        (list, _) => {
            let mut out = Vec::new();
            for collection in list {
                let history = History::open_existing(&library.collection_dir(&collection.folder));
                let title = format!("the collection {}", collection.name);
                out.push(match history {
                    Ok(history) => {
                        let name = |file: &str| {
                            let key = card::play::key_of_rel(&format!("collections/{}/{file}", collection.folder))?;
                            Some(play.key_name(&key).trim_end_matches(&format!(" in {}", collection.name)).to_owned())
                        };
                        saves(&history, &title, limit(args), reader, &name)?
                    }
                    Err(_) => format!("{title} has no history yet."),
                });
            }
            Ok(out.join("\n"))
        }
    }
}

pub(super) fn tool(tool: &MakeTool, play: bool) -> Value {
    let text = |description: &str| json!({"type": "string", "description": description});
    let of = match play {
        true => "The deck's name; left out, the last changes to the whole collection.",
        false => {
            "A card's file or name, a lore page, goals.toml or set.toml; left out, the last changes to the whole set."
        }
    };
    let mut properties = json!({"of": text(of), "limit": {"type": "integer", "minimum": 1, "maximum": MOST,
        "description": format!("Default {DEFAULT}.")}});
    if play {
        properties["collection"] = text("Without of: this collection's.");
    }
    tool(
        "read_history",
        "Read the history",
        "What changed, when, by whom and what an agent was asked, newest first: each version with what it changed (before → after) and its id, for restore_version.",
        properties,
        &[],
    )
}

/// The full id of the version of `file` that starts with `asked`, or
/// "previous": the one before the newest.
pub(crate) fn version(history: &History, file: &str, asked: &str) -> anyhow::Result<Entry> {
    let log = log_of(history, file, ALL).log;
    let asked = asked.trim().to_lowercase();
    if asked == "previous" {
        return log.into_iter().nth(1).context("it has no earlier version");
    }
    // Its number, from the first, as a person is told it.
    if let Some(number) = asked.parse::<usize>().ok().filter(|_| asked.len() < 6) {
        let at = log.len().checked_sub(number).filter(|_| number > 0);
        return at.and_then(|at| log.into_iter().nth(at)).with_context(|| format!("it has no version {number}"));
    }
    let known = asked.len() >= 6 && asked.bytes().all(|b| b.is_ascii_hexdigit());
    let found = log.into_iter().find(|entry| known && entry.id.starts_with(&asked));
    found.with_context(|| format!("it has no version {asked}: read_history gives them"))
}
