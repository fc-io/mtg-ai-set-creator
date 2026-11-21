//! The set overview's card filter and sort: colour, rarity, type, mana
//! value, lints, art, archetype and free text, kept per set in
//! `.mtg/session.toml`. Each part left at its default lets every card
//! through; parts are AND-ed, the choices within a part OR-ed.
//!
//! Colours: the WUBRG toggles match by the mana cost's colours, either
//! *including* (the card has any of the chosen colours) or *exactly* (its
//! colours are the chosen ones, no more); the multicolour, colourless and
//! land toggles add those cards. Types match a word of the type line
//! ("creature", "token", "saga"), a face's, or the card's layout
//! (`adventure`, `transform`, …). The text matches
//! every word in the name, type line or rules text (a face's too), as typed or as a name
//! key ([`crate::art_match::normalize`], as the file tree's filter does).

use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

use crate::Card;
use crate::art_match::normalize;
use crate::lint::Severity;
use crate::mana::{self, ManaColor};
use crate::stats::{self, CardType, ColorGroup};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorMode {
    #[default]
    Including,
    Exactly,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LintFilter {
    #[default]
    Any,
    /// At least one error.
    Errors,
    /// At least one warning.
    Warnings,
    /// No error or warning (suggestions allowed).
    Clean,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArtFilter {
    #[default]
    Any,
    Has,
    /// No real art yet ([`crate::art_missing::needs_art`]).
    Missing,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SortKey {
    /// Collector number, the set's own order.
    #[default]
    Number,
    Name,
    ManaValue,
    Color,
    Rarity,
    Type,
}

impl SortKey {
    pub const ALL: [SortKey; 6] =
        [SortKey::Number, SortKey::Name, SortKey::ManaValue, SortKey::Color, SortKey::Rarity, SortKey::Type];

    pub fn label(self) -> &'static str {
        match self {
            SortKey::Number => "Number",
            SortKey::Name => "Name",
            SortKey::ManaValue => "Mana value",
            SortKey::Color => "Colour",
            SortKey::Rarity => "Rarity",
            SortKey::Type => "Type",
        }
    }
}

/// The type words the overview always offers; others ("token", "saga",
/// …) show once a card of the set has them ([`type_words`]).
pub const MAIN_TYPES: [&str; 7] = ["creature", "instant", "sorcery", "enchantment", "artifact", "planeswalker", "land"];

/// Words of type lines that are worth a filter beside [`MAIN_TYPES`].
const OTHER_TYPES: [&str; 15] = [
    "battle",
    "legendary",
    "token",
    "saga",
    "adventure",
    "transform",
    "modal_dfc",
    "split",
    "aura",
    "equipment",
    "vehicle",
    "class",
    "case",
    "room",
    "kindred",
];

/// What a card is filtered by beside the card itself.
#[derive(Clone, Copy, Debug, Default)]
pub struct Facts {
    /// Its worst lint, if any.
    pub worst: Option<Severity>,
    pub warnings: bool,
    pub needs_art: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CardFilter {
    /// The WUBRG letters chosen, in that order: `"WU"`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub colors: String,
    #[serde(skip_serializing_if = "is_default")]
    pub color_mode: ColorMode,
    #[serde(skip_serializing_if = "is_default")]
    pub multicolor: bool,
    #[serde(skip_serializing_if = "is_default")]
    pub colorless: bool,
    #[serde(skip_serializing_if = "is_default")]
    pub land: bool,
    /// `"common"`, `"rare"`, …
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rarities: Vec<String>,
    /// Lowercase type words: `"creature"`, `"token"`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub types: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mana_min: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mana_max: Option<u32>,
    #[serde(skip_serializing_if = "is_default")]
    pub lints: LintFilter,
    #[serde(skip_serializing_if = "is_default")]
    pub art: ArtFilter,
    /// An archetype's colour pair: `"WU"`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub archetype: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(skip_serializing_if = "is_default")]
    pub sort: SortKey,
    /// The overview's numbers count the filtered cards, not the set.
    #[serde(skip_serializing_if = "is_default")]
    pub stats_filtered: bool,
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// A rarity's key, as [`CardFilter::rarities`] holds it.
pub fn rarity_key(rarity: crate::Rarity) -> &'static str {
    match rarity {
        crate::Rarity::Common => "common",
        crate::Rarity::Uncommon => "uncommon",
        crate::Rarity::Rare => "rare",
        crate::Rarity::Mythic => "mythic",
        crate::Rarity::Special => "special",
    }
}

fn colors_of(card: &Card) -> Vec<ManaColor> {
    mana::colors(card.mana_cost.as_deref().unwrap_or(""))
}

/// Whether `word` is one of the type words of the card (or of a face),
/// or its layout ([`Card::card_layout`]).
fn has_type(card: &Card, word: &str) -> bool {
    let lines =
        std::iter::once(card.type_line.as_deref()).chain(card.faces.iter().map(|face| face.type_line.as_deref()));
    lines.flatten().any(|line| line.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|part| part == word))
        || card.card_layout().name() == word
}

/// The type words to offer for these cards: [`MAIN_TYPES`], then the
/// others some card has.
pub fn type_words<'a>(cards: impl IntoIterator<Item = &'a Card>) -> Vec<&'static str> {
    let cards: Vec<&Card> = cards.into_iter().collect();
    let mut words: Vec<&'static str> = MAIN_TYPES.to_vec();
    words.extend(OTHER_TYPES.iter().filter(|word| cards.iter().any(|card| has_type(card, word))));
    words
}

