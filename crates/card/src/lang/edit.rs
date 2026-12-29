//! Edits to a set's own dictionary (`locales/<code>.toml`), key by key:
//! the agent's `update_dictionary` sets and removes single entries of the
//! known tables ([`TABLES`]) and leaves the rest of the file (comments,
//! order, other keys) as it was.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, anyhow, bail};
use toml_edit::{DocumentMut, Item, Table, Value};

use super::{Dictionary, LOCALES_DIR};

/// The tables a set's dictionary may set words in. `reminder` only has
/// `and` as a word (its `numbers` and `ordinals` are lists).
pub const TABLES: &[&str] =
    &["text", "supertypes", "types", "subtypes", "keywords", "reminder", "reminder.this", "glossary"];

/// The longest key or word an edit may write.
const MAX_CHARS: usize = 300;

/// Words to set and remove in one language's dictionary.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DictionaryEdit {
    /// The language's code: `sv`.
    pub lang: String,
    /// Table → English key → the set's word.
    pub set: BTreeMap<String, BTreeMap<String, String>>,
    /// Table → English keys to take out.
    pub remove: BTreeMap<String, Vec<String>>,
}

/// One entry an edit changes: `before` `None` for a new key, `after`
/// `None` for one taken out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntryChange {
    pub table: String,
    pub key: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

impl EntryChange {
    /// "glossary: enters tapped = kommer in tappat", "subtypes: Elk: Alg →
    /// Älg", "glossary: old term (removed)".
    pub fn line(&self) -> String {
        let (table, key) = (&self.table, &self.key);
        match (&self.before, &self.after) {
            (None, Some(after)) => format!("{table}: {key} = {after}"),
            (Some(before), Some(after)) => format!("{table}: {key}: {before} → {after}"),
            (Some(before), None) => format!("{table}: {key} (removed, was {before})"),
            (None, None) => format!("{table}: {key}"),
        }
    }
}

/// A language code safe as a file name: letters, digits, `-` and `_`.
pub fn checked_code(lang: &str) -> anyhow::Result<String> {
    let code = super::code(lang);
    let ok = code.len() <= 16 && code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !ok {
        bail!("\"{lang}\" isn't a language code (sv, de, pt-br)");
    }
    if code == super::ENGLISH {
        bail!("English has no dictionary: the cards themselves are English");
    }
    Ok(code)
}

/// The set's dictionary file for `code`: `<root>/locales/<code>.toml`.
pub fn path(root: &Path, code: &str) -> PathBuf {
    root.join(LOCALES_DIR).join(format!("{code}.toml"))
}

impl DictionaryEdit {
    /// Whether it changes nothing.
    pub fn is_empty(&self) -> bool {
        self.set.values().all(BTreeMap::is_empty) && self.remove.values().all(Vec::is_empty)
    }

    /// Checks the tables, keys and words: an unknown table, a blank key
    /// or word, a list in `reminder` are errors.
    pub fn validate(&self) -> anyhow::Result<()> {
        checked_code(&self.lang)?;
        let known = TABLES.join(", ");
        for table in self.set.keys().chain(self.remove.keys()) {
            if !TABLES.contains(&table.as_str()) {
                bail!("the dictionary has no table \"{table}\" (its tables: {known})");
            }
        }
        for (table, entries) in &self.set {
            for (key, word) in entries {
                if key.trim().is_empty() {
                    bail!("a blank key in {table}");
                }
                if word.trim().is_empty() {
                    bail!("{table}: \"{key}\" has no word (take a key out with \"remove\")");
                }
                if key.chars().count() > MAX_CHARS || word.chars().count() > MAX_CHARS {
                    bail!("{table}: \"{key}\" is longer than {MAX_CHARS} characters");
                }
                if table == "reminder" && key != "and" {
                    bail!("reminder only has the word \"and\" (its numbers and ordinals are lists)");
                }
            }
        }
        Ok(())
    }

    /// `old` (the file's text, `""` for none) with the edit made: each key
    /// set (an existing key in any case keeps its place and comment) or
    /// taken out, tables made as needed. The result must still read as a
    /// dictionary.
    pub fn apply(&self, old: &str) -> anyhow::Result<String> {
        self.validate()?;
        let mut doc = parse(old)?;
        for (table, entries) in &self.set {
            if entries.is_empty() {
                continue;
            }
            let target = table_mut(&mut doc, table)?;
            for (key, word) in entries {
                let word = word.trim();
                match found_key(target, key) {
                    Some(existing) => match target.get_mut(&existing).and_then(Item::as_value_mut) {
                        Some(value) => {
                            let decor = value.decor().clone();
                            *value = Value::from(word);
                            *value.decor_mut() = decor;
                        }
                        None => bail!("{table}: \"{existing}\" isn't a word in the file"),
                    },
                    None => {
                        target.insert(key.trim(), toml_edit::value(word));
                    }
                }
            }
        }
        for (table, keys) in &self.remove {
            let Some(target) = find_table_mut(&mut doc, table) else { continue };
            for key in keys {
                if let Some(existing) = found_key(target, key) {
                    target.remove(&existing);
                }
            }
        }
        let text = doc.to_string();
        let table: toml::Table = text.parse().context("the edited dictionary isn't valid TOML")?;
        Dictionary::from_table(table).map_err(|err| anyhow!("the edited dictionary doesn't read: {err}"))?;
        Ok(text)
    }
}

