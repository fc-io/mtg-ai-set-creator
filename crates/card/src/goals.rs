//! `goals.toml`: what the set aims for, in a file of its own in the set's
//! folder: the goals [`crate::targets::Targets`] holds (what they are
//! based on, the size, rarities, colors, types, curves, creatures at
//! common) at its top level, so `[targets.rarities]` in an older
//! `set.toml` is `[rarities]` here. [`crate::project::load_set`] reads it
//! into `SetMeta::targets`; without it, an older `set.toml`'s `[targets]`
//! still counts (read, never written), and without either the goals are
//! the default's. [`migrate`] moves `[targets]` out of `set.toml` when the
//! app opens the set. `docs/set-format.md` has the format.

use std::path::Path;

use toml_edit::{DocumentMut, Item};

use crate::targets::Targets;

pub const GOALS_FILE: &str = "goals.toml";

/// The comment a new `goals.toml` starts with.
pub const HEADER: &str = "\
# The set's goals: what the set page counts the cards against
# (docs/set-format.md). Edit them on this file's Preview, or here.
# preset: the set the goals are based on (\"default\", \"zendikar\", …);
# any goal written below overrides that set's number.
";

/// A new `goals.toml`: the header, based on the default.
pub fn template() -> String {
    format!("{HEADER}preset = \"default\"\n")
}

/// Whether `path` is the set's `goals.toml`, in the set's folder (next to
/// `set.toml`).
pub fn is_goals_file(path: &Path) -> bool {
    path.file_name().is_some_and(|name| name == GOALS_FILE)
        && path.parent().is_some_and(|dir| dir.join(crate::project::SET_FILE).is_file())
}

/// The goals in `text`.
pub fn from_toml(text: &str) -> Result<Targets, toml::de::Error> {
    toml::from_str(text)
}

/// `<root>/goals.toml`'s goals: `None` when there is no such file, an
/// error when it doesn't parse.
pub fn load(root: &Path) -> anyhow::Result<Option<Targets>> {
    match crate::platform::read_text(&root.join(GOALS_FILE)) {
        Ok(text) => Ok(Some(from_toml(&text)?)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err.into()),
    }
}

/// Whether `set.toml` still has `[targets]` for [`migrate`] to move.
pub fn needs_migration(root: &Path) -> bool {
    let text = crate::platform::read_text(&root.join(crate::project::SET_FILE)).unwrap_or_default();
    text.parse::<DocumentMut>().is_ok_and(|doc| doc.contains_key("targets"))
}

/// What [`migrate`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Migrated {
    /// `[targets]` became `goals.toml`.
    Moved,
    /// There was a `goals.toml` already, which wins: `[targets]` was only
    /// taken out of `set.toml`.
    Dropped,
}

/// Moves `set.toml`'s `[targets]` into a new `goals.toml` (its keys, sub
/// tables and comments as they were, at the top level) and takes it out
/// of `set.toml`, the rest of that file, comments included, as it was.
/// `None` if there was nothing to move.
pub fn migrate(root: &Path) -> anyhow::Result<Option<Migrated>> {
    let set_path = root.join(crate::project::SET_FILE);
    // Its goals go into goals.toml: never from behind a link nobody allowed.
    crate::links::check_take(&set_path)?;
    let text = crate::platform::read_text(&set_path)?;
    let mut doc: DocumentMut = text.parse()?;
    let Some(item) = doc.remove("targets") else { return Ok(None) };
    let goals_path = root.join(GOALS_FILE);
    let migrated = if goals_path.exists() {
        Migrated::Dropped
    } else {
        // A comment above `[targets]` goes with it.
        let mut comment = String::new();
        let goals = match item {
            Item::Table(mut table) => {
                let prefix = table.decor().prefix().and_then(|raw| raw.as_str()).unwrap_or_default();
                comment = prefix.lines().map(str::trim).filter(|line| line.starts_with('#')).fold(
                    String::new(),
                    |mut out, line| {
                        out.push_str(line);
                        out.push('\n');
                        out
                    },
                );
                table.set_implicit(false);
                table.decor_mut().clear();
                table.set_position(None);
                DocumentMut::from(table)
            }
            Item::Value(toml_edit::Value::InlineTable(inline)) => DocumentMut::from(inline.into_table()),
            _ => anyhow::bail!("[targets] in set.toml isn't a table"),
        };
        let mut body = goals.to_string();
        // Sub-tables keep their own header lines; drop the leading blank.
        body = body.trim_start_matches('\n').to_string();
        // The body must still read as the same goals.
        let check: Targets = from_toml(&body)?;
        let old: Targets = crate::SetMeta::from_toml(&text)?.targets.unwrap_or_default();
        anyhow::ensure!(check == old, "the goals didn't read the same after the move");
        crate::project::atomic_write(&goals_path, &format!("{HEADER}{comment}{body}"))?;
        Migrated::Moved
    };
    crate::project::atomic_write(&set_path, &doc.to_string())?;
    Ok(Some(migrated))
}

#[cfg(test)]
#[path = "goals_tests.rs"]
mod tests;
