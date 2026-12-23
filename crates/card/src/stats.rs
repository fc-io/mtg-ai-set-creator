//! A set's numbers, for the set overview: colours, rarities, the mana
//! curve, card types and creature count, and the order of collector
//! numbers (assigned in [`crate::numbering`]).

use crate::card::{Card, Rarity};
use crate::mana::{self, ManaColor};

/// A card's colour group, as a set's colour bar and goals count them:
/// lands are a group of their own, whatever their colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ColorGroup {
    White,
    Blue,
    Black,
    Red,
    Green,
    Multicolor,
    Colorless,
    Land,
}

impl ColorGroup {
    pub const ALL: [ColorGroup; 8] = [
        ColorGroup::White,
        ColorGroup::Blue,
        ColorGroup::Black,
        ColorGroup::Red,
        ColorGroup::Green,
        ColorGroup::Multicolor,
        ColorGroup::Colorless,
        ColorGroup::Land,
    ];

    /// A land's group is [`ColorGroup::Land`]; any other card's is its
    /// mana cost's: one colour, several, or none. A split or adventure
    /// card's costs count together ([`Card::colour_costs`]); a
    /// double-faced card's is its front's.
    pub fn of(card: &Card) -> ColorGroup {
        if is_land(card) {
            return ColorGroup::Land;
        }
        let colors = mana::colors(&card.colour_costs());
        match colors.as_slice() {
            [] => ColorGroup::Colorless,
            [ManaColor::White] => ColorGroup::White,
            [ManaColor::Blue] => ColorGroup::Blue,
            [ManaColor::Black] => ColorGroup::Black,
            [ManaColor::Red] => ColorGroup::Red,
            [ManaColor::Green] => ColorGroup::Green,
            _ => ColorGroup::Multicolor,
        }
    }

    /// Its name as the app shows it, in American English as the rest of
    /// the app and Magic's own terms: White … Green, Multicolor,
    /// Colorless, Land. The one place these names are spelled.
    pub const fn label(self) -> &'static str {
        match self {
            ColorGroup::White => "White",
            ColorGroup::Blue => "Blue",
            ColorGroup::Black => "Black",
            ColorGroup::Red => "Red",
            ColorGroup::Green => "Green",
            ColorGroup::Multicolor => "Multicolor",
            ColorGroup::Colorless => "Colorless",
            ColorGroup::Land => "Land",
        }
    }

    /// Its letter in a legend: W, U, B, R, G, M, C, L.
    pub fn letter(self) -> &'static str {
        match self {
            ColorGroup::White => "W",
            ColorGroup::Blue => "U",
            ColorGroup::Black => "B",
            ColorGroup::Red => "R",
            ColorGroup::Green => "G",
            ColorGroup::Multicolor => "M",
            ColorGroup::Colorless => "C",
            ColorGroup::Land => "L",
        }
    }

    /// Its index in [`ColorGroup::ALL`].
    pub fn index(self) -> usize {
        self as usize
    }
}

/// A main card type, as the type goals, the Card types panel and the
/// presets count them: a card counts once for each of creature, instant,
/// sorcery, enchantment, artifact, planeswalker and land its front face's
/// type line has (an artifact creature is an artifact and a creature, a
/// Dryad Arbor a land and a creature, a vehicle an artifact), as Scryfall's
/// `t:artifact` and the card filter count; a card with none of them, such
/// as a battle, is `Other`. Colours are counted apart: a red artifact is
/// red as well. [`TYPE_RULE`] says it for the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CardType {
    Creature,
    Instant,
    Sorcery,
    Enchantment,
    Artifact,
    Planeswalker,
    Land,
    Other,
}

impl CardType {
    /// In the order the overview lists them.
    pub const ALL: [CardType; 8] = [
        CardType::Creature,
        CardType::Instant,
        CardType::Sorcery,
        CardType::Enchantment,
        CardType::Artifact,
        CardType::Planeswalker,
        CardType::Land,
        CardType::Other,
    ];

