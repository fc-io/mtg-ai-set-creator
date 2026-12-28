//! A card's colors ([`Card::colors`]), the one place that decides them:
//! everything that means a card's color (the filter, the set's counts and
//! goals, decks, drafts, checks, the agent, Cockatrice) asks here. What
//! means its cost (pips, lands to suggest, what it can be cast with) reads
//! [`Card::colour_costs`]. Documented in `docs/card-format.md`, "A card's
//! colors".

use crate::faces::CardLayout;
use crate::frame_color::{Words, color_name};
use crate::mana::{self, ManaColor};
use crate::{Card, Frame};

const ALL: [ManaColor; 5] = [ManaColor::White, ManaColor::Blue, ManaColor::Black, ManaColor::Red, ManaColor::Green];

/// What "this …" may be for a sentence to be about the card.
const SELVES: [&str; 11] = [
    "card",
    "spell",
    "creature",
    "permanent",
    "artifact",
    "enchantment",
    "land",
    "planeswalker",
    "aura",
    "equipment",
    "vehicle",
];

impl Card {
    /// The card's colors in WUBRG order, none for a colorless card: its
    /// mana cost's; when that gives none, those its `color` names (the
    /// card's color indicator, in effect); when that names none either,
    /// what its rules text says it is ("This card is red."). Both halves'
    /// of a split or adventure card; else the front's, as the rules say:
    /// a back never gives its front a color.
    pub fn colors(&self) -> Vec<ManaColor> {
        let mut colors = self.front_colors();
        if matches!(self.card_layout(), CardLayout::Split | CardLayout::Adventure) {
            for face in &self.faces {
                colors
                    .extend(face_colors(&face.name, [&face.mana_cost, &face.color, &face.type_line, &face.rules_text]));
            }
            colors.sort();
            colors.dedup();
        }
        colors
    }

    /// The colors of its front alone.
    pub fn front_colors(&self) -> Vec<ManaColor> {
        face_colors(&self.name, [&self.mana_cost, &self.color, &self.type_line, &self.rules_text])
    }

    /// Its colors in words when its mana cost doesn't tell them: `red`,
    /// `white and blue`; `None` when the cost does, or it has none.
    pub fn untold_colors(&self) -> Option<String> {
        if !mana::colors(&self.colour_costs()).is_empty() {
            return None;
        }
        let names: Vec<&str> = self.colors().into_iter().map(color_name).collect();
        let (last, rest) = names.split_last()?;
        Some(if rest.is_empty() { (*last).to_owned() } else { format!("{} and {last}", rest.join(", ")) })
    }
}

/// One face's colors, of its mana cost, `color`, type line and rules text.
fn face_colors(name: &str, [cost, color, types, rules]: [&Option<String>; 4]) -> Vec<ManaColor> {
    let mut colors = mana::colors(cost.as_deref().unwrap_or(""));
    if colors.is_empty() {
        colors = named(color.as_deref().unwrap_or(""), types.as_deref().unwrap_or(""));
    }
    if colors.is_empty() {
        colors = said(name, rules.as_deref().unwrap_or(""));
    }
    colors.sort();
    colors.dedup();
    colors
}

/// The colors a `color` value gives a card. A land's (`land, green`) are
/// the tint of the mana it makes, but a land creature's its own (Dryad
/// Arbor); a colored artifact's (`artifact, blue`) are the artifact's.
fn named(color: &str, types: &str) -> Vec<ManaColor> {
    if color.trim().is_empty() {
        return Vec::new();
    }
    let words = Words::read(color);
    match words.base {
        Some(Frame::Colorless) => Vec::new(),
        Some(Frame::Land) if !types.to_ascii_lowercase().contains("creature") => Vec::new(),
        _ => words.colors,
    }
}

/// The colors `rules` says the card has, in a sentence of its own: "This
/// card is red.", "(Transguild Courier is all colors.)". A sentence with
/// a condition, or about another card, gives none.
fn said(name: &str, rules: &str) -> Vec<ManaColor> {
    if !rules.contains(" is ") {
        return Vec::new();
    }
    let name = name.trim().to_lowercase();
    let short = name.split(',').next().unwrap_or(&name);
    let own = |subject: &str| {
        subject == "~"
            || (!name.is_empty() && (subject == name || subject == short))
            || subject.strip_prefix("this ").is_some_and(|what| SELVES.contains(&what))
    };
    rules
        .to_lowercase()
        .lines()
        .flat_map(|line| line.split('.'))
        .filter_map(|sentence| {
            sentence.trim_matches(|c: char| c.is_whitespace() || "()".contains(c)).split_once(" is ")
        })
        .filter(|(subject, _)| own(subject.trim()))
        .find_map(|(_, list)| color_list(list))
        .unwrap_or_default()
}

/// `all colors`, `red`, `white and blue`, `white, blue, and black`; `None`
/// for anything else.
fn color_list(text: &str) -> Option<Vec<ManaColor>> {
    if text.trim() == "all colors" {
        return Some(ALL.to_vec());
    }
    let of = |word: &str| ALL.into_iter().find(|color| color_name(*color) == word);
    text.replace(" and ", ",").split(',').map(str::trim).filter(|word| !word.is_empty()).map(of).collect()
}

#[cfg(test)]
#[path = "card_colors_tests.rs"]
mod tests;
