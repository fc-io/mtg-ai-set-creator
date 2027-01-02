//! The card filter every card view shares (the file tree, the set
//! overview, Go to): color, rarity, type, mana value, rules text, lints, art and flags, kept
//! per set in `.mtg/session.toml`, plus the search box's text (never
//! kept). Each part left at its default lets
//! every card through; parts are AND-ed, the choices within a part OR-ed.
//!
//! Sets keeps the cards of any chosen set, where cards of several sets show
//! together (a deck collection's Cards overview). A card doesn't say its
//! set, so the view that knows asks [`CardFilter::in_set`] beside
//! [`CardFilter::matches`].
//!
//! Flagged keeps the cards flagged for review ([`crate::flags`]).
//!
//! Rules text keeps the cards with any, vanilla cards (none) or French
//! vanilla ones (keyword abilities only), all faces together
//! ([`crate::rules_text`]).
//!
//! Colors: the WUBRG toggles match by the card's colors ([`Card::colors`]), either
//! *including* (the card has any of the chosen colors) or *exactly* (the
//! default: its colors are all of the chosen ones, no more); the multicolor, colorless and
//! land toggles add those cards. Types match a word of the type line
//! ("creature", "token", "saga"), a face's, or the card's layout
//! (`adventure`, `transform`, …; a layout named as a type, such as
//! `planeswalker`, is only a frame and never counts).
//!
//! Type, color and mana value judge a card together, by its costs
//! ([`CostMode`]; Card's mana cost only is the default): with Each face and a type word chosen, a card passes when
//! one face (one the overviews count, [`crate::compare::counted_faces`])
//! has the type, the color and the mana value by its own type line and
//! cost, so "Instant, mana value 2" finds Bonecrusher Giant by Stomp's
//! {1}{R}; different faces can't each meet a different part. A card whose
//! type comes from no counted face (a layout word, a transform card's
//! back) is judged whole. With Type: All, or with Card's mana cost only,
//! the card is judged whole: by its front's type line (any face's with
//! Each face), its colors (a split card's halves together) and its mana
//! value as the rules count it ([`Card::mana_value`]). The text matches
//! every word in the name, type line or rules text (a face's too), as typed or as a name
//! key ([`crate::art_match::normalize`], as the file tree's filter does).

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::Card;
use crate::art_match::normalize;
use crate::lint::Severity;
use crate::mana::ManaColor;
use crate::rules_text::RulesKind;
use crate::stats;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorMode {
    /// Any of the chosen colors. Written out in a saved filter.
    Including,
    /// All of the chosen colors and no others.
    #[default]
    Exactly,
}

/// Which costs the type, color and mana value filters judge a card by,
/// and the overviews count it with (module docs).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CostMode {
    /// Each face with its own cost when a type word is chosen: an
    /// adventure's spell, each half of a split card, each face of a modal
    /// double-faced card. Written out in a saved filter.
    EachFace,
    /// The card once, by its front's type line and its own mana cost and
    /// mana value; no alternative costs.
    #[default]
    Card,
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

/// The Rules text part ([`crate::rules_text`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RulesFilter {
    #[default]
    Any,
    /// Some face has rules text.
    Has,
    /// No face has rules text.
    Vanilla,
    /// Keyword abilities only.
    FrenchVanilla,
}

