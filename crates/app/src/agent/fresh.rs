//! A fresh value for one field of the open card (the card sidebar's
//! "Suggest name", "Suggest mana cost", …, [`card::fresh`]): the request
//! ([`request`]), a prompt that never shows the field's current value
//! ([`user_prompt`]), and the check that the answer sets only that field
//! ([`check`]).
//!
//! The prompt leaves the field out of the open card's TOML (a name goes
//! with the art paths named after it), leaves the open card out of the
//! card list and the goals (the full card is below), and has no lints and
//! no thread, which could quote it. The open card is called
//! [`OPEN_CARD_FILE`], as its file name may give its name away; a name
//! the rest of the set still uses becomes [`NAME_STAND_IN`].

use card::Card;
use card::fresh::{FreshField, FreshRequest};
use serde_json::Value;

use super::AgentContext;
use super::prompt::{LORE_NAME, file_name, prompt_with};

/// How a fresh-value request starts.
pub const FRESH_REQUEST: &str = "Suggest a new";
/// What the prompt calls the open card's file.
pub const OPEN_CARD_FILE: &str = "open_card.toml";
/// What the prompt says where the old name was (another card naming it,
/// old-style rules text).
pub const NAME_STAND_IN: &str = "CARDNAME";

/// The message asking for a fresh value of `request`'s field on `card`.
/// It names the face by number, not by name. AI prompt: suggest-field
pub fn request(card: &Card, request: FreshRequest) -> String {
    let field = request.field;
    let face = face_phrase(card, request);
    let keys = request.keys(card).join(" and ");
    let counter_hint = card
        .counter(request.face)
        .map(|c| format!("a whole number of starting {} counters (at least {})", c.name, c.minimum))
        .unwrap_or_default();
    let what = match field {
        FreshField::Name => {
            "an evocative name in the style of Magic card names (one to four words) that fits its type line, rules \
             text, flavor text, colors and art prompt, and is unlike every other card's name in the set. Only \
             the name: the file keeps its name"
        }
        FreshField::TypeLine => {
            "a type line in the card format (supertypes, card types, an em dash, then subtypes from Magic's lists) \
             that fits its name, rules text, mana cost, stats and art prompt"
        }
        FreshField::RulesText => {
            "rules text in modern Oracle templating, one ability per line, that fits its name, type line, mana \
             cost, stats, colors (the color pie) and rarity under New World Order (a common has one or two \
             simple lines); a planeswalker's are loyalty abilities (“+1: …”), a saga's are chapters (“I — …”)"
        }
        FreshField::FlavorText => {
            "flavor text: one or two evocative sentences, under 25 words, that fit its name, type line, \
             abilities, colors and art prompt, without restating its rules"
        }
        FreshField::Rarity => {
            "a rarity (common, uncommon, rare or mythic) that fits its complexity under New World Order, its \
             power for its cost, whether it is legendary, and the set's rarity goals"
        }
        FreshField::ManaCost => {
            "a mana cost in braces ({2}{W}) that fits its rules text, stats, type line and rarity under modern \
             design norms (rate it against recent cards at that rarity), in the card's colors"
        }
        FreshField::PowerToughness => {
            "power and toughness that fit its mana cost, rarity, rules text and creature types under modern \
             design norms"
        }
        FreshField::Loyalty => "a starting loyalty that fits its mana cost, rarity and loyalty abilities",
        FreshField::Counter => &counter_hint,
        FreshField::Defense => "a defense that fits its mana cost, rarity and what happens when it is defeated",
    };
    let colors = match field {
        FreshField::ManaCost => format!(" Keep the card's colors ({}).", card.frame().name()),
        _ => String::new(),
    };
    // The answer sets only the name; the moment it is from goes in its text.
    let lore = match field {
        FreshField::Name => format!(" {LORE_NAME}"),
        _ => String::new(),
    };
    let face_key = match request.face {
        0 => String::new(),
        face => format!(", \"face\": {}", face + 1),
    };
    format!(
        "{FRESH_REQUEST} {label} for the open card ({OPEN_CARD_FILE}{face}). Its current {label} is left out on \
         purpose: make up {what}, from the card's other fields and the set, not from any earlier {label}.{colors}{lore} \
         Answer with exactly one action, {{\"type\": \"set_fields\", \"filename\": \"{OPEN_CARD_FILE}\"{face_key}, \
         \"fields\": {{…}}}}, setting only {keys}, and change nothing else.",
        label = field.label(),
    )
}

/// ", the back" or ", face 3": which face `request` is about, on a card
/// with more than one; the card's rarity is no face's.
fn face_phrase(card: &Card, request: FreshRequest) -> String {
    if card.face_count() < 2 || request.field == FreshField::Rarity {
        return String::new();
    }
    match (card.card_layout().double_faced(), request.face) {
        (true, 0) => ", its front".into(),
        (true, 1) => ", its back".into(),
        (_, face) => format!(", face {}", face + 1),
    }
}

