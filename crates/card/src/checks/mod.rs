//! A set's own checks (`docs/checks.md`): rules in `checks.toml` that run
//! as lints, beside the built-in ones ([`crate::lint`]), so they show in
//! the card tab and Issues and the agent's check-and-repair loop sees
//! them. Each `[[check]]` picks cards by rarity, color and type and says
//! what they must (not) have: words their rules text must not use, fields
//! they must fill, a longest rules text, a mana value range, reminder
//! text after a keyword, a creature type from the lore's creature-type
//! pages, or a pattern a field must (not) match. Declarative on purpose:
//! no scripting.
//!
//! [`load`] reads the file with the set ([`crate::project::load_set`]
//! keeps it in [`crate::SetMeta::checks`]); [`run::lint`] runs it on a
//! card. A file that doesn't parse, or a check that is wrong, never stops
//! the rest: what is wrong is [`Checks::error`], one `checks-file` lint
//! for the set ([`Checks::file_lint`]).

mod run;
#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::path::Path;
use std::sync::{LazyLock, Mutex};

use serde::Deserialize;

use crate::lint::{Lint, Severity};

pub use run::lint;

/// The file, at the set's root.
pub const CHECKS_FILE: &str = "checks.toml";

/// The id of the lint about a `checks.toml` that is wrong.
pub const FILE_LINT: &str = "checks-file";

/// The fields a check may name (`require_fields`, `field`): a face's
/// text and numbers, its rarity and artist.
pub const FIELDS: &[&str] = &[
    "name",
    "mana_cost",
    "type_line",
    "rarity",
    "rules_text",
    "flavor_text",
    "art_prompt",
    "artist",
    "power",
    "toughness",
    "loyalty",
    "defense",
];

/// The set's checks, as read from `checks.toml`.
#[derive(Clone, Debug, Default)]
pub struct Checks {
    pub checks: Vec<Check>,
    /// What is wrong with the file, when something is: it doesn't parse
    /// (no check runs), or some checks are wrong (the others run).
    pub error: Option<String>,
    /// The file's text, for comparing ([`PartialEq`]).
    source: String,
    /// The creature types of the lore's creature-type pages, as English
    /// type line words: read only when a check wants them.
    pub lore_types: Vec<String>,
}

impl PartialEq for Checks {
    fn eq(&self, other: &Checks) -> bool {
        self.source == other.source && self.lore_types == other.lore_types && self.error == other.error
    }
}

/// One check.
#[derive(Clone, Debug)]
pub struct Check {
    /// Its lint's id: kebab-case, `no-hexproof-at-common`.
    pub id: &'static str,
    pub severity: Severity,
    pub message: String,
    /// How to fix it, added to the message.
    pub hint: Option<String>,
    /// Which cards it is for; empty: every card.
    pub rarity: Vec<crate::Rarity>,
    /// `W`, `U`, `B`, `R`, `G`, `C` (colorless), `M` (multicolor): a card
    /// of any of them.
    pub color: Vec<char>,
    /// Words of the type line (`creature`, `Elf`): a card with any.
    pub types: Vec<String>,
    pub conditions: Vec<Condition>,
}

/// What a check wants of the cards it is for.
#[derive(Clone, Debug)]
pub enum Condition {
    /// None of these words or phrases in the rules text, outside reminder
    /// text (parentheses), any case, as whole words.
    ForbidWords(Vec<String>),
    /// These fields filled in (on the front).
    RequireFields(Vec<&'static str>),
    /// At most this many characters of rules text per face.
    MaxRulesLength(usize),
    /// The mana value at least / at most this.
    ManaValue { min: Option<u32>, max: Option<u32> },
    /// Each line using one of these keywords has reminder text, written
    /// or drawn (a set keyword's own, `auto_reminder`).
    RequireReminder(Vec<String>),
    /// A creature has one of the creature types of the lore's
    /// creature-type pages ([`Checks::lore_types`]).
    LoreCreatureType,
    /// The field matches (or, `negate`, doesn't match) the pattern.
    Pattern { field: &'static str, regex: regex::Regex, source: String, negate: bool },
}

impl Condition {
    /// The card field the condition is about.
    pub fn fields(&self) -> Vec<&'static str> {
        match self {
            Condition::ForbidWords(_) | Condition::MaxRulesLength(_) | Condition::RequireReminder(_) => {
                vec!["rules_text"]
            }
            Condition::RequireFields(fields) => fields.clone(),
            Condition::ManaValue { .. } => vec!["mana_cost"],
            Condition::LoreCreatureType => vec!["type_line"],
            Condition::Pattern { field, .. } => vec![field],
        }
    }
}

impl Checks {
    /// Whether a check reads the lore (so lore changes are set changes).
    pub fn uses_lore(&self) -> bool {
        self.checks.iter().any(|check| check.conditions.iter().any(|c| matches!(c, Condition::LoreCreatureType)))
    }

    /// The check with lint id `id`.
    pub fn get(&self, id: &str) -> Option<&Check> {
        self.checks.iter().find(|check| check.id == id)
    }

