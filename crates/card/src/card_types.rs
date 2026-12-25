//! Set-defined permanent types. Definitions travel with cards in memory,
//! never in the card's TOML. Counter values stay in the original table.
use crate::{Card, SetMeta, fields};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, LazyLock};

pub mod edit;

pub const DIR: &str = "card types";
pub const RUNE: &str = include_str!("rune.toml");

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    pub name: String,
    #[serde(default)]
    pub layout: Layout,
    #[serde(default)]
    pub attackable: bool,
    /// Both players can use this permanent on equal terms.
    #[serde(default)]
    pub shared: bool,
    pub defender: Option<Defender>,
    #[serde(default)]
    pub rules: String,
    pub counter: Option<Counter>,
    #[serde(default)]
    pub lang: BTreeMap<String, Translation>,
}

#[derive(Clone, Copy, Debug, PartialEq, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    #[default]
    Normal,
    Planeswalker,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Defender {
    OpponentOfAttacker,
    Controller,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Translation {
    pub name: Option<String>,
    pub counter: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Counter {
    pub name: String,
    pub field: String,
    /// Optional previous spelling. New cards use `field`.
    pub legacy_field: Option<String>,
    #[serde(default)]
    pub display: Display,
    #[serde(default)]
    pub position: Position,
    #[serde(default = "one")]
    pub minimum: u32,
}
fn one() -> u32 {
    1
}

#[derive(Clone, Copy, Debug, PartialEq, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Display {
    #[default]
    Shield,
    Plate,
}
#[derive(Clone, Copy, Debug, PartialEq, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Position {
    #[default]
    BottomRight,
}

impl Counter {
    pub fn valid(&self, value: &str) -> bool {
        value.trim().parse::<u32>().is_ok_and(|n| n >= self.minimum)
    }
    pub fn accepts(&self, key: &str) -> bool {
        self.field == key || self.legacy_field.as_deref() == Some(key)
    }
    pub fn key(&self, table: &toml::Table) -> &str {
        if !table.contains_key(&self.field)
            && let Some(old) = self.legacy_field.as_deref()
            && table.contains_key(old)
        {
            return old;
        }
        &self.field
    }
    pub fn value(&self, table: &toml::Table) -> Option<String> {
        match table.get(self.key(table))? {
            toml::Value::String(s) => Some(s.trim().to_owned()),
            toml::Value::Integer(n) => Some(n.to_string()),
            _ => None,
        }
    }
}

impl Definition {
    pub fn parse(source: &str) -> Result<Self> {
        let def: Self = toml::from_str(source)?;
        let name = def.name.to_lowercase();
        ensure!(!name.is_empty() && def.name.chars().all(char::is_alphabetic), "Use one word for the card type name");
        ensure!(
            !crate::filter::reserved_type(&name) && !crate::lint::reserved_type(&name),
            "Already a built-in type: {}",
            def.name
        );
        ensure!(
            def.attackable == def.defender.is_some(),
            "An attackable type must specify a defender; otherwise omit defender"
        );
        if let Some(c) = &def.counter {
            ensure!(!c.name.trim().is_empty(), "Counter name cannot be blank");
            ensure!(c.legacy_field.as_ref() != Some(&c.field), "Legacy field must differ from the counter field");
            for key in std::iter::once(&c.field).chain(&c.legacy_field) {
                ensure!(
                    key.starts_with(|c: char| c.is_ascii_lowercase())
                        && key.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'),
                    "Use a lowercase field like durability or ward_points"
                );
                ensure!(
                    !fields::known(fields::Level::Card).contains(key)
                        && !fields::known(fields::Level::Face).contains(key)
                        && !fields::is_own(key),
                    "Reserved card field: {key}"
                );
            }
        }
        for (code, entry) in &def.lang {
            ensure!(
                !code.trim().is_empty()
                    && entry.name.as_ref().is_none_or(|s| !s.trim().is_empty())
                    && entry.counter.as_ref().is_none_or(|s| !s.trim().is_empty()),
                "Empty translation for {code}"
            );
        }
        Ok(def)
    }

    pub fn counter_label(&self, code: &str) -> Option<&str> {
        let counter = self.counter.as_ref()?;
        Some(self.lang.get(code).and_then(|t| t.counter.as_deref()).unwrap_or(&counter.name))
    }
}

/// A cheap snapshot per set. No global mutable registry, so two open sets
/// can define the same word differently.
#[derive(Clone, Debug, PartialEq)]
pub struct Catalog(Arc<Data>);

#[derive(Debug, PartialEq)]
struct Data {
    types: BTreeMap<String, Definition>,
    errors: Vec<String>,
    source: String,
}

impl Default for Catalog {
    fn default() -> Self {
        static DEFAULT: LazyLock<Catalog> = LazyLock::new(|| {
            // Do not call fields::known here: it constructs an example Card.
            let def: Definition = toml::from_str(RUNE).expect("bundled Rune");
            Catalog::new(BTreeMap::from([(def.name.to_lowercase(), def)]), vec![])
        });
        DEFAULT.clone()
    }
}