/// The prompt for `message`, a fresh-value request: the project as
/// [`prompt_with`] gives it, without the field's value.
pub fn user_prompt(context: &AgentContext, request: FreshRequest, message: &str) -> String {
    let mut scrubbed = context.clone();
    scrubbed.fresh = None;
    let Some((path, text)) = &context.active else {
        return prompt_with(&scrubbed, &[], message, false);
    };
    scrubbed.cards.retain(|(card, _)| card != path);
    let stripped =
        context.active_card().and_then(|(_, card)| card::fresh::strip_for(text, request, &card)).unwrap_or_default();
    scrubbed.active = Some((path.with_file_name(OPEN_CARD_FILE), stripped));
    let mut out = prompt_with(&scrubbed, &[], message, false);
    if request.field == FreshField::Name {
        let old = Card::from_toml(text).map(|card| card::fresh::current_values(&card, request)).unwrap_or_default();
        for name in old.iter().filter(|name| name.chars().count() >= 3) {
            out = replace_ignoring_case(&out, name, NAME_STAND_IN);
        }
        // The file is named after the front (a back face's name is
        // another).
        let stem = file_name(path).trim_end_matches(".toml").to_string();
        if request.face == 0 && stem.chars().count() >= 3 {
            out = replace_ignoring_case(&out, &stem, "open_card");
        }
    }
    out
}

/// `text` with every `from` (ASCII case aside) replaced by `to`.
fn replace_ignoring_case(text: &str, from: &str, to: &str) -> String {
    let (lower, needle) = (text.to_ascii_lowercase(), from.to_ascii_lowercase());
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for (start, _) in lower.match_indices(&needle) {
        out.push_str(&text[last..start]);
        out.push_str(to);
        last = start + needle.len();
    }
    out.push_str(&text[last..]);
    out
}

/// The answer's actions, if they are exactly one set_fields of the open
/// card's `request` field (its face, only its keys, not blank), as the
/// action to carry out: the real file name and face filled in. Otherwise
/// why not.
pub fn check(context: &AgentContext, request: FreshRequest, actions: &[Value]) -> Result<Value, String> {
    let field = request.field;
    let active = context.active_card();
    let mut wanted = active.as_ref().map(|(_, card)| request.keys(card)).unwrap_or_default();
    let keys_label = wanted.join(" and ");
    let fail = |why: String| {
        Err(format!(
            "The agent's {} wasn't one set_fields action with only {}: {why}. Nothing was changed.",
            field.label(),
            keys_label.as_str(),
        ))
    };
    let Some((path, text)) = &context.active else {
        return fail("no card is open".into());
    };
    let filename = file_name(path);
    let [action] = actions else {
        return fail(format!("it had {} actions", actions.len()));
    };
    let kind = action.get("type").and_then(Value::as_str).unwrap_or_default();
    if kind != "set_fields" {
        return fail(format!("it was {kind}"));
    }
    let named = action.get("filename").and_then(Value::as_str).unwrap_or_default();
    let named = named.trim().rsplit('/').next().unwrap_or_default();
    if ![OPEN_CARD_FILE, filename.as_str()].contains(&named) {
        return fail(format!("it was for {named}"));
    }
    let face = match action.get("face") {
        None | Some(Value::Null) => Some(0),
        Some(Value::String(target)) => {
            Card::from_toml(text).ok().and_then(|card| card::face_edit::resolve(&card, target))
        }
        Some(other) => Card::from_toml(text).ok().and_then(|card| card::face_edit::resolve(&card, &other.to_string())),
    };
    if field != FreshField::Rarity && face != Some(request.face) {
        return fail(format!("it was for another face ({})", action.get("face").unwrap_or(&Value::Null)));
    }
    let Some(fields) = action.get("fields").and_then(Value::as_object) else {
        return fail("it had no fields".into());
    };
    let mut keys: Vec<&str> = fields.keys().map(String::as_str).collect();
    keys.sort_unstable();
    if wanted.is_empty() {
        return fail("no matching field".into());
    }
    wanted.sort_unstable();
    if keys != wanted {
        return fail(format!("it set {}", keys.join(", ")));
    }
    let value = |value: &Value| match value {
        Value::String(text) => text.trim().to_string(),
        Value::Null => String::new(),
        other => other.to_string(),
    };
    let values: serde_json::Map<String, Value> =
        fields.iter().map(|(key, v)| (key.clone(), Value::String(value(v)))).collect();
    if let Some((key, _)) = values.iter().find(|(_, v)| v.as_str().is_none_or(str::is_empty)) {
        return fail(format!("{key} was blank"));
    }
    if field == FreshField::Counter
        && let Some(c) = active.as_ref().and_then(|(_, card)| card.counter(request.face))
        && !values.get(wanted[0]).and_then(Value::as_str).is_some_and(|s| c.valid(s))
    {
        return fail(format!("{} must be a whole number of at least {}", c.field, c.minimum));
    }
    if let Some(rarity) = values.get("rarity").and_then(Value::as_str)
        && card::Rarity::parse(rarity).is_none()
    {
        return fail(format!("“{rarity}” isn't a rarity"));
    }
    let mut checked = serde_json::json!({"type": "set_fields", "filename": filename, "fields": values});
    if request.face > 0 {
        checked["face"] = Value::from(request.face + 1);
    }
    Ok(checked)
}

#[cfg(test)]
#[path = "fresh_tests.rs"]
mod tests;
