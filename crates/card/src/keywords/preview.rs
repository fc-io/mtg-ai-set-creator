//! What a keyword's Preview shows (`docs/keywords.md`, "Preview"): its
//! parameters and the reminder's other placeholders explained with
//! examples, example abilities with sample values (`Pack 1` and `Pack 2`,
//! so plurals show), an example card for each (and a land and an Aura
//! when the reminder says `{this:…}`), drawn by the real renderer with
//! the reminder text, and the set's cards that use it.

use super::template::{Subject, fill};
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
    /// with what it means and examples ("in words: one (Pack 1), two
    /// (Pack 2)").
    pub uses: Vec<(String, String)>,
}

/// The reminder's placeholders in braces, each once, in order: `N:s`.
fn placeholders(reminder: &str) -> Vec<&str> {
    let mut found: Vec<&str> = Vec::new();
    let mut rest = reminder;
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}') else { break };
        let inner = &rest[open + 1..open + close];
        if !found.contains(&inner) {
            found.push(inner);
        }
        rest = &rest[open + close + 1..];
    }
    found
}

/// The pattern's parameters, each with the reminder's uses of it and
/// what they write for the sample values (`Pack 1`, `Pack 2`).
pub fn param_notes(keyword: &Keyword) -> Vec<ParamNote> {
    let params = keyword.params();
    params
        .iter()
        .map(|(name, kind)| {
            let uses = placeholders(&keyword.reminder)
                .into_iter()
                .filter(|inner| inner.split_once(':').map_or(*inner, |(key, _)| key) == name)
                .map(|inner| {
                    let form = inner.split_once(':').map_or("", |(_, form)| form);
                    let examples: Vec<String> = (0..2)
                        .map(|n| {
                            let values: Vec<(String, String)> =
                                params.iter().map(|(p, k)| (p.clone(), sample(*k, n).to_string())).collect();
                            let written = fill(&format!("{{{inner}}}"), &values, Subject::default());
                            let shown =
                                if written.is_empty() { "nothing".to_string() } else { format!("“{written}”") };
                            format!("{shown} ({})", sample_ability(keyword, n))
                        })
                        .collect();
                    (format!("{{{inner}}}"), format!("{}: {}", form_meaning(*kind, form), examples.join(", ")))
                })
                .collect();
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

/// The types `{this:…}` is shown on: a creature, a land, an Aura and an
/// instant, each with its type line.
const SUBJECTS: [(&str, &str); 4] = [
    ("a creature", "Creature — Beast"),
    ("a land", "Land"),
    ("an Aura", "Enchantment — Aura"),
    ("an instant", "Instant"),
];

/// The reminder's placeholders that aren't parameters: `{this:…}` (what
/// it writes on a creature, a land, an Aura and an instant) and
/// `CARDNAME`/`~`, each explained.
pub fn other_notes(keyword: &Keyword) -> Vec<ParamNote> {
    let params = keyword.params();
    let mut notes: Vec<ParamNote> = placeholders(&keyword.reminder)
        .into_iter()
        .filter(|inner| {
            let key = inner.split_once(':').map_or(*inner, |(key, _)| key);
            matches!(key, "this" | "This")
        })
        .map(|inner| {
            let form = inner.split_once(':').map_or("type", |(_, form)| form);
            let what = match form.trim() {
                "type" | "" => "the card with the keyword, by its own type".to_string(),
                "creature" => "the creature with the keyword, another permanent by its own type, or the \
                               creature an Aura, Equipment or spell gives it to"
                    .to_string(),
                "creature|that" => "the creature with the keyword, or “that creature” on any card that isn't \
                                    one (as MSE writes it)"
                    .to_string(),
                kind => format!("the {kind} with the keyword, or the one the card gives it to"),
            };
            let uses: Vec<(String, String)> = SUBJECTS
                .iter()
                .map(|(on, type_line)| {
                    let written = fill(&format!("{{{inner}}}"), &[], Subject { name: "", type_line });
                    (format!("on {on}"), format!("“{written}”"))
                })
                .collect();
            let mut uses: Vec<(String, String)> = uses;
            if !matches!(form.trim(), "type" | "") {
                let own = fill("{this:type}", &[], Subject { name: "", type_line: "Enchantment — Aura" });
                uses.push(("{this:type} instead".into(), format!("the card's own type, “{own}” on an Aura")));
            }
            ParamNote { placeholder: format!("{{{inner}}}"), what, uses }
        })
        .collect();
    let reminder = keyword.reminder.as_str();
    if reminder.contains("CARDNAME") || reminder.contains('~') {
        let written = if reminder.contains("CARDNAME") { "CARDNAME" } else { "~" };
        let example = sample_ability(keyword, 0);
        let card = if params.is_empty() || example.contains('{') {
            format!("{} Example", keyword.name.trim())
        } else {
            format!("{example} Example")
        };
        notes.push(ParamNote {
            placeholder: written.into(),
            what: "the card's name".into(),
            uses: vec![("on the first example card".into(), format!("“{card}”"))],
        });
    }
    notes
}

/// The `n`th example ability (`Pack 1`, `Pack 2`).
fn sample_ability(keyword: &Keyword, n: usize) -> String {
    let mut out = keyword.written().to_string();
    for (name, kind) in keyword.params() {
        out = out.replacen(&format!("{{{name}}}"), sample(kind, n), 1);
    }
    out
}

/// What `form` of a parameter writes, for the Preview.
fn form_meaning(kind: Param, form: &str) -> &'static str {
    if form.contains('|') {
        return "the first word for one, the second otherwise";
    }
    if form.starts_with('+') {
        return "for a mana cost the text after + then the cost; a cost in words in lower case";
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
    let count = if keyword.params().is_empty() { 1 } else { 2 };
    (0..count).map(|n| sample_ability(keyword, n)).collect()
}

/// The example cards the Preview draws: a green creature with each example
/// ability (or the keyword's own `example` rules text, the abilities in
/// it), its reminder text drawn even when the set's cards don't get it
/// (the keyword in it has `auto_reminder` on). When the reminder says
/// `{this:…}`, a land and an Aura with the first one too, so "this
/// creature", "this land" and "that creature" show side by side.
pub fn example_cards(keyword: &Keyword) -> Vec<Card> {
    let mut cards = creature_examples(keyword);
    let says_this =
        placeholders(&keyword.reminder).iter().any(|inner| inner.starts_with("this") || inner.starts_with("This"));
    if says_this && let Some(first) = cards.first().cloned() {
        let base = first.name.trim_end_matches(" Example").to_string();
        let mut land = Card::named(format!("{base} Land"));
        land.type_line = Some("Land".into());
        land.rarity = Some("common".into());
        land.rules_text = first.rules_text.clone();
        let mut aura = Card::named(format!("{base} Aura"));
        aura.mana_cost = Some("{1}{G}".into());
        aura.type_line = Some("Enchantment — Aura".into());
        aura.rarity = Some("common".into());
        aura.rules_text = first.rules_text.map(|rules| format!("Enchant creature\n{rules}"));
        cards.push(land);
        cards.push(aura);
    }
    cards
}

/// What an example card other than the creatures is, for the Preview's
/// "How it reads": "a land", "an Aura".
pub fn example_kind(card: &Card) -> Option<&'static str> {
    match card.type_line.as_deref()? {
        "Land" => Some("a land"),
        "Enchantment — Aura" => Some("an Aura"),
        _ => None,
    }
}

/// The example creatures: one per example ability, or the keyword's own
/// example.
fn creature_examples(keyword: &Keyword) -> Vec<Card> {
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
