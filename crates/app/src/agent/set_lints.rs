//! The set's lints for the agent: all of them counted by kind, as Issues
//! lists them ([`list`], the `list_lints` tool), and the app's own one-click
//! fixes on one card, some or all (`fix_lints`, [`parse_action`]): exact, by
//! `card::lint`, never the model's guess.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use anyhow::{bail, ensure};
use card::SetMeta;
use card::lint::Lint;
use card::lint::fix_many::{Fixed, all_lints, fix_many, is_fixable};
use card::lint::words;
use serde_json::Value;

use super::review::FieldChange;
use super::set_step::{SetEdit, SetStep};
use super::tools::{For, some_of};
use super::{AgentAction, AgentContext, Applied};
use crate::ui::count;

/// The most cards a kind names, and lines a list has.
const NAMED: usize = 12;
const LINES: usize = 80;

/// A card file and its lints.
pub struct Linted {
    /// As the agent names it: `red/bolt.toml`.
    pub file: String,
    pub name: String,
    pub lints: Vec<Lint>,
}

/// How many cards `found` is on.
fn files_of(found: &[(&Linted, &Lint)]) -> usize {
    found.iter().map(|(card, _)| card.file.as_str()).collect::<BTreeSet<_>>().len()
}

/// Every lint of `cards` counted by kind; each one's line too for `ids` or
/// when `lines`.
pub fn list(cards: &[Linted], ids: &[String], lines: bool, reader: For) -> String {
    let wanted = |lint: &&Lint| ids.is_empty() || ids.iter().any(|id| id == lint.id);
    let found: Vec<(&Linted, &Lint)> =
        cards.iter().flat_map(|card| card.lints.iter().filter(wanted).map(move |lint| (card, lint))).collect();
    let looked = count(cards.len(), "card", "cards");
    if found.is_empty() {
        return format!("No problems on {looked}.");
    }
    let fixable: Vec<_> = found.iter().copied().filter(|(_, lint)| is_fixable(lint)).collect();
    let all: Vec<Lint> = found.iter().map(|(_, lint)| (*lint).clone()).collect();
    let [errors, warnings, infos] = card::lint::counts(&all);
    if reader == For::Person {
        return shown(&found, &fixable, &looked, lines || !ids.is_empty());
    }
    let mut out = format!(
        "{} on {} of {looked}: {}, {}, {}. The app's own fixes (fix_lints) settle {} of them, on {}.\n\n| Kind | \
         Severity | Problems | The app fixes | Cards |\n|---|---|---|---|---|\n",
        count(found.len(), "problem", "problems"),
        files_of(&found),
        count(errors, "error", "errors"),
        count(warnings, "warning", "warnings"),
        count(infos, "suggestion", "suggestions"),
        fixable.len(),
        count(files_of(&fixable), "card", "cards"),
    );
    let mut kinds: BTreeMap<(usize, &str), Vec<(&Linted, &Lint)>> = BTreeMap::new();
    for (card, lint) in &found {
        kinds.entry((lint.severity as usize, lint.id)).or_default().push((card, lint));
    }
    for ((_, id), of) in &kinds {
        let mut names: Vec<&str> = of.iter().map(|(card, _)| card.name.as_str()).collect();
        names.dedup();
        let more = names.len().saturating_sub(NAMED);
        names.truncate(NAMED);
        let more = if more > 0 { format!(" and {more} more") } else { String::new() };
        let fixes = of.iter().filter(|(_, lint)| is_fixable(lint)).count();
        let severity = of[0].1.severity.name();
        let _ = writeln!(out, "| {id} | {severity} | {} | {fixes} | {}{more} |", of.len(), names.join(", "));
    }
    if lines || !ids.is_empty() {
        out.push('\n');
        for (card, lint) in found.iter().take(LINES) {
            let fix = lint.fix.as_ref().filter(|_| is_fixable(lint)).map(|fix| format!(" (fix: {})", fix.label));
            let _ = writeln!(out, "- {}: {} {}{}", card.file, lint.id, lint.message, fix.unwrap_or_default());
        }
        if found.len() > LINES {
            let _ = writeln!(out, "- … and {} more", found.len() - LINES);
        }
    }
    out
}

