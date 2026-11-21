//! A set's numbers, for the set overview: colours, rarities, the mana
//! curve, card types and creature count, and the order cards are numbered
//! in.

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

/// A card's one type for the type goals: the first of land, creature,
/// planeswalker, instant, sorcery, enchantment and artifact it has (an
/// artifact creature is a creature, an artifact land a land); anything
/// else, such as a battle, is `Other`.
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

    pub fn of(card: &Card) -> CardType {
        let types = types(card);
        [
            ("land", CardType::Land),
            ("creature", CardType::Creature),
            ("planeswalker", CardType::Planeswalker),
            ("instant", CardType::Instant),
            ("sorcery", CardType::Sorcery),
            ("enchantment", CardType::Enchantment),
            ("artifact", CardType::Artifact),
        ]
        .into_iter()
        .find(|(word, _)| types.contains(word))
        .map_or(CardType::Other, |(_, kind)| kind)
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
    /// Cards per [`CardType::ALL`], by the front face's type line (one type
    /// per card: an adventure is a creature, an MDFC with a land back a
    /// spell).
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
            stats.types[CardType::of(card).index()] += 1;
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

/// Where a card goes when a set is numbered: white, blue, black, red,
/// green, multicolor, colourless non-artifacts, artifacts, then lands.
fn numbering_group(card: &Card) -> u8 {
    if is_land(card) {
        return 8;
    }
    match ColorGroup::of(card) {
        ColorGroup::Colorless if types(card).contains("artifact") => 7,
        group => group.index() as u8,
    }
}

/// The new collector numbers for `cards`, in their order: numbered from
/// 001 by colour group (as [`numbering_group`]), then by name.
pub fn assign_collector_numbers(cards: &[Card]) -> Vec<String> {
    let mut order: Vec<usize> = (0..cards.len()).collect();
    order.sort_by_key(|&ix| (numbering_group(&cards[ix]), cards[ix].name.to_lowercase()));
    let width = cards.len().to_string().len().max(3);
    let mut numbers = vec![String::new(); cards.len()];
    for (n, ix) in order.into_iter().enumerate() {
        numbers[ix] = format!("{:0width$}", n + 1);
    }
    numbers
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
    fn one_type_per_card() {
        let kind = |types| CardType::of(&card("X", "", types));
        assert_eq!(kind("Artifact Creature — Golem"), CardType::Creature);
        assert_eq!(kind("Artifact Land"), CardType::Land);
        assert_eq!(kind("Legendary Planeswalker — Nissa"), CardType::Planeswalker);
        assert_eq!(kind("Kindred Instant — Elf"), CardType::Instant);
        assert_eq!(kind("Enchantment — Aura"), CardType::Enchantment);
        assert_eq!(kind("Battle — Siege"), CardType::Other);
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

    #[test]
    fn numbers_in_color_order() {
        let cards = [
            card("Island", "", "Basic Land — Island"),
            card("Ring", "{1}", "Artifact"),
            card("Bolt", "{R}", "Instant"),
            card("Eldrazi", "{7}", "Creature — Eldrazi"),
            card("Angel", "{3}{W}", "Creature — Angel"),
            card("Charm", "{W}{U}", "Instant"),
        ];
        assert_eq!(assign_collector_numbers(&cards), ["006", "005", "002", "004", "001", "003"]);
    }
}
