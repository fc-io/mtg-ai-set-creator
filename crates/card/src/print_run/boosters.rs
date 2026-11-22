//! Boosters: each booster kind's slots ([`slots_for`]) and filling them
//! from the set's cards ([`booster`]). Why these slots and odds:
//! `docs/print-runs.md`, "Generation".
//!
//! No card twice in a booster; a slot whose rarity has nothing left
//! takes the nearest rarity that has. Slots are filled land first (so a
//! set without basics keeps a common land for the land slot), then in
//! order, and print in order: rare first, land and wildcards last.

use crate::card::{Card, Rarity};
use crate::faces::CardLayout;
use crate::stats;

use super::rarity::is_basic_land;
use super::sheets::Rng;
use super::{BoosterParams, Kind, Mythics};

/// What a slot of a booster holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    /// A rare, or a mythic M ÷ (2R + M) of the time (classic boosters
    /// draw mythics as rares, or not at all: [`Mythics`]).
    RareOrMythic,
    Mythic,
    Uncommon,
    Common,
    /// A common, or in 1.5% of boosters a special-rarity card (a special
    /// guest) when the set has any.
    CommonOrGuest,
    /// A special-rarity card (Time Spiral's timeshifted slot).
    Special,
    /// A basic land; without basics a common land, else a common.
    Land,
    /// Any rarity: common 8/24, uncommon 13/24, rare or mythic 3/24.
    Wildcard,
    /// A wildcard marked foil (printed like any other card).
    FoilWildcard,
}

impl Slot {
    /// As written in `slots`: `rare`, `uncommon`, `common`, …
    pub fn key(self) -> &'static str {
        match self {
            Slot::RareOrMythic => "rare",
            Slot::Mythic => "mythic",
            Slot::Uncommon => "uncommon",
            Slot::Common => "common",
            Slot::CommonOrGuest => "guest",
            Slot::Special => "special",
            Slot::Land => "land",
            Slot::Wildcard => "wildcard",
            Slot::FoilWildcard => "foil",
        }
    }

    /// Reads one `slots` entry: `<slot>[ <n>]`, `common 10`.
    pub fn parse_spec(text: &str) -> Result<Vec<Slot>, String> {
        let mut words = text.split_whitespace();
        let name = words.next().ok_or("an empty slot")?;
        let n = match words.next() {
            Some(n) => {
                n.parse::<usize>().ok().filter(|n| (1..=30).contains(n)).ok_or(format!("\"{text}\": bad count"))?
            }
            None => 1,
        };
        let slot = match name {
            "rare" => Slot::RareOrMythic,
            "mythic" => Slot::Mythic,
            "uncommon" => Slot::Uncommon,
            "common" => Slot::Common,
            "guest" => Slot::CommonOrGuest,
            "special" | "timeshifted" => Slot::Special,
            "land" => Slot::Land,
            "wildcard" => Slot::Wildcard,
            "foil" => Slot::FoilWildcard,
            _ => {
                return Err(format!(
                    "\"{name}\": expected rare, mythic, uncommon, common, guest, special, land, wildcard or foil"
                ));
            }
        };
        Ok(vec![slot; n])
    }
}

const fn repeat<const N: usize>(slot: Slot) -> [Slot; N] {
    [slot; N]
}

/// The Play Booster: 14 playable cards (the token or ad slot is skipped).
pub fn play_booster() -> Vec<Slot> {
    let mut slots = vec![Slot::RareOrMythic];
    slots.extend(repeat::<3>(Slot::Uncommon));
    slots.extend(repeat::<6>(Slot::Common));
    slots.extend([Slot::CommonOrGuest, Slot::Land, Slot::Wildcard, Slot::FoilWildcard]);
    slots
}

/// The Draft Booster (2009–2023): 1 R/M, 3 U, 10 C, 1 basic land.
pub fn draft_booster() -> Vec<Slot> {
    let mut slots = vec![Slot::RareOrMythic];
    slots.extend(repeat::<3>(Slot::Uncommon));
    slots.extend(repeat::<10>(Slot::Common));
    slots.push(Slot::Land);
    slots
}

/// The classic booster (1993–2008): 1 R, 3 U, 11 C; with `special_slot`
/// Time Spiral's 1 R, 1 timeshifted, 3 U, 10 C.
pub fn classic_booster(special_slot: bool) -> Vec<Slot> {
    let mut slots = vec![Slot::RareOrMythic];
    if special_slot {
        slots.push(Slot::Special);
    }
    slots.extend(repeat::<3>(Slot::Uncommon));
    slots.extend(std::iter::repeat_n(Slot::Common, if special_slot { 10 } else { 11 }));
    slots
}