/// [`list`] for a person: a line a kind, by the cards' names.
fn shown(found: &[(&Linted, &Lint)], fixable: &[(&Linted, &Lint)], looked: &str, lines: bool) -> String {
    let mut out = format!(
        "**{} on {} of {looked}**\n\nThe app can fix {} of them by itself.\n\n",
        count(found.len(), "problem", "problems"),
        files_of(found),
        fixable.len(),
    );
    // By kind, whatever its severity here: the gravest first.
    let mut kinds: Vec<(&str, Vec<(&Linted, &Lint)>)> = Vec::new();
    let mut sorted = found.to_vec();
    sorted.sort_by_key(|(_, lint)| lint.severity);
    for (card, lint) in sorted {
        match kinds.iter_mut().find(|(id, _)| *id == lint.id) {
            Some((_, of)) => of.push((card, lint)),
            None => kinds.push((lint.id, vec![(card, lint)])),
        }
    }
    for (id, of) in &kinds {
        let mut names: Vec<String> = of.iter().map(|(card, _)| card.name.clone()).collect();
        names.dedup();
        let _ = writeln!(out, "- **{}** ({}): {}", words::of(id), of.len(), some_of(&names, NAMED));
        if lines {
            for (card, lint) in of.iter().take(LINES / 4) {
                let _ = writeln!(out, "  - {}: {}", card.name, lint.message);
            }
        }
    }
    out
}

/// The kinds `asked` for, by their names or in words ("the type lines"); an error
/// for what is none.
pub fn ids_of(set: &SetMeta, asked: &[String]) -> anyhow::Result<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for name in asked {
        // One of the set's own checks goes by its name.
        let own = set.checks.checks.iter().find(|check| check.id.eq_ignore_ascii_case(name));
        let ids: Vec<String> = match own {
            Some(check) => vec![check.id.to_string()],
            None => words::kinds(name).into_iter().map(str::to_owned).collect(),
        };
        ensure!(!ids.is_empty(), "the app knows no problem called {name}");
        out.extend(ids.into_iter().filter(|id| !out.contains(id)).collect::<Vec<_>>());
    }
    Ok(out)
}

/// The names in `value`, a list or one; none for "all".
fn names(value: Option<&Value>) -> Vec<String> {
    let mut names = super::tools::names(value);
    names.retain(|name| !name.eq_ignore_ascii_case("all"));
    names
}

/// What the fixes of `lints` (all when empty) do to the card `file` whose
/// text is `text`; `None` when nothing.
fn fixed(root: &Path, set: &SetMeta, text: &str, lints: &[String]) -> anyhow::Result<Fixed> {
    fix_many(root, text, lints, set)
}

