//! Which text fields a card still lacks, face by face, for the card tab's
//! "Suggest text for missing fields": what its layout and types call for
//! and it leaves blank (left out, or only spaces). Set-level fields
//! (`collector_number`, `rarity`, `artist`, `set_symbol`) and the art
//! files are never listed: the set and the art versions own them.
//!
//! Per face (0 the front, `n` the `n`th `[[faces]]`):
//!
//! - `name`: a face with none;
//! - `mana_cost`: a spell's face, but not a land, a token, the back of a
//!   transform, meld or battle card, or a flip card's second half;
//! - `type_line`: blank, or a creature, planeswalker or battle with no
//!   subtypes (then only the subtypes are wanted, [`MissingField::hint`]);
//! - `rules_text`: a face whose types do nothing without it (instants,
//!   sorceries, enchantments, sagas (their chapters), planeswalkers,
//!   battles, Runes, non-creature artifacts, non-basic lands); a creature may be
//!   vanilla;
//! - `power` and `toughness`: creatures and vehicles; `loyalty`:
//!   planeswalkers; `defense`: battles; the configured counter field: custom card types;
//! - `flavor_text`: the front, and the back of a double-faced card, but
//!   not planeswalkers, Runes, sagas, classes, levelers, tokens or basic lands (they rarely
//!   have any), nor the second half of a split, flip or adventure card;
//! - `art_prompt`: every face with art of its own
//!   ([`Card::face_wants_art`]), unless the card is a finished image
//!   (`card_image`).

use crate::Card;
use crate::faces::CardLayout;

/// One field a face leaves blank.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingField {
    /// The face: 0 the top-level fields, `n` the `n`th `[[faces]]`.
    pub face: usize,
    /// The field as the card file names it: `flavor_text`.
    pub field: String,
    /// What to write, when there is more to say than the field: "keep
    /// “Creature” and add its subtypes".
    pub hint: Option<String>,
}

/// The fields in the order they are listed, as a card file has them.
pub const FIELDS: [&str; 10] = [
    "name",
    "mana_cost",
    "type_line",
    "rules_text",
    "power",
    "toughness",
    "loyalty",
    "defense",
    "flavor_text",
    "art_prompt",
];

/// Every blank field `card` should have, front first, in [`FIELDS`] order
/// on each face.
pub fn missing_fields(card: &Card) -> Vec<MissingField> {
    (0..card.face_count()).flat_map(|ix| face_missing(card, ix)).collect()
}

/// The text face `ix` holds itself in `field` (the top-level field or the
/// `[[faces]]` table's, not the front's it may fall back to), trimmed;
/// `None` when blank.
pub fn own<'a>(card: &'a Card, ix: usize, field: &str) -> Option<&'a str> {
    let value = if ix == 0 {
        match field {
            "name" => Some(card.name.as_str()),
            "mana_cost" => card.mana_cost.as_deref(),
            "type_line" => card.type_line.as_deref(),
            "rules_text" => card.rules_text.as_deref(),
            "power" => card.power.as_deref(),
            "toughness" => card.toughness.as_deref(),
            "loyalty" => card.loyalty.as_deref(),
            "defense" => card.defense.as_deref(),
            "flavor_text" => card.flavor_text.as_deref(),
            "art_prompt" => crate::art_prompts::default_of(&card.art_prompt),
            _ => None,
        }
    } else {
        let face = card.faces.get(ix - 1)?;
        match field {
            "name" => Some(face.name.as_str()),
            "mana_cost" => face.mana_cost.as_deref(),
            "type_line" => face.type_line.as_deref(),
            "rules_text" => face.rules_text.as_deref(),
            "power" => face.power.as_deref(),
            "toughness" => face.toughness.as_deref(),
            "loyalty" => face.loyalty.as_deref(),
            "defense" => face.defense.as_deref(),
            "flavor_text" => face.flavor_text.as_deref(),
            "art_prompt" => crate::art_prompts::default_of(&face.art_prompt),
            _ => None,
        }
    };
    value.map(str::trim).filter(|value| !value.is_empty())
}

/// The fields face `ix` calls for, set or not, in [`FIELDS`] order but
/// for `type_line` (always wanted, and not listed).
pub fn wanted(card: &Card, ix: usize) -> Vec<&'static str> {
    wants(card, ix).into_iter().map(|(field, _)| field).collect()
}

