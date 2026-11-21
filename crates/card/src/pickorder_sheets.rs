//! The print order: the sequence the printed copies come in, shared by
//! the PDF (`print::Plan::slots`) and the Pick Order tab's Print preview,
//! so the two always agree.
//!
//! - [`PrintOrder::Pick`]: the pick order, each item `count` times in a row.
//! - [`PrintOrder::Sheets`]: modelled on how boosters were printed and
//!   collated (`docs/print-sheets.md`): one *print run* per rarity
//!   (rares with mythics, uncommons, commons, special, basic lands), in
//!   that order, each run laid out like a run off a real sheet: striped by
//!   colour so neighbours differ in colour, and every card's copies spread
//!   as far apart as the run allows, so the same card never sits next to
//!   itself and a stretch of a run (a pack's worth) holds no duplicates.
//!   Which colour and card come next is decided from a seed, so the same
//!   counts and seed give the same order, and a new seed a new one.
//!
//! Counts are kept exactly; nothing is padded.

use crate::card::Card;
use crate::stats::ColorGroup;

use super::limited::{RARITY_BUCKETS, rarity_bucket};

/// `[print] order`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrintOrder {
    /// The pick order, each item's copies together.
    #[default]
    Pick,
    /// Print runs per rarity, striped by colour, from `[print] seed`.
    Sheets,
}

impl PrintOrder {
    /// As written in the file: `pick`, `sheets`.
    pub fn key(self) -> &'static str {
        match self {
            PrintOrder::Pick => "pick",
            PrintOrder::Sheets => "sheets",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            PrintOrder::Pick => "Pick order",
            PrintOrder::Sheets => "Print sheets",
        }
    }

    pub fn parse(text: &str) -> Option<PrintOrder> {
        match text.trim().to_ascii_lowercase().as_str() {
            "pick" => Some(PrintOrder::Pick),
            "sheets" | "sheet" => Some(PrintOrder::Sheets),
            _ => None,
        }
    }
}

/// The largest seed the app writes; any non-negative integer is read.
pub const MAX_FRESH_SEED: u64 = 999_999;

/// A new seed, different each time (from the clock and std's random
/// hasher keys), small enough to read: 0 to [`MAX_FRESH_SEED`].
pub fn fresh_seed() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    hasher.write_u128(nanos);
    hasher.finish() % (MAX_FRESH_SEED + 1)
}

/// Each printed copy in print order, as the index of its item in `items`:
/// item `i` `items[i].0` times. An item without a card (no file, or one
/// that doesn't read) isn't printed, whatever its count.
pub fn sequence(items: &[(u32, Option<&Card>)], order: PrintOrder, seed: u64) -> Vec<usize> {
    let count = |&(count, card): &(u32, Option<&Card>)| if card.is_some() { count as usize } else { 0 };
    match order {
        PrintOrder::Pick => items
            .iter()
            .enumerate()
            .flat_map(|(ix, item)| std::iter::repeat_n(ix, count(item)))
            .collect(),
        PrintOrder::Sheets => {
            let mut runs: Vec<Vec<Copies>> = vec![Vec::new(); RARITY_BUCKETS];
            for (ix, item) in items.iter().enumerate() {
                let (copies, Some(card)) = (count(item), item.1) else { continue };
                if copies > 0 {
                    runs[rarity_bucket(card) as usize].push(Copies {
                        item: ix,
                        color: ColorGroup::of(card).index(),
                        left: copies,
                    });
                }
            }
            let mut rng = Rng::new(seed);
            runs.into_iter().flat_map(|run| stripe(run, &mut rng)).collect()
        }
    }
}

/// For each slot of a [`sequence`], which copy of its item it is (0 for
/// the first): copies cycle through a card's printed art versions
/// (`art_versions::art_for_copy`).
pub fn copy_numbers(slots: &[usize]) -> Vec<usize> {
    let mut seen = std::collections::HashMap::new();
    slots
        .iter()
        .map(|&item| {
            let copy = seen.entry(item).or_insert(0);
            *copy += 1;
            *copy - 1
        })
        .collect()
}

#[derive(Clone)]
struct Copies {
    item: usize,
    /// [`ColorGroup::index`].
    color: usize,
    left: usize,
}

