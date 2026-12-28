//! The keys a card file may hold, at each level (the top-level table, a
//! `[[faces]]` entry, a `[lang.sv]` table), taken from [`Card`], [`Face`]
//! and [`Translation`] as serde writes them, so they can't drift from the
//! structs; what each key's value should be; and parse errors about a
//! value of the wrong type that say so plainly ([`clarify`]):
//! "`mana_cost` should be text in quotes, like \"{2}{W}\", found the
//! number 3". Keys of a card's own ([`is_own`]) are never unknown.
//! `docs/card-format.md`, "Your own fields" and "Value types".

use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde::de::{DeserializeSeed, Error as _, IgnoredAny, MapAccess, SeqAccess, Visitor};

use crate::Card;
use crate::faces::Face;
use crate::lang::Translation;

/// Where a table sits in a card file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// The top-level fields: the card and its first face.
    Card,
    /// A `[[faces]]` entry.
    Face,
    /// A `[lang.sv]` table, the card's or a face's.
    Lang,
}

/// The keys known at `level`, in the structs' order.
pub fn known(level: Level) -> &'static [String] {
    static CARD: LazyLock<Vec<String>> = LazyLock::new(|| keys(&every_card_field()));
    static FACE: LazyLock<Vec<String>> = LazyLock::new(|| keys(&every_face_field()));
    static LANG: LazyLock<Vec<String>> = LazyLock::new(|| keys(&every_translation_field()));
    match level {
        Level::Card => &CARD,
        Level::Face => &FACE,
        Level::Lang => &LANG,
    }
}

/// A key of the card's own, which the app keeps and never calls unknown:
/// `notes` (a note or a `[notes]` table), anything starting with `x_` or
/// `x-`, and `mse`, the fields a card imported from Magic Set Editor
/// keeps for export (`docs/mse.md`).
pub fn is_own(key: &str) -> bool {
    key == "notes" || key == "mse" || key.starts_with("x_") || key.starts_with("x-")
}

/// The keys serde writes for `value`, every field set.
fn keys(value: &impl serde::Serialize) -> Vec<String> {
    let table = toml::Table::try_from(value).expect("a card part serializes");
    table.keys().cloned().collect()
}

// The three below name every field, without `..Default::default()`, so a
// field added to a struct doesn't build until it is set here too, and
// `tests::every_field_is_known` checks none is left empty.

fn every_card_field() -> Card {
    let text = || Some("x".to_string());
    Card {
        name: "x".into(),
        layout: text(),
        split_kind: text(),
        meld_with: text(),
        melds_into: text(),
        mana_cost: text(),
        color: text(),
        border: text(),
        frame_effect: text(),
        type_line: text(),
        rarity: text(),
        set_symbol: text(),
        collector_number: text(),
        scryfall_id: text(),
        art: text(),
        printed_art: vec![1],
        card_image: text(),
        art_prompt: text().map(Into::into),
        art_style: text(),
        artist: text(),
        rules_text: text(),
        auto_reminder: Some(true),
        flavor_text: text(),
        power: text(),
        toughness: text(),
        loyalty: text(),
        defense: text(),
        types: Default::default(),
        archetype: vec!["x".into()],
        lore: vec!["x".into()],
        flag: text(),
        parts: BTreeMap::from([("x".into(), 1)]),
        lang: BTreeMap::from([("x".into(), every_translation_field())]),
        faces: vec![every_face_field()],
        extra: toml::Table::new(),
    }
}

fn every_face_field() -> Face {
    let text = || Some("x".to_string());
    Face {
        name: "x".into(),
        scryfall_id: text(),
        mana_cost: text(),
        color: text(),
        type_line: text(),
        art: text(),
        printed_art: vec![1],
        art_prompt: text().map(Into::into),
        art_style: text(),
        artist: text(),
        rules_text: text(),
        flavor_text: text(),
        power: text(),
        toughness: text(),
        loyalty: text(),
        defense: text(),
        parts: BTreeMap::from([("x".into(), 1)]),
        lang: BTreeMap::from([("x".into(), every_translation_field())]),
        extra: toml::Table::new(),
    }
}

fn every_translation_field() -> Translation {
    let text = || Some("x".to_string());
    Translation { name: text(), type_line: text(), rules_text: text(), flavor_text: text(), extra: toml::Table::new() }
}

/// What a known key's value should be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    /// Text, or a number made text: `power = 3`.
    TextOrNumber,
    /// A list of text, or one text: `lore = "characters/keiga"`.
    TextOrList,
    Bool,
    /// `true`, `false` or a note.
    Flag,
    /// Art version numbers, or one: `printed_art = 2`.
    Versions,
    /// `[parts]`: part names and version numbers.
    Parts,
    /// `[lang.<code>]` tables.
    Lang,
    /// `[[faces]]` tables.
    Faces,
}

