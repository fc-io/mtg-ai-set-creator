//! `restore_version` in a set: a card, a lore page, the goals or `set.toml` as
//! an earlier version of the history has it, written as any change is: a new
//! save, with Undo, never a rewritten history.

use std::path::PathBuf;

use anyhow::{Context as _, bail, ensure};
use card::history::History;
use serde_json::Value;

use super::print::PrintChange;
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
    let live = [&context.active, &context.open_lore].into_iter().flatten().find(|(open, _)| *open == path);
    let now = match live {
        Some((_, text)) => text.clone(),
        None => card::platform::read_text_to_change(&path)?.unwrap_or_default(),
    };
    let when = at(entry.time);
    if now == text {
        said.push(format!("{shown} {is} {when} already."));
        return Ok(None);
    }
    let change = if settings {
        match name == card::goals::GOALS_FILE {
            true => drop(card::goals::from_toml(&text).context("those goals don't read")?),
            false => drop(card::SetMeta::from_toml(&text).context("that set.toml doesn't read")?),
        }
        AgentAction::PrintFiles(PrintChange {
            title: format!(
                "{}{}",
                super::set_settings::TITLE,
                if name == card::goals::GOALS_FILE { "goals" } else { "name and more" }
            ),
            summary: vec![format!("as it was {when}")],
            writes: vec![(path, Some(text))],
        })
    } else if page {
        AgentAction::WriteLore { path, text }
    } else {
        ensure!(path.is_file(), "{file} isn't there any more: bring it back from the archive first");
        if let Err(err) = context.set.parse_card(&text) {
            bail!("that version of {file} doesn't read: {err}");
        }
        AgentAction::UpdateCard { path, text }
    };
    said.push(format!("{shown} {is} {when} again, as a new save: what came after is still in its history."));
    Ok(Some(change))
}

#[cfg(test)]
#[path = "versions_tests.rs"]
mod tests;
