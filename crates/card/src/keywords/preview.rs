//! What a keyword's Preview shows (`docs/keywords.md`, "Preview"): its
//! parameters explained, example abilities with sample values (`Pack 1`
//! and `Pack 2`, so plurals show), an example card for each, drawn by
//! the real renderer with the reminder text, and the set's cards that use
//! it.

use super::{Keyword, Param, keyword_abilities, strip_prefix_ci};
use crate::Card;

/// A parameter of the pattern and what the reminder does with it.
#[derive(Clone, Debug, PartialEq)]
pub struct ParamNote {
    /// `{N}`.
    pub placeholder: String,
    /// "a number (or X)".
    pub what: String,
    /// The forms the reminder writes it in (`{N:words}`, `{N:s}`), each
    /// with what it means.
    pub uses: Vec<(String, &'static str)>,
}

/// The pattern's parameters, each with the reminder's uses of it.
pub fn param_notes(keyword: &Keyword) -> Vec<ParamNote> {
    keyword
        .params()
        .into_iter()
        .map(|(name, kind)| {
            let mut uses: Vec<(String, &'static str)> = Vec::new();
            let mut rest = keyword.reminder.as_str();
            while let Some(open) = rest.find('{') {
                let Some(close) = rest[open..].find('}') else { break };
                let inner = &rest[open + 1..open + close];
                let (key, form) = inner.split_once(':').unwrap_or((inner, ""));
                let placeholder = format!("{{{inner}}}");
                if key == name && !uses.iter().any(|(p, _)| *p == placeholder) {
                    uses.push((placeholder, form_meaning(kind, form)));
                }
                rest = &rest[open + close + 1..];
            }
            let what = match kind {
                Param::Number => "a number (or X)",
                Param::Mana => "a mana cost ({2}{G})",
                Param::Cost => "a cost: mana, or words (Discard a card)",
                Param::Text => "some text",
            };
            ParamNote { placeholder: format!("{{{name}}}"), what: what.into(), uses }
        })
        .collect()
}

/// What `form` of a parameter writes, for the Preview.
fn form_meaning(kind: Param, form: &str) -> &'static str {
    if form.contains('|') {
        return "the first word for one, the second otherwise";
    }
    if form.starts_with('+') {
        return "a mana cost after the text; a cost in words in lower case";
    }
    match form {
        "" => "as written",
        "words" => "in words: two",
        "Words" => "in words, capitalised: Two",
        "a" if kind == Param::Number => "in words, a for one",
        "A" if kind == Param::Number => "in words, capitalised, A for one",
        "a" | "A" => "after a or an",
        "multiple" => "in words, nothing for one",
        "ordinal" => "first, second…",
        "Ordinal" => "First, Second…",
        "s" => "s unless it is one",
        "lower" => "in lower case",
        _ => "as written (unknown form)",
    }
}

/// A sample value for parameter `kind`, the `n`th (0 or 1): numbers 1 and
/// 2 so plurals show; a mana cost and a cost in words.
fn sample(kind: Param, n: usize) -> &'static str {
    match (kind, n) {
        (Param::Number, 0) => "1",
        (Param::Number, _) => "2",
        (Param::Mana, 0) => "{1}{G}",
        (Param::Mana, _) => "{3}{G}{G}",
        (Param::Cost, 0) => "{2}{G}",
        (Param::Cost, _) => "Discard a card",
        (Param::Text, 0) => "Elf",
        (Param::Text, _) => "Goblin",
    }
}

/// The keyword written with sample values: two abilities when it has
/// parameters (`Pack 1`, `Pack 2`), else the name.
pub fn example_abilities(keyword: &Keyword) -> Vec<String> {
    let params = keyword.params();
    let count = if params.is_empty() { 1 } else { 2 };
    (0..count)
        .map(|n| {
            let mut out = keyword.written().to_string();
            for (name, kind) in &params {
                out = out.replacen(&format!("{{{name}}}"), sample(*kind, n), 1);
            }
            out
        })
        .collect()
}

/// The example cards the Preview draws: a green creature with each example
/// ability (or the keyword's own `example` rules text, the abilities in
/// it), its reminder text drawn even when the set's cards don't get it
/// (the keyword in it has `auto_reminder` on).
pub fn example_cards(keyword: &Keyword) -> Vec<Card> {
    let lines: Vec<String> = if keyword.example.trim().is_empty() {
        example_abilities(keyword)
    } else {
        vec![keyword.example.trim().to_string()]
    };
    lines
        .into_iter()
        .map(|rules| {
            // Named after the ability (Pack 2 Example, for CARDNAME), unless
            // it has symbols, which a name can't show.
            let first = rules.split('\n').next().unwrap_or("").trim();
            let name = match keyword.example.trim().is_empty() && !first.contains('{') {
                true => format!("{first} Example"),
                false => format!("{} Example", keyword.name.trim()),
            };
            let mut card = Card::named(name);
            card.mana_cost = Some("{2}{G}".into());
            card.type_line = Some("Creature — Beast".into());
            card.rarity = Some("common".into());
            card.power = Some("3".into());
            card.toughness = Some("3".into());
            card.rules_text = Some(rules);
            card
        })
        .collect()
}

/// `keyword` as the example cards draw it: its reminder text on.
pub fn drawn(keyword: &Keyword) -> Keyword {
    Keyword { auto_reminder: true, ..keyword.clone() }
}

/// Whether `card` uses `keyword`: an ability of a keyword line is it (or
/// starts with its words, as the lint catches), or its words are in the
/// rules text as a word of their own.
pub fn uses(card: &Card, keyword: &Keyword) -> bool {
    let head = keyword.head();
    if head.is_empty() {
        return false;
    }
    card.face_cards().iter().any(|face| {
        let rules = crate::rules_markup::plain(face.rules_text.as_deref().unwrap_or(""));
        let on_line = rules.split('\n').filter_map(keyword_abilities).flatten().any(|part| {
            keyword.matches(part).is_some()
                || strip_prefix_ci(part, head).is_some_and(|rest| !rest.starts_with(char::is_alphanumeric))
        });
        on_line || contains_word(&rules, head)
    })
}

/// Whether `words` is in `text` (any case) with no letter or digit
/// either side.
fn contains_word(text: &str, words: &str) -> bool {
    let lower = text.to_lowercase();
    let want = words.to_lowercase();
    let mut from = 0;
    while let Some(at) = lower[from..].find(&want) {
        let start = from + at;
        let end = start + want.len();
        let before = lower[..start].chars().next_back().is_some_and(char::is_alphanumeric);
        let after = lower[end..].chars().next().is_some_and(char::is_alphanumeric);
        if !before && !after {
            return true;
        }
        from = end;
    }
    false
}

#[cfg(test)]
#[path = "preview_tests.rs"]
mod tests;