/// What `key` at `level` holds; `None` for a key the app doesn't know.
pub fn kind(level: Level, key: &str) -> Option<Kind> {
    if !known(level).iter().any(|known| known == key) {
        return None;
    }
    Some(match key {
        "power" | "toughness" | "loyalty" | "defense" | "collector_number" => Kind::TextOrNumber,
        "archetype" | "lore" | "art_prompt" => Kind::TextOrList,
        "auto_reminder" => Kind::Bool,
        "flag" => Kind::Flag,
        "printed_art" => Kind::Versions,
        "parts" => Kind::Parts,
        "lang" => Kind::Lang,
        "faces" => Kind::Faces,
        _ => Kind::Text,
    })
}

/// What a value of `kind` for `key` should be, for a message.
fn expected(kind: Kind, key: &str) -> String {
    match kind {
        Kind::Text => format!("text in quotes, like {}", example(key)),
        Kind::TextOrNumber if key == "collector_number" => "a number or text in quotes, like \"7a\"".into(),
        Kind::TextOrNumber => "text like \"3\" or \"*\", or a number".into(),
        Kind::TextOrList if key == "archetype" => "a color pair or a list of them, like [\"WU\", \"UB\"]".into(),
        Kind::TextOrList if key == "art_prompt" => {
            "text in quotes or a list of them, the first the default, like [\"A knight at the gate\", \"The gate \
             from above\"]"
                .into()
        }
        Kind::TextOrList => "a lore page or a list of them, like [\"characters/keiga\"]".into(),
        Kind::Bool => "`true` or `false`".into(),
        Kind::Flag => "`true`, `false` or a note in quotes".into(),
        Kind::Versions => "art version numbers, like [1, 3]".into(),
        Kind::Parts => "a table of template part versions, like [parts] with landsymbol = 2".into(),
        Kind::Lang => "a table for each language, like [lang.sv]".into(),
        Kind::Faces => "[[faces]] tables, one for each face after the first".into(),
    }
}

fn example(key: &str) -> &'static str {
    match key {
        "name" => "\"Serra Angel\"",
        "mana_cost" => "\"{2}{W}\"",
        "type_line" => "\"Creature — Angel\"",
        "rarity" => "\"common\"",
        "color" => "\"white\"",
        "rules_text" => "\"Flying\"",
        "art" | "card_image" => "\"card art/serra_angel.png\"",
        _ => "\"…\"",
    }
}

/// `value` described for a message: "the number 3", "a list holding the
/// text \"1\"" (its first item `kind` doesn't take).
fn found(value: &toml::Value, kind: Kind) -> String {
    match value {
        toml::Value::String(text) => {
            let short: String = text.chars().take(40).collect();
            let more = if short.len() < text.len() { "…" } else { "" };
            format!("the text \"{short}{more}\"")
        }
        toml::Value::Integer(int) => format!("the number {int}"),
        toml::Value::Float(float) => format!("the number {float}"),
        toml::Value::Boolean(bool) => format!("`{bool}`"),
        toml::Value::Datetime(date) => format!("the date {date}"),
        toml::Value::Array(items) if items.is_empty() => "an empty list".into(),
        toml::Value::Array(items) => {
            let fits_item = |item: &&toml::Value| match kind {
                Kind::Versions => is_version(item),
                Kind::Faces => item.is_table(),
                _ => item.is_str(),
            };
            match items.iter().find(|item| !fits_item(item)) {
                Some(odd) => format!("a list holding {}", found(odd, kind)),
                None if items.iter().all(toml::Value::is_str) => "a list of text".into(),
                None => "a list".into(),
            }
        }
        toml::Value::Table(_) => "a table".into(),
    }
}

/// Whether `value` is one serde takes for `kind` (tables are checked
/// key by key, [`check_table`]).
fn fits(kind: Kind, value: &toml::Value) -> bool {
    let version = is_version;
    match kind {
        Kind::Text => value.is_str(),
        Kind::TextOrNumber => value.is_str() || value.is_integer() || value.is_float(),
        Kind::TextOrList => {
            value.is_str() || value.as_array().is_some_and(|items| items.iter().all(toml::Value::is_str))
        }
        Kind::Bool => value.is_bool(),
        Kind::Flag => value.is_str() || value.is_bool(),
        Kind::Versions => version(value) || value.as_array().is_some_and(|items| items.iter().all(version)),
        Kind::Parts | Kind::Lang => value.is_table(),
        Kind::Faces => value.as_array().is_some_and(|items| items.iter().all(toml::Value::is_table)),
    }
}

/// An art or part version: a number from 0 to [`u32::MAX`].
fn is_version(value: &toml::Value) -> bool {
    value.as_integer().is_some_and(|n| u32::try_from(n).is_ok())
}

/// A step to a value in a card file: a key, or an index in an array.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Key(String),
    Index(usize),
}

