//! A keyword's reminder text once per face, as Magic prints it: Jadelight
//! Ranger "explores, then it explores again. (Reveal …)", Secrets of the
//! Key "Investigate. If …, investigate twice instead. (Create a Clue …)".
//! The reminder goes in the first line (ability) that uses the keyword,
//! after its last use there; a numbered keyword used with different
//! numbers gets the reminder with X for them, as Cryptic Annelid's "scry 1,
//! then scry 2, then scry 3. (To scry X, …)" and Tidings of War's "Amass
//! Goblins 1. … amass Goblins 3 instead. (To amass Goblins X, …)"
//! (`docs/keywords.md`, "Once per card").

use std::collections::{HashMap, HashSet};

use super::{Keyword, Param, actions, keyword_abilities};

/// The keywords one face's rules text uses and whose reminder it has had.
pub(crate) struct Once {
    /// The values of each use, by keyword ([`key`]).
    uses: HashMap<String, Vec<Vec<(String, String)>>>,
    given: HashSet<String>,
}

/// A keyword as counted: its reminder template, the same for a keyword
/// in English and in the set's language
/// ([`crate::lang::shown::localized_keywords`]).
fn key(keyword: &Keyword) -> String {
    keyword.reminder.trim().to_string()
}

/// Whether `a` and `b` are the same keyword, by [`key`].
pub(crate) fn same(a: &Keyword, b: &Keyword) -> bool {
    a.reminder.trim() == b.reminder.trim()
}

impl Once {
    /// The uses of `keywords` in `text` (one face's rules text), as
    /// [`super::expand_reminders`] finds them, but those with the card's
    /// own reminder text after them.
    pub(crate) fn new(text: &str, keywords: &[&Keyword], actions: &actions::Actions) -> Once {
        let mut uses: HashMap<String, Vec<Vec<(String, String)>>> = HashMap::new();
        for line in text.split('\n') {
            let parts = keyword_abilities(line).unwrap_or_default();
            let found: Vec<_> =
                parts.iter().map(|part| keywords.iter().find_map(|k| Some((k, k.matches(part)?)))).collect();
            let own = line.contains('(') && found.iter().all(Option::is_some);
            for (keyword, values) in found.into_iter().flatten().filter(|_| !own) {
                uses.entry(key(keyword)).or_default().push(values);
            }
            for found in actions.find(line) {
                if !line[found.end..].trim_start().starts_with('(') {
                    uses.entry(key(found.keyword)).or_default().push(found.values);
                }
            }
        }
        Once { uses, given: HashSet::new() }
    }

    /// Whether the face has had `keyword`'s reminder (or its own).
    pub(crate) fn given(&self, keyword: &Keyword) -> bool {
        self.given.contains(&key(keyword))
    }

    pub(crate) fn give(&mut self, keyword: &Keyword) {
        self.given.insert(key(keyword));
    }

    /// The values `keyword`'s one reminder is filled in with: `values`
    /// (a use's), with X for a number the face's uses differ in.
    pub(crate) fn values(&self, keyword: &Keyword, values: &[(String, String)]) -> Vec<(String, String)> {
        let uses = self.uses.get(&key(keyword)).map(Vec::as_slice).unwrap_or_default();
        values
            .iter()
            .map(|(name, value)| {
                let differs = uses.iter().flatten().any(|(other, v)| other == name && !v.eq_ignore_ascii_case(value));
                let value = if differs && Param::of(name) == Param::Number { "X" } else { value.as_str() };
                (name.clone(), value.to_string())
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "once_tests.rs"]
mod tests;