impl RulesFilter {
    /// The choice as the Filters tab and its chip name it.
    pub fn label(self) -> &'static str {
        match self {
            RulesFilter::Any => "Any",
            RulesFilter::Has => "Has rules text",
            RulesFilter::Vanilla => "Vanilla",
            RulesFilter::FrenchVanilla => "French vanilla",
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

pub fn reserved_type(name: &str) -> bool {
    MAIN_TYPES.iter().chain(&OTHER_TYPES).chain([&OTHER_TYPE]).any(|key| key.eq_ignore_ascii_case(name))
}

/// What a card is filtered by beside the card itself.
#[derive(Clone, Copy, Debug, Default)]
pub struct Facts {
    /// Its worst lint, if any.
    pub worst: Option<Severity>,
    pub warnings: bool,
    pub needs_art: bool,
    /// What its rules text is, by the set's keywords; left out, worked
    /// out from Magic's keywords alone.
    pub rules: Option<RulesKind>,
}

impl Facts {
    /// Lints the card (its art too) and looks for its art in `root`.
    pub fn of(root: &Path, card: &Card) -> Facts {
        let set = crate::project::load_set(root).unwrap_or_default();
        Facts::of_in(&crate::art_match::ArtFolders::new(root), card, &set)
    }

    /// [`Facts::of`] with the art folders (and the set: its keywords and
    /// language) read once for many cards.
    pub fn of_in(art: &crate::art_match::ArtFolders, card: &Card, set: &crate::SetMeta) -> Facts {
        let mut lints = crate::lint::lint_for_set(card, set);
        lints.extend(crate::lint::art::card_art_lints_in(art, card));
        Facts {
            worst: lints.iter().map(|lint| lint.severity).min(),
            warnings: lints.iter().any(|lint| lint.severity == Severity::Warn),
            needs_art: crate::art_missing::needs_art_in(art, card),
            rules: Some(crate::rules_text::kind_of(card, &set.keywords)),
        }
    }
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
    pub costs: CostMode,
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
    /// The library's codes of the sets chosen ([`crate::play::KnownSet`]),
    /// in the order picked: `"DMU"`. Only a deck collection's filter has any.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sets: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mana_min: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mana_max: Option<u32>,
    #[serde(skip_serializing_if = "is_default")]
    pub rules_text: RulesFilter,
    #[serde(skip_serializing_if = "is_default")]
    pub lints: LintFilter,
    #[serde(skip_serializing_if = "is_default")]
    pub art: ArtFilter,
    /// Only cards flagged for review ([`Card::is_flagged`]).
    #[serde(skip_serializing_if = "is_default")]
    pub flagged: bool,
    /// The search box's words, matched in name, type line and rules
    /// text; set by the workspace, never kept.
    #[serde(skip)]
    pub text: String,
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// The type word for a card with none of [`MAIN_TYPES`] and no battle or custom type:
/// the overview's Type ▾ "Other".
pub const OTHER_TYPE: &str = "other";

/// Matches any set-defined type, including the default Rune. A type
/// name is a single word, so it cannot collide with this filter key.
pub const ALL_CUSTOM_TYPES: &str = "all_custom_types";

/// Whether `word` is one of the type words of the card (or of a face),
/// or its layout ([`Card::card_layout`]); [`OTHER_TYPE`] for a card with
/// no main type ([`stats::CardType::all_of`]) that isn't a battle or custom type.
fn has_type(card: &Card, word: &str) -> bool {
    if word == OTHER_TYPE {
        return stats::CardType::all_of(card) == [stats::CardType::Other]
            && !has_type(card, "battle")
            && !(0..card.face_count()).any(|ix| card.definition(ix).is_some());
    }
    type_lines(card).any(|line| line_has(card, line, word)) || is_layout(card, word)
}

/// Layouts named as a type a type line says. Only the line decides those:
/// a Rune with `layout = "planeswalker"` is drawn on that frame and is no
/// planeswalker.
const TYPED_LAYOUTS: [&str; 4] = ["planeswalker", "battle", "saga", "class"];

/// Whether `word` names the card's layout (`adventure`, `split`, `token`,
/// …), and isn't a type: one of [`TYPED_LAYOUTS`] or a type of the set's.
fn is_layout(card: &Card, word: &str) -> bool {
    !TYPED_LAYOUTS.contains(&word) && card.types.get(word).is_none() && card.card_layout().name() == word
}

/// The type words a filter offers whatever the cards: a bit each in
/// [`TypeWords`].
fn fixed_type_words() -> impl Iterator<Item = &'static str> {
    MAIN_TYPES.into_iter().chain(OTHER_TYPES).chain([OTHER_TYPE, ALL_CUSTOM_TYPES])
}

/// `word`'s bit in [`TypeWords`], if it is one of [`fixed_type_words`].
fn type_bit(word: &str) -> Option<u32> {
    fixed_type_words().position(|fixed| fixed == word).map(|ix| 1 << ix)
}

/// Which of the fixed type words (the main types, the others, "other" and
/// every custom type) a card has, by any face ([`has_type`]) and by its
/// front ([`front_has_type`]), worked out once for many filters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TypeWords {
    front: u32,
    any: u32,
}

impl TypeWords {
    pub fn of(card: &Card) -> TypeWords {
        let mut words = TypeWords::default();
        for (ix, word) in fixed_type_words().enumerate() {
            words.front |= u32::from(front_has_type(card, word)) << ix;
            words.any |= u32::from(has_type(card, word)) << ix;
        }
        words
    }
}

fn type_lines(card: &Card) -> impl Iterator<Item = &str> {
    card.type_line.iter().chain(card.faces.iter().filter_map(|face| face.type_line.as_ref())).map(String::as_str)
}

/// [`has_type`] by the front's type line only (and the layout), for
/// [`CostMode::Card`]: an adventure card isn't an instant.
fn front_has_type(card: &Card, word: &str) -> bool {
    if word == OTHER_TYPE {
        return card.face(0).is_some_and(|front| face_has_type(&front, word));
    }
    line_has(card, card.type_line.as_deref().unwrap_or(""), word) || is_layout(card, word)
}

fn line_has(card: &Card, line: &str, word: &str) -> bool {
    if word == ALL_CUSTOM_TYPES {
        return card.types.matching(line).is_some();
    }
    if let Some(def) = card.types.get(word) {
        return card.types.matches(line).any(|found| found.name == def.name);
    }
    line.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|part| part == word)
}

