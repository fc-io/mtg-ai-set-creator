//! The agent and the set's own checks (`checks.toml`, `docs/checks.md`):
//! what the prompt says about them ([`prompt_section`]: how to write one
//! and the set's, a line each) and the `set_check` and `remove_check`
//! actions ([`add`]), which write `checks.toml` through the review list
//! as a file write, keeping its comments and the other checks. A check
//! that is wrong isn't written: the answer gets the error instead, as
//! `card::checks::parse` words it.

use std::fmt::Write as _;
use std::path::Path;

use anyhow::{anyhow, bail};
use card::checks::CHECKS_FILE;
use serde_json::Value;

use super::print::PrintChange;
use super::{AgentAction, AgentContext};

/// The start of the title of a change to `checks.toml`.
pub const TITLE: &str = "Checks: ";

/// The action types.
pub const TYPES: &[&str] = &["set_check", "remove_check"];

/// How to write a check, for the prompt.
const HOW: &str = r#"The set's own checks are rules in checks.toml that the app runs as lints on every card, beside the built-in ones (in Issues, the card tab and the check of your changes). When asked to "add a check", "make a rule that …" or "warn when …", write one with set_check (it adds the check, or replaces the one with that id, whole); remove_check takes one out:
  {"type": "set_check", "id": "no-hexproof-at-common", "severity": "warning", "message": "No hexproof at common", "fix": "Use ward {1}, or make it uncommon.", "rarity": "common", "forbid_words": ["hexproof", "shroud"]}
  {"type": "remove_check", "id": "no-hexproof-at-common"}
