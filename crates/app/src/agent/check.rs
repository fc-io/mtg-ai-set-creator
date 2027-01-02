//! Checking an answer's changes once they are written, so the model sees
//! whether what it wrote is valid, as a coding harness compiles and tests
//! after each edit (`docs/agent.md`, "Checking the agent's changes"). The
//! panel runs [`check`] on the files an answer created or updated
//! ([`crate::agent::panel`]'s `repair`), and when it finds problems sends
//! one repair round ([`repair_request`]) in the same chat.
//!
//! Each file the answer created or updated is checked:
//!
//! - a card file: it parses; its lints ([`card::lint::lint_for_set`],
//!   errors and warnings, art prompts' language and style words among
//!   them); and its text fits the frame at a readable size
//!   ([`card_render::fit`]);
//! - a deck or collection of the Play library: what its preview says of it
//!   ([`super::play::check`]);
//! - any other TOML file (a keyword, a print run, an art style): it
//!   parses; `checks.toml`, the set's own checks, also has no wrong check.
//!
//! Only problems the answer brought count: a card's lints and overflows
//! are compared with those of its text before the answer ([`Applied::before`];
//! a new card had none), and a problem it already had counts only when the
//! answer changed a field the problem is about ([`problem_fields`]). So a
//! card's old issues the user didn't ask about never start a repair.

use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use card::lint::{Lint, Severity};
use card::{Card, SetMeta};
use card_render::fit::{Overflow, Part};

use super::Applied;

/// The most repair rounds after one answer (each round of a big job is
/// an answer): one, then what is left shows as it is.
pub const REPAIR_ROUNDS: usize = 1;

/// How a repair round's message starts; the stub knows it by this.
pub const REPAIR_REQUEST: &str = "The app checked the files your last answer wrote and found problems.";

/// The most problems one repair message lists.
const MAX_LISTED: usize = 40;

/// One problem in a file.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    /// The lint's id, `parse` (the file doesn't parse) or `text-fit`.
    pub id: String,
    pub error: bool,
    pub message: String,
    /// How to fix it: the lint's fix, or what to change.
    pub fix: Option<String>,
}

/// The problems of one file.
#[derive(Clone, Debug, PartialEq)]
pub struct FileProblems {
    /// Relative to the set.
    pub file: String,
    /// The card's name, when it is a card that parses.
    pub name: Option<String>,
    pub problems: Vec<Problem>,
    /// The card's fields the user wrote, when the agent wrote others
    /// ([`super::memory::authorship`]): the repair leaves them alone
    /// unless the problem is in them.
    pub user_written: Vec<String>,
}

/// How many problems `found` has.
pub fn count(found: &[FileProblems]) -> usize {
    found.iter().map(|file| file.problems.len()).sum()
}

/// "1 problem", "3 problems".
pub fn problems(n: usize) -> String {
    match n {
        1 => "1 problem".into(),
        n => format!("{n} problems"),
    }
}

/// The files `applied` created or updated, each with its text before the
/// first change (`None`: created), in order.
pub fn written(applied: &[Applied]) -> Vec<(PathBuf, Option<String>)> {
    let mut out: Vec<(PathBuf, Option<String>)> = Vec::new();
    for chip in applied {
        // A deck moved after it was changed is checked where it is.
        if chip.verb == "Moved" {
            let moved = |path: &Path| {
                let (from, to) = chip.moved.first()?;
                path.strip_prefix(from).ok().map(|rest| match rest.as_os_str().is_empty() {
                    true => to.clone(),
                    false => to.join(rest),
                })
            };
            out.iter_mut().for_each(|(path, _)| *path = moved(path).unwrap_or_else(|| path.clone()));
        }
        if !matches!(chip.verb, "Created" | "Updated") {
            continue;
        }
        let before = if chip.verb == "Created" { None } else { chip.before.clone() };
        match out.iter_mut().find(|(path, _)| *path == chip.path) {
            // Made by this answer: it had no text before.
            Some(seen) if chip.verb == "Created" => seen.1 = None,
            Some(_) => {}
            None => out.push((chip.path.clone(), before)),
        }
    }
    out
}

