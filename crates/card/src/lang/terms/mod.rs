//! Terminology belongs to the source that wrote it. Inspect the translated
//! fields themselves; the set-wide pass attributes generated reminders to
//! their keyword instead of offering to paste them into individual cards.
use super::{Dictionary, Locale, english_name};
use crate::Card;
use crate::keywords::Keyword;
use crate::lint::{FieldEdit, Fix, Lint, Severity};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, LazyLock};

pub mod history;
pub mod shared;
#[cfg(test)]
mod tests;

pub const OLD: &str = "outdated-term";
pub const CHECK: &str = "translation-term";

type Words = BTreeMap<String, String>;

pub(super) fn tables(dict: &Dictionary) -> [(&'static str, &Words); 5] {
    [
        ("supertypes", &dict.supertypes),
        ("types", &dict.types),
        ("subtypes", &dict.subtypes),
        ("keywords", &dict.keywords),
        ("glossary", &dict.glossary),
    ]
}

pub(super) fn words<'a>(dict: &'a Dictionary, table: &str) -> Option<&'a Words> {
    tables(dict).into_iter().find(|(t, _)| *t == table).map(|(_, words)| words)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Index(Arc<Vec<Term>>);

#[derive(Clone, Debug, PartialEq)]
struct Term {
    english: String,
    current: String,
    previous: Vec<String>,
    types: bool,
    glossary: bool,
}

impl Index {
    pub(super) fn new(dict: &Dictionary) -> Self {
        let mut terms = Vec::new();
        // Keep the type line's spelling separate from the glossary's
        // prose. An earlier name of a subtype can occur in either.
        for (table, entries) in tables(dict) {
            for (english, current) in entries {
                let key = english.to_lowercase();
                let types = matches!(table, "types" | "supertypes" | "subtypes");
                if key.is_empty() || current.trim().is_empty() || english.contains(['(', '{']) {
                    continue;
                }
                let previous = dict
                    .previous
                    .iter()
                    .filter(|(concept, _)| {
                        concept.split_once('.').is_some_and(|(t, name)| t == table && name.to_lowercase() == key)
                    })
                    .flat_map(|(_, list)| list.iter())
                    .filter(|s| !s.trim().is_empty() && s.to_lowercase() != current.to_lowercase())
                    .cloned()
                    .collect();
                terms.push(Term {
                    english: english.clone(),
                    current: current.clone(),
                    previous,
                    types,
                    glossary: table == "glossary",
                });
            }
        }
        // Match a phrase before any shorter concept it contains.
        terms.sort_by_key(|t| std::cmp::Reverse(t.english.len()));
        Self(Arc::new(terms))
    }
}

// Keep byte offsets in the original spelling, including non-ASCII text.
// A placeholder, symbol or tag is never a translated word.
static WORD: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"\{[^{}\n]*\}|<[^>\n]*>|[\pL\pM\pN_]+(?:[-’'][\pL\pM\pN_]+)*").unwrap());

struct Text<'a> {
    raw: &'a str,
    lower: String,
    spans: Vec<(usize, usize, String)>,
}

impl<'a> Text<'a> {
    fn new(raw: &'a str) -> Self {
        let spans = WORD
            .find_iter(raw)
            .filter(|m| !m.as_str().starts_with(['{', '<']))
            .map(|m| (m.start(), m.end(), m.as_str().to_lowercase()))
            .collect();
        Self { raw, lower: raw.to_lowercase(), spans }
    }

    /// The matching range and whether a language-specific ending was
    /// recognized. Endings can suppress or raise a warning, never a fix.
    fn matches(&self, phrase: &str, language: &str) -> Vec<(std::ops::Range<usize>, bool)> {
        let phrase = phrase.to_lowercase();
        if !self.lower.contains(phrase.split_whitespace().next().unwrap_or("")) {
            return vec![];
        }
        let parts: Vec<_> = phrase.split_whitespace().collect();
        if parts.is_empty() {
            return vec![];
        }
        self.spans
            .windows(parts.len())
            .filter_map(|slice| {
                let last = slice.last()?;
                if !slice.windows(2).all(|pair| self.raw[pair[0].1..pair[1].0].chars().all(char::is_whitespace))
                    || !slice.iter().zip(&parts).take(parts.len() - 1).all(|(word, part)| word.2 == *part)
                {
                    return None;
                }
                let end = last.2.strip_prefix(*parts.last()?)?;
                let inflected = !end.is_empty();
                if inflected
                    && !(language == "sv"
                        && phrase.chars().count() >= 4
                        && matches!(
                            end,
                            "s" | "n"
                                | "t"
                                | "en"
                                | "et"
                                | "na"
                                | "ar"
                                | "er"
                                | "or"
                                | "ens"
                                | "ets"
                                | "ars"
                                | "ers"
                                | "ors"
                                | "arna"
                                | "erna"
                                | "orna"
                                | "arnas"
                                | "ernas"
                                | "ornas"
                        ))
                {
                    return None;
                }
                Some((slice[0].0..last.1, inflected))
            })
            .collect()
    }
}

fn replacement(word: &str, wanted: &str) -> Option<String> {
    if word == word.to_lowercase() {
        Some(wanted.to_lowercase())
    } else if word == word.to_uppercase() {
        Some(wanted.to_uppercase())
    } else if word == super::dictionary::capitalise(&word.to_lowercase()) {
        Some(super::dictionary::capitalise(wanted))
    } else {
        None
    }
}

struct Field<'a> {
    face: usize,
    code: &'a str,
    key: &'static str,
    english: &'a str,
    translated: &'a str,
}

