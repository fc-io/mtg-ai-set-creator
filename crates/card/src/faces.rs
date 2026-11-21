//! Cards with more than one face, and the layouts cards come in. A card
//! file's top-level fields are its first face (the front of a
//! double-faced card, the left half of a split card, the creature of an
//! adventure); `[[faces]]` tables hold the others, in order. A card with
//! one face is written as it always was. See `docs/card-format.md`,
//! "Layouts and faces".

use serde::{Deserialize, Serialize};

use crate::card::{Card, string_or_number};
use crate::mana;

/// A face after the first: `[[faces]]` in a card file. Fields left out
/// are blank (not the front's), except where [`Card::face`] says.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Face {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mana_cost: Option<String>,
    /// The frame colour, as the card's `color`. Left out on a face with no
    /// mana cost (a transform card's back), the front's colour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub type_line: Option<String>,
    /// The face's own image; left out, the image in `art/` named after the
    /// face ([`crate::art_versions`]), as for any card.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub art: Option<String>,
    /// The versions of the face's art printed, as the card's `printed_art`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub printed_art: Vec<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub art_prompt: Option<String>,
    /// Left out, the card's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flavor_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "string_or_number")]
    pub power: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "string_or_number")]
    pub toughness: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "string_or_number")]
    pub loyalty: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "string_or_number")]
    pub defense: Option<String>,
    /// The face's part override versions, as the card's `[parts]`
    /// (`[faces.parts]` under its `[[faces]]`).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub parts: std::collections::BTreeMap<String, u32>,
    /// Fields this version doesn't know, kept as they were.
    #[serde(flatten)]
    pub extra: toml::Table,
}

/// How a card's faces are laid out: the card's `layout`, Scryfall's
/// names. Left out, it follows the type line ([`Card::card_layout`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CardLayout {
    Normal,
    Token,
    /// Chapter boxes down the left, the art on the right half.
    Saga,
    /// The creature, with its adventure (the second face) in a book on the
    /// left of the text box.
    Adventure,
    /// A double-faced card that transforms: the back is printed on the
    /// back.
    Transform,
    /// A modal double-faced card: either face can be played.
    ModalDfc,
    /// Two half cards side by side, turned sideways on one card.
    Split,
    /// A horizontal battle with its defense, transforming into its back.
    Battle,
}

impl CardLayout {
    pub const ALL: [CardLayout; 8] = [
        CardLayout::Normal,
        CardLayout::Token,
        CardLayout::Saga,
        CardLayout::Adventure,
        CardLayout::Transform,
        CardLayout::ModalDfc,
        CardLayout::Split,
        CardLayout::Battle,
    ];

    /// `"modal_dfc"`, `"split"`, … (aliases: `dfc`, `mdfc`, `aftermath`,
    /// `fuse`, `double_faced_token`). Unknown names are `None`.
    pub fn parse(text: &str) -> Option<CardLayout> {
        Some(match text.trim().to_ascii_lowercase().replace(['-', ' '], "_").as_str() {
            "" | "normal" => CardLayout::Normal,
            "token" | "double_faced_token" => CardLayout::Token,
            "saga" => CardLayout::Saga,
            "adventure" => CardLayout::Adventure,
            "transform" | "dfc" => CardLayout::Transform,
            "modal_dfc" | "mdfc" | "modal" => CardLayout::ModalDfc,
            "split" | "aftermath" | "fuse" => CardLayout::Split,
            "battle" => CardLayout::Battle,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            CardLayout::Normal => "normal",
            CardLayout::Token => "token",
            CardLayout::Saga => "saga",
            CardLayout::Adventure => "adventure",
            CardLayout::Transform => "transform",
            CardLayout::ModalDfc => "modal_dfc",
            CardLayout::Split => "split",
            CardLayout::Battle => "battle",
        }
    }

    /// Whether each face is a side of its own (front and back), not two
    /// parts of one side.
    pub fn double_faced(self) -> bool {
        matches!(self, CardLayout::Transform | CardLayout::ModalDfc | CardLayout::Battle)
    }

    /// How many faces the layout is for: 2 for multi-face layouts, 1 for
    /// the rest.
    pub fn faces(self) -> usize {
        match self {
            CardLayout::Adventure | CardLayout::Transform | CardLayout::ModalDfc | CardLayout::Split => 2,
            // A battle's back is usual but not required.
            _ => 1,
        }
    }
}

impl Card {
    /// The layout: `layout` if it names one, else a token, saga or battle
    /// by its type line, else normal.
    pub fn card_layout(&self) -> CardLayout {
        if let Some(layout) = self.layout.as_deref().and_then(CardLayout::parse) {
            return layout;
        }
        let types = self.type_line.as_deref().unwrap_or("").to_ascii_lowercase();
        let words: Vec<&str> = types.split(|ch: char| !ch.is_alphanumeric()).collect();
        if words.contains(&"token") {
            CardLayout::Token
        } else if words.contains(&"saga") {
            CardLayout::Saga
        } else if words.contains(&"battle") {
            CardLayout::Battle
        } else {
            CardLayout::Normal
        }
    }