    /// The fields check `id` is about (for the agent's repair: an old
    /// problem counts once the answer changes one of them).
    pub fn fields(&self, id: &str) -> Vec<&'static str> {
        self.get(id).map(|check| check.conditions.iter().flat_map(Condition::fields).collect()).unwrap_or_default()
    }

    /// The `checks-file` lint, when the file is wrong: one for the set.
    pub fn file_lint(&self) -> Option<Lint> {
        let error = self.error.as_ref()?;
        let what = if self.checks.is_empty() { "its checks don't run" } else { "the others run" };
        Some(Lint {
            id: FILE_LINT,
            severity: Severity::Error,
            message: format!("{CHECKS_FILE} has a mistake ({what}): {error}"),
            fix: None,
        })
    }
}

/// Reads `<root>/checks.toml` ([`parse`]); no file, no checks. With a
/// check of the lore's creature types, reads the lore's pages for them
/// (`dict`, the set's dictionary, takes their words to English).
pub fn load(root: &Path, dict: &crate::lang::Dictionary) -> Checks {
    load_taking(root, dict, &|_| true)
}

/// [`load`] of only the files `take` takes (`checks.toml`, the lore pages
/// it reads creature types from): see [`crate::project::load_set_taking`].
pub fn load_taking(root: &Path, dict: &crate::lang::Dictionary, take: &dyn Fn(&Path) -> bool) -> Checks {
    let path = root.join(CHECKS_FILE);
    if !take(&path) {
        return Checks::default();
    }
    let Ok(text) = std::fs::read_to_string(path) else { return Checks::default() };
    let mut checks = parse(&text);
    if checks.uses_lore() {
        let mut types: Vec<String> = Vec::new();
        for page in crate::lore::pages(root).into_iter().filter(|page| take(&page.path)) {
            for word in page.english_types(dict) {
                if !types.iter().any(|seen| seen.eq_ignore_ascii_case(&word)) {
                    types.push(word);
                }
            }
        }
        types.sort();
        checks.lore_types = types;
    }
    checks
}

/// A `[[check]]` as written.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    #[serde(default)]
    id: String,
    #[serde(default)]
    severity: String,
    #[serde(default)]
    message: String,
    #[serde(default)]
    fix: Option<String>,
    #[serde(default)]
    rarity: OneOrMany,
    #[serde(default)]
    color: OneOrMany,
    #[serde(default, rename = "type")]
    types: OneOrMany,
    #[serde(default)]
    forbid_words: OneOrMany,
    #[serde(default)]
    require_fields: OneOrMany,
    #[serde(default)]
    max_rules_length: Option<usize>,
    #[serde(default)]
    min_mana_value: Option<u32>,
    #[serde(default)]
    max_mana_value: Option<u32>,
    #[serde(default)]
    require_reminder: OneOrMany,
    #[serde(default)]
    lore_creature_type: bool,
    #[serde(default)]
    field: Option<String>,
    #[serde(default)]
    matches: Option<String>,
    #[serde(default)]
    not_matches: Option<String>,
}

/// A string or a list of them.
#[derive(Debug, Default, Deserialize)]
#[serde(untagged)]
enum OneOrMany {
    #[default]
    None,
    One(String),
    Many(Vec<String>),
}

