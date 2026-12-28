//! The goal presets' cards, for the Creature and Mana cost overviews
//! ([`crate::compare`]): each real preset's `<key>.cards.csv`, written by
//! `script/presets-from-scryfall.py` beside its `.toml`, one row per card
//! counted in its `size` (numbers only: rarity, color group, types, mana
//! value, front mana cost, power and toughness). A split, adventure or
//! modal double-faced card's other faces follow its row as face rows,
//! `+` for the rarity, each with its own color group, types, mana value,
//! cost and power and toughness, for the overviews' type filter
//! ([`crate::compare`]); a file without them (older ones) reads as
//! before, every card its front.
//!
//! The hand-written default preset has no cards of its own: it is the
//! "typical set", every real preset's cards together, each preset
//! weighted so it counts as one set ([`weight`]), so its numbers are the
//! real presets' average.

use std::sync::OnceLock;

use crate::card::Rarity;
use crate::mana::ManaColor;
use crate::presets::{self, Preset};
use crate::stats::{CardType, ColorGroup};

/// A creature's power or toughness: a number, or `*`, `1+*`, X.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stat {
    Fixed(u32),
    Variable,
}

impl Stat {
    /// `"3"` is three; anything else not empty (`*`, `1+*`, `X`) varies.
    pub fn parse(text: &str) -> Option<Stat> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        Some(text.parse().map_or(Stat::Variable, Stat::Fixed))
    }

    pub fn fixed(self) -> Option<u32> {
        match self {
            Stat::Fixed(n) => Some(n),
            Stat::Variable => None,
        }
    }
}

/// One card of a preset.
#[derive(Clone, Debug, PartialEq)]
pub struct RefCard {
    pub rarity: Rarity,
    pub group: ColorGroup,
    /// In [`CardType::ALL`] order; `[Other]` for none.
    pub types: Vec<CardType>,
    pub mana_value: u32,
    /// The front face's mana cost: `{2}{W}{W}`, empty for none.
    pub cost: String,
    /// For a creature.
    pub power: Option<Stat>,
    pub toughness: Option<Stat>,
    /// The faces after the front that are cast or played from the hand
    /// (its face rows), each with the card's rarity and no faces.
    pub faces: Vec<RefCard>,
}

impl RefCard {
    /// Its colors ([`row_colors`]): its mana cost's, a split card's halves together (a
    /// split card is the one whose mana value is more than its front's).
    pub fn colors(&self) -> Vec<ManaColor> {
        let mut costs = self.cost.clone();
        if !self.faces.is_empty() && self.mana_value > crate::mana::mana_value(&self.cost) {
            self.faces.iter().for_each(|face| costs.push_str(&face.cost));
        }
        row_colors(&costs, self.group)
    }

    /// The types any face has, as the filter matches a card by any
    /// face's type line; in [`CardType::ALL`] order.
    pub fn all_types(&self) -> Vec<CardType> {
        let mut kinds: Vec<CardType> = CardType::ALL
            .into_iter()
            .filter(|kind| *kind != CardType::Other && self.faces.iter().chain([self]).any(|f| f.types.contains(kind)))
            .collect();
        if kinds.is_empty() {
            kinds.push(CardType::Other);
        }
        kinds
    }
}

/// The colors of a card known by its costs and color group: the costs';
/// when they give none, its group's one color (Ancestral Vision has no
/// cost and is blue).
pub fn row_colors(costs: &str, group: ColorGroup) -> Vec<ManaColor> {
    let colors = crate::mana::colors(costs);
    match group {
        _ if !colors.is_empty() => colors,
        ColorGroup::White => vec![ManaColor::White],
        ColorGroup::Blue => vec![ManaColor::Blue],
        ColorGroup::Black => vec![ManaColor::Black],
        ColorGroup::Red => vec![ManaColor::Red],
        ColorGroup::Green => vec![ManaColor::Green],
        ColorGroup::Multicolor | ColorGroup::Colorless | ColorGroup::Land => Vec::new(),
    }
}

/// The type letters of the CSV, in [`CardType::ALL`] order.
const TYPE_LETTERS: [(char, CardType); 7] = [
    ('C', CardType::Creature),
    ('I', CardType::Instant),
    ('S', CardType::Sorcery),
    ('E', CardType::Enchantment),
    ('A', CardType::Artifact),
    ('P', CardType::Planeswalker),
    ('L', CardType::Land),
];

