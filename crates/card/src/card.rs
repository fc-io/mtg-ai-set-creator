//! One card: a `card/*.toml` file. See `docs/card-format.md`.

use serde::{Deserialize, Deserializer, Serialize};

use crate::art_prompts::ArtPrompts;

/// A card as its TOML file holds it. Every field but `name` may be left
/// out. Fields this version doesn't know are kept in `extra` and written
/// back after the known ones, so a newer file survives an older app.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Card {
    /// The title, in the title bar.
    pub name: String,
    /// The card's layout, including an optional single-face frame override
    /// (see [`CardLayout`](crate::CardLayout) and [`Card::card_layout`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<String>,
    /// A split card's kind: `aftermath` (the second half turned on the
    /// bottom half) or `fuse` (a fuse bar across the bottom). Left out,
    /// the `layout` (`aftermath`, `fuse`) or the halves' keywords say
    /// ([`Card::split_kind`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split_kind: Option<String>,
    /// A meld card: the name of the card it melds with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meld_with: Option<String>,
    /// A meld card: the name of the card the two meld into, a `[[faces]]`
    /// of one of them ([`crate::faces::meld_result`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub melds_into: Option<String>,
    /// Mana symbols in braces: `{2}{W}{U}`, `{X}{R}`, `{G/W}`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mana_cost: Option<String>,
    /// The frame color: white, blue, black, red, green, multicolor,
    /// colorless, artifact or land. Left out, it follows the mana cost and
    /// type line ([`Card::frame`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// The outer border: black (default), white, silver or borderless.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border: Option<String>,
    /// The frame's effect: nyx (a starfield, as on Theros's enchantment
    /// creatures), snow (frosted), devoid (see-through, the art under it)
    /// or none. Left out, it follows the card ([`Card::frame_effect`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_effect: Option<String>,
    /// `Legendary Creature — Angel`: supertypes, types, an em dash (or
    /// `-`), then subtypes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub type_line: Option<String>,
    /// common, uncommon, rare, mythic or special: the set symbol's color.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rarity: Option<String>,
    /// The set symbol's text; the set's code when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set_symbol: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "string_or_number")]
    pub collector_number: Option<String>,
    /// A card or side of a real Magic set: the ID of its printing at
    /// Scryfall ([`crate::magic_set`]), by which Cockatrice knows it too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scryfall_id: Option<String>,
    /// The image, relative to the project folder: `card art/serra_angel.png`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub art: Option<String>,
    /// The art versions printed, by number (`[1, 3]`): the copies of the
    /// card cycle through them. Left out, only the art shown is printed.
    /// A single number works too.
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "one_or_many_versions")]
    pub printed_art: Vec<u32>,
    /// A finished card image (a scan, an MSE or Card Conjurer export),
    /// relative to the project folder. When set, it is shown and exported
    /// as the card instead of drawing a frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card_image: Option<String>,
    /// What an image generator should draw for `art`: one prompt, or a
    /// list whose first is the default ([`crate::art_prompts`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub art_prompt: Option<ArtPrompts>,
    /// The art style its art is drawn in, an id in `art styles/`
    /// (`crate::art_styles`); left out, the set's `art_style`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub art_style: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
    /// Rules text; a blank line or newline starts a paragraph. Mana symbols
    /// in braces (`{T}`, `{R}`) render as symbols.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules_text: Option<String>,
    /// `false`: no reminder text drawn after the set's keywords on this
    /// card ([`crate::keywords::with_reminders`]); left out, the set's
    /// keywords say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_reminder: Option<bool>,
    /// Italic text under the rules text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flavor_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "string_or_number")]
    pub power: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "string_or_number")]
    pub toughness: Option<String>,
    /// A planeswalker's starting loyalty, shown in place of P/T.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "string_or_number")]
    pub loyalty: Option<String>,
    /// A battle's defense, shown in the shield at the bottom right.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "string_or_number")]
    pub defense: Option<String>,
    /// Definitions from this card's set. The actual counter lives in `extra`.
    #[serde(skip)]
    pub types: crate::card_types::Catalog,
    /// The draft archetypes the card is for, as color pairs: `["WU"]`.
    /// A single string works too.
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "one_or_many")]
    pub archetype: Vec<String>,
    /// The lore pages the card is about, as paths inside `lore/` without
    /// `.md`: `["characters/keiga"]` (`crate::lore`). A single string works too.
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "one_or_many")]
    pub lore: Vec<String>,
    /// Flagged for review, with what to look at: `flag = "Too strong at
    /// 3 mana?"`, or `flag = true` without a note (`Some("")` here).
    /// The whole card's, never a face's ([`crate::flags`]).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::flags::de",
        serialize_with = "crate::flags::ser"
    )]
    pub flag: Option<String>,
    /// The version of each per-card template part override shown
    /// (`[parts] landsymbol = 2`); a part left out shows its lowest
    /// version (`card_parts`, `docs/templates.md`).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub parts: std::collections::BTreeMap<String, u32>,
    /// The card's text in other languages, by language code: `[lang.sv]`
    /// with `name`, `type_line`, `rules_text` and `flavor_text`, each
    /// optional ([`crate::lang`], `docs/languages.md`). The English fields
    /// stay the card; these are only drawn and shown.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub lang: std::collections::BTreeMap<String, crate::lang::Translation>,
    /// The faces after the first (`[[faces]]`): a double-faced card's back,
    /// a split card's right half, an adventure (`faces.rs`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<crate::faces::Face>,
    /// Fields this version doesn't know, kept as they were.
    #[serde(flatten)]
    pub extra: toml::Table,
}