/// The problems the answer that made `applied` brought to the set at
/// `root`, file by file; nothing when all is well.
pub fn check(root: &Path, applied: &[Applied]) -> Vec<FileProblems> {
    let files = written(applied);
    if files.is_empty() {
        return Vec::new();
    }
    // What the repair round's request may carry ([`super::linked`]).
    let set = super::linked::load_set(root).unwrap_or_default();
    // A deck's format's cards, read (or found kept) once for every deck.
    let mut pools = super::play::check::Pools::default();
    let mut found: Vec<FileProblems> = files
        .into_iter()
        .filter_map(|(path, before)| {
            let path = if path.is_absolute() { path } else { root.join(path) };
            check_file(root, &set, &path, before.as_deref(), &mut pools)
        })
        .collect();
    // Who wrote the fields of the cards with problems, from the history.
    if let Some(history) = super::memory::history_of(root) {
        let cards: Vec<(usize, (String, String))> = (found.iter().enumerate())
            .filter(|(_, file)| file.name.is_some())
            .filter_map(|(ix, file)| Some((ix, (file.file.clone(), super::linked::read(&root.join(&file.file))?))))
            .collect();
        let texts: Vec<(String, String)> = cards.iter().map(|(_, card)| card.clone()).collect();
        for ((ix, _), authorship) in cards.iter().zip(super::memory::authorship::of_each(&history, &texts)) {
            if let Some(authorship) = authorship.filter(super::memory::authorship::Authorship::is_mixed) {
                found[*ix].user_written = authorship.user;
            }
        }
    }
    found
}

/// The problems the answer brought to the file at `path`, whose text was
/// `before` it.
fn check_file(
    root: &Path,
    set: &SetMeta,
    path: &Path,
    before: Option<&str>,
    pools: &mut super::play::check::Pools,
) -> Option<FileProblems> {
    if path.extension().is_none_or(|ext| ext != "toml") {
        return None;
    }
    let text = super::linked::read(path)?;
    let file = card::paths::rel(root, path);
    let play = super::play::check::is_play_file(&file)
        .then(|| super::play::check::problems_with(root, &file, &text, before, pools));
    let found = |name, problems: Vec<Problem>| {
        (!problems.is_empty()).then_some(FileProblems { file, name, problems, user_written: Vec::new() })
    };
    if let Some(problems) = play {
        return found(None, problems);
    }
    if !card::project::is_card_file(path) {
        let mut problem = text.parse::<toml::Table>().err().map(|err| parse_problem("TOML", &err.to_string()));
        if problem.is_none() && path == root.join(card::checks::CHECKS_FILE) {
            problem = card::checks::parse(&text).file_lint().map(|lint| Problem {
                fix: Some("Write the check again as docs/checks.md describes it.".into()),
                ..lint_problem(&lint)
            });
        }
        return found(None, problem.into_iter().collect());
    }
    let card = match set.parse_card(&text) {
        Ok(card) => card,
        Err(err) => return found(None, vec![parse_problem("a card", err.message())]),
    };
    let old = before.and_then(|before| set.parse_card(before).ok());
    let changed = changed_fields(before, &text);
    let touched = |fields: &[&str]| fields.iter().any(|field| changed.contains(*field));
    let mut problems = Vec::new();
    let old_lints: HashSet<(&str, String)> = old
        .as_ref()
        .map(|old| lints(old, set).into_iter().map(|lint| (lint.id, lint.message)).collect())
        .unwrap_or_default();
    for lint in lints(&card, set) {
        let new = !old_lints.contains(&(lint.id, lint.message.clone()));
        if new || touched(problem_fields(lint.id)) || touched(&set.checks.fields(lint.id)) {
            problems.push(lint_problem(&lint));
        }
    }
    let old_overflows: Vec<(usize, Part)> = old
        .as_ref()
        .map(|old| overflows(old, set, root).into_iter().map(|o| (o.face, o.part)).collect())
        .unwrap_or_default();
    for overflow in overflows(&card, set, root) {
        let new = !old_overflows.contains(&(overflow.face, overflow.part));
        if new || touched(overflow_fields(overflow.part)) {
            problems.push(overflow_problem(&overflow));
        }
    }
    found(Some(card.name.clone()), problems)
}

