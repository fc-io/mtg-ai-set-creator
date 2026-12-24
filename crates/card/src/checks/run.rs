//! Running a set's checks on a card ([`lint`]).

use super::{Check, Checks, Condition};
use crate::Card;
use crate::keywords::Keyword;
use crate::lint::Lint;
use crate::lore::mentions;
use crate::mana::ManaColor;

/// The lints of `checks` on `card`: per check, one for each of its
/// conditions the card (or a face of it) fails. Conditions on the
/// card's fields (`require_fields`, the mana value) look at the front;
/// those on its text at each face, a later face's lint naming it.
/// `keywords` (the set's) tell which reminder texts are drawn.
pub fn lint(card: &Card, checks: &Checks, keywords: &[Keyword]) -> Vec<Lint> {
    if checks.checks.is_empty() {
        return Vec::new();
    }
    let colors = card_colors(card);
    let mut out = Vec::new();
    for (ix, face) in card.face_cards().into_iter().enumerate() {
        for check in &checks.checks {
            if !selects(check, card, &face, &colors) {
                continue;
            }
            for condition in &check.conditions {
                let front_only = matches!(condition, Condition::RequireFields(_) | Condition::ManaValue { .. });
                if front_only && ix > 0 {
                    continue;
                }
                let subject = if front_only { card } else { &face };
                let Some(detail) = failure(condition, subject, checks, keywords) else { continue };
                out.push(found(check, ix, &face, &detail));
            }
        }
    }
    out.sort_by_key(|lint| lint.severity);
    out
}

fn found(check: &Check, ix: usize, face: &Card, detail: &str) -> Lint {
    let mut message = format!("{}: {detail}.", check.message.trim_end_matches(['.', ':']));
    if ix > 0 {
        message = format!("{}: {message}", face.name.trim());
    }
    if let Some(hint) = &check.hint {
        message.push_str(&format!(" Fix: {hint}"));
    }
    Lint { id: check.id, severity: check.severity, message, fix: None }
}

/// Whether `check` is for `face` of `card`: its rarity, the card's
/// colors, the face's type line.
fn selects(check: &Check, card: &Card, face: &Card, colors: &[char]) -> bool {
    if !check.rarity.is_empty() && !check.rarity.contains(&card.rarity()) {
        return false;
    }
    if !check.color.is_empty() && !check.color.iter().any(|c| colors.contains(c)) {
        return false;
    }
    let line = face.type_line.as_deref().unwrap_or_default();
    check.types.is_empty() || check.types.iter().any(|word| mentions(line, word))
}

/// The card's color letters, `C` when it has none, `M` too when it has
/// two or more: its mana costs' (both halves of a split card).
fn card_colors(card: &Card) -> Vec<char> {
    let colors: Vec<ManaColor> = crate::mana::colors(&card.colour_costs());
    let mut out: Vec<char> = colors.iter().map(|color| color.letter()).collect();
    match out.len() {
        0 => out.push('C'),
        1 => {}
        _ => out.push('M'),
    }
    out
}

