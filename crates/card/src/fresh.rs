//! A fresh value for one field of a card, for the card tab's "Suggest
//! name", "Suggest mana cost", …: which fields can be asked for on a face
//! ([`FreshField::state`]), and the card's text with the field's current
//! value taken out ([`strip`]), so whoever suggests one sees only the
//! other fields.
//!
//! Unlike "Suggest text for missing fields" ([`crate::missing`]), a field
//! that is set can be asked for too: the suggestion replaces it.

use toml_edit::DocumentMut;

use crate::Card;
use crate::missing;

/// A field (or pair of fields) a fresh value can be asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FreshField {
    Name,
    TypeLine,
    RulesText,
    FlavorText,
    Rarity,
    ManaCost,
    /// `power` and `toughness`, together.
    PowerToughness,
    Loyalty,
    Defense,
    Counter,
}

/// One "suggest a fresh value" request: the field, on face `face` (0 the
/// top-level fields, `n` the `n`th `[[faces]]`; always 0 for
/// [`FreshField::Rarity`], which is the card's).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FreshRequest {
    pub field: FreshField,
    pub face: usize,
}

impl FreshRequest {
    pub fn keys(self, card: &Card) -> Vec<&str> {
        if self.field == FreshField::Counter {
            card.counter_key(self.face).into_iter().collect()
        } else {
            self.field.keys().to_vec()
        }
    }

    pub fn new(field: FreshField, face: usize) -> Self {
        let face = if field == FreshField::Rarity { 0 } else { face };
        Self { field, face }
    }
}

impl FreshField {
    /// Every field, in the sidebar's order.
    pub const ALL: [FreshField; 10] = [
        FreshField::Name,
        FreshField::TypeLine,
        FreshField::RulesText,
        FreshField::FlavorText,
        FreshField::Rarity,
        FreshField::ManaCost,
        FreshField::PowerToughness,
        FreshField::Loyalty,
        FreshField::Defense,
        FreshField::Counter,
    ];

    /// The card file's keys it sets.
    pub fn keys(self) -> &'static [&'static str] {
        match self {
            FreshField::Name => &["name"],
            FreshField::TypeLine => &["type_line"],
            FreshField::RulesText => &["rules_text"],
            FreshField::FlavorText => &["flavor_text"],
            FreshField::Rarity => &["rarity"],
            FreshField::ManaCost => &["mana_cost"],
            FreshField::PowerToughness => &["power", "toughness"],
            FreshField::Loyalty => &["loyalty"],
            FreshField::Defense => &["defense"],
            FreshField::Counter => &[],
        }
    }

    /// Its name as the app shows it, in British English as the rest of the
    /// app ("flavour text"); [`Self::label`] is the official one, for the
    /// agent.
    pub fn shown(self) -> &'static str {
        match self {
            FreshField::FlavorText => "flavour text",
            other => other.label(),
        }
    }

    /// Its official name, lowercase: "type line", "power/toughness".
    pub fn label(self) -> &'static str {
        match self {
            FreshField::Name => "name",
            FreshField::TypeLine => "type line",
            FreshField::RulesText => "rules text",
            FreshField::FlavorText => "flavor text",
            FreshField::Rarity => "rarity",
            FreshField::ManaCost => "mana cost",
            FreshField::PowerToughness => "power/toughness",
            FreshField::Loyalty => "loyalty",
            FreshField::Defense => "defense",
            FreshField::Counter => "counter",
        }
    }

    /// Whether it can be asked for on face `face` of `card`: `Err` with
    /// why not. Always when the face has a value; otherwise mana costs
    /// only on faces that have one, power/toughness on creatures and
    /// vehicles, loyalty on planeswalkers, defense on battles, counters on custom types.
    pub fn state(self, card: &Card, face: usize) -> Result<(), &'static str> {
        let face = if self == FreshField::Rarity { 0 } else { face };
        let wanted = missing::wanted(card, face);
        let set = self.keys().iter().any(|key| match *key {
            "rarity" => card.rarity.as_deref().is_some_and(|r| !r.trim().is_empty()),
            key => missing::own(card, face, key).is_some(),
        });
        let wants = |key: &str| set || wanted.contains(&key);
        match self {
            FreshField::ManaCost if !wants("mana_cost") => Err("This face has no mana cost"),
            FreshField::PowerToughness if !wants("power") => Err("Not a creature"),
            FreshField::Loyalty if !wants("loyalty") => Err("Not a planeswalker"),
            FreshField::Defense if !wants("defense") => Err("Not a battle"),
            FreshField::Counter if card.counter(face).is_none() => Err("No counter on this face"),
            _ => Ok(()),
        }
    }

    /// The field the sidebar's stats row asks for on face `face`: loyalty
    /// for a planeswalker, defense for a battle, a custom counter if defined, else power/toughness.
    pub fn stats(card: &Card, face: usize) -> FreshField {
        [FreshField::Counter, FreshField::Loyalty, FreshField::Defense]
            .into_iter()
            .find(|field| field.state(card, face).is_ok())
            .unwrap_or(FreshField::PowerToughness)
    }
}