/// Remember changes by concept, not by replacement: after A → B → C
/// both A and B point directly to C. Never guess at a removed concept.
pub fn remember(old: &str, new: &str, code: &str) -> anyhow::Result<String> {
    let before = super::Locale::from_texts(code, Some(old))?;
    let after = super::Locale::from_texts(code, Some(new))?;
    let mut doc = parse(new)?;
    let mut changed = false;
    for (table, entries) in super::terms::tables(&before.dict) {
        let current = super::terms::words(&after.dict, table).unwrap();
        for (key, was) in entries {
            let Some(now) = current.get(key) else { continue };
            if was.trim().is_empty() || was.to_lowercase() == now.to_lowercase() {
                continue;
            }
            let concept = format!("{table}.{key}");
            let previous = table_mut(&mut doc, "previous")?;
            if !previous.contains_key(&concept) {
                let mut list = toml_edit::Array::new();
                for word in before.dict.previous.get(&concept).into_iter().flatten() {
                    list.push(word.as_str());
                }
                previous.insert(&concept, toml_edit::value(list));
            }
            let words = previous[&concept].as_array_mut().context("previous words must be a list")?;
            if !words.iter().filter_map(Value::as_str).any(|s| s.to_lowercase() == was.to_lowercase()) {
                words.push(was.as_str());
                changed = true;
            }
        }
    }
    Ok(if changed { doc.to_string() } else { new.to_owned() })
}

/// The string entries of the known tables that differ between two texts
/// of a dictionary file (`""` for none), in table order: each table's
/// entries as `new` has them, then those `new` took out.
pub fn diff(old: &str, new: &str) -> anyhow::Result<Vec<EntryChange>> {
    let (old, new) = (parse(old)?, parse(new)?);
    let mut out = Vec::new();
    for table in TABLES {
        let entries = |doc: &DocumentMut| -> Vec<(String, String)> {
            let Some(table) = find_table(doc, table) else { return Vec::new() };
            table.iter().filter_map(|(k, v)| Some((k.to_string(), v.as_str()?.to_string()))).collect()
        };
        let (before, after) = (entries(&old), entries(&new));
        let get = |list: &[(String, String)], key: &str| list.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
        for (key, word) in &after {
            let was = get(&before, key);
            if was.as_deref() != Some(word.as_str()) {
                let (table, key) = (table.to_string(), key.clone());
                out.push(EntryChange { table, key, before: was, after: Some(word.clone()) });
            }
        }
        for (key, word) in &before {
            if get(&after, key).is_none() {
                let (table, key) = (table.to_string(), key.clone());
                out.push(EntryChange { table, key, before: Some(word.clone()), after: None });
            }
        }
    }
    Ok(out)
}

/// How many entries `changes` sets and takes out, by table: "2 glossary
/// terms, 1 subtype, 1 glossary term removed".
pub fn summary(changes: &[EntryChange]) -> String {
    let mut set: BTreeMap<usize, (&str, usize)> = BTreeMap::new();
    let mut removed: BTreeMap<usize, (&str, usize)> = BTreeMap::new();
    for change in changes {
        let ix = TABLES.iter().position(|t| *t == change.table).unwrap_or(TABLES.len());
        let counts = if change.after.is_some() { &mut set } else { &mut removed };
        counts.entry(ix).or_insert((change.table.as_str(), 0)).1 += 1;
    }
    let noun = |table: &str, n: usize| {
        let (one, many) = match table {
            "glossary" => ("glossary term", "glossary terms"),
            "supertypes" => ("supertype", "supertypes"),
            "types" => ("type", "types"),
            "subtypes" => ("subtype", "subtypes"),
            "keywords" => ("keyword", "keywords"),
            "text" => ("text word", "text words"),
            "reminder.this" => ("reminder \"this\" phrase", "reminder \"this\" phrases"),
            _ => ("reminder word", "reminder words"),
        };
        format!("{n} {}", if n == 1 { one } else { many })
    };
    let mut parts: Vec<String> = set.values().map(|(table, n)| noun(table, *n)).collect();
    parts.extend(removed.values().map(|(table, n)| format!("{} removed", noun(table, *n))));
    parts.join(", ")
}

fn parse(text: &str) -> anyhow::Result<DocumentMut> {
    text.parse::<DocumentMut>().context("the dictionary file isn't valid TOML")
}

/// `table`'s path in the file: `reminder.this` is `["reminder", "this"]`.
fn parts(table: &str) -> Vec<&str> {
    table.split('.').collect()
}

fn find_table<'a>(doc: &'a DocumentMut, table: &str) -> Option<&'a Table> {
    let mut at = doc.as_table();
    for part in parts(table) {
        at = at.get(part)?.as_table()?;
    }
    Some(at)
}