/// The slots of a booster of `kind` with `params` (its `slots` override
/// when given).
pub fn slots_for(kind: Kind, params: &BoosterParams) -> Vec<Slot> {
    if !params.slots.is_empty() {
        return params.slots.clone();
    }
    match kind {
        Kind::DraftBooster => draft_booster(),
        Kind::ClassicBooster => classic_booster(params.special_slot),
        _ => play_booster(),
    }
}

/// In 1,000 boosters, how many have a special guest (1.5%, since Bloomburrow).
const GUEST_PER_MILLE: usize = 15;
/// A wildcard's rarity, out of 24: common 8, uncommon 13, rare or mythic 3.
const WILDCARD_COMMON: usize = 8;
const WILDCARD_UNCOMMON: usize = 13;
const WILDCARD_OUT_OF: usize = 24;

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

/// The cards a booster draws from, by rarity, as indices into the set's
/// cards.
pub struct Pools {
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
    /// `cards` sorted into rarities; `None` entries (excluded) and tokens
    /// left out; classic boosters' mythics as rares or out.
    pub fn of(cards: &[Option<&Card>], kind: Kind, mythics: Mythics) -> Pools {
        let mut pools = Pools {
            mythic: Vec::new(),
            rare: Vec::new(),
            uncommon: Vec::new(),
            common: Vec::new(),
            special: Vec::new(),
            basic: Vec::new(),
            common_land: Vec::new(),
        };
        let classic = kind == Kind::ClassicBooster;
        for (ix, card) in cards.iter().enumerate() {
            let Some(card) = card else { continue };
            if card.card_layout() == CardLayout::Token {
                continue;
            }
            if is_basic_land(card) {
                pools.basic.push(ix);
                continue;
            }
            match card.rarity() {
                Rarity::Mythic if classic && mythics == Mythics::Exclude => {}
                Rarity::Mythic if classic => pools.rare.push(ix),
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

    pub fn is_empty(&self) -> bool {
        FALLBACK.iter().all(|&pool| self.get(pool).is_empty()) && self.basic.is_empty()
    }

    /// The basic lands, for the extras.
    pub fn basics(&self) -> &[usize] {
        &self.basic
    }
}

/// One card of a booster: the card (an index into the set's cards) and
/// whether it is foil.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pick {
    pub card: usize,
    pub slot: Slot,
    pub foil: bool,
}

/// One booster with `slots`, in slot order. With `foil_one_in`, 1 booster
/// in that many has its last common replaced by a foil of any rarity.
pub fn booster(pools: &Pools, slots: &[Slot], foil_one_in: u32, rng: &mut Rng) -> Vec<Pick> {
    let mut slots = slots.to_vec();
    if foil_one_in > 0
        && rng.below(foil_one_in as usize) == 0
        && let Some(ix) = slots.iter().rposition(|s| *s == Slot::Common)
    {
        slots[ix] = Slot::FoilWildcard;
    }
    let mut order: Vec<usize> = (0..slots.len()).collect();
    order.sort_by_key(|&ix| slots[ix] != Slot::Land);
    let mut used: Vec<usize> = Vec::with_capacity(slots.len());
    let mut filled: Vec<Option<usize>> = vec![None; slots.len()];
    for ix in order {
        let card = match slots[ix] {
            Slot::RareOrMythic => {
                let first = rare_or_mythic(pools, rng);
                take(pools, first, &used, rng)
            }
            Slot::Mythic => take(pools, Pool::Mythic, &used, rng),
            Slot::Uncommon => take(pools, Pool::Uncommon, &used, rng),
            Slot::Common => take(pools, Pool::Common, &used, rng),
            Slot::Special => take(pools, Pool::Special, &used, rng),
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
        if let Some(card) = card {
            used.push(card);
            filled[ix] = Some(card);
        }
    }
    filled
        .iter()
        .zip(&slots)
        .filter_map(|(card, &slot)| Some(Pick { card: (*card)?, slot, foil: slot == Slot::FoilWildcard }))
        .collect()
}

/// Rare or mythic for one rare slot: as on a rare sheet with two of each
/// rare to one of each mythic, a mythic M ÷ (2R + M) of the time.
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
/// booster: a rare slot falls back to mythics (and back), then all
/// through [`FALLBACK`].
fn take(pools: &Pools, first: Pool, used: &[usize], rng: &mut Rng) -> Option<usize> {
    let partner = match first {
        Pool::Rare => Some(Pool::Mythic),
        Pool::Mythic => Some(Pool::Rare),
        _ => None,
    };
    std::iter::once(first).chain(partner).chain(FALLBACK).find_map(|pool| pick_from(pools.get(pool), used, rng))
}

/// One of `pool` not in `used`, chosen by the seed.
pub(super) fn pick_from(pool: &[usize], used: &[usize], rng: &mut Rng) -> Option<usize> {
    let left: Vec<usize> = pool.iter().copied().filter(|item| !used.contains(item)).collect();
    if left.is_empty() { None } else { Some(left[rng.below(left.len())]) }
}