impl CardFilter {
    /// Whether it lets every card through (the sort and stats choice
    /// aside).
    pub fn is_empty(&self) -> bool {
        let mut plain = self.clone();
        plain.sort = SortKey::default();
        plain.stats_filtered = false;
        plain.text = plain.text.trim().to_string();
        plain == CardFilter::default()
    }

    /// Whether it is the default in every part, the sort and stats choice
    /// too (to leave it out of `session.toml`).
    pub fn is_default_filter(&self) -> bool {
        *self == CardFilter::default()
    }

    /// Clears what filters, keeping the sort and stats choice.
    pub fn clear(&mut self) {
        *self = CardFilter { sort: self.sort, stats_filtered: self.stats_filtered, ..CardFilter::default() };
    }

    pub fn matches(&self, card: &Card, facts: Facts) -> bool {
        self.matches_colors(card)
            && (self.rarities.is_empty() || self.rarities.iter().any(|r| r == rarity_key(card.rarity())))
            && (self.types.is_empty() || self.types.iter().any(|word| has_type(card, word)))
            && self.matches_mana_value(card)
            && match self.lints {
                LintFilter::Any => true,
                LintFilter::Errors => facts.worst == Some(Severity::Error),
                LintFilter::Warnings => facts.warnings,
                LintFilter::Clean => facts.worst.is_none_or(|worst| worst == Severity::Info),
            }
            && match self.art {
                ArtFilter::Any => true,
                ArtFilter::Has => !facts.needs_art,
                ArtFilter::Missing => facts.needs_art,
            }
            && self
                .archetype
                .as_ref()
                .is_none_or(|pair| card.archetype.iter().any(|tag| tag.eq_ignore_ascii_case(pair)))
            && self.matches_text(card)
    }

    fn matches_colors(&self, card: &Card) -> bool {
        let chosen: Vec<ManaColor> = self.colors.chars().filter_map(ManaColor::of_letter).collect();
        if chosen.is_empty() && !self.multicolor && !self.colorless && !self.land {
            return true;
        }
        let land = stats::is_land(card);
        let colors = colors_of(card);
        let by_letters = !chosen.is_empty()
            && match self.color_mode {
                ColorMode::Including => colors.iter().any(|c| chosen.contains(c)),
                ColorMode::Exactly => colors.len() == chosen.len() && colors.iter().all(|c| chosen.contains(c)),
            };
        by_letters
            || (self.multicolor && colors.len() > 1)
            || (self.colorless && colors.is_empty() && !land)
            || (self.land && land)
    }

    fn matches_mana_value(&self, card: &Card) -> bool {
        if self.mana_min.is_none() && self.mana_max.is_none() {
            return true;
        }
        let value = mana::mana_value(card.mana_cost.as_deref().unwrap_or(""));
        self.mana_min.is_none_or(|min| value >= min) && self.mana_max.is_none_or(|max| value <= max)
    }

    fn matches_text(&self, card: &Card) -> bool {
        let words: Vec<&str> = self.text.split_whitespace().collect();
        if words.is_empty() {
            return true;
        }
        let faces = card
            .faces
            .iter()
            .flat_map(|face| [Some(face.name.as_str()), face.type_line.as_deref(), face.rules_text.as_deref()]);
        let text = [Some(card.name.as_str()), card.type_line.as_deref(), card.rules_text.as_deref()]
            .into_iter()
            .chain(faces)
            .flatten()
            .collect::<Vec<_>>()
            .join("\n");
        let lower = text.to_lowercase();
        let key = text.lines().map(normalize).collect::<Vec<_>>().join("\n");
        words.iter().all(|word| {
            let word = word.to_lowercase();
            let word_key = normalize(&word);
            lower.contains(&word) || (!word_key.is_empty() && key.contains(&word_key))
        })
    }

    /// Orders two cards by [`CardFilter::sort`], then collector number.
    pub fn compare(&self, a: &Card, b: &Card) -> Ordering {
        let by = match self.sort {
            SortKey::Number => Ordering::Equal,
            SortKey::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            SortKey::ManaValue => mana_value(a).cmp(&mana_value(b)),
            SortKey::Color => ColorGroup::of(a).cmp(&ColorGroup::of(b)),
            SortKey::Rarity => rarity_rank(a).cmp(&rarity_rank(b)),
            SortKey::Type => CardType::of(a).index().cmp(&CardType::of(b).index()),
        };
        by.then_with(|| stats::collector_key(a).cmp(&stats::collector_key(b)))
    }
}

fn mana_value(card: &Card) -> u32 {
    mana::mana_value(card.mana_cost.as_deref().unwrap_or(""))
}

fn rarity_rank(card: &Card) -> usize {
    stats::RARITIES.iter().position(|r| *r == card.rarity()).unwrap_or(stats::RARITIES.len())
}

#[cfg(test)]
#[path = "filter_tests.rs"]
mod tests;
