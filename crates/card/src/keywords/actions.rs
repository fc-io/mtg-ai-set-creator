//! Keyword actions: a set keyword whose pattern ends with "." (`Scry {N}.`,
//! `Stonecast {N}.`) is a sentence, not an ability, and is found anywhere
//! in a line: alone (`Stonecast 3.`), after a cost (`{T}: Stonecast 3.`) or
//! inside a sentence (`When this creature enters, stonecast 3.`). Its
//! reminder text goes right after its sentence's period, as Magic prints
//! `Scry 1. (Look at the top card…)` ([`with_actions`];
//! `docs/keywords.md`, "Keyword actions").

use super::once::{Once, same};
use super::{Keyword, Subject, loose, strip_prefix_ci};
use crate::lang::dictionary::ReminderWords;

impl Keyword {
    /// Whether it's a keyword action: its pattern ends with ".".
    pub fn is_action(&self) -> bool {
        self.written().ends_with('.')
    }

    /// The action as matched in a sentence: its pattern without the period.
    pub(crate) fn action_body(&self) -> Keyword {
        let pattern = self.written().trim_end_matches('.').trim_end().to_string();
        Keyword { pattern, lang: Default::default(), ..self.clone() }
    }
}

/// A keyword action found in a line.
#[derive(Debug)]
pub(crate) struct Found<'k> {
    pub keyword: &'k Keyword,
    pub values: Vec<(String, String)>,
    /// Where its words start in the line.
    pub start: usize,
    /// Where its reminder goes: after its sentence's period (or where the
    /// sentence ends without one).
    pub end: usize,
}

/// Where each word in `line` starts, outside parentheses, and whether it
/// starts a clause (the line's start, or after `.`, `:`, `,`, `;` or a dash).
pub(crate) fn word_starts(line: &str) -> Vec<(usize, bool)> {
    let mut out = Vec::new();
    let (mut depth, mut prev, mut last_mark) = (0usize, None::<char>, None::<char>);
    for (at, c) in line.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth == 0 && c.is_alphanumeric() && !prev.is_some_and(|p| p.is_alphanumeric() || p == '{') {
            let clause = last_mark.is_none_or(|mark| ".:,;—–".contains(mark));
            out.push((at, clause));
        }
        if !c.is_whitespace() {
            last_mark = Some(c);
        }
        prev = Some(c);
    }
    out
}

/// The sentence from `start`: where it stops (its period, a parenthesis or
/// the line's end) and where a reminder goes after it.
fn sentence_end(line: &str, start: usize) -> (usize, usize) {
    let stop = line[start..].find(['.', '(']).map_or(line.len(), |at| start + at);
    if line[stop..].starts_with('.') { (stop, stop + 1) } else { (stop, line[..stop].trim_end().len()) }
}

/// The keyword actions among some keywords, each with the body it's
/// matched by ([`Keyword::action_body`]), made once for many lines.
pub(crate) struct Actions<'k>(Vec<(&'k Keyword, Keyword)>);

impl<'k> Actions<'k> {
    pub(crate) fn new(keywords: impl IntoIterator<Item = &'k Keyword>) -> Self {
        Actions(
            keywords
                .into_iter()
                .filter(|k| k.is_action() && !k.head().is_empty())
                .map(|k| (k, k.action_body()))
                .collect(),
        )
    }

    /// [`actions_in`] with the actions made already.
    pub(crate) fn find(&self, line: &str) -> Vec<Found<'k>> {
        let actions = &self.0;
        let mut out: Vec<Found> = Vec::new();
        for (start, claactionstart) in word_starts(line) {
            if out.last().is_some_and(|found| start < found.end) {
                continue;
            }
            let (stop, end) = sentence_end(line, start);
            let sentence = &line[start..stop];
            for (keyword, body) in actions {
                let starts = strip_prefix_ci(sentence, keyword.head())
                    .is_some_and(|rest| !rest.starts_with(char::is_alphanumeric));
                if !starts {
                    continue;
                }
                let values = body.matches(sentence).or_else(|| {
                    // More words after it: only where a clause starts.
                    claactionstart.then(|| {
                        sentence
                            .match_indices([' ', ',', ';'])
                            .map(|(at, _)| at)
                            .rev()
                            .find_map(|at| body.matches(&sentence[..at]))
                    })?
                });
                if let Some(values) = values {
                    out.push(Found { keyword, values, start, end });
                    break;
                }
            }
        }
        out
    }
}

/// The keyword actions of `keywords` in `line`, in order: each whose words
/// are the rest of a sentence (`… stonecast 3.`), or start a clause with
/// more after them (`Stonecast 3 and draw a card.`).
pub(crate) fn actions_in<'k>(line: &str, keywords: &'k [Keyword]) -> Vec<Found<'k>> {
    Actions::new(keywords).find(line)
}

/// `line` with the reminder text of the keyword actions in it (whose
/// reminder is on and written) after their sentences, filled in for
/// `subject`; `None` when nothing changes. An action used more than once
/// gets it after its last use in the line, and not in a later line
/// ([`Once`]). Not for an action whose reminder the line has already (in
/// any case), or a use followed by parentheses (the card's own reminder).
pub(crate) fn with_actions(
    line: &str,
    actions: &Actions,
    subject: Subject,
    words: Option<&ReminderWords>,
    once: &mut Once,
    inserted: &mut dyn FnMut(&Keyword),
) -> Option<String> {
    let found = actions.find(line);
    if found.is_empty() {
        return None;
    }
    let written = loose(&crate::rules_markup::plain(line));
    let mut out = String::new();
    let mut from = 0;
    for (ix, action) in found.iter().enumerate() {
        let keyword = action.keyword;
        if once.given(keyword) || found[ix + 1..].iter().any(|later| same(later.keyword, keyword)) {
            continue;
        }
        once.give(keyword);
        let reminder = keyword.reminder_in(&once.values(keyword, &action.values), subject, words);
        let inner = loose(reminder.trim_start_matches('(').trim_end_matches(')'));
        let own = found
            .iter()
            .filter(|other| same(other.keyword, keyword))
            .any(|other| line[other.end..].trim_start().starts_with('('));
        if written.contains(&inner) || own {
            continue;
        }
        out.push_str(&line[from..action.end]);
        out.push(' ');
        inserted(keyword);
        out.push_str(&reminder);
        from = action.end;
    }
    if from == 0 {
        return None;
    }
    out.push_str(&line[from..]);
    Some(out)
}

#[cfg(test)]
#[path = "actions_tests.rs"]
mod tests;