/// Accepts `power = 3` as well as `power = "*"`.
pub(crate) fn string_or_number<'de, D: Deserializer<'de>>(de: D) -> Result<Option<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Value {
        Text(String),
        Int(i64),
        Float(f64),
    }
    Ok(Some(match Value::deserialize(de)? {
        Value::Text(text) => text,
        Value::Int(int) => int.to_string(),
        Value::Float(float) => float.to_string(),
    }))
}

/// Accepts `printed_art = 2` as well as `printed_art = [1, 3]`.
pub(crate) fn one_or_many_versions<'de, D: Deserializer<'de>>(de: D) -> Result<Vec<u32>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Value {
        One(u32),
        Many(Vec<u32>),
    }
    Ok(match Value::deserialize(de)? {
        Value::One(one) => vec![one],
        Value::Many(many) => many,
    })
}

/// Accepts `archetype = "WU"` as well as `archetype = ["WU", "UB"]`.
fn one_or_many<'de, D: Deserializer<'de>>(de: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Value {
        One(String),
        Many(Vec<String>),
    }
    Ok(match Value::deserialize(de)? {
        Value::One(one) => vec![one],
        Value::Many(many) => many,
    })
}

/// The frame color of a card.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Frame {
    White,
    Blue,
    Black,
    Red,
    Green,
    Multicolor,
    Colorless,
    Artifact,
    Land,
}

impl Frame {
    pub const ALL: [Frame; 9] = [
        Frame::White,
        Frame::Blue,
        Frame::Black,
        Frame::Red,
        Frame::Green,
        Frame::Multicolor,
        Frame::Colorless,
        Frame::Artifact,
        Frame::Land,
    ];