/// Whether `word` is a type word of one face (a card from
/// [`Card::face`]): its own type line, the layout left out, so an
/// adventure card's Stomp is an instant and not a creature;
/// [`OTHER_TYPE`] for a face with no main type that isn't a battle or custom type.
pub(crate) fn face_has_type(face: &Card, word: &str) -> bool {
    if word == OTHER_TYPE {
        return stats::CardType::all_of(face) == [stats::CardType::Other]
            && !face_has_type(face, "battle")
            && face.definition(0).is_none();
    }
    line_has(face, face.type_line.as_deref().unwrap_or(""), word)
}

/// The type words to offer for these cards: [`MAIN_TYPES`], then the
/// others some card has.
pub fn type_words<'a>(cards: impl IntoIterator<Item = &'a Card>) -> Vec<&'a str> {
    let cards: Vec<&Card> = cards.into_iter().collect();
    let mut words: Vec<&'a str> = MAIN_TYPES.to_vec();
    words.extend(OTHER_TYPES.iter().filter(|word| cards.iter().any(|card| has_type(card, word))));
    let mut custom = std::collections::BTreeSet::new();
    for card in cards {
        for line in type_lines(card) {
            custom.extend(card.types.matches(line).filter_map(|def| card.types.key(&def.name)));
        }
    }
    if !custom.is_empty() {
        words.push(ALL_CUSTOM_TYPES);
        words.extend(custom);
    }
    words
}

impl CardFilter {
    /// The group and individual custom choices replace each other;
    /// built-in types can be selected alongside either.
    pub fn toggle_type(&mut self, word: &str) {
        if let Some(ix) = self.types.iter().position(|key| key == word) {
            self.types.remove(ix);
            return;
        }
        if word == ALL_CUSTOM_TYPES {
            self.types.retain(|key| reserved_type(key));
        } else if !reserved_type(word) {
            self.types.retain(|key| key != ALL_CUSTOM_TYPES);
        }
        self.types.push(word.to_owned());
    }