/// `key` at `path` for a message: "`power`", "`name` in [lang.sv]",
/// "`power` in [[faces]] table 1".
fn label(path: &[Step]) -> String {
    let face = path.iter().find_map(|step| match step {
        Step::Index(ix) => Some(ix + 1),
        Step::Key(_) => None,
    });
    let keys: Vec<&str> = path
        .iter()
        .filter_map(|step| match step {
            Step::Key(key) => Some(key.as_str()),
            Step::Index(_) => None,
        })
        .collect();
    let (last, tables) = keys.split_last().map(|(last, rest)| (*last, rest)).unwrap_or(("", &[]));
    let mut label = format!("`{last}`");
    let tables: Vec<&str> = tables.iter().copied().filter(|key| *key != "faces").collect();
    if !tables.is_empty() {
        let prefix = if face.is_some() { "faces." } else { "" };
        label.push_str(&format!(" in [{prefix}{}]", tables.join(".")));
    }
    if let Some(face) = face {
        label.push_str(&format!(" {} [[faces]] table {face}", if tables.is_empty() { "in" } else { "of" }));
    }
    label
}

/// The first value in `table` (at `level`, reached by `path`) whose type
/// serde won't take, with the message to give.
fn check_table(table: &toml::Table, level: Level, path: &[Step]) -> Option<(Vec<Step>, String)> {
    let at = |key: &str| [path, &[Step::Key(key.to_string())]].concat();
    if level != Level::Lang && !table.contains_key("name") {
        let what = if level == Level::Card { "A card" } else { "Each [[faces]] table" };
        return Some((path.to_vec(), format!("{what} needs a `name`, like name = \"Serra Angel\"")));
    }
    for (key, value) in table {
        let Some(kind) = kind(level, key) else { continue };
        let path = at(key);
        if !fits(kind, value) {
            let message = format!("{} should be {}, found {}", label(&path), expected(kind, key), found(value, kind));
            return Some((path, message));
        }
        let problem = match (kind, value) {
            (Kind::Parts, toml::Value::Table(parts)) => parts.iter().find(|(_, version)| !is_version(version)).map(
                |(part, version)| {
                    let path = [path.clone(), vec![Step::Key(part.clone())]].concat();
                    let found = found(version, Kind::Versions);
                    let message = format!("{} should be a version number, like 2, found {found}", label(&path));
                    (path, message)
                },
            ),
            (Kind::Lang, toml::Value::Table(langs)) => langs.iter().find_map(|(code, inner)| {
                let path = [path.clone(), vec![Step::Key(code.clone())]].concat();
                match inner {
                    toml::Value::Table(inner) => check_table(inner, Level::Lang, &path),
                    other => Some((
                        path.clone(),
                        format!(
                            "{} should be a table of the card's text in that language, like [lang.sv] with name = \"…\", found {}",
                            label(&path),
                            found(other, Kind::Lang)
                        ),
                    )),
                }
            }),
            (Kind::Faces, toml::Value::Array(faces)) => faces.iter().enumerate().find_map(|(ix, face)| {
                let path = [path.clone(), vec![Step::Index(ix)]].concat();
                check_table(face.as_table()?, Level::Face, &path)
            }),
            _ => None,
        };
        if problem.is_some() {
            return problem;
        }
    }
    None
}

/// `err`, from parsing the card file `text`, as a plain message when a
/// value has the wrong type or `name` is missing: which field, what was
/// found and what is expected, at the value (so the line shows). Any
/// other error is returned as it is.
pub(crate) fn clarify(text: &str, err: toml::de::Error) -> toml::de::Error {
    let Ok(table) = text.parse::<toml::Table>() else { return err };
    let Some((path, message)) = check_table(&table, Level::Card, &[]) else { return err };
    error_at(text, &path, &message).unwrap_or(err)
}

/// A parse error of `text` saying `message` at the value at `path`, so it
/// carries that value's place as toml's own errors do.
fn error_at(text: &str, path: &[Step], message: &str) -> Option<toml::de::Error> {
    let de = toml::de::Deserializer::parse(text).ok()?;
    let mut err = At { path, message }.deserialize(de).err()?;
    err.set_input(Some(text));
    Some(err)
}

/// Walks to `path` and fails there with `message`.
struct At<'a> {
    path: &'a [Step],
    message: &'a str,
}

impl<'de> DeserializeSeed<'de> for At<'_> {
    type Value = ();

    fn deserialize<D: serde::Deserializer<'de>>(self, de: D) -> Result<(), D::Error> {
        match self.path.first() {
            None => Err(D::Error::custom(self.message)),
            Some(Step::Key(_)) => de.deserialize_map(self),
            Some(Step::Index(_)) => de.deserialize_seq(self),
        }
    }
}

impl<'de> Visitor<'de> for At<'_> {
    type Value = ();

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("a card file")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        let Some(Step::Key(want)) = self.path.first() else { return Ok(()) };
        while let Some(key) = map.next_key::<String>()? {
            if &key == want {
                map.next_value_seed(At { path: &self.path[1..], message: self.message })?;
            } else {
                map.next_value::<IgnoredAny>()?;
            }
        }
        Ok(())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        let Some(Step::Index(want)) = self.path.first() else { return Ok(()) };
        let mut ix = 0;
        loop {
            let more = if ix == *want {
                seq.next_element_seed(At { path: &self.path[1..], message: self.message })?.is_some()
            } else {
                seq.next_element::<IgnoredAny>()?.is_some()
            };
            if !more {
                return Ok(());
            }
            ix += 1;
        }
    }
}

#[cfg(test)]
#[path = "fields_tests.rs"]
mod tests;