    /// Every main type the card has, in [`CardType::ALL`] order; `[Other]`
    /// when it has none.
    pub fn all_of(card: &Card) -> Vec<CardType> {
        let line = types(card);
        // Card types come before the dash; subtypes after it don't count.
        let main = line.split(['—', '–']).next().unwrap_or("");
        let main = main.split(" - ").next().unwrap_or("");
        let words: Vec<&str> = main.split(|c: char| !c.is_alphanumeric()).collect();
        let found: Vec<CardType> =
            CardType::ALL[..7].iter().copied().filter(|kind| words.contains(&kind.key())).collect();
        if found.is_empty() { vec![CardType::Other] } else { found }
    }

    /// Whether the card counts as `self` ([`CardType::all_of`]).
    pub fn is_of(self, card: &Card) -> bool {
        CardType::all_of(card).contains(&self)
    }

    /// Its index in [`CardType::ALL`].
    pub fn index(self) -> usize {
        self as usize
    }

    /// Its key in `[targets.types]`: `"creature"`.
    pub fn key(self) -> &'static str {
        match self {
            CardType::Creature => "creature",
            CardType::Instant => "instant",
            CardType::Sorcery => "sorcery",
            CardType::Enchantment => "enchantment",
            CardType::Artifact => "artifact",
            CardType::Planeswalker => "planeswalker",
            CardType::Land => "land",
            CardType::Other => "other",
        }
    }

    /// The type whose [`CardType::key`] is `key`.
    pub fn from_key(key: &str) -> Option<CardType> {
        CardType::ALL.into_iter().find(|kind| kind.key() == key)
    }

    /// `"Creature"`.
    pub fn label(self) -> &'static str {
        match self {
            CardType::Creature => "Creature",
            CardType::Instant => "Instant",
            CardType::Sorcery => "Sorcery",
            CardType::Enchantment => "Enchantment",
            CardType::Artifact => "Artifact",
            CardType::Planeswalker => "Planeswalker",
            CardType::Land => "Land",
            CardType::Other => "Other",
        }
    }
}

/// How cards are counted by type, for a tooltip, in short lines.
pub const TYPE_RULE: &str = "A card counts once for each type it has:\nan artifact creature is an artifact and a creature,\n\
     a vehicle an artifact. So the types can add up\nto more than the set. Colours are counted apart\n(a red artifact is red too).";

pub const RARITIES: [Rarity; 5] = [Rarity::Common, Rarity::Uncommon, Rarity::Rare, Rarity::Mythic, Rarity::Special];

/// The mana curve's last column counts this mana value and up.
pub const CURVE_MAX: usize = 7;

fn types(card: &Card) -> String {
    card.type_line.as_deref().unwrap_or("").to_ascii_lowercase()
}

pub fn is_land(card: &Card) -> bool {
    types(card).contains("land")
}

/// A basic land: goals and presets leave basics out.
pub fn is_basic_land(card: &Card) -> bool {
    let types = types(card);
    types.contains("basic") && types.contains("land")
}

pub fn is_creature(card: &Card) -> bool {
    types(card).contains("creature")
}

/// A set's numbers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SetStats {
    pub cards: usize,
    /// Cards per [`ColorGroup::ALL`].
    pub colors: [usize; 8],
    /// Cards per [`RARITIES`].
    pub rarities: [usize; 5],
    /// Non-land cards by mana value, 0 to [`CURVE_MAX`]+.
    pub curve: [usize; CURVE_MAX + 1],
    /// Cards per [`CardType::ALL`], by the front face's type line, once per
    /// type ([`CardType::all_of`]: an artifact creature in both, an
    /// adventure a creature, an MDFC with a land back a spell).
    pub types: [usize; 8],
    pub creatures: usize,
    pub non_creatures: usize,
}

impl SetStats {
    pub fn of<'a>(cards: impl IntoIterator<Item = &'a Card>) -> SetStats {
        let mut stats = SetStats::default();
        for card in cards {
            stats.cards += 1;
            let group = ColorGroup::of(card);
            stats.colors[group.index()] += 1;
            let rarity = card.rarity();
            stats.rarities[RARITIES.iter().position(|r| *r == rarity).unwrap_or(0)] += 1;
            if !is_land(card) {
                let value = card.mana_value() as usize;
                stats.curve[value.min(CURVE_MAX)] += 1;
            }
            for kind in CardType::all_of(card) {
                stats.types[kind.index()] += 1;
            }
            if is_creature(card) {
                stats.creatures += 1;
            } else {
                stats.non_creatures += 1;
            }
        }
        stats
    }
}