impl OneOrMany {
    fn list(self) -> Vec<String> {
        match self {
            OneOrMany::None => Vec::new(),
            OneOrMany::One(one) => vec![one],
            OneOrMany::Many(many) => many,
        }
        .into_iter()
        .map(|item| item.trim().to_string())
        .filter(|item| !item.is_empty())
        .collect()
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    check: Vec<toml::Value>,
}

/// The checks in `text` (a `checks.toml`): each `[[check]]` that is
/// right, and what is wrong with the rest, one line each, in
/// [`Checks::error`].
pub fn parse(text: &str) -> Checks {
    let source = text.to_string();
    let file: File = match toml::from_str(text) {
        Ok(file) => file,
        Err(err) => {
            let message = err.message().trim().trim_end_matches('.').to_string();
            let at = err.span().map(|span| line_of(text, span.start)).map(|line| format!(" (line {line})"));
            return Checks {
                error: Some(format!("{message}{}", at.unwrap_or_default())),
                source,
                ..Default::default()
            };
        }
    };
    let mut checks = Vec::new();
    let mut errors = Vec::new();
    let mut ids = HashSet::new();
    for (ix, value) in file.check.into_iter().enumerate() {
        let label = value.get("id").and_then(|id| id.as_str()).map(|id| format!("check {id}"));
        let label = label.unwrap_or_else(|| format!("check {}", ix + 1));
        match value.try_into::<Raw>().map_err(|err| err.message().trim().to_string()).and_then(compile) {
            Ok(check) if !ids.insert(check.id) => errors.push(format!("{label}: the id is used twice")),
            Ok(check) => checks.push(check),
            Err(err) => errors.push(format!("{label}: {}", err.trim_end_matches('.'))),
        }
    }
    let error = (!errors.is_empty()).then(|| errors.join("; "));
    Checks { checks, error, source, lore_types: Vec::new() }
}

fn line_of(text: &str, at: usize) -> usize {
    text.get(..at).map_or(1, |before| before.matches('\n').count() + 1)
}

fn compile(raw: Raw) -> Result<Check, String> {
    let id = raw.id.trim();
    if id.is_empty() {
        return Err("no id".into());
    }
    if !id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
        return Err(format!("the id {id:?} isn't kebab-case (a-z, 0-9 and -)"));
    }
    let severity = match raw.severity.trim().to_lowercase().as_str() {
        "error" => Severity::Error,
        "" | "warning" | "warn" => Severity::Warn,
        "suggestion" | "info" => Severity::Info,
        other => return Err(format!("severity {other:?}: use error, warning or suggestion")),
    };
    let message = raw.message.trim().to_string();
    if message.is_empty() {
        return Err("no message".into());
    }
    let rarity = raw
        .rarity
        .list()
        .iter()
        .map(|word| {
            crate::Rarity::parse(word)
                .ok_or_else(|| format!("rarity {word:?}: use common, uncommon, rare, mythic or special"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let color = raw.color.list().iter().map(|word| color_letter(word)).collect::<Result<Vec<_>, _>>()?;
    let mut conditions = Vec::new();
    let words = raw.forbid_words.list();
    if !words.is_empty() {
        conditions.push(Condition::ForbidWords(words));
    }
    let fields = raw.require_fields.list().iter().map(|field| known_field(field)).collect::<Result<Vec<_>, _>>()?;
    if !fields.is_empty() {
        conditions.push(Condition::RequireFields(fields));
    }
    if let Some(max) = raw.max_rules_length {
        conditions.push(Condition::MaxRulesLength(max));
    }
    if raw.min_mana_value.is_some() || raw.max_mana_value.is_some() {
        if let (Some(min), Some(max)) = (raw.min_mana_value, raw.max_mana_value)
            && min > max
        {
            return Err(format!("min_mana_value {min} is over max_mana_value {max}"));
        }
        conditions.push(Condition::ManaValue { min: raw.min_mana_value, max: raw.max_mana_value });
    }
    let keywords = raw.require_reminder.list();
    if !keywords.is_empty() {
        conditions.push(Condition::RequireReminder(keywords));
    }
    if raw.lore_creature_type {
        conditions.push(Condition::LoreCreatureType);
    }
    let field = raw.field.as_deref().map(known_field).transpose()?;
    for (pattern, negate) in [(raw.matches, false), (raw.not_matches, true)] {
        let Some(source) = pattern else { continue };
        let regex = regex::RegexBuilder::new(&source)
            .size_limit(1 << 20)
            .build()
            .map_err(|err| format!("the pattern {source:?} isn't a valid regular expression: {err}"))?;
        conditions.push(Condition::Pattern { field: field.unwrap_or("rules_text"), regex, source, negate });
    }
    if field.is_some() && !conditions.iter().any(|c| matches!(c, Condition::Pattern { .. })) {
        return Err("field without matches or not_matches".into());
    }
    if conditions.is_empty() {
        return Err("nothing to check: give forbid_words, require_fields, max_rules_length, min_mana_value, \
                    max_mana_value, require_reminder, lore_creature_type, matches or not_matches"
            .into());
    }
    let hint = raw.fix.map(|fix| fix.trim().to_string()).filter(|fix| !fix.is_empty());
    Ok(Check { id: intern(id), severity, message, hint, rarity, color, types: raw.types.list(), conditions })
}

fn known_field(field: &str) -> Result<&'static str, String> {
    FIELDS
        .iter()
        .copied()
        .find(|known| *known == field)
        .ok_or_else(|| format!("{field:?} isn't a field a check knows; use one of {}", FIELDS.join(", ")))
}

fn color_letter(word: &str) -> Result<char, String> {
    let letter = match word.to_lowercase().as_str() {
        "w" | "white" => 'W',
        "u" | "blue" => 'U',
        "b" | "black" => 'B',
        "r" | "red" => 'R',
        "g" | "green" => 'G',
        "c" | "colorless" | "colourless" => 'C',
        "m" | "multicolor" | "multicolored" | "multicolour" | "gold" => 'M',
        _ => return Err(format!("color {word:?}: use W, U, B, R, G, C (colorless) or M (multicolor)")),
    };
    Ok(letter)
}

/// `id` as a `&'static str`, for [`Lint::id`]: each distinct id is kept
/// once for the run of the app (a set has a handful).
fn intern(id: &str) -> &'static str {
    static IDS: LazyLock<Mutex<HashSet<&'static str>>> = LazyLock::new(Default::default);
    let mut ids = IDS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(seen) = ids.get(id) {
        return seen;
    }
    let leaked: &'static str = Box::leak(id.to_string().into_boxed_str());
    ids.insert(leaked);
    leaked
}