fn find_table_mut<'a>(doc: &'a mut DocumentMut, table: &str) -> Option<&'a mut Table> {
    let mut at = doc.as_table_mut();
    for part in parts(table) {
        at = at.get_mut(part)?.as_table_mut()?;
    }
    Some(at)
}

/// `table` in the file, made (at the end, as a `[table]` header) if it
/// isn't there; a parent made only for its child stays implicit.
fn table_mut<'a>(doc: &'a mut DocumentMut, table: &str) -> anyhow::Result<&'a mut Table> {
    let parts = parts(table);
    let last = parts.len() - 1;
    let mut at = doc.as_table_mut();
    for (ix, part) in parts.into_iter().enumerate() {
        if !at.contains_key(part) {
            let mut new = Table::new();
            new.set_implicit(ix < last);
            at.insert(part, Item::Table(new));
        }
        at =
            at.get_mut(part).and_then(Item::as_table_mut).ok_or_else(|| anyhow!("{part} in the file isn't a table"))?;
    }
    Ok(at)
}

/// The key of `table` that is `key`, compared without case or extra
/// spaces, as the dictionary looks words up.
fn found_key(table: &Table, key: &str) -> Option<String> {
    let norm = |key: &str| key.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let wanted = norm(key);
    table.iter().map(|(k, _)| k).find(|k| norm(k) == wanted).map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(set: &[(&str, &str, &str)], remove: &[(&str, &str)]) -> DictionaryEdit {
        let mut edit = DictionaryEdit { lang: "sv".into(), ..Default::default() };
        for (table, key, word) in set {
            edit.set.entry(table.to_string()).or_default().insert(key.to_string(), word.to_string());
        }
        for (table, key) in remove {
            edit.remove.entry(table.to_string()).or_default().push(key.to_string());
        }
        edit
    }

    const FILE: &str = "# The set's own words.\n\n[subtypes]\n# Our elks.\nElk = \"Alg\" # was a typo\nWolf = \"Varg\"\n\n[glossary]\n\"old term\" = \"gammalt\"\n\"draw a card\" = \"dra ett kort\"\n";

    #[test]
    fn sets_and_removes_keys_keeping_comments_and_order() {
        let edit = edit(
            &[("glossary", "enters tapped", "kommer in tappat"), ("subtypes", "elk", "Älg")],
            &[("glossary", "Old Term")],
        );
        let text = edit.apply(FILE).unwrap();
        assert_eq!(
            text,
            "# The set's own words.\n\n[subtypes]\n# Our elks.\nElk = \"Älg\" # was a typo\nWolf = \"Varg\"\n\n[glossary]\n\"draw a card\" = \"dra ett kort\"\n\"enters tapped\" = \"kommer in tappat\"\n"
        );
        let changes = diff(FILE, &text).unwrap();
        let lines: Vec<String> = changes.iter().map(EntryChange::line).collect();
        assert_eq!(
            lines,
            [
                "subtypes: Elk: Alg → Älg",
                "glossary: enters tapped = kommer in tappat",
                "glossary: old term (removed, was gammalt)"
            ]
        );
        assert_eq!(summary(&changes), "1 subtype, 1 glossary term, 1 glossary term removed");
        // Done again, it changes nothing.
        assert_eq!(edit.apply(&text).unwrap(), text);
    }

    #[test]
    fn makes_a_missing_file_and_its_tables() {
        let edit = edit(
            &[
                ("glossary", "if the kicker cost was paid", "om kickerkostnaden betalades"),
                ("reminder.this", "this elk", "denna älg"),
            ],
            &[],
        );
        let text = edit.apply("").unwrap();
        let table: toml::Table = text.parse().unwrap();
        assert_eq!(table["glossary"]["if the kicker cost was paid"].as_str(), Some("om kickerkostnaden betalades"));
        assert_eq!(table["reminder"]["this"]["this elk"].as_str(), Some("denna älg"));
        assert!(!text.contains("[reminder]\n"), "{text}");
        let locale = super::super::Locale::from_texts("sv", Some(&text)).unwrap();
        assert_eq!(locale.dict.glossary["if the kicker cost was paid"], "om kickerkostnaden betalades");
    }

    #[test]
    fn an_unknown_table_or_a_bad_entry_is_an_error() {
        let err = edit(&[("glosary", "a", "b")], &[]).apply("").unwrap_err().to_string();
        assert!(err.contains("no table \"glosary\"") && err.contains("glossary"), "{err}");
        assert!(edit(&[], &[("creatures", "Elk")]).validate().is_err());
        assert!(edit(&[("glossary", "a", " ")], &[]).validate().is_err());
        assert!(edit(&[("reminder", "numbers", "x")], &[]).validate().is_err());
        assert!(edit(&[("reminder", "and", "och")], &[]).validate().is_ok());
        let mut english = edit(&[("glossary", "a", "b")], &[]);
        english.lang = "en".into();
        assert!(english.validate().is_err());
        english.lang = "../sv".into();
        assert!(english.validate().is_err());
    }
}