    /// Chooses the set `code`, or no longer.
    pub fn toggle_set(&mut self, code: &str) {
        match self.sets.iter().position(|set| set == code) {
            Some(ix) => {
                self.sets.remove(ix);
            }
            None => self.sets.push(code.to_owned()),
        }
    }

    /// Whether cards of the set `code` pass the sets chosen: any does while
    /// none is.
    pub fn in_set(&self, code: &str) -> bool {
        self.sets.is_empty() || self.sets.iter().any(|set| set == code)
    }

    /// This filter with its type left out, counted the same way: what a
    /// type's share is out of. With [`CostMode::EachFace`] and a type
    /// chosen, every type is chosen instead, so each face that passes
    /// counts once (a split card's two halves are two of the cards shown,
    /// as they are two instants) and a share stays within 100%.
    pub fn untyped(&self) -> CardFilter {
        let types = match (self.costs, self.types.is_empty()) {
            (CostMode::EachFace, false) => crate::stats::CardType::ALL
                .iter()
                .map(|kind| kind.key())
                .chain(["battle", ALL_CUSTOM_TYPES])
                .map(str::to_owned)
                .collect(),
            _ => Vec::new(),
        };
        CardFilter { types, ..self.clone() }
    }

    /// Whether it lets every card through.
    pub fn is_empty(&self) -> bool {
        self.active_groups().is_empty() && self.text.trim().is_empty()
    }

    /// Clears every part.
    pub fn clear(&mut self) {
        *self = CardFilter::default();
    }

    /// The parts that filter (not the text), each as "Color: U, R": for
    /// the filter button's count and tooltip.
    pub fn active_groups(&self) -> Vec<String> {
        let mut groups = Vec::new();
        let mut colours: Vec<String> = self.colors.chars().map(String::from).collect();
        if !colours.is_empty() && self.color_mode == ColorMode::Exactly {
            colours = vec![format!("exactly {}", self.colors)];
        }
        for (on, name) in [(self.multicolor, "multicolor"), (self.colorless, "colorless"), (self.land, "land")] {
            if on {
                colours.push(name.into());
            }
        }
        if !colours.is_empty() {
            groups.push(format!("Color: {}", colours.join(", ")));
        }
        if !self.rarities.is_empty() {
            groups.push(format!("Rarity: {}", self.rarities.join(", ")));
        }
        if !self.types.is_empty() {
            groups.push(format!("Card type: {}", self.types.join(", ").replace('_', " ")));
        }
        if !self.sets.is_empty() {
            groups.push(format!("Set: {}", self.sets.join(", ")));
        }
        match (self.mana_min, self.mana_max) {
            (None, None) => {}
            (Some(min), None) => groups.push(format!("Mana value: {min}+")),
            (None, Some(max)) => groups.push(format!("Mana value: 0–{max}")),
            (Some(min), Some(max)) => groups.push(format!("Mana value: {min}–{max}")),
        }
        if self.rules_text != RulesFilter::Any {
            groups.push(format!("Rules text: {}", self.rules_text.label()));
        }
        match self.lints {
            LintFilter::Any => {}
            LintFilter::Errors => groups.push("Lints: errors".into()),
            LintFilter::Warnings => groups.push("Lints: warnings".into()),
            LintFilter::Clean => groups.push("Lints: none".into()),
        }
        match self.art {
            ArtFilter::Any => {}
            ArtFilter::Has => groups.push("Art: has art".into()),
            ArtFilter::Missing => groups.push("Art: missing".into()),
        }
        if self.flagged {
            groups.push("Review: flagged".into());
        }
        groups
    }

    /// Whether the card passes every part but the sets ([`Self::in_set`]).
    pub fn matches(&self, card: &Card, facts: Facts) -> bool {
        self.matcher().matches(card, facts)
    }