/// `fix_lints`: {"lints": ["etb-wording"], "cards": ["bolt.toml"]}, each
/// left out for every one. `resolve`: a card's file by its name in an
/// answer. What the app found goes in `said`; none when there is nothing to
/// fix.
pub fn parse_action(
    context: &AgentContext,
    action: &Value,
    resolve: &dyn Fn(&str) -> anyhow::Result<std::path::PathBuf>,
    said: &mut Vec<String>,
) -> anyhow::Result<Option<AgentAction>> {
    let ids = ids_of(&context.set, &names(action.get("lints").or_else(|| action.get("lint"))))?;
    let asked = names(action.get("cards").or_else(|| action.get("filename")));
    let files: Vec<std::path::PathBuf> = match asked.is_empty() {
        true => card::project::card_files(&context.root),
        false => asked.iter().map(|name| resolve(name)).collect::<anyhow::Result<_>>()?,
    };
    let (mut changes, mut steps, mut kinds) = (Vec::new(), Vec::new(), BTreeMap::<&str, usize>::new());
    let mut left: BTreeMap<&str, usize> = BTreeMap::new();
    for path in &files {
        let live = context.active.as_ref().filter(|(open, _)| open == path).map(|(_, text)| text.clone());
        let text = match live {
            Some(text) => text,
            None => card::platform::read_text(path)?,
        };
        let done = match fixed(&context.root, &context.set, &text, &ids) {
            Ok(done) => done,
            Err(err) if asked.is_empty() => {
                eprintln!("mtg-ai-set-creator: {} isn't linted: {err:#}", path.display());
                continue;
            }
            Err(err) => bail!("{} doesn't read: {err:#}", card::paths::rel(&context.root, path)),
        };
        done.left.iter().for_each(|lint| *left.entry(lint.id).or_default() += 1);
        if done.fixed.is_empty() {
            continue;
        }
        done.fixed.iter().for_each(|id| *kinds.entry(id).or_default() += 1);
        let name = context.cards.iter().find(|(own, _)| own == path).map(|(_, card)| card.full_name());
        let file = card::paths::rel(&context.root, path);
        changes.push(FieldChange {
            field: name.unwrap_or_else(|| file.clone()),
            before: None,
            after: Some(counted(done.fixed.iter().fold(BTreeMap::new(), |mut of, id| {
                *of.entry(*id).or_insert(0) += 1;
                of
            }))),
        });
        steps.push(file);
    }
    let remain = match left.is_empty() {
        true => String::new(),
        false => format!(" Left, without a fix of the app's: {}.", counted(left)),
    };
    let total: usize = kinds.values().sum();
    if total == 0 {
        said.push(format!("The app has nothing to fix there by itself.{remain}"));
        return Ok(None);
    }
    let cards = count(steps.len(), "card", "cards");
    said.push(format!("Fixed {} on {cards}: {}.{remain}", count(total, "problem", "problems"), counted(kinds)));
    Ok(Some(AgentAction::Step(Box::new(SetEdit {
        title: format!("{} on {cards}", count(total, "fix", "fixes")),
        step: SetStep::FixLints { files: steps, lints: ids },
        changes,
    }))))
}

/// "8 etb-wording, 3 type-line-hyphen", most first.
fn counted(kinds: BTreeMap<&str, usize>) -> String {
    let mut kinds: Vec<(&str, usize)> = kinds.into_iter().collect();
    kinds.sort_by_key(|(id, n)| (std::cmp::Reverse(*n), *id));
    kinds.iter().map(|(id, n)| format!("{} ({n})", words::of(id))).collect::<Vec<_>>().join(", ")
}

/// Fixes the card at `file`, whose text is `before`: its new text and chip;
/// `None` when nothing of it is left to fix.
pub fn fix_card(
    root: &Path,
    set: &SetMeta,
    file: &str,
    before: &str,
    lints: &[String],
) -> anyhow::Result<Option<Applied>> {
    let done = fixed(root, set, before, lints)?;
    if done.fixed.is_empty() {
        return Ok(None);
    }
    let mut chip = Applied::new("Updated", root.join(file));
    chip.changes = super::actions::field_changes(before, &done.text);
    chip.before = Some(before.to_owned());
    chip.after = Some(done.text);
    Ok(Some(chip))
}

/// The lints of the card file `text`, for [`list`].
pub fn of_card(root: &Path, set: &SetMeta, text: &str) -> Vec<Lint> {
    all_lints(root, text, set).unwrap_or_default()
}

/// That a kind asked about is one some card has.
pub fn check_ids(cards: &[Linted], ids: &[String]) -> anyhow::Result<()> {
    let known: BTreeSet<&str> = cards.iter().flat_map(|card| card.lints.iter().map(|lint| lint.id)).collect();
    if !ids.is_empty() && ids.iter().all(|id| !known.contains(id.as_str())) {
        let asked: Vec<String> = ids.iter().map(|id| words::of(id)).collect();
        ensure!(!known.is_empty(), "No card has that problem ({}), nor any other.", asked.join(", "));
        let known: Vec<String> = known.into_iter().map(words::of).collect();
        bail!("No card has that problem ({}). There are: {}.", asked.join(", "), known.join("; "));
    }
    Ok(())
}

#[cfg(test)]
#[path = "set_lints_tests.rs"]
pub(crate) mod tests;
