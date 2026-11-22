//! Rarity groupings the kinds share: the print-sheet runs
//! ([`rarity_bucket`]), the overview's order ([`rank`]) and the pool
//! kind's copies per rarity ([`PoolCounts`]).

use crate::card::{Card, Rarity};
use crate::stats::{self, ColorGroup};

pub use crate::stats::is_basic_land;

/// How many [`rarity_bucket`]s there are.
pub const RARITY_BUCKETS: usize = 5;

/// A card's print run in print-sheet order ([`super::sheets`]): 0 rares
/// and mythics (one sheet, as since Shards of Alara), 1 uncommons, 2
/// commons, 3 special, 4 basic lands.
pub fn rarity_bucket(card: &Card) -> u8 {
    if is_basic_land(card) {
        return 4;
    }
    match card.rarity() {
        Rarity::Mythic | Rarity::Rare => 0,
        Rarity::Uncommon => 1,
        Rarity::Common => 2,
        Rarity::Special => 3,
    }
}

/// Where a card goes in rarity order: rarity (mythic, rare, uncommon,
/// common, special, then basic lands), then colour (W, U, B, R, G,
/// multicolour, colourless, land). Ties go by name.
pub fn rank(card: &Card) -> (u8, u8) {
    let rarity = if is_basic_land(card) {
        5
    } else {
        match card.rarity() {
            Rarity::Mythic => 0,
            Rarity::Rare => 1,
            Rarity::Uncommon => 2,
            Rarity::Common => 3,
            Rarity::Special => 4,
        }
    };
    let color = if stats::is_land(card) {
        ColorGroup::ALL.len() as u8
    } else {
        ColorGroup::ALL.iter().position(|&g| g == ColorGroup::of(card)).unwrap_or(0) as u8
    };
    (rarity, color)
}

/// Copies of each card by rarity: the `[pool]` table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PoolCounts {
    pub mythic: u32,
    pub rare: u32,
    pub uncommon: u32,
    pub common: u32,
    /// Special and bonus cards.
    pub special: u32,
    /// Basic lands of any rarity: usually supplied apart from the pool.
    pub basic_land: u32,
}

impl Default for PoolCounts {
    fn default() -> Self {
        PoolCounts { mythic: 1, rare: 1, uncommon: 2, common: 6, special: 1, basic_land: 0 }
    }
}

impl PoolCounts {
    /// No copies of anything: a sheet of listed cards only.
    pub const NONE: PoolCounts = PoolCounts { mythic: 0, rare: 0, uncommon: 0, common: 0, special: 0, basic_land: 0 };

    pub const KEYS: [&'static str; 6] = ["mythic", "rare", "uncommon", "common", "special", "basic_land"];

    /// Copies of `card`.
    pub fn of(&self, card: &Card) -> u32 {
        if is_basic_land(card) {
            return self.basic_land;
        }
        match card.rarity() {
            Rarity::Mythic => self.mythic,
            Rarity::Rare => self.rare,
            Rarity::Uncommon => self.uncommon,
            Rarity::Common => self.common,
            Rarity::Special => self.special,
        }
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut u32> {
        Some(match key {
            "mythic" => &mut self.mythic,
            "rare" => &mut self.rare,
            "uncommon" => &mut self.uncommon,
            "common" => &mut self.common,
            "special" => &mut self.special,
            "basic_land" => &mut self.basic_land,
            _ => return None,
        })
    }

    pub fn get(mut self, key: &str) -> u32 {
        self.get_mut(key).map_or(0, |n| *n)
    }

    /// `2R · 1M`, `6C`: the rarities with copies (all of them `1R · 2U · 6C` style).
    pub fn label(&self) -> String {
        let parts: Vec<String> = [
            (self.mythic, "M"),
            (self.rare, "R"),
            (self.uncommon, "U"),
            (self.common, "C"),
            (self.special, "S"),
            (self.basic_land, "× basic lands"),
        ]
        .iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, key)| format!("{n}{key}"))
        .collect();
        if parts.is_empty() { "listed cards".into() } else { parts.join(" · ") }
    }

    /// Whether every rarity has the same copies (basic lands aside): `Some(n)`.
    pub fn uniform(&self) -> Option<u32> {
        let n = self.common;
        [self.mythic, self.rare, self.uncommon, self.special].iter().all(|m| *m == n).then_some(n)
    }
}