    /// The filter ready to judge many cards, its search's words and colors
    /// worked out once.
    pub fn matcher(&self) -> Matcher<'_> {
        Matcher {
            filter: self,
            words: Words::of(&self.text),
            chosen: self.colors.chars().filter_map(ManaColor::of_letter).collect(),
            type_bits: self.types.iter().map(|word| type_bit(word)).collect(),
        }
    }

    /// Every part but the search's text (and the sets, never in the card).
    fn beside_text(&self) -> CardFilter {
        CardFilter { text: String::new(), ..self.clone() }
    }

    /// Whether every card this filter lets through, `before` let through
    /// too: the same parts, and a search typed on ("gob", then "gobl";
    /// [`Words::narrows`]).
    pub fn narrows(&self, before: &CardFilter) -> bool {
        self.beside_text() == before.beside_text() && Words::of(&self.text).narrows(&Words::of(&before.text))
    }

    pub(crate) fn matches_rules(&self, card: &Card, facts: Facts) -> bool {
        if self.rules_text == RulesFilter::Any {
            return true;
        }
        let kind = facts.rules.unwrap_or_else(|| crate::rules_text::kind_of(card, &[]));
        match self.rules_text {
            RulesFilter::Any => true,
            RulesFilter::Has => kind != RulesKind::Vanilla,
            RulesFilter::Vanilla => kind == RulesKind::Vanilla,
            RulesFilter::FrenchVanilla => kind == RulesKind::KeywordsOnly,
        }
    }

    /// Whether type words pick faces ([`CostMode::EachFace`] with a type
    /// word chosen).
    pub fn by_face(&self) -> bool {
        self.costs == CostMode::EachFace && !self.types.is_empty()
    }

    /// The parts of `card` that pass the type, color and mana value
    /// filters together (module docs), each a face index for
    /// [`Card::face`] or `None` for the whole card; none when it fails.
    /// The overviews count these.
    pub fn passing_parts(&self, card: &Card) -> Vec<Option<usize>> {
        if self.by_face() && !card.faces.is_empty() {
            let typed: Vec<(usize, Card)> = crate::compare::counted_faces(card)
                .into_iter()
                .filter_map(|ix| Some((ix, card.face(ix)?)))
                .filter(|(_, face)| self.types.iter().any(|word| face_has_type(face, word)))
                .collect();
            if !typed.is_empty() {
                return typed
                    .into_iter()
                    .filter(|(_, face)| self.matches_costs(face))
                    .map(|(ix, _)| Some(ix))
                    .collect();
            }
        }
        let has = |word: &String| match self.costs {
            CostMode::EachFace => has_type(card, word),
            CostMode::Card => front_has_type(card, word),
        };
        let typed = self.types.is_empty() || self.types.iter().any(has);
        if typed && self.matches_costs(card) { vec![None] } else { Vec::new() }
    }

    /// Whether a goal preset's card ([`crate::compare::Sample`]) passes
    /// the parts it can be filtered by: color, rarity, main type and mana
    /// value (a type word that isn't a main type, such as "token", and
    /// rules text, lints, art, flags and the search, only filter the set's own cards;
    /// [`CardFilter::goal_unfiltered`]).
    pub fn matches_sample(&self, sample: &crate::compare::Sample) -> bool {
        self.matches_goal(sample, &sample.types, &sample.colors())
    }

    /// [`CardFilter::matches_sample`] with the types and colors to judge
    /// it by given: a goal card's whole, all its faces' types with
    /// [`CostMode::EachFace`], a split card's halves' colors.
    pub fn matches_goal(
        &self,
        sample: &crate::compare::Sample,
        types: &[stats::CardType],
        colors: &[ManaColor],
    ) -> bool {
        let has = |word: &str| {
            if word == OTHER_TYPE {
                return types == [stats::CardType::Other];
            }
            stats::CardType::from_key(word).is_none_or(|kind| types.contains(&kind))
        };
        self.matches_color_list(colors, types.contains(&stats::CardType::Land))
            && (self.rarities.is_empty() || self.rarities.iter().any(|r| r == sample.rarity.name()))
            && (self.types.is_empty() || self.types.iter().any(|word| has(word)))
            && self.matches_value(sample.mana_value)
    }

    /// The parts [`CardFilter::matches_sample`] can't apply to a goal
    /// preset's cards, as "Card type: token", "Search".
    pub fn goal_unfiltered(&self) -> Vec<String> {
        let mut parts = Vec::new();
        let other: Vec<&str> = self
            .types
            .iter()
            .map(String::as_str)
            .filter(|word| *word != OTHER_TYPE && stats::CardType::from_key(word).is_none())
            .collect();
        if !other.is_empty() {
            parts.push(format!("Card type: {}", other.join(", ").replace('_', " ")));
        }
        for (on, name) in [
            (self.rules_text != RulesFilter::Any, "Rules text"),
            (self.lints != LintFilter::Any, "Lints"),
            (self.art != ArtFilter::Any, "Art"),
            (self.flagged, "Review"),
            (!self.text.trim().is_empty(), "Search"),
        ] {
            if on {
                parts.push(name.to_string());
            }
        }
        parts
    }

    /// The card's (or a face's) own color and mana value.
    fn matches_costs(&self, card: &Card) -> bool {
        self.matches_color_list(&card.colors(), stats::is_land(card)) && self.matches_value(card.mana_value())
    }

    fn matches_color_list(&self, colors: &[ManaColor], land: bool) -> bool {
        let chosen: Vec<ManaColor> = self.colors.chars().filter_map(ManaColor::of_letter).collect();
        self.color_list_passes(&chosen, colors, land)
    }

    /// [`Self::matches_color_list`] with the chosen colors worked out.
    fn color_list_passes(&self, chosen: &[ManaColor], colors: &[ManaColor], land: bool) -> bool {
        if chosen.is_empty() && !self.multicolor && !self.colorless && !self.land {
            return true;
        }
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

    fn matches_value(&self, value: u32) -> bool {
        self.mana_min.is_none_or(|min| value >= min) && self.mana_max.is_none_or(|max| value <= max)
    }
}