/// `text`, a card file, without `request`'s field on its face; the name
/// goes with the art paths (`art`, `card_image`), which are named after
/// it. `None` when `text` doesn't parse or has no such face.
pub fn strip(text: &str, request: FreshRequest) -> Option<String> {
    strip_for(text, request, &Card::from_toml(text).ok()?)
}

pub fn strip_for(text: &str, request: FreshRequest, card: &Card) -> Option<String> {
    let mut doc: DocumentMut = text.parse().ok()?;
    let table = crate::face_edit::table_mut(&mut doc, request.face).ok()?;
    for key in &request.keys(card) {
        table.remove(key);
    }
    if request.field == FreshField::Counter
        && let Some(c) = card.counter(request.face)
        && let Some(old) = &c.legacy_field
    {
        table.remove(old);
    }
    if request.field == FreshField::Name {
        table.remove("art");
        table.remove("card_image");
    }
    Some(doc.to_string())
}

/// The value(s) `request`'s field holds on `card` now, trimmed and not
/// blank: what a request must not show.
pub fn current_values(card: &Card, request: FreshRequest) -> Vec<String> {
    if request.field == FreshField::Counter {
        return card.counter_value(request.face).into_iter().collect();
    }
    request
        .field
        .keys()
        .iter()
        .filter_map(|key| match *key {
            "rarity" => card.rarity.as_deref().map(str::trim).filter(|r| !r.is_empty()),
            key => missing::own(card, request.face, key),
        })
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DELVER: &str = "name = \"Delver\"\nlayout = \"transform\"\nmana_cost = \"{U}\"\nrarity = \"uncommon\"\n\
                          type_line = \"Creature — Human Wizard\"\nart = \"art/delver.png\"\npower = \"1\"\n\
                          toughness = \"1\"\n\n[[faces]]\nname = \"Aberration\"\n\
                          type_line = \"Creature — Insect\"\nrules_text = \"Flying\"\npower = \"3\"\n\
                          toughness = \"2\"\n";

    #[test]
    fn strips_only_the_field_on_its_face() {
        let back = strip(DELVER, FreshRequest::new(FreshField::PowerToughness, 1)).unwrap();
        let card = Card::from_toml(&back).unwrap();
        assert_eq!((card.power.as_deref(), card.toughness.as_deref()), (Some("1"), Some("1")));
        assert_eq!((card.faces[0].power.as_deref(), card.faces[0].toughness.as_deref()), (None, None));

        let name = strip(DELVER, FreshRequest::new(FreshField::Name, 0)).unwrap();
        assert!(!name.contains("Delver") && !name.contains("delver"), "{name}");
        assert!(name.contains("Aberration"));

        // Rarity is the card's, whatever the face.
        let rarity = strip(DELVER, FreshRequest::new(FreshField::Rarity, 1)).unwrap();
        assert!(!rarity.contains("uncommon"));
    }

    #[test]
    fn states_follow_the_face() {
        let card = Card::from_toml(DELVER).unwrap();
        // The back of a transform card has no mana cost.
        assert_eq!(FreshField::ManaCost.state(&card, 1), Err("This face has no mana cost"));
        assert_eq!(FreshField::ManaCost.state(&card, 0), Ok(()));
        // A set field can always be asked for again.
        assert_eq!(FreshField::Name.state(&card, 0), Ok(()));
        assert_eq!(FreshField::stats(&card, 1), FreshField::PowerToughness);
        let bolt = Card::from_toml("name = \"Bolt\"\ntype_line = \"Instant\"\n").unwrap();
        assert_eq!(FreshField::PowerToughness.state(&bolt, 0), Err("Not a creature"));
        let walker = Card::from_toml("name = \"Jace\"\ntype_line = \"Legendary Planeswalker — Jace\"\n").unwrap();
        assert_eq!(FreshField::stats(&walker, 0), FreshField::Loyalty);
        let battle = Card::from_toml("name = \"Siege\"\ntype_line = \"Battle — Siege\"\n").unwrap();
        assert_eq!(FreshField::stats(&battle, 0), FreshField::Defense);
        let land = Card::from_toml("name = \"Vale\"\ntype_line = \"Land\"\n").unwrap();
        assert!(FreshField::ManaCost.state(&land, 0).is_err());
    }

    #[test]
    fn current_values_are_the_faces() {
        let card = Card::from_toml(DELVER).unwrap();
        let back = FreshRequest::new(FreshField::PowerToughness, 1);
        assert_eq!(current_values(&card, back), ["3", "2"]);
        assert_eq!(current_values(&card, FreshRequest::new(FreshField::Rarity, 1)), ["uncommon"]);
    }
}
