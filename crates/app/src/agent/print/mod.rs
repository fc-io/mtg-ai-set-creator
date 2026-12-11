//! The agent's print run and booster actions (`docs/agent.md`, "Print runs
//! and boosters"): `create_print_run`, `update_print_run`,
//! `delete_print_run`, `create_boosters`, `update_boosters`, `size_runs`,
//! `generate` and `check`. Each is worked out when the answer arrives, on
//! a [`desk::Desk`] that holds the answer's earlier changes, with the
//! code New Print Run…, New Boosters…, Size runs, Generate and the
//! warnings strip use (`card::print_run`); the result is a
//! [`PrintChange`], the files' new texts, which is an item of the answer's
//! changes like a card's. `check` changes nothing: its warnings go in the
//! answer's text.

pub mod desk;
mod ops;
pub mod prompt;
pub mod recipe;
pub mod stub;
mod summary;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail};
use card::print_run::{self, Folder};
use serde_json::{Map, Value};

pub use desk::Desk;

/// How many print actions (all but `check`) one batch writes
/// ([`super::actions::batch`]).
pub const BATCH_PRINT: usize = 8;

/// The print actions' types.
pub const TYPES: [&str; 8] = [
    "create_print_run",
    "update_print_run",
    "delete_print_run",
    "create_boosters",
    "update_boosters",
    "size_runs",
    "generate",
    "check",
];

/// What one print action does to the set's print files.
#[derive(Clone, Debug, PartialEq)]
pub struct PrintChange {
    /// "New boosters: Draft night 2", "Size runs for 24: Draft night 2".
    pub title: String,
    /// What it makes, a line each, for the review list.
    pub summary: Vec<String>,
    /// Each file's new text; `None` puts it in the archive.
    pub writes: Vec<(PathBuf, Option<String>)>,
}

/// A print action worked out.
pub enum Outcome {
    Change(PrintChange),
    /// Text for the answer (a check's warnings, "already up to date").
    Note(String),
}

/// Works out the print action `action` (of type `kind`, one of [`TYPES`])
/// on `desk`, which then holds its writes.
pub fn parse_action(desk: &mut Desk, kind: &str, action: &Value) -> anyhow::Result<Outcome> {
    let mut fields: Map<String, Value> = action.as_object().cloned().unwrap_or_default();
    // Models nest the recipe as "parameters"; it reads the same.
    if let Some(Value::Object(params)) = fields.remove("parameters") {
        for (key, value) in params {
            fields.entry(key).or_insert(value);
        }
    }
    let outcome = match kind {
        "create_print_run" => ops::create_run(desk, &fields)?,
        "update_print_run" => ops::update(desk, &fields, Folder::Runs)?,
        "delete_print_run" => ops::delete(desk, &fields)?,
        "create_boosters" => ops::create_boosters(desk, &fields)?,
        "update_boosters" => ops::update(desk, &fields, Folder::Boosters)?,
        "size_runs" => ops::size_runs(desk, &fields)?,
        "generate" => ops::generate(desk, &fields)?,
        "check" => ops::check(desk, &fields)?,
        other => bail!("not a print action: {other}"),
    };
    if let Outcome::Change(change) = &outcome {
        for (path, text) in &change.writes {
            let Some(folder) = print_run::folder_of(path) else { continue };
            desk.write(folder, &print_run::stem_of(path), text.clone());
        }
    }
    Ok(outcome)
}

/// The stem `name` names in `folder`: `draft-night`, `draft-night.toml`
/// or `boosters/draft-night.toml`. Only a plain name (letters, digits,
/// `-` and `_`) in that folder, so an answer can't write elsewhere.
pub fn stem_of(name: &str, folder: Folder) -> anyhow::Result<String> {
    let trimmed = name.trim();
    let other = match folder {
        Folder::Runs => Folder::Boosters,
        Folder::Boosters => Folder::Runs,
    };
    let rest = trimmed.strip_prefix(&format!("{}/", folder.name())).unwrap_or(trimmed);
    if rest.starts_with(&format!("{}/", other.name())) {
        bail!("“{name}” is in {}/, not {}/", other.name(), folder.name());
    }
    // Accented letters as the file names have them: `draftkväll` is
    // `draftkvall` (`print_run::slug`).
    let stem = card::fold::fold(rest.strip_suffix(".toml").unwrap_or(rest));
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    if stem.is_empty() || stem.len() > 80 || stem.starts_with(['-', '_']) || !stem.chars().all(plain) {
        bail!("“{name}” isn't a file name in {}/ (letters, digits, - and _)", folder.name());
    }
    Ok(stem)
}

/// The existing print file `name` names: its folder from a `boosters/`
/// or `print runs/` prefix, else whichever has it.
pub fn resolve(desk: &Desk, name: &str) -> anyhow::Result<(Folder, String)> {
    let name = name.trim();
    for folder in [Folder::Boosters, Folder::Runs] {
        if name.starts_with(&format!("{}/", folder.name())) {
            let stem = stem_of(name, folder)?;
            if !desk.exists(folder, &stem) {
                bail!("There is no {name}");
            }
            return Ok((folder, stem));
        }
    }
    let found: Vec<(Folder, String)> = [Folder::Boosters, Folder::Runs]
        .into_iter()
        .filter_map(|folder| {
            let stem = stem_of(name, folder).ok()?;
            desk.exists(folder, &stem).then_some((folder, stem))
        })
        .collect();
    match found.as_slice() {
        [one] => Ok(one.clone()),
        [] => bail!(
            "There is no print run or booster file “{name}” (boosters: {}; print runs: {})",
            list(&desk.stems(Folder::Boosters)),
            list(&desk.stems(Folder::Runs))
        ),
        _ => bail!("Both boosters/ and print runs/ have “{name}”: say which, as boosters/{name} or print runs/{name}"),
    }
}

fn list(stems: &[String]) -> String {
    if stems.is_empty() { "none".into() } else { stems.join(", ") }
}

/// The action's file name (`file`, else `filename`).
fn file_field(fields: &Map<String, Value>) -> Option<&str> {
    ["file", "filename"].iter().find_map(|key| fields.get(*key)?.as_str()).filter(|name| !name.trim().is_empty())
}

fn required_file(fields: &Map<String, Value>, kind: &str) -> anyhow::Result<String> {
    file_field(fields).map(str::to_string).ok_or_else(|| anyhow!("{kind} without a file"))
}

/// `path` relative to the set, for messages: `boosters/draft-night.toml`.
pub fn shown(root: &Path, path: &Path) -> String {
    // With / on Windows too: the agent names files as the request shows them.
    card::paths::rel(root, path)
}
