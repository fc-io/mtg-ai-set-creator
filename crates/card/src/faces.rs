//! Cards with more than one face, and the layouts cards come in. A card
//! file's top-level fields are its first face (the front of a
//! double-faced card, the left half of a split card, the creature of an
//! adventure); `[[faces]]` tables hold the others, in order. A card with
//! one face is written as it always was. See `docs/card-format.md`,
//! "Layouts and faces".

use serde::{Deserialize, Serialize};

use crate::card::{Card, one_or_many_versions, string_or_number};
use crate::mana;

/// A face after the first: `[[faces]]` in a card file. Fields left out
/// are blank (not the front's), except where [`Card::face`] says.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Face {
    pub name: String,
    /// Of a card two others meld into, in a real Magic set: its own ID at
    /// Scryfall. Any other side has the card's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scryfall_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mana_cost: Option<String>,
    /// The frame color, as the card's `color`. Left out on a face with no
    /// mana cost (a transform card's back), the front's color.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub type_line: Option<String>,
    /// The face's own image; left out, the image in `card art/` named after the
    /// face ([`crate::art_versions`]), as for any card.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub art: Option<String>,
    /// The versions of the face's art printed, as the card's `printed_art`.
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "one_or_many_versions")]
    pub printed_art: Vec<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub art_prompt: Option<crate::art_prompts::ArtPrompts>,
    /// The face's art style; left out, the card's (then the set's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub art_style: Option<String>,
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
    /// The face's text in other languages (`[faces.lang.sv]` under its
    /// `[[faces]]`), as the card's `[lang.sv]` ([`crate::lang`]).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub lang: std::collections::BTreeMap<String, crate::lang::Translation>,
    /// Fields this version doesn't know, kept as they were.
    #[serde(flatten)]
    pub extra: toml::Table,
}

/// How a card's faces are laid out: the card's `layout`, Scryfall's
/// names. Left out, it follows the type line ([`Card::card_layout`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CardLayout {
    Normal,
    /// Use the planeswalker frame on this card, without changing its type or counter.
    Planeswalker,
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
    /// Two halves on one card (Kamigawa's flip cards): the second face
    /// upside down at the bottom, sharing the art.
    Flip,
    /// A double-faced card that melds with another (`meld_with`) into a
    /// third (`melds_into`): each back is half of the melded card
    /// ([`meld_result`]).
    Meld,
    /// Level sections (`{2}{G}: Level 2`) in a tall text box, the art on
    /// the left.
    Class,
    /// Rise of the Eldrazi's level up cards: the text box in bands, each
    /// `LEVEL 2-6` with its badge and P/T ([`crate::leveler`]).
    Leveler,
}

/// What kind of split card: two halves side by side, an aftermath (the
/// second half turned on the bottom half), or a fuse card (a fuse bar
/// across the bottom).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplitKind {
    Plain,
    Aftermath,
    Fuse,
}

/// Which half of the melded card a meld card's back is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeldHalf {
    /// The card whose `[[faces]]` holds the melded card.
    Top,
    /// The card that names it in `melds_into`.
    Bottom,
}

impl CardLayout {
    pub const ALL: [CardLayout; 13] = [
        CardLayout::Normal,
        CardLayout::Planeswalker,
        CardLayout::Token,
        CardLayout::Saga,
        CardLayout::Adventure,
        CardLayout::Transform,
        CardLayout::ModalDfc,
        CardLayout::Split,
        CardLayout::Battle,
        CardLayout::Flip,
        CardLayout::Meld,
        CardLayout::Class,
        CardLayout::Leveler,
    ];