impl Catalog {
    fn new(types: BTreeMap<String, Definition>, errors: Vec<String>) -> Self {
        let source = toml::to_string(&types).expect("card type definitions");
        Self(Arc::new(Data { types, errors, source }))
    }
    pub(crate) fn key(&self, word: &str) -> Option<&str> {
        self.0.types.get_key_value(&word.to_lowercase()).map(|(key, _)| key.as_str())
    }
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.0.types.keys().map(String::as_str)
    }
    pub fn definitions(&self) -> impl Iterator<Item = &Definition> {
        self.0.types.values()
    }
    pub fn errors(&self) -> &[String] {
        &self.0.errors
    }
    pub fn source(&self) -> &str {
        &self.0.source
    }
    pub fn get(&self, word: &str) -> Option<&Definition> {
        self.0.types.get(&word.to_lowercase())
    }
    pub fn has_field(&self, field: &str) -> bool {
        self.definitions().any(|d| d.counter.as_ref().is_some_and(|c| c.accepts(field)))
    }
    pub fn matching(&self, line: &str) -> Option<&Definition> {
        line.split(['—', '–', '-']).next().unwrap_or_default().split_whitespace().find_map(|word| self.get(word))
    }
    pub fn matches<'a>(&'a self, line: &'a str) -> impl Iterator<Item = &'a Definition> {
        line.split(['—', '–', '-']).next().unwrap_or_default().split_whitespace().filter_map(|word| self.get(word))
    }
    pub fn load(root: &Path) -> Self {
        Self::load_taking(root, &|_| true)
    }

    /// [`Self::load`] of only the files `take` takes: see
    /// [`crate::project::load_set_taking`].
    pub fn load_taking(root: &Path, take: &dyn Fn(&Path) -> bool) -> Self {
        let mut files = crate::folders::files_under(&root.join(DIR));
        files.retain(|p| p.extension().is_some_and(|s| s == "toml") && take(p));
        if files.is_empty() {
            return Self::default();
        }
        files.sort();
        let mut types = Self::default().0.types.clone();
        let mut seen = BTreeSet::new();
        let mut errors = vec![];
        for path in files {
            let read = std::fs::read_to_string(&path).context("Cannot read type").and_then(|s| Definition::parse(&s));
            match read {
                Ok(def) => {
                    let key = def.name.to_lowercase();
                    if !seen.insert(key.clone()) {
                        errors.push(format!("{}: duplicate card type {}", crate::paths::rel(root, &path), def.name));
                    } else {
                        types.insert(key, def);
                    }
                }
                Err(e) => errors.push(format!("{}: {e:#}", crate::paths::rel(root, &path))),
            }
        }
        Self::new(types, errors)
    }
}

/// Create a valid example without overwriting an existing file or
/// shadowing a type that lives under a different filename.
pub fn create(root: &Path) -> Result<std::path::PathBuf> {
    use std::io::Write;
    let dir = root.join(DIR);
    crate::links::create_dir_all(&dir)?;
    let catalog = Catalog::load(root);
    for i in 0..=26u8 {
        let suffix = if i == 0 { String::new() } else { char::from(b'A' + i - 1).to_string() };
        let name = format!("Fortress{suffix}");
        if catalog.get(&name).is_some() {
            continue;
        }
        let path = dir.join(format!("{}.toml", name.to_lowercase()));
        let body = format!(
            r#"# Use this name before the dash in a card's type_line.
name = "{name}"
layout = "normal"
attackable = true
defender = "controller"
rules = "Opponents may attack this fortress. Its controller may block. Damage removes that many durability counters. At zero, sacrifice it."

# Set durability = 4 on the card. Remove this table for a type without a counter.
[counter]
name = "Durability"
field = "durability"
display = "shield"
position = "bottom_right"
minimum = 1

[lang.sv]
name = "Fästning{suffix}"
counter = "Hållbarhet"
"#
        );
        match std::fs::File::create_new(&path) {
            Ok(mut file) => {
                file.write_all(body.as_bytes())?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    anyhow::bail!("Rename an unused Fortress definition before creating another")
}

impl Card {
    pub fn definition(&self, face: usize) -> Option<&Definition> {
        let line = if face == 0 { self.type_line.as_deref() } else { self.faces.get(face - 1)?.type_line.as_deref() }?;
        self.types.matching(line)
    }
    pub fn counter(&self, face: usize) -> Option<&Counter> {
        self.definition(face)?.counter.as_ref()
    }
    pub fn counter_key(&self, face: usize) -> Option<&str> {
        Some(self.counter(face)?.key(if face == 0 { &self.extra } else { &self.faces.get(face - 1)?.extra }))
    }
    pub fn counter_value(&self, face: usize) -> Option<String> {
        self.counter(face)?.value(if face == 0 { &self.extra } else { &self.faces.get(face - 1)?.extra })
    }
    pub fn shield_value(&self) -> Option<String> {
        if let Some(c) = self.counter(0) {
            return (c.display == Display::Shield).then(|| c.value(&self.extra)).flatten();
        }
        self.loyalty.clone()
    }
    pub fn plate_value(&self) -> Option<String> {
        self.counter(0).filter(|c| c.display == Display::Plate)?.value(&self.extra)
    }
}

impl SetMeta {
    pub fn parse_card(&self, text: &str) -> Result<Card, toml::de::Error> {
        let mut card = Card::from_toml(text)?;
        card.types = self.card_types.clone();
        Ok(card)
    }
    pub fn bind<'a>(&self, card: &'a Card) -> std::borrow::Cow<'a, Card> {
        if Arc::ptr_eq(&self.card_types.0, &card.types.0) {
            std::borrow::Cow::Borrowed(card)
        } else {
            std::borrow::Cow::Owned(Card { types: self.card_types.clone(), ..card.clone() })
        }
    }
}
