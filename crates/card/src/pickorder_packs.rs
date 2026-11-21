//! Play Booster packs: `[print] order = "packs"` prints `packs` packs of
//! 14 playable cards each, generated from the listed cards by the Play
//! Booster's slots, instead of each card `count` times. Counts are
//! ignored: every listed card that reads (tokens left out) is in the pool.
//! Why these slots and odds: `docs/pickorder.md`, "Play Booster packs".
//!
//! A pack, in print order: 1 rare or mythic, 3 uncommons, 6 commons, 1
//! common or special guest, 1 basic land, a wildcard and a foil wildcard
//! (any rarity). No card twice in a pack; a slot whose rarity has no card
//! left takes the nearest rarity that has. The same cards, count and seed
//! give the same packs.

use crate::card::{Card, Rarity};
use crate::faces::CardLayout;
use crate::stats;

use super::limited::is_basic_land;
use super::sheets::Rng;

/// Packs printed when `[print] packs` isn't set: 8 players × 3 packs.
pub const DEFAULT_PACKS: u32 = 24;
pub const MAX_PACKS: u32 = 999;

/// What a slot of a pack holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    RareOrMythic,
    Uncommon,
    Common,
    /// A common, or in 1.5% of packs a special-rarity card (a special
    /// guest) when the set has any. We have no List: otherwise a common.
    CommonOrGuest,
    /// A basic land; without basics a common land, else a common.
    Land,
    Wildcard,
    /// A wildcard that would be foil; printed like any other card.
    FoilWildcard,
}

/// A pack's slots in print order: 14 playable cards (the token or ad
/// slot is skipped).
pub const SLOTS: [Slot; 14] = [
    Slot::RareOrMythic,
    Slot::Uncommon,
    Slot::Uncommon,
    Slot::Uncommon,
    Slot::Common,
    Slot::Common,
    Slot::Common,
    Slot::Common,
    Slot::Common,
    Slot::Common,
    Slot::CommonOrGuest,
    Slot::Land,
    Slot::Wildcard,
    Slot::FoilWildcard,
];

pub const PACK_SIZE: usize = SLOTS.len();

/// In 1,000 packs, how many have a special guest in place of the 7th
/// common (1.5%, Wizards since Bloomburrow).
const GUEST_PER_MILLE: usize = 15;

/// A wildcard's rarity, out of 24: common 8 (33%), uncommon 13 (54%),
/// rare or mythic 3 (12.5%). Approximate; see the docs for the sources.
const WILDCARD_COMMON: usize = 8;
const WILDCARD_UNCOMMON: usize = 13;
const WILDCARD_OUT_OF: usize = 24;

/// One card of a pack: the item printed and the slot it fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pick {
    pub item: usize,
    pub slot: Slot,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pool {
    Mythic,
    Rare,
    Uncommon,
    Common,
    Special,
}

/// The order a slot falls back through when its own rarity has nothing
/// left: commons first (the most of), then up.
const FALLBACK: [Pool; 5] = [Pool::Common, Pool::Uncommon, Pool::Rare, Pool::Mythic, Pool::Special];

struct Pools {
    mythic: Vec<usize>,
    rare: Vec<usize>,
    uncommon: Vec<usize>,
    common: Vec<usize>,
    special: Vec<usize>,
    basic: Vec<usize>,
    /// Non-basic common lands, for the land slot of a set without basics.
    common_land: Vec<usize>,
}

impl Pools {
    fn of(items: &[(u32, Option<&Card>)]) -> Pools {
        let mut pools = Pools {
            mythic: Vec::new(),
            rare: Vec::new(),
            uncommon: Vec::new(),
            common: Vec::new(),
            special: Vec::new(),
            basic: Vec::new(),
            common_land: Vec::new(),
        };
        for (ix, (_, card)) in items.iter().enumerate() {
            let Some(card) = card else { continue };
            if card.card_layout() == CardLayout::Token {
                continue;
            }
            if is_basic_land(card) {
                pools.basic.push(ix);
                continue;
            }
            match card.rarity() {
                Rarity::Mythic => pools.mythic.push(ix),
                Rarity::Rare => pools.rare.push(ix),
                Rarity::Uncommon => pools.uncommon.push(ix),
                Rarity::Common => {
                    pools.common.push(ix);
                    if stats::is_land(card) {
                        pools.common_land.push(ix);
                    }
                }
                Rarity::Special => pools.special.push(ix),
            }
        }
        pools
    }

    fn get(&self, pool: Pool) -> &[usize] {
        match pool {
            Pool::Mythic => &self.mythic,
            Pool::Rare => &self.rare,
            Pool::Uncommon => &self.uncommon,
            Pool::Common => &self.common,
            Pool::Special => &self.special,
        }
    }