/// A filter ready to judge many cards ([`CardFilter::matcher`]).
pub struct Matcher<'a> {
    filter: &'a CardFilter,
    words: Words,
    chosen: Vec<ManaColor>,
    /// The filter's type words' bits in [`TypeWords`], for those that have one.
    type_bits: Vec<Option<u32>>,
}

impl Matcher<'_> {
    /// [`CardFilter::matches`].
    pub fn matches(&self, card: &Card, facts: Facts) -> bool {
        let found = || self.words.is_empty() || self.words.found_in(&SearchText::of(card));
        let costs = || !self.filter.passing_parts(card).is_empty();
        self.judge(card, card.rarity(), card.is_flagged(), facts, found, costs)
    }

    /// [`CardFilter::matches`] by what was worked out of `card` once:
    /// `prepared`, `text` ([`SearchText::of`]; `None` once
    /// [`Self::text_passes`] said it does) and `types` ([`TypeWords::of`]),
    /// if worked out. `card` is read only for the Rules text part, a type
    /// word of its own, or a face's parts.
    pub fn matches_prepared(
        &self,
        card: &Card,
        prepared: &Prepared,
        text: Option<&SearchText>,
        types: Option<TypeWords>,
        facts: Facts,
    ) -> bool {
        let found = || text.is_none_or(|text| self.text_passes(text));
        self.judge(card, prepared.rarity, prepared.flagged, facts, found, || self.parts_pass(card, prepared, types))
    }

    /// `CardFilter::passing_parts` has some, by what was prepared.
    fn parts_pass(&self, card: &Card, prepared: &Prepared, types: Option<TypeWords>) -> bool {
        let filter = self.filter;
        // With no type word chosen, a card is judged whole: by its colors,
        // land or not and mana value.
        if filter.types.is_empty() {
            return self.costs_pass(prepared);
        }
        // Each face judged by its own type and cost.
        let Some(types) = types.filter(|_| !(filter.by_face() && !card.faces.is_empty())) else {
            return !filter.passing_parts(card).is_empty();
        };
        let (bits, has): (u32, fn(&Card, &str) -> bool) = match filter.costs {
            CostMode::EachFace => (types.any, has_type),
            CostMode::Card => (types.front, front_has_type),
        };
        let typed = filter.types.iter().zip(&self.type_bits).any(|(word, bit)| match bit {
            Some(bit) => bits & bit != 0,
            None => has(card, word),
        });
        typed && self.costs_pass(prepared)
    }

    /// Whether the card passes by the parts only `text` tells: the
    /// search's words.
    pub fn text_passes(&self, text: &SearchText) -> bool {
        self.words.is_empty() || self.words.found_in(text)
    }

    /// Whether the search has words, so a card's text is read.
    pub fn has_words(&self) -> bool {
        !self.words.is_empty()
    }

    /// Whether a type word is chosen, so [`TypeWords`] are read.
    pub fn has_types(&self) -> bool {
        !self.filter.types.is_empty()
    }

    fn costs_pass(&self, prepared: &Prepared) -> bool {
        self.filter.color_list_passes(&self.chosen, &prepared.colors, prepared.land)
            && self.filter.matches_value(prepared.mana_value)
    }

    fn judge(
        &self,
        card: &Card,
        rarity: crate::Rarity,
        flagged: bool,
        facts: Facts,
        found: impl FnOnce() -> bool,
        costs: impl FnOnce() -> bool,
    ) -> bool {
        let filter = self.filter;
        (filter.rarities.is_empty() || filter.rarities.iter().any(|r| r == rarity.name()))
            && match filter.lints {
                LintFilter::Any => true,
                LintFilter::Errors => facts.worst == Some(Severity::Error),
                LintFilter::Warnings => facts.warnings,
                LintFilter::Clean => facts.worst.is_none_or(|worst| worst == Severity::Info),
            }
            && match filter.art {
                ArtFilter::Any => true,
                ArtFilter::Has => !facts.needs_art,
                ArtFilter::Missing => facts.needs_art,
            }
            && filter.matches_rules(card, facts)
            && (!filter.flagged || flagged)
            && found()
            && costs()
    }
}