    /// `"modal_dfc"`, `"split"`, … (aliases: `dfc`, `mdfc`, `aftermath`,
    /// `fuse`, `double_faced_token`). Unknown names are `None`.
    pub fn parse(text: &str) -> Option<CardLayout> {
        Some(match text.trim().to_ascii_lowercase().replace(['-', ' '], "_").as_str() {
            "" | "normal" => CardLayout::Normal,
            "planeswalker" => CardLayout::Planeswalker,
            "token" | "double_faced_token" => CardLayout::Token,
            "saga" => CardLayout::Saga,
            "adventure" => CardLayout::Adventure,
            "transform" | "dfc" => CardLayout::Transform,
            "modal_dfc" | "mdfc" | "modal" => CardLayout::ModalDfc,
            "split" | "aftermath" | "fuse" => CardLayout::Split,
            "battle" => CardLayout::Battle,
            "flip" => CardLayout::Flip,
            "meld" => CardLayout::Meld,
            "class" => CardLayout::Class,
            "leveler" | "level_up" => CardLayout::Leveler,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            CardLayout::Normal => "normal",
            CardLayout::Planeswalker => "planeswalker",
            CardLayout::Token => "token",
            CardLayout::Saga => "saga",
            CardLayout::Adventure => "adventure",
            CardLayout::Transform => "transform",
            CardLayout::ModalDfc => "modal_dfc",
            CardLayout::Split => "split",
            CardLayout::Battle => "battle",
            CardLayout::Flip => "flip",
            CardLayout::Meld => "meld",
            CardLayout::Class => "class",
            CardLayout::Leveler => "leveler",
        }
    }

    /// [`CardLayout::name`] for a reader that plays by it (a bot,
    /// Cockatrice): the planeswalker layout only picks the frame, and the
    /// type line says whether the card is a planeswalker, so it is
    /// `"normal"`, as a planeswalker without a `layout` is.
    pub fn rules_name(self) -> &'static str {
        if self == CardLayout::Planeswalker { "normal" } else { self.name() }
    }

    /// Whether each face is a side of its own (front and back), not two
    /// parts of one side.
    pub fn double_faced(self) -> bool {
        matches!(self, CardLayout::Transform | CardLayout::ModalDfc | CardLayout::Battle | CardLayout::Meld)
    }

    /// How many faces the layout is for: 2 for multi-face layouts, 1 for
    /// the rest.
    pub fn faces(self) -> usize {
        match self {
            CardLayout::Adventure
            | CardLayout::Transform
            | CardLayout::ModalDfc
            | CardLayout::Split
            | CardLayout::Flip => 2,
            // A battle's back is usual but not required; only one of two
            // meld cards holds the melded card.
            _ => 1,
        }
    }
}