/// The card's errors and warnings (no suggestions).
fn lints(card: &Card, set: &SetMeta) -> Vec<Lint> {
    card::lint::lint_for_set(card, set).into_iter().filter(|lint| lint.severity != Severity::Info).collect()
}

fn overflows(card: &Card, set: &SetMeta, root: &Path) -> Vec<Overflow> {
    card_render::fit::overflows(card, set, root)
}

/// The fields a lint is about ([`super::lint_texts::lint_fields`], and
/// those of the lints of a missing value); empty: none clear, so a lint
/// the card had before never counts.
pub fn problem_fields(id: &str) -> &'static [&'static str] {
    match id {
        "missing-art-prompt" => &["art_prompt"],
        "pt-missing" => &["type_line", "power", "toughness"],
        "loyalty-missing" => &["type_line", "loyalty"],
        "cardname" | "empty-rules" => &["rules_text"],
        _ => super::lint_texts::lint_fields(id),
    }
}

fn overflow_fields(part: Part) -> &'static [&'static str] {
    match part {
        Part::Name => &["name"],
        Part::TypeLine => &["type_line"],
        Part::Text => &["rules_text", "flavor_text"],
    }
}

/// The field names whose values differ between the card files `before`
/// (none: a new card, every field) and `after`: the front's and every
/// face's, by name, and the fields of their `[lang.*]` tables.
pub fn changed_fields(before: Option<&str>, after: &str) -> HashSet<String> {
    let parse = |text: &str| text.parse::<toml::Table>().unwrap_or_default();
    let after = parse(after);
    let Some(before) = before.map(parse) else { return all_fields(&after) };
    let mut changed = HashSet::new();
    diff_tables(&before, &after, &mut changed);
    changed
}

fn all_fields(table: &toml::Table) -> HashSet<String> {
    let mut out = HashSet::new();
    diff_tables(&toml::Table::new(), table, &mut out);
    out
}

/// Collects into `out` the keys whose values differ between `a` and `b`,
/// going into `faces` and `lang` tables (their fields count by name).
fn diff_tables(a: &toml::Table, b: &toml::Table, out: &mut HashSet<String>) {
    let keys: HashSet<&String> = a.keys().chain(b.keys()).collect();
    for key in keys {
        let (x, y) = (a.get(key), b.get(key));
        if x == y {
            continue;
        }
        match key.as_str() {
            "faces" => {
                let faces = |v: Option<&toml::Value>| v.and_then(|v| v.as_array()).cloned().unwrap_or_default();
                let (fa, fb) = (faces(x), faces(y));
                for ix in 0..fa.len().max(fb.len()) {
                    let table = |faces: &[toml::Value]| faces.get(ix).and_then(|f| f.as_table()).cloned();
                    diff_tables(&table(&fa).unwrap_or_default(), &table(&fb).unwrap_or_default(), out);
                }
            }
            "lang" => {
                let langs = |v: Option<&toml::Value>| v.and_then(|v| v.as_table()).cloned().unwrap_or_default();
                let (la, lb) = (langs(x), langs(y));
                for code in la.keys().chain(lb.keys()) {
                    let table = |l: &toml::Table| l.get(code).and_then(|t| t.as_table()).cloned().unwrap_or_default();
                    diff_tables(&table(&la), &table(&lb), out);
                }
            }
            _ => {
                out.insert(key.clone());
            }
        }
    }
}

fn parse_problem(what: &str, err: &str) -> Problem {
    let err = err.trim().trim_end_matches('.');
    Problem {
        id: "parse".into(),
        error: true,
        message: format!("The file doesn't parse as {what}: {err}."),
        fix: Some("Write the whole file again as valid TOML (escape \" and \\ inside strings).".into()),
    }
}

fn lint_problem(lint: &Lint) -> Problem {
    Problem {
        id: lint.id.to_string(),
        error: lint.severity == Severity::Error,
        message: lint.message.clone(),
        fix: lint.fix.as_ref().map(fix_words),
    }
}