/// One run: the copies in `run` ordered as a striped print run.
///
/// Each step picks a colour, then a card of it:
///
/// - a card or colour with more than half the copies left goes now, or
///   two of it would have to sit side by side later (this rule alone keeps
///   neighbours apart whenever that is possible at all);
/// - otherwise not the colour just printed (nor a colour whose only card
///   left is the card just printed), and not the one before it if another
///   is left; among those, one with about as many copies left as the most
///   (within a quarter), so no colour is left to clump at the end, chosen
///   by a seeded shuffle of the colours, reshuffled every eight cards;
/// - within the colour, the card printed longest ago (never printed first,
///   in a seeded shuffle), so a colour's cards take turns and copies of a
///   card are spread as far apart as the run allows.
///
/// A colour with more copies than all the others and one can't be kept
/// apart; it comes in stretches as short and even as can be.
fn stripe(mut run: Vec<Copies>, rng: &mut Rng) -> Vec<usize> {
    let total: usize = run.iter().map(|c| c.left).sum();
    // The seeded shuffle that breaks ties: by card, and by colour.
    rng.shuffle(&mut run);
    let mut color_rank = [0usize; ColorGroup::ALL.len()];
    let mut colors: Vec<usize> = (0..color_rank.len()).collect();
    rng.shuffle(&mut colors);
    for (rank, color) in colors.into_iter().enumerate() {
        color_rank[color] = rank;
    }
    // A colour with more copies than all the others and one can't be kept
    // apart; its stretches are then as short and as even as they can be.
    let mut by_color = [0usize; ColorGroup::ALL.len()];
    for copies in &run {
        by_color[copies.color] += copies.left;
    }
    let most = by_color.iter().copied().max().unwrap_or(0);
    let max_streak = most.div_ceil(total - most + 1).max(1);
    let mut last_used: Vec<Option<usize>> = vec![None; run.len()];
    let mut recent: Vec<usize> = Vec::new();
    let mut out = Vec::with_capacity(total);
    for position in 0..total {
        let mut left_by_color = [0usize; ColorGroup::ALL.len()];
        for copies in &run {
            left_by_color[copies.color] += copies.left;
        }
        let left = total - position;
        let streak = |c: usize| recent.iter().rev().take_while(|&&r| r == c).count();
        let before_last = recent.len().checked_sub(2).map(|ix| recent[ix]);
        // Skipping a colour (or card) with more than half the copies left
        // would put two of it side by side later.
        let urgent = |n: usize| 2 * n > left;
        let last_item = out.last().copied();
        // Whether the colour has a card other than the one just printed.
        let fresh = |c: usize| run.iter().any(|r| r.color == c && r.left > 0 && Some(r.item) != last_item);
        let streak_limit = |c: usize| if by_color[c] == most { max_streak } else { 1 };
        let urgent_card = (0..run.len())
            .find(|&ix| urgent(run[ix].left) && Some(run[ix].item) != last_item);
        let color = match urgent_card {
            Some(ix) => run[ix].color,
            None => {
                let have: Vec<usize> = (0..left_by_color.len()).filter(|&c| left_by_color[c] > 0).collect();
                let allowed: Vec<usize> =
                    have.iter().copied().filter(|&c| fresh(c) && streak(c) < streak_limit(c)).collect();
                let allowed = if allowed.is_empty() { have } else { allowed };
                match allowed.iter().copied().find(|&c| urgent(left_by_color[c])) {
                    Some(c) => c,
                    None => {
                        // Not the colour before last either, if there's another.
                        let spaced: Vec<usize> = allowed.iter().copied().filter(|&c| Some(c) != before_last).collect();
                        let choices = if spaced.is_empty() { allowed } else { spaced };
                        // Any colour with about as many left as the most;
                        // the seed decides which.
                        let most_left = choices.iter().map(|&c| left_by_color[c]).max().expect("a colour");
                        let slack = (most_left / 4).max(1);
                        choices
                            .into_iter()
                            .filter(|&c| left_by_color[c] + slack >= most_left)
                            .min_by_key(|&c| color_rank[c])
                            .expect("a colour")
                    }
                }
            }
        };
        // Within it, the card printed longest ago; then the one with the
        // most copies left; then the shuffle's order.
        let pick = urgent_card.unwrap_or_else(|| {
            (0..run.len())
                .filter(|&ix| run[ix].color == color && run[ix].left > 0)
                .max_by_key(|&ix| {
                    let since = last_used[ix].map_or(usize::MAX, |at| position - at);
                    (since, run[ix].left, std::cmp::Reverse(ix))
                })
                .expect("a card of that colour")
        });
        run[pick].left -= 1;
        last_used[pick] = Some(position);
        recent.push(run[pick].color);
        out.push(run[pick].item);
        // The order rotates between colours tied on copies left, so that
        // the stripes don't repeat one fixed colour pattern.
        if position % (ColorGroup::ALL.len()) == ColorGroup::ALL.len() - 1 {
            let mut colors: Vec<usize> = (0..color_rank.len()).collect();
            rng.shuffle(&mut colors);
            for (rank, color) in colors.into_iter().enumerate() {
                color_rank[color] = rank;
            }
        }
    }
    out
}

/// SplitMix64: small, seedable and the same on every platform, which is
/// all the order needs (no crate for it).
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed ^ 0x5DEE_CE66_D1CE_4E5B)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            items.swap(i, self.below(i + 1));
        }
    }
}

#[cfg(test)]
#[path = "pickorder_sheets_tests.rs"]
mod tests;