/// What is wrong, when `card` fails `condition`: "uses “hexproof”".
fn failure(condition: &Condition, card: &Card, checks: &Checks, keywords: &[Keyword]) -> Option<String> {
    let rules = card.rules_text.as_deref().unwrap_or_default();
    match condition {
        Condition::ForbidWords(words) => {
            let text = outside_parentheses(rules);
            let used: Vec<String> =
                words.iter().filter(|word| mentions(&text, word)).map(|word| format!("“{word}”")).collect();
            (!used.is_empty()).then(|| format!("uses {}", used.join(", ")))
        }
        Condition::RequireFields(fields) => {
            let missing: Vec<&str> = fields
                .iter()
                .copied()
                .filter(|field| field_value(card, field).is_none_or(|value| value.trim().is_empty()))
                .collect();
            (!missing.is_empty()).then(|| format!("no {}", missing.join(", ")))
        }
        Condition::MaxRulesLength(max) => {
            let length = rules.replace("<i>", "").replace("</i>", "").trim().chars().count();
            (length > *max).then(|| format!("its rules text is {length} characters, over {max}"))
        }
        Condition::ManaValue { min, max } => {
            let value = card.mana_value();
            if max.is_some_and(|max| value > max) {
                return Some(format!("mana value {value}, over {}", max.unwrap_or_default()));
            }
            min.filter(|&min| value < min).map(|min| format!("mana value {value}, under {min}"))
        }
        Condition::RequireReminder(words) => {
            let drawn = |word: &str| {
                card.auto_reminder != Some(false)
                    && keywords.iter().any(|keyword| {
                        keyword.name.trim().eq_ignore_ascii_case(word)
                            && keyword.auto_reminder
                            && !keyword.reminder.trim().is_empty()
                    })
            };
            let bare: Vec<String> = words
                .iter()
                .filter(|word| !drawn(word))
                .filter(|word| {
                    rules.lines().any(|line| mentions(&outside_parentheses(line), word) && !line.contains('('))
                })
                .map(|word| format!("“{word}”"))
                .collect();
            (!bare.is_empty()).then(|| format!("{} without reminder text", bare.join(", ")))
        }
        Condition::LoreCreatureType => {
            let line = card.type_line.as_deref().unwrap_or_default();
            if !mentions(line, "creature") {
                return None;
            }
            let subtypes: Vec<&str> =
                line.split_once('—').map(|(_, rest)| rest.split_whitespace().collect()).unwrap_or_default();
            if subtypes.iter().any(|word| checks.lore_types.iter().any(|known| known.eq_ignore_ascii_case(word))) {
                return None;
            }
            if checks.lore_types.is_empty() {
                return Some("the lore has no creature-type pages yet".into());
            }
            let mut known = checks.lore_types.iter().take(12).cloned().collect::<Vec<_>>().join(", ");
            if checks.lore_types.len() > 12 {
                known.push_str(", …");
            }
            Some(match subtypes.is_empty() {
                true => format!("it has no creature type (the lore's: {known})"),
                false => format!("“{}” isn't a creature type of the lore's ({known})", subtypes.join(" ")),
            })
        }
        Condition::Pattern { field, regex, source, negate } => {
            let value = field_value(card, field).unwrap_or_default();
            match (regex.find(&value), negate) {
                (None, false) => Some(format!("its {field} doesn't match /{source}/")),
                (Some(found), true) => Some(format!("its {field} has “{}” (/{source}/)", short(found.as_str()))),
                _ => None,
            }
        }
    }
}

/// A face's field by its name in the file ([`super::FIELDS`]).
fn field_value(card: &Card, field: &str) -> Option<String> {
    let text = |value: &Option<String>| value.clone();
    match field {
        "name" => Some(card.name.clone()),
        "mana_cost" => text(&card.mana_cost),
        "type_line" => text(&card.type_line),
        "rarity" => text(&card.rarity),
        "rules_text" => text(&card.rules_text),
        "flavor_text" => text(&card.flavor_text),
        "art_prompt" => card.art_prompt.as_ref().and_then(|prompts| prompts.first()).map(str::to_string),
        "artist" => text(&card.artist),
        "power" => text(&card.power),
        "toughness" => text(&card.toughness),
        "loyalty" => text(&card.loyalty),
        "defense" => text(&card.defense),
        _ => None,
    }
}

/// `text` with what is inside parentheses (reminder text) blanked.
fn outside_parentheses(text: &str) -> String {
    let mut depth = 0usize;
    text.chars()
        .map(|c| match c {
            '(' => {
                depth += 1;
                ' '
            }
            ')' => {
                depth = depth.saturating_sub(1);
                ' '
            }
            _ if depth > 0 => ' ',
            c => c,
        })
        .collect()
}

fn short(text: &str) -> String {
    match text.chars().count() {
        0..=40 => text.to_string(),
        _ => format!("{}…", text.chars().take(40).collect::<String>()),
    }
}
