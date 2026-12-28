//! `restore_version` in a set: a card, a lore page, the goals or `set.toml` as
//! an earlier version of the history has it, written as any change is: a new
//! save, with Undo, never a rewritten history.

use std::path::PathBuf;

use anyhow::{Context as _, bail, ensure};
use card::history::History;
use serde_json::Value;

use super::review::{FieldChange, field_diff};
use super::set_step::{SetEdit, SetStep};
use super::tools::history::{at, version};
use super::{AgentAction, AgentContext};

/// Reads the action; what it says goes in `said`, and nothing is done when the
/// file is as it was then.
pub fn parse_action(
    context: &AgentContext,
    action: &Value,
    card: &dyn Fn(&str) -> anyhow::Result<PathBuf>,
    said: &mut Vec<String>,
) -> anyhow::Result<Option<AgentAction>> {
    let text_of = |key: &str| action.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty());
    let name = text_of("filename").or_else(|| text_of("file")).context("no file is named")?;
    let asked = text_of("version").context("no version is given: read_history gives them")?;
    let page = name.ends_with(".md") || name.starts_with("lore/");
    let settings = super::set_settings::is_settings(name);
    let path = match () {
        _ if settings => context.root.join(name),
        _ if page => card::lore::checked_path(&context.root, name.trim_start_matches("lore/"))?,
        _ => card(name)?,
    };
    let file = card::paths::rel(&context.root, &path);
    // What the chat calls it: a name, never a file.
    let title = super::archiving::name_of(&context.root, &file).unwrap_or_else(|| file.clone());
    let shown = title.strip_prefix("the ").map_or_else(|| title.clone(), |rest| format!("The {rest}"));
    let is = if name == card::goals::GOALS_FILE || name == card::project::SET_FILE {
        "are as they were"
    } else {
        "is as it was"
    };
    let history = History::open_existing(&context.root).context("the set has no history yet")?;
    let entry = version(&history, &file, asked)?;
    let bytes =
        history.version_at(&entry.id, &file)?.with_context(|| format!("{file} wasn't there in that version"))?;
    let text = String::from_utf8(bytes).context("that version isn't text")?;
    let is_card = !settings && !page;
    let live = [&context.active, &context.open_lore].into_iter().flatten().find(|(open, _)| *open == path);
    let now = match live {
        Some((_, text)) => text.clone(),
        None => card::platform::read_text_to_change(&path)?.unwrap_or_default(),
    };
    // Its number is the set's order's, not the version's: the one it has now
    // stays, so that no two cards get the same.
    let text = if is_card { numbered_as(&text, &now) } else { text };
    let when = at(entry.time);
    if now == text {
        said.push(format!("{shown} {is} {when} already."));
        return Ok(None);
    }
    match () {
        _ if name == card::goals::GOALS_FILE => drop(card::goals::from_toml(&text).context("those goals don't read")?),
        _ if settings => drop(card::SetMeta::from_toml(&text).context("those settings don't read")?),
        _ if page => {}
        _ => {
            ensure!(path.is_file(), "it isn't there any more: bring it back from the archive first");
            if let Err(err) = context.set.parse_card(&text) {
                bail!("that version of {title} doesn't read: {err}");
            }
        }
    }
    let was = FieldChange { field: "as it was".into(), before: None, after: Some(when.clone()) };
    let edit = SetEdit {
        title: match settings {
            true => super::set_settings::title(&file).to_owned(),
            false => title.clone(),
        },
        changes: std::iter::once(was).chain(diff(&file, &now, &text)).collect(),
        step: SetStep::Write { file, text: text.clone(), restored: true },
    };
    let change = AgentAction::Step(Box::new(edit));
    said.push(format!("{shown} {is} {when} again, as a new save: what came after is still in its history."));
    // Said, never repaired: it is what was asked for.
    let lints = if is_card { super::set_lints::of_card(&context.root, &context.set, &text) } else { Vec::new() };
    let mut kinds: Vec<String> = Vec::new();
    for lint in lints.iter().filter(|lint| lint.severity != card::lint::Severity::Info) {
        let words = card::lint::words::of(lint.id);
        if !kinds.contains(&words) {
            kinds.push(words);
        }
    }
    if !kinds.is_empty() {
        said.push(format!(
            "That version has something the app's checks mark: {}. It is left as it was.",
            kinds.join("; ")
        ));
    }
    Ok(Some(change))
}

/// The card file `text` with the collector number `now` has, or none.
fn numbered_as(text: &str, now: &str) -> String {
    const NUMBER: &str = "collector_number";
    let read = |text: &str| text.parse::<toml_edit::DocumentMut>().ok();
    let (Some(mut card), Some(now)) = (read(text), read(now)) else { return text.to_owned() };
    match now.get(NUMBER).and_then(toml_edit::Item::as_str) {
        Some(number) if card.get(NUMBER).and_then(toml_edit::Item::as_str) != Some(number) => {
            card::face_edit::set_value(card.as_table_mut(), NUMBER, number.to_owned());
        }
        Some(_) => return text.to_owned(),
        None => drop(card.remove(NUMBER)),
    }
    card.to_string()
}

/// What differs, for the answer's list.
fn diff(file: &str, now: &str, text: &str) -> Vec<FieldChange> {
    match file.ends_with(".toml") {
        true => field_diff(now, text),
        false => Vec::new(),
    }
}

#[cfg(test)]
#[path = "versions_tests.rs"]
mod tests;