fn check(locale: &Locale, field: Field<'_>) -> Vec<Lint> {
    let Field { face, code, key, english, translated } = field;
    if translated.trim().is_empty() {
        return Vec::new();
    }
    let type_line = key == "type_line";
    let source = Text::new(english);
    let own = Text::new(translated);
    let language = english_name(code);
    let label = match key {
        "type_line" => "type line",
        "rules_text" => "rules text",
        "reminder" => "reminder text",
        "pattern" => "pattern",
        _ => "name",
    };
    let place =
        if face == 0 { format!("{language} {label}") } else { format!("{language}, face {} {label}", face + 1) };
    let mut out = Vec::new();
    let mut reported = BTreeSet::new();
    let mut covered: Vec<std::ops::Range<usize>> = Vec::new();
    let terms = locale.dict.terms.0.as_ref();
    for term in terms {
        if type_line && !term.types {
            continue;
        }
        let concept = term.english.to_lowercase();
        let wanted =
            if type_line { &term.current } else { locale.dict.glossary.get(&concept).unwrap_or(&term.current) };
        let english_hits = source.matches(&term.english, "en");
        let matches_source = !english_hits.is_empty();
        let current = wanted.to_lowercase();
        for old in &term.previous {
            if old.to_lowercase() == current {
                continue;
            }
            let mut hits = own.matches(old, &locale.code);
            if !hits.is_empty() {
                // A rename can lengthen the old term ("stone" → "moon
                // stone"). Don't flag the word inside the new phrase.
                for (valid, _) in own.matches(wanted, &locale.code) {
                    hits.retain(|(range, _)| range.start < valid.start || range.end > valid.end);
                }
            }
            let Some((first, _)) = hits.first() else { continue };
            if reported.contains(&concept) {
                continue;
            }
            // An old word can still be correct in another context. Never
            // replace it without the English concept or on a guessed ending.
            let ambiguous = terms.iter().any(|other| {
                other.english.to_lowercase() != concept
                    && (other.current.to_lowercase() == old.to_lowercase()
                        || other.previous.iter().any(|s| s.to_lowercase() == old.to_lowercase()))
            });
            if !matches_source && ambiguous {
                continue;
            }
            reported.insert(concept.clone());
            let found = &translated[first.clone()];
            let mut changed = translated.to_string();
            let safe = matches_source
                && hits.len() <= english_hits.len()
                && !ambiguous
                && hits
                    .iter()
                    .all(|(range, inflected)| !inflected && replacement(&translated[range.clone()], wanted).is_some())
                && Text::new(wanted).matches(old, &locale.code).is_empty();
            let fix = safe.then(|| {
                for (range, _) in hits.into_iter().rev() {
                    let word = replacement(&translated[range.clone()], wanted).unwrap();
                    changed.replace_range(range, &word);
                }
                Fix {
                    label: format!("Replace “{found}” with “{wanted}” in the {label}"),
                    face,
                    edits: vec![FieldEdit { field: key, value: Some(changed), lang: Some(code.to_owned()) }],
                    rename: None,
                    key: None,
                }
            });
            out.push(Lint {
                id: OLD,
                severity: Severity::Warn,
                message: format!("{place}: “{found}” is outdated. Use “{wanted}” for “{}”.", term.english),
                fix,
            });
        }
        // Source-only evidence is weaker. In prose, compare glossary
        // entries and capitalized Magic terms, not every ordinary noun.
        if !matches_source
            || reported.contains(&concept)
            || (!type_line
                && !english_hits.iter().any(|(r, _)| english[r.clone()].starts_with(char::is_uppercase))
                && !(term.glossary && !locale.dict.common_glossary.contains(&concept)))
            || (!type_line && !term.glossary && locale.dict.glossary.contains_key(&concept))
            || english_hits.iter().all(|(r, _)| covered.iter().any(|c| c.start <= r.start && c.end >= r.end))
        {
            continue;
        }
        covered.extend(english_hits.into_iter().map(|(r, _)| r));
        if !own.matches(wanted, &locale.code).is_empty() {
            continue;
        }
        if reported.insert(concept) {
            out.push(Lint {
                id: CHECK,
                severity: Severity::Info,
                fix: None,
                message: format!(
                    "{place}: check “{}”. The dictionary suggests “{wanted}”, which wasn’t found.",
                    term.english
                ),
            });
        }
    }
    out
}

pub fn card_lints(card: &Card, locale: &Locale) -> Vec<Lint> {
    let mut out = Vec::new();
    for (face, c) in card.face_cards().iter().enumerate() {
        let Some((code, own)) = c.lang.iter().find(|(code, _)| code.eq_ignore_ascii_case(&locale.code)) else {
            continue;
        };
        for (key, original) in [("type_line", &c.type_line), ("rules_text", &c.rules_text)] {
            if let Some(translated) = own.field(key) {
                out.extend(check(
                    locale,
                    Field { face, code, key, english: original.as_deref().unwrap_or(""), translated },
                ));
            }
        }
    }
    out
}

pub fn keyword_lints(keyword: &Keyword, locale: &Locale) -> Vec<Lint> {
    keyword_fields(keyword, locale).into_iter().map(|(_, lint)| lint).collect()
}

fn keyword_fields(keyword: &Keyword, locale: &Locale) -> Vec<(&'static str, Lint)> {
    let Some((code, own)) = keyword.lang.iter().find(|(code, _)| code.eq_ignore_ascii_case(&locale.code)) else {
        return vec![];
    };
    [
        ("name", keyword.name.as_str(), own.name.as_str()),
        ("pattern", keyword.written(), own.pattern.as_str()),
        ("reminder", keyword.reminder.as_str(), own.reminder.as_str()),
    ]
    .into_iter()
    .flat_map(|(key, english, translated)| {
        check(locale, Field { face: 0, code, key, english, translated }).into_iter().map(move |lint| (key, lint))
    })
    .collect()
}
