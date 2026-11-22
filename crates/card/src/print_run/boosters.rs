//! Boosters: each booster type's slots ([`slots_for`]), what each slot
//! takes ([`Slot::takes`]) and the odds of the slots whose rarity varies
//! ([`odds`]). Filling them from print runs is collation
//! ([`super::collate`]). Why these slots and odds: `docs/print-runs.md`.

use crate::card::{Card, Rarity};

use super::rarity::is_basic_land;
use super::{BoosterParams, Kind};

/// What a slot of a booster holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    /// A rare or mythic: whichever comes next on the rare sheet (two of
    /// each rare to one of each mythic make a mythic M ÷ (2R + M) of the time).
    RareOrMythic,
    Mythic,
    Uncommon,
    Common,
    /// A common, or in 1.5% of boosters a special-rarity card (a special
    /// guest) when its runs have any.
    CommonOrGuest,
    /// A special-rarity card (Time Spiral's timeshifted slot).
    Special,
    /// A basic land.
    Land,
    /// Any rarity: common 8/24, uncommon 13/24, rare or mythic 3/24.
    Wildcard,
    /// A wildcard marked foil (printed like any other card).
    FoilWildcard,
}

impl Slot {
    /// The slots' keys, as in `slots` and `[sources]`.
    pub const KEYS: [&'static str; 9] =
        ["rare", "mythic", "uncommon", "common", "guest", "special", "land", "wildcard", "foil"];

    /// As written in `slots` and `[sources]`: `rare`, `uncommon`, `common`, …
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

    /// `Rare`, `Common or guest`, … as the booster tab shows a slot.
    pub fn label(self) -> &'static str {
        match self {
            Slot::RareOrMythic => "Rare",
            Slot::Mythic => "Mythic",
            Slot::Uncommon => "Uncommon",
            Slot::Common => "Common",
            Slot::CommonOrGuest => "Guest",
            Slot::Special => "Special",
            Slot::Land => "Land",
            Slot::Wildcard => "Wildcard",
            Slot::FoilWildcard => "Foil",
        }
    }

    pub fn from_key(key: &str) -> Option<Slot> {
        Slot::parse_spec(key).ok().and_then(|slots| slots.first().copied())
    }

    /// Whether a slot's rarity varies from booster to booster: decided for
    /// the whole job by [`odds`], so the copies it takes are known ahead.
    pub fn varies(self) -> bool {
        matches!(self, Slot::CommonOrGuest | Slot::Wildcard | Slot::FoilWildcard)
    }

    /// The classes of card a slot of fixed rarity takes (for one that
    /// varies, each class it can be: [`odds`]).
    pub fn takes(self) -> &'static [Class] {
        match self {
            Slot::RareOrMythic => &[Class::Rare, Class::Mythic],
            Slot::Mythic => &[Class::Mythic],
            Slot::Uncommon => &[Class::Uncommon],
            Slot::Common => &[Class::Common],
            Slot::Special => &[Class::Special],
            Slot::Land => &[Class::Basic],
            Slot::CommonOrGuest => &[Class::Common, Class::Special],
            Slot::Wildcard | Slot::FoilWildcard => &[Class::Common, Class::Uncommon, Class::Rare, Class::Mythic],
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
/// when given). With `foil_one_in`, the boosters that get a foil have
/// their last common slot replaced by [`Slot::FoilWildcard`] ([`super::collate`]).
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

/// The distinct slots of `slots`, in first-seen order, with how many of
/// each a booster has.
pub fn slot_counts(slots: &[Slot]) -> Vec<(Slot, usize)> {
    let mut counts: Vec<(Slot, usize)> = Vec::new();
    for &slot in slots {
        match counts.iter_mut().find(|(s, _)| *s == slot) {
            Some((_, n)) => *n += 1,
            None => counts.push((slot, 1)),
        }
    }
    counts
}

/// What a card is to collation: a rarity, or a basic land.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Class {
    Mythic,
    Rare,
    Uncommon,
    Common,
    Special,
    Basic,
}

impl Class {
    pub fn of(card: &Card) -> Class {
        if is_basic_land(card) {
            return Class::Basic;
        }
        match card.rarity() {
            Rarity::Mythic => Class::Mythic,
            Rarity::Rare => Class::Rare,
            Rarity::Uncommon => Class::Uncommon,
            Rarity::Common => Class::Common,
            Rarity::Special => Class::Special,
        }
    }

    /// `rares`, `commons`, … for "12 commons unused".
    pub fn plural(self) -> &'static str {
        match self {
            Class::Mythic => "mythics",
            Class::Rare => "rares",
            Class::Uncommon => "uncommons",
            Class::Common => "commons",
            Class::Special => "special cards",
            Class::Basic => "basic lands",
        }
    }
}

/// What a varying slot can be: the classes, and the share of boosters each
/// gets, out of [`ODDS_OUT_OF`]. `Rare` stands for rare or mythic.
pub fn odds(slot: Slot) -> &'static [(Class, u32)] {
    match slot {
        Slot::CommonOrGuest => &[(Class::Special, GUEST_PER_MILLE), (Class::Common, 1000 - GUEST_PER_MILLE)],
        Slot::Wildcard | Slot::FoilWildcard => &[
            (Class::Common, WILDCARD_COMMON * 1000 / WILDCARD_OUT_OF),
            (Class::Uncommon, WILDCARD_UNCOMMON * 1000 / WILDCARD_OUT_OF),
            (Class::Rare, 1000 - (WILDCARD_COMMON + WILDCARD_UNCOMMON) * 1000 / WILDCARD_OUT_OF),
        ],
        _ => &[],
    }
}

/// [`odds`] are out of this.
pub const ODDS_OUT_OF: u32 = 1000;
/// In 1,000 boosters, how many have a special guest (1.5%, since Bloomburrow).
const GUEST_PER_MILLE: u32 = 15;
/// A wildcard's rarity, out of 24: common 8, uncommon 13, rare or mythic 3.
const WILDCARD_COMMON: u32 = 8;
const WILDCARD_UNCOMMON: u32 = 13;
const WILDCARD_OUT_OF: u32 = 24;

/// How many of `n` go to each share of `shares` (out of `out_of`),
/// rounded so they add up to `n` (largest remainder; ties to the first).
pub fn apportion(n: u32, shares: &[u32]) -> Vec<u32> {
    let total: u64 = shares.iter().map(|&s| s as u64).sum();
    if total == 0 {
        return vec![0; shares.len()];
    }
    let exact: Vec<u64> = shares.iter().map(|&s| n as u64 * s as u64).collect();
    let mut out: Vec<u32> = exact.iter().map(|e| (e / total) as u32).collect();
    let mut left = n - out.iter().sum::<u32>();
    let mut order: Vec<usize> = (0..shares.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(exact[i] % total));
    for i in order {
        if left == 0 {
            break;
        }
        if shares[i] > 0 {
            out[i] += 1;
            left -= 1;
        }
    }
    out
}
