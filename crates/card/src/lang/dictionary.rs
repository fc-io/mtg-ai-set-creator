//! A language's dictionary (`locales/sv.toml`): the words the app uses
//! for cards drawn in that language. Tables:
//!
//! - `[text]`: fixed text the renderer writes (`language_code`, `level`,
//!   `fuse`, …);
//! - `[supertypes]`, `[types]`, `[subtypes]`: type line words, English
//!   keys (any case) to the language's words; keys of several words
//!   (`"Basic Land"`) win over single ones, so compounds come out whole;
//! - `[keywords]`: Magic's keyword abilities (`Flying`, `"First strike"`);
//! - `[reminder]`: `numbers` and `ordinals` from zero, `and`, and
//!   `[reminder.this]`, what `{this:…}` writes (`"this creature"`);
//! - `[glossary]`: terms for the agent.
//!
//! A set's file is merged over the built-in one key by key ([`merge`]).

use std::collections::BTreeMap;

use serde::Deserialize;

/// The longest key in words the type and keyword tables are searched for.
const MAX_PHRASE: usize = 4;

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Dictionary {
    /// The language's own name: "Svenska".
    pub name: String,
    pub text: BTreeMap<String, String>,
    pub supertypes: BTreeMap<String, String>,
    pub types: BTreeMap<String, String>,
    pub subtypes: BTreeMap<String, String>,
    pub keywords: BTreeMap<String, String>,
    pub reminder: ReminderWords,
    pub glossary: BTreeMap<String, String>,
    /// Old translations by "table.English term". Only the current word
    /// can be drawn; earlier ones are evidence for terminology checks.
    pub previous: BTreeMap<String, Vec<String>>,
    #[serde(skip)]
    pub(super) terms: super::terms::Index,
    #[serde(skip)]
    pub(super) common_glossary: std::collections::BTreeSet<String>,
    /// Every type line word and phrase by its key in lower case.
    #[serde(skip)]
    type_index: BTreeMap<String, String>,
    #[serde(skip)]
    pub(super) custom_types: BTreeMap<String, String>,
    #[serde(skip)]
    keyword_index: BTreeMap<String, String>,
}

/// What reminder text is filled in with in this language
/// ([`crate::keywords::template`]).
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ReminderWords {
    /// Numbers in words from zero: `{N:words}`, `{N:a}`.
    pub numbers: Vec<String>,
    /// Ordinals from zero: `{N:ordinal}`.
    pub ordinals: Vec<String>,
    /// Joins a cost's parts ("discard a card and pay 2 life").
    pub and: String,
    /// What `{this:…}` writes, by the English words: `"this creature" =
    /// "denna varelse"`.
    pub this: BTreeMap<String, String>,
}

impl ReminderWords {
    /// `n` in words, if the list has it.
    pub fn number(&self, n: u64) -> Option<&str> {
        self.numbers.get(n as usize).map(String::as_str)
    }

    pub fn ordinal(&self, n: u64) -> Option<&str> {
        self.ordinals.get(n as usize).map(String::as_str)
    }

    /// The words for an English `{this:…}` phrase ("this creature").
    pub fn this_phrase(&self, english: &str) -> Option<&str> {
        let key = english.to_lowercase();
        self.this.iter().find(|(k, _)| k.to_lowercase() == key).map(|(_, v)| v.as_str())
    }
}

/// `own`'s keys over `base`'s: tables merge key by key, at any depth;
/// anything else (a string, an array) replaces the base's whole.
pub fn merge(base: &mut toml::Table, own: toml::Table) {
    for (key, value) in own {
        match (base.get_mut(&key), value) {
            (Some(toml::Value::Table(base)), toml::Value::Table(own)) => merge(base, own),
            (_, value) => {
                base.insert(key, value);
            }
        }
    }
}

fn index(tables: &[&BTreeMap<String, String>]) -> BTreeMap<String, String> {
    let mut index = BTreeMap::new();
    for table in tables {
        for (key, value) in table.iter() {
            let key = key.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
            if !key.is_empty() {
                index.insert(key, value.clone());
            }
        }
    }
    index
}