/// A fix for the repair message: its label, and what it writes in each
/// translation, so the agent fixes every language the same way
/// (`Use "this creature"; lang.sv.rules_text = "…"`).
fn fix_words(fix: &card::lint::Fix) -> String {
    let mut out = fix.label.clone();
    for edit in &fix.edits {
        let (Some(code), Some(value)) = (&edit.lang, &edit.value) else { continue };
        // One line, quoted and escaped as in a TOML basic string.
        out.push_str(&format!("; lang.{code}.{} = {value:?}", edit.field));
    }
    out
}

fn overflow_problem(overflow: &Overflow) -> Problem {
    let fix = match overflow.part {
        Part::Name => "Use a shorter name.",
        Part::TypeLine => "Shorten the type line (fewer or shorter subtypes).",
        Part::Text => {
            "Shorten the rules text or the flavor text (cut the flavor text first) so the card stays readable."
        }
    };
    Problem { id: "text-fit".into(), error: false, message: overflow.message(), fix: Some(fix.into()) }
}

/// The repair round's message: [`REPAIR_REQUEST`], then per file its
/// problems with how to fix each, and how to fix the lints whose fix the
/// agent writes ([`super::lint_texts::how_to_fix`]), once each.
pub fn repair_request(found: &[FileProblems]) -> String {
    let decks = found.iter().all(|file| super::play::check::is_play_file(&file.file));
    // AI prompt: agent-repair
    let cards = format!(
        "{REPAIR_REQUEST} Fix only these problems, in these files, with set_fields (or update_card); change \
         nothing else, and keep the rest of each card as it is. Don't give \"remaining\" or \"more\": this only \
         fixes your last answer. A problem you can't fix without changing what the user asked for: leave it and \
         say why. Fix every language of a card: when a fix changes a field its translation ([lang.sv]) also has, \
         change the translated field the same way (lang.sv.rules_text), and a problem that names a language \
         (\"Swedish: …\") is in that translation.\n"
    );
    let mut out = match decks {
        true => format!("{REPAIR_REQUEST} {}\n", super::play::check::REPAIR),
        false => cards,
    };
    let mut listed = 0;
    let mut ids: BTreeMap<&str, ()> = BTreeMap::new();
    for file in found {
        if listed >= MAX_LISTED {
            break;
        }
        let name = file.name.as_ref().map(|name| format!(" ({name})")).unwrap_or_default();
        let _ = write!(out, "\n{}{name}:\n", file.file);
        if !file.user_written.is_empty() {
            let _ = writeln!(
                out,
                "(Written by the user: {}. Leave these as they are unless the problem is in one of them; fix it in \
                 your own fields first.)",
                file.user_written.join(", ")
            );
        }
        for problem in &file.problems {
            if listed >= MAX_LISTED {
                break;
            }
            listed += 1;
            ids.insert(&problem.id, ());
            let kind = if problem.error { "error" } else { "warning" };
            let fix = problem.fix.as_ref().map(|fix| format!(" Fix: {}", fix.trim())).unwrap_or_default();
            let _ = writeln!(out, "- {kind} ({}): {}{fix}", problem.id, problem.message.trim());
        }
    }
    let total = count(found);
    if total > listed {
        let _ = writeln!(out, "\n({} more not listed; fix these first.)", total - listed);
    }
    for id in ids.keys() {
        if let Some(how) = super::lint_texts::how_to_fix(id) {
            let _ = write!(out, "\nHow to fix {id}: {how}\n");
        }
    }
    out
}

/// What is left after the repair, under its answer: "1 problem left:
/// card/x.toml: …", each problem on a line of its own.
pub fn left_note(found: &[FileProblems]) -> String {
    let mut out = format!("{} left:", problems(count(found)));
    for file in found {
        for problem in &file.problems {
            let _ = write!(out, "\n{}: {}", file.file, problem.message.trim());
        }
    }
    out
}

#[cfg(test)]
#[path = "check_tests.rs"]
mod tests;