/// The words of face `ix`'s own type line, lowercased.
fn type_words(card: &Card, ix: usize) -> Vec<String> {
    let lower = own(card, ix, "type_line").unwrap_or("").to_lowercase();
    lower.split(|ch: char| !ch.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

fn wants(card: &Card, ix: usize) -> Vec<(&'static str, Option<String>)> {
    let layout = card.card_layout();
    let words = type_words(card, ix);
    let has = |word: &str| words.iter().any(|w| w == word);
    let creature = has("creature") || has("vehicle");
    let walker = has("planeswalker");
    let battle = has("battle") || (ix == 0 && layout == CardLayout::Battle);
    let custom = card.definition(ix).is_some();
    let saga = has("saga") || (ix == 0 && layout == CardLayout::Saga);
    let token = has("token") || layout == CardLayout::Token;
    // Classes and levelers: their text box is full of levels.
    let class = has("class") || matches!(layout, CardLayout::Class | CardLayout::Leveler);
    let land = has("land");
    let basic = land && has("basic");

    let mut wants: Vec<(&'static str, Option<String>)> = vec![("name", None)];
    let costless_back = ix > 0 && matches!(layout, CardLayout::Transform | CardLayout::Meld | CardLayout::Battle);
    let flip_half = ix > 0 && layout == CardLayout::Flip;
    if !land && !token && !costless_back && !flip_half {
        wants.push(("mana_cost", None));
    }
    let needs_rules = ["instant", "sorcery", "enchantment"].iter().any(|t| has(t))
        || saga
        || walker
        || battle
        || custom
        || (has("artifact") && !creature)
        || (land && !basic);
    if !words.is_empty() && needs_rules {
        let hint = if saga {
            Some("its chapters, one per line: “I — …”, “II — …”, “III — …”".to_string())
        } else if walker {
            Some("its loyalty abilities, one per line: “+1: …”, “−2: …”".to_string())
        } else {
            None
        };
        wants.push(("rules_text", hint));
    }
    if creature {
        wants.push(("power", None));
        wants.push(("toughness", None));
    }
    if walker {
        wants.push(("loyalty", None));
    }
    if battle {
        wants.push(("defense", None));
    }
    let flavored_face = ix == 0 || layout.double_faced();
    if flavored_face && !custom && !walker && !saga && !token && !basic && !class {
        wants.push(("flavor_text", None));
    }
    if card.face_wants_art(ix) && card.card_image.is_none() {
        wants.push(("art_prompt", None));
    }
    wants
}

fn face_missing(card: &Card, ix: usize) -> Vec<MissingField> {
    let line = own(card, ix, "type_line").unwrap_or("");
    let words = type_words(card, ix);
    let has = |word: &str| words.iter().any(|w| w == word);
    let walker = has("planeswalker");
    let mut missing: Vec<MissingField> = wants(card, ix)
        .into_iter()
        .filter(|(field, _)| own(card, ix, field).is_none())
        .map(|(field, hint)| MissingField { face: ix, field: field.into(), hint })
        .collect();
    if let Some(c) = card.counter(ix)
        && card.counter_value(ix).is_none_or(|v| v.is_empty())
    {
        missing.push(MissingField {
            face: ix,
            field: card.counter_key(ix).unwrap_or(&c.field).into(),
            hint: Some(format!("starting {} counters (whole number, at least {})", c.name.to_lowercase(), c.minimum)),
        });
    }
    // A set type line can still miss its subtypes: a creature's, a
    // planeswalker's or a battle's.
    let subtyped = (has("creature") || walker || has("battle")) && !line.contains('—') && !line.contains(" - ");
    if line.is_empty() {
        missing.push(MissingField { face: ix, field: "type_line".into(), hint: None });
    } else if subtyped {
        let hint = format!("keep “{line}” and add its subtypes after an em dash");
        missing.push(MissingField { face: ix, field: "type_line".into(), hint: Some(hint) });
    }
    let order = |field: &str| FIELDS.iter().position(|f| *f == field).unwrap_or(FIELDS.len());
    missing.sort_by_key(|missing| order(&missing.field));
    missing
}

#[cfg(test)]
#[path = "missing_tests.rs"]
mod tests;