/// Each real preset's id and its cards.
const FILES: [(&str, &str); 7] = [
    ("invasion", include_str!("../presets/inv.cards.csv")),
    ("mirrodin", include_str!("../presets/mrd.cards.csv")),
    ("ravnica", include_str!("../presets/rav.cards.csv")),
    ("time-spiral", include_str!("../presets/tsp.cards.csv")),
    ("zendikar", include_str!("../presets/zen.cards.csv")),
    ("rise-of-the-eldrazi", include_str!("../presets/roe.cards.csv")),
    ("bloomburrow", include_str!("../presets/blb.cards.csv")),
];

/// The rows of a `.cards.csv`, its comments and heading skipped; a face
/// row (`+`) goes to the card above it.
pub fn parse(text: &str) -> Result<Vec<RefCard>, String> {
    let rows = text.lines().filter(|line| !line.starts_with('#') && !line.trim().is_empty()).skip(1);
    let mut cards: Vec<RefCard> = Vec::new();
    for line in rows {
        let bad = || format!("bad row: {line}");
        if line.starts_with("+,") {
            let card = cards.last_mut().ok_or_else(bad)?;
            let face = parse_row(line, Some(card.rarity)).ok_or_else(bad)?;
            card.faces.push(face);
        } else {
            cards.push(parse_row(line, None).ok_or_else(bad)?);
        }
    }
    Ok(cards)
}

/// A card's row, or with `face_of` (the card's rarity) a face row.
fn parse_row(line: &str, face_of: Option<Rarity>) -> Option<RefCard> {
    let fields: Vec<&str> = line.split(',').collect();
    let [rarity, group, types, mana_value, cost, power, toughness] = fields.as_slice() else { return None };
    let rarity = match *rarity {
        "+" => face_of?,
        "c" => Rarity::Common,
        "u" => Rarity::Uncommon,
        "r" => Rarity::Rare,
        "m" => Rarity::Mythic,
        "s" => Rarity::Special,
        _ => return None,
    };
    let group = ColorGroup::ALL.into_iter().find(|g| g.letter() == *group)?;
    let mut kinds: Vec<CardType> =
        TYPE_LETTERS.iter().filter(|(letter, _)| types.contains(*letter)).map(|(_, kind)| *kind).collect();
    if kinds.is_empty() {
        kinds.push(CardType::Other);
    }
    Some(RefCard {
        rarity,
        group,
        types: kinds,
        mana_value: mana_value.parse().ok()?,
        cost: cost.to_string(),
        power: Stat::parse(power),
        toughness: Stat::parse(toughness),
        faces: Vec::new(),
    })
}

/// A real preset's cards; none for the default.
pub fn own_cards(id: &str) -> &'static [RefCard] {
    static ALL: OnceLock<Vec<(&'static str, Vec<RefCard>)>> = OnceLock::new();
    let all = ALL.get_or_init(|| {
        FILES.iter().map(|(id, text)| (*id, parse(text).expect("built-in preset cards parse"))).collect()
    });
    all.iter().find(|(key, _)| *key == id).map_or(&[], |(_, cards)| cards.as_slice())
}

/// Whether `preset` is the typical set: no cards of its own, so every
/// real preset's together.
pub fn is_typical(preset: &Preset) -> bool {
    own_cards(&preset.id).is_empty()
}

/// The cards the goals compare against, each with its weight: a real
/// preset's own cards at 1; for the default, every real preset's at
/// 1 / the number of real presets, so they add up to an average set.
pub fn cards(preset: &Preset) -> Vec<(&'static RefCard, f32)> {
    let own = own_cards(&preset.id);
    if !own.is_empty() {
        return own.iter().map(|card| (card, 1.)).collect();
    }
    let w = weight();
    FILES.iter().flat_map(|(id, _)| own_cards(id)).map(|card| (card, w)).collect()
}

/// A typical-set card's weight.
pub fn weight() -> f32 {
    1. / FILES.len() as f32
}

/// What the overviews call the goal set: `"Zendikar (ZEN)"`, or for the
/// default `"a typical set (the average of 7 real sets)"`.
pub fn goal_name(preset: &Preset) -> String {
    if is_typical(preset) {
        format!("a typical set (the average of {} real sets)", FILES.len())
    } else if preset.code.is_empty() {
        preset.name.clone()
    } else {
        format!("{} ({})", preset.name, preset.code)
    }
}

