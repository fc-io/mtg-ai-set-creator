//! Scoped edits to an existing, set-owned type. Never write the bundled default.
use super::{DIR, Definition};
use anyhow::{Context, Result, ensure};
use std::path::{Path, PathBuf};
use toml_edit::{DocumentMut, Value};

/// Verify every path component, also when a saved suggestion is applied.
pub fn existing(root: &Path, file: &str) -> Result<PathBuf> {
    ensure!(
        file.split('/').next() == Some(DIR) && file.ends_with(".toml") && !file.contains(['\\', ':']),
        "Use an existing file such as card types/rune.toml"
    );
    let mut path = root.to_path_buf();
    for part in file.split('/') {
        ensure!(!part.is_empty() && !part.starts_with('.'), "Invalid card type path: {file}");
        path.push(part);
        let meta = path.symlink_metadata().with_context(|| format!("Cannot open {file}"))?;
        ensure!(!meta.is_symlink(), "Cannot edit a linked card type: {file}");
    }
    ensure!(path.is_file(), "Not a card type file: {file}");
    Ok(path)
}

/// Change only scalar fields. Validate the result as a whole, so related
/// changes such as setting `attackable` and `defender` can go together.
pub fn apply<'a>(source: &str, edits: impl IntoIterator<Item = (&'a str, Option<Value>)>) -> Result<String> {
    let old = Definition::parse(source)?;
    let mut doc = source.parse::<DocumentMut>()?;
    let mut changed = false;
    'edit: for (field, value) in edits {
        let keys: Vec<_> = field.split('.').collect();
        ensure!(
            matches!(
                keys.as_slice(),
                ["layout" | "attackable" | "shared" | "defender" | "rules"]
                    | ["counter", "name" | "field" | "legacy_field" | "display" | "position" | "minimum"]
                    | ["lang", _, "name" | "counter"]
            ) && keys.iter().all(|k| !k.is_empty() && k.trim() == *k),
            "Not an editable card type field: {field}"
        );
        let mut table = doc.as_table_mut() as &mut dyn toml_edit::TableLike;
        let (key, parents) = keys.split_last().unwrap();
        for parent in parents {
            if !table.contains_key(parent) {
                if value.is_none() {
                    continue 'edit;
                }
                let mut new = toml_edit::Table::new();
                new.set_implicit(true);
                table.insert(parent, toml_edit::Item::Table(new));
            }
            table = table.get_mut(parent).and_then(|v| v.as_table_like_mut()).context("Expected a table")?;
        }
        match value {
            None => {
                changed |= table.remove(key).is_some();
            }
            Some(mut value) => {
                if let Some(old) = table.get_mut(key).and_then(|item| item.as_value_mut()) {
                    *value.decor_mut() = old.decor().clone();
                    *old = value;
                } else {
                    table.insert(key, toml_edit::Item::Value(value));
                }
                changed = true;
            }
        }
    }
    if !changed {
        return Ok(source.to_string());
    }
    let text = doc.to_string();
    let new = Definition::parse(&text)?;
    ensure!(old.name == new.name, "Rename card types separately");
    Ok(text)
}

pub fn check_card(old: &Definition, new: &Definition, card: &crate::Card) -> Result<()> {
    let Some(counter) = &old.counter else { return Ok(()) };
    for ix in 0..card.face_count() {
        if card.definition(ix).is_none_or(|d| d.name != old.name) {
            continue;
        }
        let fields = if ix == 0 { &card.extra } else { &card.faces[ix - 1].extra };
        if let Some(value) = counter.value(fields)
            && counter.valid(&value)
        {
            ensure!(
                new.counter.as_ref().is_some_and(|c| c.value(fields).is_some_and(|v| c.valid(&v))),
                "{} still uses {} = {value}. Update the card first.",
                card.full_name(),
                counter.key(fields)
            );
        }
    }
    Ok(())
}
