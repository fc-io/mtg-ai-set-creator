//! `type-reminder`: a face whose type has rules players need on the card
//! but no reminder text in its `rules_text`. The app draws reminders only
//! for the set's keywords (`docs/keywords.md`); a Saga's lore counters, a
//! Class's levels and a set-defined card type's rules (a Rune's shared
//! use and Galder counters, `docs/card-types.md`) are the card's own text,
//! the reminder in parentheses first. `auto_reminder = false` turns it off.

use super::{Fix, Lint, Severity};
use crate::Card;

/// A Class's reminder, as Oracle prints it.
pub const CLASS_REMINDER: &str = "(Gain the next level as a sorcery to add its ability.)";

pub(super) fn check(card: &Card, lints: &mut Vec<Lint>) {
    if card.auto_reminder == Some(false) {
        return;
    }
    let rules = crate::rules_markup::plain(card.rules_text.as_deref().unwrap_or(""));
    if has_reminder(&rules) {
        return;
    }
    let subtypes = subtypes(card);
    let (message, fix) = if subtypes.iter().any(|word| word == "saga") {
        let last = last_chapter(&rules).unwrap_or(3);
        let reminder = format!(
            "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after {}.)",
            roman(last)
        );
        ("A Saga starts with its reminder text: “(As this Saga enters …)”.".to_string(), Some(reminder))
    } else if subtypes.iter().any(|word| word == "class") {
        ("A Class starts with its reminder text: “(Gain the next level …)”.".to_string(), Some(CLASS_REMINDER.into()))
    } else if let Some(def) = card.type_line.as_deref().and_then(|line| card.types.matching(line)) {
        let message = format!(
            "A {} has no reminder text: start its rules text with how a {} works, in parentheses (the app doesn't draw it).",
            def.name, def.name
        );
        (message, None)
    } else {
        return;
    };
    let fix = fix.map(|reminder| {
        let text = card.rules_text.as_deref().unwrap_or("").trim();
        let value = if text.is_empty() { reminder } else { format!("{reminder}\n{text}") };
        Fix::set("Add the reminder text", "rules_text", value)
    });
    lints.push(Lint { id: "type-reminder", severity: Severity::Warn, message, fix });
}

/// `type-reminder` on a translation's rules text `own` of `face` (the
/// English face): a Saga or Class whose translation has no reminder
/// text, or a set-defined card type's whose English has one. No fix:
/// the reminder is translated by hand.
pub(super) fn check_translation(face: &Card, own: &str, lints: &mut Vec<Lint>) {
    if face.auto_reminder == Some(false) || has_reminder(&crate::rules_markup::plain(own)) {
        return;
    }
    let english = crate::rules_markup::plain(face.rules_text.as_deref().unwrap_or(""));
    let subtypes = subtypes(face);
    let kind = if subtypes.iter().any(|word| word == "saga") {
        "Saga".to_string()
    } else if subtypes.iter().any(|word| word == "class") {
        "Class".to_string()
    } else if let Some(def) = face.type_line.as_deref().and_then(|line| face.types.matching(line))
        && has_reminder(&english)
    {
        def.name.clone()
    } else {
        return;
    };
    let message = format!(
        "A {kind} starts with its reminder text, in parentheses: translate the English one into this rules text by \
         hand."
    );
    lints.push(Lint { id: "type-reminder", severity: Severity::Warn, message, fix: None });
}

/// Whether a line of `rules` (plain text) is reminder text: it starts
/// with "(".
fn has_reminder(rules: &str) -> bool {
    rules.lines().any(|line| line.trim_start().starts_with('('))
}

/// The face's subtypes, lower case: the words after the type line's dash.
fn subtypes(card: &Card) -> Vec<String> {
    let line = card.type_line.as_deref().unwrap_or("");
    let Some((_, after)) = line.split_once(['—', '-']) else { return Vec::new() };
    after.split_whitespace().map(str::to_lowercase).collect()
}

/// A Saga's last chapter: the highest numeral that starts a line
/// ("I, II — …", "III — …").
fn last_chapter(rules: &str) -> Option<u32> {
    rules
        .lines()
        .filter_map(|line| line.split_once('—').map(|(head, _)| head))
        .flat_map(|head| head.split(',').map(str::trim).collect::<Vec<_>>())
        .filter_map(numeral)
        .max()
}

const NUMERALS: [&str; 10] = ["I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X"];

fn numeral(text: &str) -> Option<u32> {
    NUMERALS.iter().position(|n| *n == text).map(|ix| ix as u32 + 1)
}

fn roman(n: u32) -> &'static str {
    NUMERALS.get(n.saturating_sub(1) as usize).copied().unwrap_or("III")
}