/// What the filter asks of a card beside its text, types and rules text,
/// worked out once for many filters (a collection's cards,
/// [`crate::filter_index`]): [`Matcher::matches_prepared`].
#[derive(Clone, Debug)]
pub struct Prepared {
    rarity: crate::Rarity,
    flagged: bool,
    /// [`Card::colors`].
    colors: Box<[ManaColor]>,
    land: bool,
    mana_value: u32,
}

impl Prepared {
    pub fn of(card: &Card) -> Prepared {
        Prepared {
            rarity: card.rarity(),
            flagged: card.is_flagged(),
            colors: card.colors().into(),
            land: stats::is_land(card),
            mana_value: card.mana_value(),
        }
    }
}

/// The text a search looks for its words in (module docs): the name, type
/// line and rules text, the faces' and every translation's, as name keys, a
/// line each, and what a word with no name key can be found in.
///
/// A word is found as typed in the lowercased text or by its name key in
/// the keys. A word with a key is found by the keys alone: where it is in
/// the lowercased text, its key is in that line's key. One without (digits,
/// punctuation, other scripts: `4711`, `ゴブリン`) has no Latin letter in
/// it, so of the lowercased text only the rest is kept, each run of Latin
/// letters and spaces a line break, which no word has. Where a line's
/// lowercased key isn't its key (a letter that lowercases into a Latin one,
/// as `K`, the Kelvin sign, does), the lowercased text is kept whole.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct SearchText {
    key: Box<str>,
    /// The lowercased text without its Latin letters, or all of it (`whole`).
    rest: Box<str>,
    whole: bool,
}