/// Every preset with cards of its own has a file here.
pub fn covers_every_real_preset() -> bool {
    presets::all().iter().skip(1).all(|p| !own_cards(&p.id).is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_costless_goal_card_has_its_groups_color() {
        let tsp = FILES.iter().find(|(id, _)| *id == "time-spiral").unwrap().1;
        let costless: Vec<RefCard> =
            parse(tsp).unwrap().into_iter().filter(|c| c.cost.is_empty() && c.group != ColorGroup::Land).collect();
        // Time Spiral's suspend cards, one of each color.
        let colors: Vec<Vec<ManaColor>> =
            costless.iter().filter(|c| !c.colors().is_empty()).map(|c| c.colors()).collect();
        use ManaColor::*;
        assert_eq!(colors, [vec![White], vec![Blue], vec![Black], vec![Red], vec![Green]]);
        for (card, colors) in costless.iter().filter(|c| !c.colors().is_empty()).zip(colors) {
            let sample = crate::compare::Sample::of_reference(card, 1.);
            assert_eq!(sample.colors(), colors);
            let letters = colors.iter().map(|c| c.letter()).collect();
            let filter = crate::filter::CardFilter { colors: letters, ..Default::default() };
            assert!(filter.matches_sample(&sample));
        }
    }

    #[test]
    fn every_real_preset_has_its_cards() {
        assert!(covers_every_real_preset());
        for preset in presets::all().iter().skip(1) {
            let cards = own_cards(&preset.id);
            assert_eq!(cards.len() as u32, preset.size, "{}", preset.id);
            let creatures = cards.iter().filter(|c| c.types.contains(&CardType::Creature)).count() as u32;
            assert_eq!(creatures, preset.types.creature, "{} creatures", preset.id);
            let lands = cards.iter().filter(|c| c.group == ColorGroup::Land).count() as u32;
            assert_eq!(lands, preset.colors.land, "{} lands", preset.id);
            let commons = cards.iter().filter(|c| c.rarity == Rarity::Common).count() as u32;
            assert_eq!(commons, preset.rarities.common, "{} commons", preset.id);
            // Every creature has a power and toughness.
            assert!(cards.iter().filter(|c| c.types.contains(&CardType::Creature)).all(|c| c.power.is_some()));
        }
    }

    #[test]
    fn parses_rows() {
        let cards = parse("# x\nrarity,color,types,mv,cost,power,toughness\nr,W,C,2,{W}{W},2,*\nc,L,L,0,,,\n").unwrap();
        assert_eq!(cards[0].power, Some(Stat::Fixed(2)));
        assert_eq!(cards[0].toughness, Some(Stat::Variable));
        assert_eq!((cards[1].group, cards[1].types.as_slice()), (ColorGroup::Land, &[CardType::Land][..]));
        assert!(parse("h\nq,W,C,2,,,\n").is_err());
        assert_eq!(Stat::parse("1+*"), Some(Stat::Variable));
        assert_eq!(Stat::parse(""), None);
    }

    #[test]
    fn parses_face_rows() {
        let text = "h\nr,R,C,3,{2}{R},4,3\n+,R,I,2,{1}{R},,\nu,M,I,4,{1}{R},,\n+,U,I,2,{1}{U},,\nc,G,C,1,{G},1,1\n";
        let cards = parse(text).unwrap();
        assert_eq!(cards.len(), 3);
        // An adventure card: the creature, then Stomp.
        let stomp = &cards[0].faces[0];
        assert_eq!(
            (stomp.rarity, stomp.types.as_slice(), stomp.mana_value),
            (Rarity::Rare, &[CardType::Instant][..], 2)
        );
        assert_eq!((stomp.cost.as_str(), stomp.power), ("{1}{R}", None));
        assert_eq!(cards[0].all_types(), [CardType::Creature, CardType::Instant]);
        assert_eq!((cards[1].faces[0].group, cards[2].faces.len()), (ColorGroup::Blue, 0));
        // A face row needs a card above it.
        assert!(parse("h\n+,R,I,2,{1}{R},,\n").is_err());
    }

    #[test]
    fn the_default_is_a_typical_set() {
        let default = presets::default_preset();
        assert!(is_typical(default));
        let cards = cards(default);
        let size: f32 = cards.iter().map(|(_, w)| w).sum();
        let average = presets::all().iter().skip(1).map(|p| p.size as f32).sum::<f32>() / 7.;
        assert!((size - average).abs() < 0.01, "{size} vs {average}");
        assert!(goal_name(default).starts_with("a typical set"));
        assert_eq!(goal_name(presets::find("zen").unwrap()), "Zendikar (ZEN)");
    }
}