    pub fn parse(text: &str) -> Option<Frame> {
        Some(match text.trim().to_ascii_lowercase().as_str() {
            "white" | "w" => Frame::White,
            "blue" | "u" => Frame::Blue,
            "black" | "b" => Frame::Black,
            "red" | "r" => Frame::Red,
            "green" | "g" => Frame::Green,
            "multicolor" | "multicolour" | "multi" | "gold" => Frame::Multicolor,
            "colorless" | "colourless" | "c" => Frame::Colorless,
            "artifact" => Frame::Artifact,
            "land" => Frame::Land,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Frame::White => "white",
            Frame::Blue => "blue",
            Frame::Black => "black",
            Frame::Red => "red",
            Frame::Green => "green",
            Frame::Multicolor => "multicolor",
            Frame::Colorless => "colorless",
            Frame::Artifact => "artifact",
            Frame::Land => "land",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Border {
    Black,
    White,
    /// The silver border of Un-sets and playtest cards.
    Silver,
    Borderless,
}

impl Border {
    /// Its word in a card file and a template's `{border}`: `black`,
    /// `white`, `silver`, `borderless`.
    pub fn name(self) -> &'static str {
        match self {
            Border::Black => "black",
            Border::White => "white",
            Border::Silver => "silver",
            Border::Borderless => "borderless",
        }
    }
}

/// A frame drawn otherwise than its color's plain one, as printed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameEffect {
    /// A starry night sky in the frame (Theros's enchantment creatures).
    Nyx,
    /// Frost over the frame, the plates and text box white (Kaldheim).
    Snow,
    /// A see-through frame over the art, which fills the card (devoid
    /// cards and colorless Eldrazi, Battle for Zendikar).
    Devoid,
}

impl FrameEffect {
    pub fn name(self) -> &'static str {
        match self {
            FrameEffect::Nyx => "nyx",
            FrameEffect::Snow => "snow",
            FrameEffect::Devoid => "devoid",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rarity {
    Common,
    Uncommon,
    Rare,
    Mythic,
    Special,
}

impl Rarity {
    /// Its word in a card file: `common`, `uncommon`, `rare`, `mythic`,
    /// `special` (also a card filter's key and a template's `{rarity}`).
    pub fn name(self) -> &'static str {
        match self {
            Rarity::Common => "common",
            Rarity::Uncommon => "uncommon",
            Rarity::Rare => "rare",
            Rarity::Mythic => "mythic",
            Rarity::Special => "special",
        }
    }

    /// Its letter on the collector line: `C`, `U`, `R`, `M`, `S`.
    pub fn letter(self) -> &'static str {
        match self {
            Rarity::Common => "C",
            Rarity::Uncommon => "U",
            Rarity::Rare => "R",
            Rarity::Mythic => "M",
            Rarity::Special => "S",
        }
    }

    pub fn parse(text: &str) -> Option<Rarity> {
        Some(match text.trim().to_ascii_lowercase().as_str() {
            "common" | "c" => Rarity::Common,
            "uncommon" | "u" => Rarity::Uncommon,
            "rare" | "r" => Rarity::Rare,
            "mythic" | "mythic rare" | "m" => Rarity::Mythic,
            "special" | "s" | "bonus" => Rarity::Special,
            _ => return None,
        })
    }
}

impl Card {
    /// A card named `name` with nothing else set.
    pub fn named(name: impl Into<String>) -> Self {
        Self { name: name.into(), ..Default::default() }
    }

    /// Parses a card file's text. A value of the wrong type, or no
    /// `name`, gives an error saying which field, what was found and what
    /// it should be ([`crate::fields::clarify`]).
    pub fn from_toml(text: &str) -> Result<Card, toml::de::Error> {
        toml::from_str(text).map_err(|err| crate::fields::clarify(text, err))
    }

    /// The default `art_prompt` (the first of several), trimmed, when it
    /// says anything.
    pub fn default_art_prompt(&self) -> Option<&str> {
        crate::art_prompts::default_of(&self.art_prompt)
    }

    /// The card with only its art prompt `ix` (0 the first), which
    /// generating it then draws; `None` when it has no such prompt. Without
    /// prompts, `ix` 0 is the card as it is.
    pub fn with_art_prompt(&self, ix: usize) -> Option<Card> {
        let only = match &self.art_prompt {
            Some(prompts) => Some(prompts.only(ix)?),
            None if ix == 0 => None,
            None => return None,
        };
        Some(Card { art_prompt: only, ..self.clone() })
    }

    /// The card as a file's text: known fields first, in schema order, then
    /// the unknown ones.
    pub fn to_toml(&self) -> String {
        toml::to_string_pretty(self).expect("a card always serializes")
    }

    /// `color` if it names a frame; otherwise lands are land frames, cards
    /// of two or more colors multicolor, of one color that color's, and
    /// colorless ones artifact frames when they are artifacts.
    /// The frame key: the `color` field's, else what the mana cost and
    /// type line give ([`Card::frame_color`]).
    pub fn frame(&self) -> Frame {
        self.frame_color().frame
    }

    pub fn border(&self) -> Border {
        match self.border.as_deref().map(|b| b.trim().to_ascii_lowercase()) {
            Some(b) if b == "white" => Border::White,
            Some(b) if b == "silver" || b == "acorn" => Border::Silver,
            Some(b) if b == "borderless" || b == "none" => Border::Borderless,
            _ => Border::Black,
        }
    }

    /// The frame's effect: the `frame_effect` field's (`none` for none),
    /// else as printed: devoid for a card with devoid (a rules text line
    /// starting with it) or a colorless frame and a mana cost, snow for a snow card, nyx
    /// for an enchantment creature or enchantment artifact.
    pub fn frame_effect(&self) -> Option<FrameEffect> {
        if let Some(effect) = self.frame_effect.as_deref().map(|e| e.trim().to_ascii_lowercase()) {
            match effect.as_str() {
                "nyx" | "nyxtouched" => return Some(FrameEffect::Nyx),
                "snow" => return Some(FrameEffect::Snow),
                "devoid" => return Some(FrameEffect::Devoid),
                "none" => return None,
                _ => {}
            }
        }
        let rules = self.rules_text.as_deref().unwrap_or("");
        let devoid = rules.lines().any(|line| {
            let word: String = line.trim_start().chars().take_while(|c| c.is_alphabetic()).collect();
            word.eq_ignore_ascii_case("devoid")
        });
        // A colorless spell with a cost (an Eldrazi's), not a blank card.
        let costed = !self.mana_cost.as_deref().unwrap_or("").trim().is_empty();
        if devoid || (costed && self.frame() == Frame::Colorless) {
            return Some(FrameEffect::Devoid);
        }
        let types = self.type_line.as_deref().unwrap_or("").to_ascii_lowercase();
        let types = types.split(['—', '-']).next().unwrap_or("");
        let has = |word: &str| types.split_whitespace().any(|w| w == word);
        if has("snow") {
            Some(FrameEffect::Snow)
        } else if has("enchantment") && (has("creature") || has("artifact")) {
            Some(FrameEffect::Nyx)
        } else {
            None
        }
    }

    pub fn rarity(&self) -> Rarity {
        self.rarity.as_deref().and_then(Rarity::parse).unwrap_or(Rarity::Common)
    }

    /// Whether the card shows a power/toughness box.
    pub fn has_power_toughness(&self) -> bool {
        self.power.is_some() || self.toughness.is_some()
    }

    /// Its power and toughness as printed: `2/3`, each side trimmed.
    pub fn pt_text(&self) -> String {
        pt_text(self.power.as_deref(), self.toughness.as_deref())
    }
}

/// A power and toughness as printed: `2/3`, each side trimmed (and empty
/// when missing: `2/`).
pub fn pt_text(power: Option<&str>, toughness: Option<&str>) -> String {
    format!("{}/{}", power.unwrap_or("").trim(), toughness.unwrap_or("").trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rarities_and_borders_have_one_name_each() {
        let names = ["common", "uncommon", "rare", "mythic", "special"];
        for (rarity, name) in crate::stats::RARITIES.into_iter().zip(names) {
            assert_eq!(rarity.name(), name);
            assert_eq!(Rarity::parse(rarity.name()), Some(rarity));
            assert_eq!(Rarity::parse(rarity.letter()), Some(rarity), "its letter");
            assert_eq!(rarity.letter(), name[..1].to_uppercase());
        }
        for (border, name) in [
            (Border::Black, "black"),
            (Border::White, "white"),
            (Border::Silver, "silver"),
            (Border::Borderless, "borderless"),
        ] {
            let card = Card { border: Some(name.into()), ..Card::named("X") };
            assert_eq!(card.border(), border);
            assert_eq!(border.name(), name);
        }
    }

    const BOLT: &str = r#"name = "Lightning Bolt"
mana_cost = "{R}"
type_line = "Instant"
rarity = "common"
rules_text = "Lightning Bolt deals 3 damage to any target."
"#;

    #[test]
    fn parses_and_round_trips() {
        let card = Card::from_toml(BOLT).unwrap();
        assert_eq!(card.name, "Lightning Bolt");
        assert_eq!(card.frame(), Frame::Red);
        assert_eq!(card.to_toml(), BOLT);
        assert_eq!(Card::from_toml(&card.to_toml()).unwrap(), card);
    }

    #[test]
    fn keeps_unknown_fields_on_save() {
        let text = format!("{BOLT}watermark = \"izzet\"\n\n[ai]\nnotes = \"too strong?\"\n");
        let card = Card::from_toml(&text).unwrap();
        assert_eq!(card.extra["watermark"].as_str(), Some("izzet"));
        let saved = card.to_toml();
        let again = Card::from_toml(&saved).unwrap();
        assert_eq!(again, card);
        assert!(saved.contains("watermark = \"izzet\""));
        assert!(saved.contains("[ai]"));
    }

    #[test]
    fn card_image_round_trips_beside_unknown_fields() {
        let text = format!("{BOLT}card_image = \"scans/bolt.png\"\nwatermark = \"izzet\"\n");
        let card = Card::from_toml(&text).unwrap();
        assert_eq!(card.card_image.as_deref(), Some("scans/bolt.png"));
        assert_eq!(card.extra["watermark"].as_str(), Some("izzet"));
        assert_eq!(Card::from_toml(&card.to_toml()).unwrap(), card);
    }

    #[test]
    fn accepts_numbers_for_power_toughness() {
        let card = Card::from_toml("name = \"Bear\"\npower = 2\ntoughness = \"*\"\n").unwrap();
        assert_eq!(card.power.as_deref(), Some("2"));
        assert_eq!(card.toughness.as_deref(), Some("*"));
        assert!(card.has_power_toughness());
    }

    #[test]
    fn multiline_text_round_trips() {
        let mut card = Card::named("Jace");
        card.rules_text = Some("+2: Look at the top card.\n0: Draw three cards.".into());
        assert_eq!(Card::from_toml(&card.to_toml()).unwrap(), card);
    }

    #[test]
    fn derives_frames() {
        let frame = |cost: &str, types: &str| {
            let mut card = Card::named("x");
            card.mana_cost = Some(cost.into());
            card.type_line = Some(types.into());
            card.frame()
        };
        assert_eq!(frame("{2}{W}{U}", "Creature"), Frame::Multicolor);
        assert_eq!(frame("{1}", "Artifact"), Frame::Artifact);
        assert_eq!(frame("", "Basic Land — Island"), Frame::Land);
        assert_eq!(frame("{3}{G}{G}", "Creature — Elf"), Frame::Green);
        assert_eq!(frame("{7}", "Creature — Eldrazi"), Frame::Colorless);
        let mut card = Card::named("x");
        card.color = Some("Gold".into());
        assert_eq!(card.frame(), Frame::Multicolor);
    }

    #[test]
    fn frame_effects_follow_the_card_unless_set() {
        let effect = |types: &str, rules: &str, cost: &str, field: Option<&str>| {
            let mut card = Card::named("X");
            card.type_line = Some(types.into());
            card.rules_text = Some(rules.into());
            card.mana_cost = Some(cost.into());
            card.frame_effect = field.map(str::to_string);
            card.frame_effect()
        };
        assert_eq!(effect("Enchantment Creature — Spirit", "", "{1}{W}", None), Some(FrameEffect::Nyx));
        assert_eq!(effect("Legendary Enchantment Artifact", "", "{2}{U}", None), Some(FrameEffect::Nyx));
        assert_eq!(effect("Enchantment — Aura", "", "{W}", None), None);
        assert_eq!(effect("Snow Creature — Bear", "", "{G}", None), Some(FrameEffect::Snow));
        assert_eq!(effect("Creature — Snowman", "", "{G}", None), None);
        assert_eq!(
            effect("Instant", "Devoid (This card has no color.)\nDraw.", "{R}", None),
            Some(FrameEffect::Devoid)
        );
        assert_eq!(effect("Instant", "Creatures without devoid die.", "{R}", None), None);
        assert_eq!(effect("Creature — Eldrazi", "", "{4}", None), Some(FrameEffect::Devoid));
        assert_eq!(Card::named("Blank").frame_effect(), None);
        assert_eq!(effect("Snow Creature — Bear", "", "{G}", Some("none")), None);
        assert_eq!(effect("Creature — Bear", "", "{G}", Some("Nyx")), Some(FrameEffect::Nyx));
    }

    #[test]
    fn parses_borders() {
        let border = |text: Option<&str>| {
            let mut card = Card::named("x");
            card.border = text.map(str::to_string);
            card.border()
        };
        assert_eq!(border(None), Border::Black);
        assert_eq!(border(Some("White")), Border::White);
        assert_eq!(border(Some("silver")), Border::Silver);
        assert_eq!(border(Some("borderless")), Border::Borderless);
        assert_eq!(border(Some("plaid")), Border::Black);
    }

    #[test]
    fn reads_archetypes() {
        let card = Card::from_toml("name = \"x\"\narchetype = \"WU\"\n").unwrap();
        assert_eq!(card.archetype, ["WU"]);
        let card = Card::from_toml("name = \"x\"\narchetype = [\"WU\", \"UB\"]\n").unwrap();
        assert_eq!(Card::from_toml(&card.to_toml()).unwrap(), card);
        assert!(!Card::named("x").to_toml().contains("archetype"));
    }

    #[test]
    fn missing_name_is_an_error() {
        assert!(Card::from_toml("mana_cost = \"{R}\"").is_err());
    }
}