- id: kebab-case (a-z, 0-9, -); severity: error, warning or suggestion; message: what is wrong, short; fix (optional): how to fix it.
- Which cards (each optional, a word or a list; a card must match all given): rarity (common uncommon rare mythic special), color (W U B R G, C colorless, M multicolor; any of them), type (words of the type line, any of them: "creature", "Elf").
- What it checks (one or more): forbid_words (words or phrases not in the rules text, outside reminder text), require_fields (fields that must be filled: name mana_cost type_line rarity rules_text flavor_text art_prompt artist power toughness loyalty defense), max_rules_length (characters), min_mana_value / max_mana_value, require_reminder (keywords whose line needs reminder text, unless the app draws it), lore_creature_type = true (a creature has a creature type from the lore's creature-type pages), field with matches / not_matches (a regular expression the field, rules_text when left out, must or must not match).
Fix what a check finds as any lint. Don't change a card only to please a check the user didn't ask about."#;

/// The prompt's checks: how to write one, then the set's, a line each,
/// and what is wrong with the file.
pub fn prompt_section(context: &AgentContext) -> String {
    let checks = &context.set.checks;
    let mut out = format!("\n# The set's own checks ({CHECKS_FILE})\n{HOW}\n");
    if checks.checks.is_empty() && checks.error.is_none() {
        out.push_str("The set has none yet.\n");
        return out;
    }
    for check in &checks.checks {
        let _ = writeln!(out, "- {} ({}): {}", check.id, check.severity.name(), check.message);
    }
    if let Some(lint) = checks.file_lint() {
        let _ = writeln!(out, "{}", lint.message);
    }
    out
}

/// Reads a `set_check` or `remove_check` and adds it to `actions` as
/// `checks.toml`'s new text; a later one in the same answer builds on the
/// earlier and replaces it. Nothing is added when it changes nothing.
pub fn add(context: &AgentContext, kind: &str, action: &Value, actions: &mut Vec<AgentAction>) -> anyhow::Result<()> {
    let path = context.root.join(CHECKS_FILE);
    let disk = std::fs::read_to_string(&path).unwrap_or_default();
    let earlier = actions.iter().position(|action| writes_checks(action, &path));
    let (old, mut summary) = match earlier.map(|ix| &actions[ix]) {
        Some(AgentAction::PrintFiles(change)) => {
            (change.writes[0].1.clone().unwrap_or_default(), change.summary.clone())
        }
        _ => (disk.clone(), Vec::new()),
    };
    let id = action.get("id").and_then(Value::as_str).unwrap_or_default().trim().to_string();
    if id.is_empty() {
        bail!("{kind} without an id");
    }
    let (text, line) = match kind {
        "remove_check" => (remove(&old, &id).ok_or_else(|| anyhow!("remove_check: the set has no check {id}"))?, {
            format!("Remove {id}")
        }),
        _ => {
            let table = table_of(action)?;
            let alone = format!("[[check]]\n{table}");
            if let Some(error) = card::checks::parse(&alone).error {
                bail!("set_check {id}: {error}");
            }
            let message = action.get("message").and_then(Value::as_str).unwrap_or_default().trim().to_string();
            let verb = if find(&old, &id).is_some() { "Change" } else { "Add" };
            (put(&old, &id, table)?, format!("{verb} {id}: {message}"))
        }
    };
    let rel = card::paths::rel(&context.root, &path);
    if summary.is_empty() {
        summary.push(rel.clone());
    }
    summary.push(line);
    let action = (text.trim() != disk.trim()).then(|| {
        AgentAction::PrintFiles(PrintChange {
            title: format!("{TITLE}{rel}"),
            summary,
            writes: vec![(path, Some(text))],
        })
    });
    match (earlier, action) {
        (Some(ix), Some(action)) => actions[ix] = action,
        (Some(ix), None) => drop(actions.remove(ix)),
        (None, Some(action)) => actions.push(action),
        (None, None) => {}
    }
    Ok(())
}

/// Whether `action` writes `checks.toml` (at `path`) alone.
fn writes_checks(action: &AgentAction, path: &Path) -> bool {
    matches!(action, AgentAction::PrintFiles(change)
        if change.title.starts_with(TITLE) && change.writes.len() == 1 && change.writes[0].0 == path)
}

/// The check's table from the action's fields (all but `type`): strings,
/// booleans, whole numbers and lists of strings.
fn table_of(action: &Value) -> anyhow::Result<toml_edit::Table> {
    let fields = action.as_object().ok_or_else(|| anyhow!("set_check isn't an object"))?;
    let mut table = toml_edit::Table::new();
    // The id first, then the rest as the answer gave them.
    let keys =
        std::iter::once("id").chain(fields.keys().map(String::as_str).filter(|key| !matches!(*key, "id" | "type")));
    for key in keys {
        let Some(value) = fields.get(key) else { continue };
        let value: toml_edit::Value = match value {
            Value::Null => continue,
            Value::String(text) => text.trim().into(),
            Value::Bool(on) => (*on).into(),
            Value::Number(n) => match n.as_i64() {
                Some(n) => n.into(),
                None => bail!("set_check: {key} should be a whole number"),
            },
            Value::Array(items) => {
                let mut array = toml_edit::Array::new();
                for item in items {
                    let Some(text) = item.as_str() else { bail!("set_check: {key} should be a list of strings") };
                    array.push(text.trim());
                }
                toml_edit::Value::Array(array)
            }
            Value::Object(_) => bail!("set_check: {key} can't be a table"),
        };
        table.insert(key, toml_edit::Item::Value(value));
    }
    Ok(table)
}

fn parse(text: &str) -> anyhow::Result<toml_edit::DocumentMut> {
    text.parse().map_err(|err| anyhow!("{CHECKS_FILE} doesn't parse now, so its checks can't be changed: {err}"))
}

/// The index of the check `id` in `text`'s `[[check]]` tables.
fn find(text: &str, id: &str) -> Option<usize> {
    let doc: toml_edit::DocumentMut = text.parse().ok()?;
    doc.get("check")?
        .as_array_of_tables()?
        .iter()
        .position(|table| table.get("id").and_then(|v| v.as_str()) == Some(id))
}

/// `text` with the check `id` set to `table`: in its place, or added.
fn put(text: &str, id: &str, mut table: toml_edit::Table) -> anyhow::Result<String> {
    let at = find(text, id);
    let fresh = text.trim().is_empty();
    let mut doc = parse(text)?;
    let checks = doc
        .entry("check")
        .or_insert_with(|| toml_edit::Item::ArrayOfTables(Default::default()))
        .as_array_of_tables_mut()
        .ok_or_else(|| anyhow!("{CHECKS_FILE}'s check isn't a list of [[check]] tables"))?;
    match at.and_then(|ix| checks.get_mut(ix)) {
        Some(old) => {
            // Its comment above it stays.
            table.decor_mut().clone_from(old.decor());
            *old = table;
        }
        None => checks.push(table),
    }
    let text = doc.to_string();
    Ok(match text.trim().starts_with('#') || !fresh {
        true => text,
        false => format!("{HEADER}\n{text}"),
    })
}

/// `text` without the check `id`; none when it has no such check.
fn remove(text: &str, id: &str) -> Option<String> {
    let at = find(text, id)?;
    let mut doc: toml_edit::DocumentMut = text.parse().ok()?;
    doc.get_mut("check")?.as_array_of_tables_mut()?.remove(at);
    Some(doc.to_string())
}

/// The first line of a new `checks.toml`.
const HEADER: &str = "# The set's own checks, run as lints on every card (docs/checks.md).\n";

#[cfg(test)]
#[path = "custom_checks_tests.rs"]
mod tests;