/// How cards sort by collector number: numbered ones by their number
/// (`7` before `10`, then `10a`), unnumbered ones last, ties by name.
pub fn collector_key(card: &Card) -> (u32, String, String) {
    let number = card.collector_number.as_deref().unwrap_or("").trim();
    let digits: String = number.chars().take_while(char::is_ascii_digit).collect();
    let value = digits.parse::<u32>().unwrap_or(u32::MAX);
    (value, number.to_string(), card.name.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(name: &str, cost: &str, types: &str) -> Card {
        let mut card = Card::named(name);
        card.mana_cost = (!cost.is_empty()).then(|| cost.into());
        card.type_line = Some(types.into());
        card
    }

    #[test]
    fn counts_a_set() {
        let cards = [
            card("Bolt", "{R}", "Instant"),
            card("Angel", "{3}{W}{W}", "Creature — Angel"),
            card("Niv", "{U}{U}{U}{R}{R}{R}", "Legendary Creature — Dragon"),
            card("Island", "", "Basic Land — Island"),
            card("Ring", "{1}", "Artifact"),
        ];
        let stats = SetStats::of(&cards);
        assert_eq!(stats.cards, 5);
        assert_eq!(stats.colors, [1, 0, 0, 1, 0, 1, 1, 1]);
        assert_eq!(stats.rarities, [5, 0, 0, 0, 0]);
        assert_eq!(stats.curve, [0, 2, 0, 0, 0, 1, 1, 0]);
        assert_eq!((stats.creatures, stats.non_creatures), (2, 3));
    }

    #[test]
    fn a_card_counts_once_per_type() {
        use CardType::*;
        let kinds = |types| CardType::all_of(&card("X", "", types));
        assert_eq!(kinds("Artifact Creature — Golem"), [Creature, Artifact]);
        assert_eq!(kinds("Artifact — Vehicle"), [Artifact]);
        assert_eq!(kinds("Artifact — Equipment"), [Artifact]);
        assert_eq!(kinds("Land Creature — Forest Dryad"), [Creature, Land]);
        assert_eq!(kinds("Artifact Land"), [Artifact, Land]);
        assert_eq!(kinds("Enchantment Creature — God"), [Creature, Enchantment]);
        assert_eq!(kinds("Legendary Planeswalker — Nissa"), [Planeswalker]);
        assert_eq!(kinds("Kindred Instant — Elf"), [Instant]);
        assert_eq!(kinds("Enchantment — Aura"), [Enchantment]);
        assert_eq!(kinds("Battle — Siege"), [Other]);
        assert_eq!(kinds(""), [Other]);
        // Subtypes don't count: a land named for an island isn't twice a land.
        assert_eq!(kinds("Creature - Island Land Spirit"), [Creature]);
        assert!(Artifact.is_of(&card("X", "", "Artifact Creature — Golem")));
        // A coloured artifact counts in its colour and as an artifact.
        let stats = SetStats::of(&[card("Red Golem", "{2}{R}", "Artifact Creature — Golem")]);
        assert_eq!(stats.colors[ColorGroup::Red.index()], 1);
        assert_eq!(stats.types[Artifact.index()], 1);
        assert_eq!(stats.types[Creature.index()], 1);
        assert!(is_basic_land(&card("Island", "", "Basic Land — Island")));
        assert!(!is_basic_land(&card("Ruins", "", "Land")));
    }

    #[test]
    fn sorts_by_collector_number() {
        let mut a = card("A", "", "");
        a.collector_number = Some("10".into());
        let mut b = card("B", "", "");
        b.collector_number = Some("9".into());
        let c = card("C", "", "");
        let mut cards = vec![a, c, b];
        cards.sort_by_key(collector_key);
        let names: Vec<_> = cards.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["B", "A", "C"]);
    }
}
