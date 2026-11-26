//! The colour × rarity skeleton for one card type: the set overview's
//! skeleton with a type picked, and "Fill skeleton gaps" for that type.
//!
//! The goals have no type per cell, only a goal per type
//! (`[targets.types]`) and a goal per cell (the skeleton). A cell's goal
//! for a type is the type's goal apportioned across the cells by their
//! skeleton goals, rounded so the cells add up to the type's goal
//! (largest remainders first, as [`crate::targets::split`]). Lands go only
//! to the Land row and every other type only to the other rows: a
//! creature is never a land and a land is always in the Land row, so
//! spreading a type over every cell would ask for cards that can't exist.

use crate::Card;
use crate::design::{Gap, Report, TARGET_RARITIES, group_name, rarity_name};
use crate::stats::{self, CardType, ColorGroup};
use crate::targets;

/// The Land row of the skeleton.
const LAND_ROW: usize = 7;

/// `kind`'s cards per `[colour][rarity]`, as [`ColorGroup::ALL`] ×
/// [`TARGET_RARITIES`]; basic lands left out, as in [`Report`]. A card
/// counts for every type it has ([`CardType::all_of`]): an artifact
/// creature is in both skeletons.
pub fn counts<'a>(cards: impl IntoIterator<Item = &'a Card>, kind: CardType) -> [[u32; 4]; 8] {
    let mut out = [[0; 4]; 8];
    for card in cards {
        if stats::is_basic_land(card) || !kind.is_of(card) {
            continue;
        }
        let Some(r) = TARGET_RARITIES.iter().position(|r| *r == card.rarity()) else { continue };
        out[ColorGroup::of(card).index()][r] += 1;
    }
    out
}

/// `type_goal` apportioned across the cells by `skeleton_targets`: lands
/// over the Land row, any other type over the other rows.
pub fn targets(skeleton_targets: &[[u32; 4]; 8], kind: CardType, type_goal: u32) -> [[u32; 4]; 8] {
    let rows = |g: usize| if kind == CardType::Land { g == LAND_ROW } else { g != LAND_ROW };
    let weights: Vec<f32> = (0..32)
        .map(|ix| {
            let (g, r) = (ix / 4, ix % 4);
            if rows(g) { skeleton_targets[g][r] as f32 } else { 0. }
        })
        .collect();
    let flat: [u32; 32] = targets::split(&weights, type_goal);
    let mut out = [[0; 4]; 8];
    for (ix, n) in flat.into_iter().enumerate() {
        out[ix / 4][ix % 4] = n;
    }
    out
}

/// The skeleton's cells for `kind` off their goal, biggest shortfall
/// first: `"Red common creature"`.
pub fn gaps(report: &Report, cards: &[&Card], kind: CardType) -> Vec<Gap> {
    let actual = counts(cards.iter().copied(), kind);
    let goal = targets(&report.skeleton_targets, kind, report.targets.types[kind.index()]);
    let mut gaps = Vec::new();
    for (g, group) in ColorGroup::ALL.iter().enumerate() {
        for (r, rarity) in TARGET_RARITIES.iter().enumerate() {
            if actual[g][r] != goal[g][r] {
                gaps.push(Gap {
                    what: format!("{} {} {}", group_name(*group), rarity_name(*rarity), kind.key()),
                    actual: actual[g][r] as i64,
                    target: goal[g][r] as i64,
                });
            }
        }
    }
    gaps.sort_by_key(|gap| std::cmp::Reverse(gap.missing()));
    gaps
}

#[cfg(test)]
#[path = "type_skeleton_tests.rs"]
mod tests;