/// `word` with its first letter in upper case.
pub(crate) fn capitalise(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// `word` with its first letter in lower case.
pub(crate) fn lower_first(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_lowercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The longest run of `words` from the start that `index` has (up to
/// [`MAX_PHRASE`] words): its translation and how many words it took.
fn longest<'a>(index: &'a BTreeMap<String, String>, words: &[&str]) -> Option<(&'a str, usize)> {
    (1..=words.len().min(MAX_PHRASE)).rev().find_map(|len| {
        let phrase = words[..len].join(" ").to_lowercase();
        index.get(&phrase).map(|t| (t.as_str(), len))
    })
}

impl Dictionary {
    /// The dictionary in `table` (a merged `locales/<code>.toml`).
    pub fn from_table(table: toml::Table) -> anyhow::Result<Dictionary> {
        let mut dict: Dictionary = toml::Value::Table(table).try_into()?;
        dict.type_index = index(&[&dict.supertypes, &dict.types, &dict.subtypes]);
        dict.keyword_index = index(&[&dict.keywords]);
        dict.terms = super::terms::Index::new(&dict);
        Ok(dict)
    }

    /// The words of a type line's part, each (or each run of up to
    /// [`MAX_PHRASE`] words the dictionary has) translated; unknown ones as
    /// they are.
    fn words(&self, text: &str, main: bool) -> String {
        let words: Vec<&str> = text.split_whitespace().collect();
        let mut out: Vec<String> = Vec::new();
        let mut at = 0;
        while at < words.len() {
            if main && let Some(s) = self.custom_types.get(&words[at].to_lowercase()) {
                out.push(s.clone());
                at += 1;
                continue;
            }
            match longest(&self.type_index, &words[at..]) {
                Some((translated, len)) => {
                    out.push(translated.to_string());
                    at += len;
                }
                None => {
                    out.push(words[at].to_string());
                    at += 1;
                }
            }
        }
        out.join(" ")
    }

    /// `type_line` translated word by word (`Legendary Creature — Human
    /// Wizard` → `Legendarisk Varelse — Människa Trollkarl`), keeping the
    /// em dash (a ` - ` becomes one); words it doesn't have stay.
    pub fn type_line(&self, type_line: &str) -> String {
        let (types, subtypes) = split_type_line(type_line);
        match subtypes {
            Some(subtypes) => {
                format!("{} — {}", self.words(types, true), self.words(subtypes, false)).trim().to_string()
            }
            None => self.words(types, true),
        }
    }

    /// The words of `type_line` the dictionary doesn't have (Devotee in
    /// `Creature — Devotee` when it has no such entry).
    pub fn unknown_type_words(&self, type_line: &str) -> Vec<String> {
        let (types, subtypes) = split_type_line(type_line);
        let mut unknown = Vec::new();
        for (i, part) in std::iter::once(types).chain(subtypes).enumerate() {
            let words: Vec<&str> = part.split_whitespace().collect();
            let mut at = 0;
            while at < words.len() {
                if i == 0 && self.custom_types.contains_key(&words[at].to_lowercase()) {
                    at += 1;
                    continue;
                }
                match longest(&self.type_index, &words[at..]) {
                    Some((_, len)) => at += len,
                    None => {
                        unknown.push(words[at].to_string());
                        at += 1;
                    }
                }
            }
        }
        unknown
    }

    /// A type line word or phrase in this language, if the dictionary has it.
    pub fn type_word(&self, english: &str) -> Option<&str> {
        let key = english.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
        self.type_index.get(&key).map(String::as_str)
    }

    /// One keyword ability (`Flying`, `first strike`, `Ward {2}`) in
    /// this language: the longest keyword it starts with translated, its
    /// parameters (numbers, mana, X) as they were and its case as written
    /// (`first strike` → `första slag`); `None` when it starts with no
    /// keyword the dictionary has, or has words after it.
    pub fn keyword(&self, ability: &str) -> Option<String> {
        translate_head(&self.keyword_index, ability)
    }

    /// `line` when it is a line of keyword abilities (`Flying,
    /// vigilance`) that `extra` (a set's keywords: English head → this
    /// language's) and the dictionary translate every one of; `None`
    /// otherwise, or when it has parentheses (its own reminder text).
    pub fn keyword_line(&self, line: &str, extra: &BTreeMap<String, String>) -> Option<String> {
        if line.contains('(') {
            return None;
        }
        let parts = crate::keywords::keyword_abilities(line)?;
        let extra = index(&[extra]);
        let mut out = Vec::new();
        for part in parts {
            let translated = translate_head(&extra, part).or_else(|| self.keyword(part))?;
            out.push(translated);
        }
        let indent = &line[..line.len() - line.trim_start().len()];
        Some(format!("{indent}{}", out.join(", ")))
    }

    /// The glossary as `english → translation` lines, for a prompt.
    pub fn glossary_lines(&self) -> Vec<String> {
        let tables = [&self.supertypes, &self.types, &self.subtypes, &self.keywords, &self.glossary];
        tables.iter().flat_map(|table| table.iter()).map(|(english, own)| format!("{english} → {own}")).collect()
    }
}

/// The ability `part` with the longest key of `index` it starts with
/// translated, keeping its case and its parameters; `None` when no key
/// starts it or words follow the key.
fn translate_head(index: &BTreeMap<String, String>, part: &str) -> Option<String> {
    let part = part.trim();
    let words: Vec<&str> = part.split_whitespace().collect();
    let (translated, len) = longest(index, &words)?;
    let rest = words[len..].join(" ");
    // Parameters only: a number, X, mana symbols ("Ward {2}", "Toxic 2").
    let parameter = |word: &str| {
        word.chars().all(|c| c.is_ascii_digit() || matches!(c, 'X' | '{' | '}' | '/' | '+' | '−' | '-'))
            || crate::keywords::template::is_mana_cost(word)
    };
    if !rest.is_empty() && !words[len..].iter().all(|word| parameter(word)) {
        return None;
    }
    let lower = part.starts_with(char::is_lowercase);
    let head = if lower { lower_first(translated) } else { capitalise(translated) };
    Some(if rest.is_empty() { head } else { format!("{head} {rest}") })
}

/// A type line's supertypes and types, and its subtypes after the em
/// dash (or ` - `) if it has any.
pub fn split_type_line(type_line: &str) -> (&str, Option<&str>) {
    if let Some((types, subtypes)) = type_line.split_once('—') {
        return (types.trim(), Some(subtypes.trim()));
    }
    match type_line.split_once(" - ") {
        Some((types, subtypes)) => (types.trim(), Some(subtypes.trim())),
        None => (type_line.trim(), None),
    }
}