    fn is_empty(&self) -> bool {
        FALLBACK.iter().all(|&pool| self.get(pool).is_empty()) && self.basic.is_empty()
    }
}

/// `count` packs from `items` (each a count, ignored, and its card,
/// `None` for one that can't be printed), shuffled by `seed`: each pack
/// its cards as indices into `items`, in [`SLOTS`] order. A pool too
/// small for 14 different cards makes shorter packs; no cards, no packs.
pub fn packs(items: &[(u32, Option<&Card>)], count: u32, seed: u64) -> Vec<Vec<Pick>> {
    let pools = Pools::of(items);
    if pools.is_empty() {
        return Vec::new();
    }
    let mut rng = Rng::new(seed);
    (0..count).map(|_| pack(&pools, &mut rng)).collect()
}

/// The packs' cards one after another, as [`super::sheets::sequence`]
/// gives them.
pub fn sequence(items: &[(u32, Option<&Card>)], count: u32, seed: u64) -> Vec<usize> {
    packs(items, count, seed).into_iter().flatten().map(|pick| pick.item).collect()
}

/// The order slots are filled in: the land first, so a set without basics
/// keeps its common land for the land slot (other slots fall back to
/// commons when their rarity runs out).
const FILL: [usize; PACK_SIZE] = [11, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 13];

fn pack(pools: &Pools, rng: &mut Rng) -> Vec<Pick> {
    let mut used: Vec<usize> = Vec::with_capacity(PACK_SIZE);
    let mut filled: [Option<usize>; PACK_SIZE] = [None; PACK_SIZE];
    for ix in FILL {
        let slot = SLOTS[ix];
        let item = match slot {
            Slot::RareOrMythic => {
                let first = rare_or_mythic(pools, rng);
                take(pools, first, &used, rng)
            }
            Slot::Uncommon => take(pools, Pool::Uncommon, &used, rng),
            Slot::Common => take(pools, Pool::Common, &used, rng),
            Slot::CommonOrGuest => {
                let guest = !pools.special.is_empty() && rng.below(1000) < GUEST_PER_MILLE;
                take(pools, if guest { Pool::Special } else { Pool::Common }, &used, rng)
            }
            Slot::Land => pick_from(&pools.basic, &used, rng)
                .or_else(|| pick_from(&pools.common_land, &used, rng))
                .or_else(|| take(pools, Pool::Common, &used, rng)),
            Slot::Wildcard | Slot::FoilWildcard => {
                let roll = rng.below(WILDCARD_OUT_OF);
                let first = if roll < WILDCARD_COMMON {
                    Pool::Common
                } else if roll < WILDCARD_COMMON + WILDCARD_UNCOMMON {
                    Pool::Uncommon
                } else {
                    rare_or_mythic(pools, rng)
                };
                take(pools, first, &used, rng)
            }
        };
        if let Some(item) = item {
            used.push(item);
            filled[ix] = Some(item);
        }
    }
    filled.iter().zip(SLOTS).filter_map(|(item, slot)| Some(Pick { item: (*item)?, slot })).collect()
}

/// Rare or mythic for one rare slot: as on a rare sheet with two of each
/// rare to one of each mythic, a mythic M ÷ (2R + M) of the time (1 in 7
/// for 60 rares and 20 mythics).
fn rare_or_mythic(pools: &Pools, rng: &mut Rng) -> Pool {
    let (rares, mythics) = (pools.rare.len(), pools.mythic.len());
    if mythics == 0 {
        return Pool::Rare;
    }
    if rares == 0 {
        return Pool::Mythic;
    }
    if rng.below(2 * rares + mythics) < mythics { Pool::Mythic } else { Pool::Rare }
}

/// A card from `first`, or from the nearest pool with one not yet in the
/// pack: a rare slot falls back to mythics (and back), then all through
/// [`FALLBACK`].
fn take(pools: &Pools, first: Pool, used: &[usize], rng: &mut Rng) -> Option<usize> {
    let partner = match first {
        Pool::Rare => Some(Pool::Mythic),
        Pool::Mythic => Some(Pool::Rare),
        _ => None,
    };
    std::iter::once(first).chain(partner).chain(FALLBACK).find_map(|pool| pick_from(pools.get(pool), used, rng))
}

/// One of `pool` not in `used`, chosen by the seed.
fn pick_from(pool: &[usize], used: &[usize], rng: &mut Rng) -> Option<usize> {
    let left: Vec<usize> = pool.iter().copied().filter(|item| !used.contains(item)).collect();
    if left.is_empty() { None } else { Some(left[rng.below(left.len())]) }
}

#[cfg(test)]
#[path = "pickorder_packs_tests.rs"]
mod tests;
