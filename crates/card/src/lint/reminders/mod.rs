//! Offline keyword reminders for the Commands and Issues lints.
//! An edit is offered only for complete, unambiguous uses on a face.
//! Set keywords own their spelling and are handled by the set's renderer.

mod library;
#[cfg(test)]
mod tests;

use super::{Fix, Lint, Severity, rules};
use crate::{Card, Rarity, keywords::Keyword, lang::Dictionary};
use library::{Entry, identify};
use serde::{Deserialize, Serialize};

/// Optional [reminder_lints] in set.toml. Keywords use their English names
/// in both languages. An explicit exclusion wins over an inclusion.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Policy {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rarities: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub include: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub exclude: Vec<String>,
}

impl Policy {
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }

    fn checks(&self, rarity: Rarity) -> bool {
        self.rarities.as_ref().map_or(rarity == Rarity::Common, |list| {
            list.iter().any(|name| name == "*" || Rarity::parse(name) == Some(rarity))
        })
    }

    fn wants(&self, entry: &Entry) -> bool {
        let mentions =
            |list: &[String]| list.iter().any(|word| word == "*" || word.trim().eq_ignore_ascii_case(entry.name));
        (entry.normally_checked() || mentions(&self.include)) && !mentions(&self.exclude)
    }
}

/// Whether a lowercase English name is a keyword, not an ability word.
pub(super) fn known(name: &str) -> bool {
    library::INDEX.contains_key(name)
}

/// Explain a single English keyword use (not a whole sentence containing
/// one). Also useful to look up abilities not linted at the card's rarity.
pub fn explanation(ability: &str, swedish: bool) -> Option<String> {
    let (entry, tail) = identify(ability.trim(), &Default::default())?;
    entry.render(tail, swedish)
}

fn shadowed(keywords: &[Keyword], name: &str, written: &str, sv: bool) -> bool {
    keywords.iter().any(|keyword| {
        let same = |k: &Keyword| {
            let head = k.head().trim_end_matches(['—', '–']).trim_end().to_lowercase();
            head == name || head == written.to_lowercase()
        };
        same(keyword) || (sv && keyword.localized("sv").is_some_and(|k| same(&k)))
    })
}

fn context_ok(card: &Card, entry: &Entry, text: &str, standalone: bool) -> bool {
    match entry.name {
        "persist" | "undying" | "prowess" => rules::has_type(card, "creature"),
        // A kicker line on an otherwise vanilla creature is unfinished:
        // there's no kicked effect for the reminder to refer to.
        "kicker" | "multikicker" if rules::has_type(card, "creature") => text.lines().any(|line| {
            let lower = line.to_lowercase();
            lower.contains("kicked") || lower.contains("kicker cost") || lower.contains("tilläggskostnad")
        }),
        _ if entry.action && standalone => rules::has_type(card, "instant") || rules::has_type(card, "sorcery"),
        _ => true,
    }
}

pub(super) fn check(
    card: &Card,
    keywords: &[Keyword],
    policy: &Policy,
    dict: Option<&Dictionary>,
    lints: &mut Vec<Lint>,
) {
    if card.auto_reminder == Some(false) || !policy.checks(card.rarity()) {
        return;
    }
    let Some(text) = card.rules_text.as_deref().filter(|s| !s.trim().is_empty()) else { return };
    let sv = dict.is_some();
    let names = dict.map(library::swedish).unwrap_or_default();
    let mut missing = Vec::new();
    let mut changes = Vec::new();
    let mut safe = true;
    let mut offset = 0;
    for raw in text.split_inclusive('\n') {
        let line = raw.trim_end();
        let base = offset;
        offset += raw.len();
        let mut starts = crate::keywords::actions::word_starts(line);
        if let Some(at) = line.find('∞')
            && line[..at].trim().is_empty()
        {
            starts.insert(0, (at, true));
        }
        for (start, clause) in starts {
            // The action scanner ignores words inside parentheses. A
            // completed reminder can also separate two instructions.
            if !clause && !line[..start].trim_end().ends_with(')') {
                continue;
            }
            let source = &line[start..];
            let Some((entry, after)) = identify(source, &names) else { continue };
            let written = &source[..source.len() - after.len()];
            if !policy.wants(entry) || shadowed(keywords, entry.name, written, sv) {
                continue;
            }
            // Abilities must be complete lines. An action can also follow
            // a trigger or cost, with its reminder after that sentence.
            let initial = line[..start].trim().is_empty();
            if !entry.action && !initial {
                continue;
            }
            let end = if entry.action {
                source.find(['.', '(']).map_or(line.len(), |i| start + i + usize::from(source[i..].starts_with('.')))
            } else {
                line.len()
            };
            let tail = &line[start + written.len()..end];
            if tail.contains('(') || line[end..].trim_start().starts_with('(') {
                continue;
            }
            // Never insert between the parts of a decimal or another
            // malformed token that only looks like a sentence boundary.
            let boundary = line[end..].chars().next().is_none_or(char::is_whitespace);
            let reminder = if boundary { entry.render(tail, sv) } else { None };
            // A word in ordinary prose isn't a truncated keyword. For
            // recognizable but incomplete parameters keep the manual lint.
            if reminder.is_none()
                && tail.trim_start().starts_with(char::is_alphabetic)
                && !tail.trim_start().starts_with(['X', 'x'])
            {
                continue;
            }
            let name = written.to_lowercase();
            if !missing.contains(&name) {
                missing.push(name);
            }
            if let Some(reminder) = reminder
                && context_ok(card, entry, text, initial && !source.contains('.'))
                && !changes.last().is_some_and(|(at, _)| *at == base + end)
            {
                changes.push((base + end, reminder));
            } else {
                safe = false;
            }
        }
    }
    if missing.is_empty() {
        return;
    }
    let fix = safe.then(|| {
        let mut fixed = text.to_owned();
        for (at, reminder) in changes.into_iter().rev() {
            fixed.insert_str(at, &format!(" ({reminder})"));
        }
        Fix::set("Add reminder text", "rules_text", fixed)
    });
    lints.push(Lint {
        id: "reminder-text",
        severity: Severity::Info,
        message: format!("At {}, give {} reminder text in parentheses.", card.rarity().name(), missing.join(", ")),
        fix,
    });
}