impl SearchText {
    pub fn of(card: &Card) -> SearchText {
        SearchText::of_text(&SearchText::joined(card))
    }

    /// The card's text as [`SearchText::of`] reads it, not yet lowercased:
    /// the same for printings that read the same.
    pub fn joined(card: &Card) -> String {
        let faces = card
            .faces
            .iter()
            .flat_map(|face| [Some(face.name.as_str()), face.type_line.as_deref(), face.rules_text.as_deref()]);
        // The card's translations too (`[lang.sv]`): a Swedish name finds it.
        let langs = std::iter::once(&card.lang).chain(card.faces.iter().map(|face| &face.lang));
        let translated = langs
            .flat_map(|lang| lang.values())
            .flat_map(|t| [t.name.as_deref(), t.type_line.as_deref(), t.rules_text.as_deref()]);
        [Some(card.name.as_str()), card.type_line.as_deref(), card.rules_text.as_deref()]
            .into_iter()
            .chain(faces)
            .chain(translated)
            .flatten()
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// [`SearchText::of`] a card whose [`SearchText::joined`] is `text`.
    pub fn of_text(text: &str) -> SearchText {
        let lower = text.to_lowercase();
        let keys: Vec<String> = text.lines().map(normalize).collect();
        let whole = !text.chars().all(crate::fold::lowercase_keeps_key);
        let rest = match whole {
            true => lower,
            false => {
                let mut rest = String::new();
                let mut gap = false;
                for ch in lower.chars() {
                    let letter = match ch.is_ascii() {
                        true => ch.is_ascii_alphabetic() || ch.is_ascii_whitespace(),
                        false => ch.is_whitespace() || crate::fold::is_latin_letter(ch),
                    };
                    if !letter {
                        if gap {
                            rest.push('\n');
                            gap = false;
                        }
                        rest.push(ch);
                    } else {
                        gap = !rest.is_empty();
                    }
                }
                rest
            }
        };
        SearchText { key: keys.join("\n").into(), rest: rest.into(), whole }
    }

    /// How many bytes it holds.
    pub fn size(&self) -> usize {
        self.rest.len() + self.key.len()
    }

    /// Whether it keeps the lowercased text whole.
    pub fn is_whole(&self) -> bool {
        self.whole
    }
}

/// The search box's words, each lowercased and as a name key
/// ([`normalize`]), worked out once for many cards.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Words(Vec<(String, String)>);

impl Words {
    pub fn of(text: &str) -> Words {
        let words = text.split_whitespace().map(|word| {
            let word = word.to_lowercase();
            let key = normalize(&word);
            (word, key)
        });
        Words(words.collect())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether every word is in `text`, as typed or as a name key.
    pub fn found_in(&self, text: &SearchText) -> bool {
        self.0.iter().all(|(word, key)| match (text.whole, key.is_empty()) {
            (true, _) => text.rest.contains(word.as_str()) || (!key.is_empty() && text.key.contains(key.as_str())),
            (false, true) => text.rest.contains(word.as_str()),
            (false, false) => text.key.contains(key.as_str()),
        })
    }

    /// Whether every text these words are found in has `before`'s too: each
    /// of `before`'s words lies within one of these, as typed and as a key
    /// (a word found by its key alone finds the shorter one by its key).
    /// So typing on in the search box narrows what it found.
    pub fn narrows(&self, before: &Words) -> bool {
        before.0.iter().all(|(word, key)| {
            self.0.iter().any(|(new, new_key)| {
                new.contains(word.as_str())
                    && (new_key.is_empty() || (!key.is_empty() && new_key.contains(key.as_str())))
            })
        })
    }
}

#[cfg(test)]
#[path = "filter_tests.rs"]
mod tests;
