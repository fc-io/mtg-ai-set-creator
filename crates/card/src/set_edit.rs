//! Edits from `set.toml`'s Preview, written into the file's text with
//! `toml_edit`: only the line (or `[[archetypes]]` entry) an edit names
//! changes; the rest of the file, comments, order and settings the
//! Preview doesn't show included, stays as it was.

use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, Value};

/// A setting of `set.toml` the Preview edits as a line of text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetField {
    Name,
    Code,
    Description,
    /// The default art style (`art_style`): a style id, or older sets' text.
    ArtStyle,
    /// The legal line on the collector line.
    Copyright,
    /// The set's language (`sv`), also the code on the collector line.
    Language,
    /// The set symbol override, `symbol = "symbols/alt.svg"`.
    Symbol,
}

impl SetField {
    pub const ALL: [SetField; 7] = [
        SetField::Name,
        SetField::Code,
        SetField::Description,
        SetField::ArtStyle,
        SetField::Copyright,
        SetField::Language,
        SetField::Symbol,
    ];

    pub fn key(self) -> &'static str {
        match self {
            SetField::Name => "name",
            SetField::Code => "code",
            SetField::Description => "description",
            SetField::ArtStyle => "art_style",
            SetField::Copyright => "copyright",
            SetField::Language => "language",
            SetField::Symbol => "symbol",
        }
    }
}

/// A field of an `[[archetypes]]` entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchetypeField {
    Pair,
    Name,
    Description,
}

impl ArchetypeField {
    pub fn key(self) -> &'static str {
        match self {
            ArchetypeField::Pair => "pair",
            ArchetypeField::Name => "name",
            ArchetypeField::Description => "description",
        }
    }
}

/// The top-level settings the Preview shows: its fields and the archetypes.
pub fn shown_keys() -> impl Iterator<Item = &'static str> {
    SetField::ALL.into_iter().map(SetField::key).chain(["archetypes"])
}

/// `text`'s top-level settings the Preview doesn't show, in file order:
/// an older set's `[targets]` and `[[keywords]]`, and any the app doesn't
/// know. They stay as they are on every edit.
pub fn other_keys(text: &str) -> Vec<String> {
    let Ok(doc) = text.parse::<DocumentMut>() else { return Vec::new() };
    doc.iter().map(|(key, _)| key.to_string()).filter(|key| !shown_keys().any(|shown| shown == key)).collect()
}

/// Sets `table`'s `key` to `value`, keeping the line's comment; an empty
/// value takes the line out unless it is to `keep` its place.
fn set_str(table: &mut Table, key: &str, value: &str, keep: bool) {
    let value = value.trim();
    if value.is_empty() && !keep {
        table.remove(key);
        return;
    }
    match table.get_mut(key).and_then(Item::as_value_mut) {
        Some(old) => {
            let decor = old.decor().clone();
            *old = Value::from(value);
            *old.decor_mut() = decor;
        }
        None => {
            table.insert(key, toml_edit::value(value));
        }
    }
}

fn parse(text: &str) -> anyhow::Result<DocumentMut> {
    Ok(text.parse::<DocumentMut>()?)
}

/// `text` with `field` set to `value`; taken out if empty, but for the
/// name and code, which keep their lines (as `""`), and so their place.
pub fn with_field(text: &str, field: SetField, value: &str) -> anyhow::Result<String> {
    let mut doc = parse(text)?;
    let keep = matches!(field, SetField::Name | SetField::Code) && doc.contains_key(field.key());
    set_str(doc.as_table_mut(), field.key(), value, keep);
    Ok(doc.to_string())
}

fn archetypes(doc: &mut DocumentMut) -> anyhow::Result<&mut ArrayOfTables> {
    doc.get_mut("archetypes")
        .and_then(Item::as_array_of_tables_mut)
        .ok_or_else(|| anyhow::anyhow!("set.toml has no [[archetypes]] tables"))
}

/// `text` with the `ix`th archetype's `field` set to `value`.
pub fn with_archetype_field(text: &str, ix: usize, field: ArchetypeField, value: &str) -> anyhow::Result<String> {
    let mut doc = parse(text)?;
    let table = archetypes(&mut doc)?.get_mut(ix).ok_or_else(|| anyhow::anyhow!("no archetype {ix}"))?;
    match field {
        // An archetype always names its pair.
        ArchetypeField::Pair => {
            let pair = value.trim().to_uppercase();
            match table.get_mut("pair").and_then(Item::as_value_mut) {
                Some(old) => {
                    let decor = old.decor().clone();
                    *old = Value::from(pair);
                    *old.decor_mut() = decor;
                }
                None => {
                    table.insert("pair", toml_edit::value(pair));
                }
            }
        }
        field => set_str(table, field.key(), value, false),
    }
    Ok(doc.to_string())
}

/// `text` with an archetype for `pair` added after the others.
pub fn with_archetype_added(text: &str, pair: &str) -> anyhow::Result<String> {
    let mut doc = parse(text)?;
    if !doc.contains_key("archetypes") {
        doc.insert("archetypes", Item::ArrayOfTables(ArrayOfTables::new()));
    }
    let mut table = Table::new();
    table.insert("pair", toml_edit::value(pair.trim().to_uppercase()));
    archetypes(&mut doc)?.push(table);
    Ok(doc.to_string())
}

/// `text` without the `ix`th archetype (and without `archetypes` once
/// none is left).
pub fn with_archetype_removed(text: &str, ix: usize) -> anyhow::Result<String> {
    let mut doc = parse(text)?;
    let list = archetypes(&mut doc)?;
    anyhow::ensure!(ix < list.len(), "no archetype {ix}");
    list.remove(ix);
    if list.is_empty() {
        doc.remove("archetypes");
    }
    Ok(doc.to_string())
}

/// The ten two-colour pairs: the allied, then the enemy ones.
pub const PAIRS: [&str; 10] = ["WU", "UB", "BR", "RG", "GW", "WB", "UR", "BG", "RW", "GU"];

/// A pair the set has no archetype for yet, for a new one: the ten
/// two-colour pairs in the usual order, `WU` if all are taken.
pub fn free_pair(taken: &[crate::targets::Archetype]) -> &'static str {
    PAIRS
        .into_iter()
        .find(|pair| !taken.iter().any(|a| crate::targets::pair_colors(&a.pair) == crate::targets::pair_colors(pair)))
        .unwrap_or("WU")
}

#[cfg(test)]
#[path = "set_edit_tests.rs"]
mod tests;