    /// How many faces the card has: 1 and its `[[faces]]`.
    pub fn face_count(&self) -> usize {
        1 + self.faces.len()
    }

    /// The faces printed as sides of their own: every face of a
    /// double-faced card, else 1.
    pub fn sides(&self) -> usize {
        if self.card_layout().double_faced() { self.face_count() } else { 1 }
    }

    /// The names of every face: `["Fire", "Ice"]`.
    pub fn face_names(&self) -> Vec<&str> {
        std::iter::once(self.name.as_str()).chain(self.faces.iter().map(|face| face.name.as_str())).collect()
    }

    /// The card's full name, its faces' names joined as Scryfall does:
    /// `Fire // Ice`; a one-face card's name.
    pub fn full_name(&self) -> String {
        self.face_names().join(" // ")
    }

    /// Face `ix` (0 the front) as a card of its own, to draw, lint and
    /// match art for: the face's fields over the card's shared ones
    /// (rarity, border, set symbol, collector number, artist, archetypes),
    /// with no faces. A back face with no mana cost and no colour takes
    /// the front's frame colour, unless it is a land. A battle's back is
    /// laid out as a transform card's back.
    pub fn face(&self, ix: usize) -> Option<Card> {
        if ix == 0 {
            let mut front = self.clone();
            front.faces.clear();
            return Some(front);
        }
        let face = self.faces.get(ix - 1)?;
        let is_land = face.type_line.as_deref().unwrap_or("").to_ascii_lowercase().contains("land");
        let costless = face.mana_cost.as_deref().is_none_or(|cost| mana::symbols(cost).is_empty());
        let color = face.color.clone().or_else(|| {
            (costless && !is_land && self.card_layout().double_faced()).then(|| self.frame().name().to_string())
        });
        let layout = match self.card_layout() {
            CardLayout::Battle => Some(CardLayout::Transform.name().to_string()),
            _ => self.layout.clone(),
        };
        Some(Card {
            name: face.name.clone(),
            layout,
            mana_cost: face.mana_cost.clone(),
            color,
            type_line: face.type_line.clone(),
            art: face.art.clone(),
            printed_art: face.printed_art.clone(),
            card_image: None,
            art_prompt: face.art_prompt.clone(),
            artist: face.artist.clone().or_else(|| self.artist.clone()),
            rules_text: face.rules_text.clone(),
            flavor_text: face.flavor_text.clone(),
            power: face.power.clone(),
            toughness: face.toughness.clone(),
            loyalty: face.loyalty.clone(),
            defense: face.defense.clone(),
            parts: face.parts.clone(),
            faces: Vec::new(),
            extra: Default::default(),
            ..self.clone()
        })
    }

    /// Every face as a card ([`Card::face`]), front first.
    pub fn face_cards(&self) -> Vec<Card> {
        (0..self.face_count()).filter_map(|ix| self.face(ix)).collect()
    }

    /// Whether face `ix` wants art of its own: every face of a
    /// double-faced or split card, only the first of the others (an
    /// adventure shares its creature's art).
    pub fn face_wants_art(&self, ix: usize) -> bool {
        ix == 0 || matches!(self.card_layout(), CardLayout::Split) || self.card_layout().double_faced()
    }

    /// The mana value as the rules count it: a split card's halves added
    /// up, any other card's front.
    pub fn mana_value(&self) -> u32 {
        let value = |cost: Option<&str>| mana::mana_value(cost.unwrap_or(""));
        let front = value(self.mana_cost.as_deref());
        match self.card_layout() {
            CardLayout::Split => front + self.faces.iter().map(|f| value(f.mana_cost.as_deref())).sum::<u32>(),
            _ => front,
        }
    }

    /// The mana costs that make the card's colours: every face's for split
    /// and adventure cards (both halves are cast from the hand), else the
    /// front's.
    pub fn colour_costs(&self) -> String {
        let mut costs = self.mana_cost.clone().unwrap_or_default();
        if matches!(self.card_layout(), CardLayout::Split | CardLayout::Adventure) {
            for face in &self.faces {
                costs.push_str(face.mana_cost.as_deref().unwrap_or(""));
            }
        }
        costs
    }
}

#[cfg(test)]
#[path = "faces_tests.rs"]
mod tests;