impl Card {
    /// The layout: `layout` if it names one, else a token, saga, battle or
    /// class by its type line, else a leveler by its rules text
    /// ([`crate::leveler::is_leveler`]), else normal.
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
        } else if words.contains(&"class") {
            CardLayout::Class
        } else if crate::leveler::is_leveler(self.rules_text.as_deref().unwrap_or("")) {
            CardLayout::Leveler
        } else {
            CardLayout::Normal
        }
    }

    /// How many faces the card has: 1 and its `[[faces]]`.
    pub fn face_count(&self) -> usize {
        1 + self.faces.len()
    }

    /// The faces printed as sides of their own: every face of a
    /// double-faced card (2 for a meld card, whose back is half of the
    /// melded card), else 1.
    pub fn sides(&self) -> usize {
        match self.card_layout() {
            CardLayout::Meld => 2,
            layout if layout.double_faced() => self.face_count(),
            _ => 1,
        }
    }

    /// The ways the preview shows the card: its sides, or for a flip card
    /// 2, the second the card turned upside down.
    pub fn views(&self) -> usize {
        if self.card_layout() == CardLayout::Flip { 2 } else { self.sides() }
    }

    /// A split card's kind: its `split_kind`, else its `layout` if that
    /// is `aftermath` or `fuse`, else an aftermath if the second half's
    /// text starts with "Aftermath", a fuse card if a half has a line
    /// starting with "Fuse", else plain.
    pub fn split_kind(&self) -> SplitKind {
        let named = |text: &str| match text.trim().to_ascii_lowercase().as_str() {
            "aftermath" => Some(SplitKind::Aftermath),
            "fuse" => Some(SplitKind::Fuse),
            "plain" => Some(SplitKind::Plain),
            _ => None,
        };
        if let Some(kind) = self.split_kind.as_deref().and_then(named) {
            return kind;
        }
        if let Some(kind) = self.layout.as_deref().and_then(named) {
            return kind;
        }
        let second = self.faces.first().and_then(|face| face.rules_text.as_deref()).unwrap_or("");
        if second.trim_start().starts_with("Aftermath") {
            return SplitKind::Aftermath;
        }
        let texts =
            std::iter::once(self.rules_text.as_deref()).chain(self.faces.iter().map(|f| f.rules_text.as_deref()));
        if texts.flatten().flat_map(str::lines).any(|line| line.trim_start().starts_with("Fuse")) {
            return SplitKind::Fuse;
        }
        SplitKind::Plain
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
    /// (rarity, border, set symbol, collector number, artist, art style,
    /// archetypes),
    /// with no faces. A back face with no mana cost and no color takes
    /// the front's frame color, unless it is a land. A battle's back is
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
        let color = face
            .color
            .clone()
            .or_else(|| (costless && !is_land && self.card_layout().double_faced()).then(|| self.frame_color().name()));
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
            art_style: face.art_style.clone().or_else(|| self.art_style.clone()),
            artist: face.artist.clone().or_else(|| self.artist.clone()),
            rules_text: face.rules_text.clone(),
            flavor_text: face.flavor_text.clone(),
            power: face.power.clone(),
            toughness: face.toughness.clone(),
            loyalty: face.loyalty.clone(),
            defense: face.defense.clone(),
            parts: face.parts.clone(),
            lang: face.lang.clone(),
            faces: Vec::new(),
            scryfall_id: face.scryfall_id.clone().or_else(|| self.scryfall_id.clone()),
            meld_with: None,
            melds_into: None,
            extra: face.extra.clone(),
            ..self.clone()
        })
    }

    /// Every face as a card ([`Card::face`]), front first.
    pub fn face_cards(&self) -> Vec<Card> {
        (0..self.face_count()).filter_map(|ix| self.face(ix)).collect()
    }

    /// [`Self::face_cards`] without a copy of a card of one face, which is
    /// its own face: for reading many cards' faces (a format's thousands).
    pub fn each_face(&self) -> Vec<std::borrow::Cow<'_, Card>> {
        match self.faces.is_empty() {
            true => vec![std::borrow::Cow::Borrowed(self)],
            false => self.face_cards().into_iter().map(std::borrow::Cow::Owned).collect(),
        }
    }

    /// Whether face `ix` wants art of its own: every face of a
    /// double-faced or split card, only the first of the others (an
    /// adventure shares its creature's art).
    pub fn face_wants_art(&self, ix: usize) -> bool {
        ix == 0 || matches!(self.card_layout(), CardLayout::Split) || self.card_layout().double_faced()
    }

    /// Whether this is a meld card: its layout, or `meld_with` set.
    pub fn is_meld(&self) -> bool {
        self.card_layout() == CardLayout::Meld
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

    /// The mana costs that count toward the card ([`Card::colors`] starts
    /// from their colors): every face's for split and adventure cards
    /// (both halves are cast from the hand), else the front's.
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

/// The melded card a meld card's back is half of, as a face of the card
/// holding it, and which half: the card's own second face (the top half),
/// else the face named `melds_into` (or the second face of the card named
/// `meld_with`) on another card in the set at `root` (the bottom half).
pub fn meld_result(root: &std::path::Path, card: &Card) -> Option<(Card, MeldHalf)> {
    if card.is_meld() && card.face_count() == 1 {
        let others = crate::project::card_files(root)
            .into_iter()
            .filter_map(|path| Card::from_toml(&std::fs::read_to_string(path).ok()?).ok());
        return meld_result_among(card, others);
    }
    meld_result_among(card, [])
}

/// [`meld_result`] with the set's cards at hand (`others`): as another
/// version of the set has them, say.
pub fn meld_result_among(card: &Card, others: impl IntoIterator<Item = Card>) -> Option<(Card, MeldHalf)> {
    if !card.is_meld() {
        return None;
    }
    if card.face_count() > 1 {
        return Some((card.face(1)?, MeldHalf::Top));
    }
    let key = |name: &str| crate::art_match::name_key(name);
    let into = card.melds_into.as_deref().map(key).filter(|k| !k.is_empty());
    let with = card.meld_with.as_deref().map(key).filter(|k| !k.is_empty());
    let own = key(&card.name);
    let others = others.into_iter().filter(|other| other.face_count() > 1 && key(&other.name) != own);
    let mut partner = None;
    for other in others {
        if let Some(ix) = other.faces.iter().position(|face| Some(key(&face.name)) == into) {
            return Some((other.face(ix + 1)?, MeldHalf::Bottom));
        }
        if partner.is_none() && with.as_ref() == Some(&key(&other.name)) {
            partner = other.face(1);
        }
    }
    partner.map(|face| (face, MeldHalf::Bottom))
}

#[cfg(test)]
#[path = "faces_tests.rs"]
mod tests;
