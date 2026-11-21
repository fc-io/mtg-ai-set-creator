//! The limited default: a pick order and print run shaped like a draft
//! pool. Every rare and mythic once, uncommons and commons several times
//! (the `[limited]` table's multipliers), best rarity first. Why these
//! numbers: `docs/pickorder.md`, "The limited default".
//!
//! ```toml
//! [limited]
//! mythic = 1
//! rare = 1
//! uncommon = 2
//! common = 6
//! special = 1
//! basic_land = 0
//! ```

use std::path::Path;

use toml_edit::{DocumentMut, Item};

use super::{Entry, MAX_COUNT, PickOrder, Warning, edit};
use crate::card::{Card, Rarity};
use crate::project;
use crate::stats::{self, ColorGroup};

/// Cards on a printed page (3 × 3).
pub const PAGE: u32 = 9;

/// Copies of each card by rarity, from the `[limited]` table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LimitedCounts {
    pub mythic: u32,
    pub rare: u32,
    pub uncommon: u32,
    pub common: u32,
    /// Special and bonus cards.
    pub special: u32,
    /// Basic lands of any rarity: usually supplied apart from the pool.
    pub basic_land: u32,
}

impl Default for LimitedCounts {
    fn default() -> Self {
        LimitedCounts { mythic: 1, rare: 1, uncommon: 2, common: 6, special: 1, basic_land: 0 }
    }
}

impl LimitedCounts {
    const KEYS: [&'static str; 6] = ["mythic", "rare", "uncommon", "common", "special", "basic_land"];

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

    /// The button's label: `1R · 2U · 6C` (mythics and specials are shown
    /// only when they differ from rares).
    pub fn label(&self) -> String {
        let mut label = String::new();
        if self.mythic != self.rare {
            label.push_str(&format!("{}M · ", self.mythic));
        }
        label.push_str(&format!("{}R · {}U · {}C", self.rare, self.uncommon, self.common));
        label
    }

    fn get_mut(&mut self, key: &str) -> Option<&mut u32> {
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

    fn get(mut self, key: &str) -> u32 {
        *self.get_mut(key).expect("a known key")
    }
}

/// `Basic Land — Island`, `Basic Snow Land — Forest`.
pub fn is_basic_land(card: &Card) -> bool {
    let types = card.type_line.as_deref().unwrap_or("").to_ascii_lowercase();
    stats::is_land(card) && types.split_whitespace().any(|word| word == "basic")
}

pub(super) fn parse_limited(item: Option<&Item>, warnings: &mut Vec<Warning>) -> LimitedCounts {
    let mut counts = LimitedCounts::default();
    let Some(table) = item.and_then(Item::as_table_like) else {
        return counts;
    };
    for (key, value) in table.iter() {
        let reason = match (counts.get_mut(key), value.as_integer()) {
            (None, _) => "unknown setting",
            (Some(count), Some(n)) if (0..=MAX_COUNT as i64).contains(&n) => {
                *count = n as u32;
                continue;
            }
            (Some(_), _) => "expected a number of copies from 0 to 999",
        };
        warnings.push(Warning::Limited { key: key.into(), reason: reason.into() });
    }
    counts
}

/// How many [`rarity_bucket`]s there are.
pub const RARITY_BUCKETS: usize = 5;

/// A card's print run in print-sheet order (`pickorder::sheets`): 0 rares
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

/// Where a card goes in the limited order: rarity (mythic, rare,
/// uncommon, common, special, then basic lands), colour (W, U, B, R, G,
/// multicolour, colourless, land), then name.
fn rank(card: &Card) -> (u8, u8) {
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

/// The limited default for the set's cards (file names with their card,
/// `None` for a file that doesn't read): each card `counts.of` copies, in
/// [`rank`] order. Unreadable files go last with 0 copies.
pub fn limited_entries(cards: &[(String, Option<Card>)], counts: &LimitedCounts) -> Vec<Entry> {
    let mut readable: Vec<(&String, &Card)> =
        cards.iter().filter_map(|(name, card)| Some((name, card.as_ref()?))).collect();
    readable.sort_by(|(a_name, a), (b_name, b)| {
        rank(a)
            .cmp(&rank(b))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a_name.cmp(b_name))
    });
    let mut entries: Vec<Entry> =
        readable.into_iter().map(|(name, card)| Entry::new(name.clone(), counts.of(card))).collect();
    let mut unreadable: Vec<&String> =
        cards.iter().filter(|(_, card)| card.is_none()).map(|(name, _)| name).collect();
    unreadable.sort();
    entries.extend(unreadable.into_iter().map(|name| Entry::new(name.clone(), 0)));
    entries
}

/// The set's card files (by name, as [`super::card_names`]) with each
/// one's card, `None` where it doesn't read.
pub fn read_cards(root: &Path) -> Vec<(String, Option<Card>)> {
    super::card_names(root)
        .into_iter()
        .map(|name| {
            let path = root.join(project::CARDS_DIR).join(format!("{name}.toml"));
            let card = std::fs::read_to_string(path).ok().and_then(|text| Card::from_toml(&text).ok());
            (name, card)
        })
        .collect()
}

/// What the limited default comes to, for its confirmation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LimitedSummary {
    pub counts: LimitedCounts,
    /// The new list.
    pub entries: Vec<Entry>,
    /// Cards listed, and how many of them are printed (more than 0 copies).
    pub cards: usize,
    pub printed: usize,
    pub copies: u32,
    pub pages: u32,
    /// Empty slots on the last page.
    pub spare: u32,
}

impl LimitedSummary {
    pub fn new(counts: LimitedCounts, entries: Vec<Entry>) -> Self {
        let copies = entries.iter().map(|e| e.count).sum::<u32>();
        let pages = copies.div_ceil(PAGE);
        LimitedSummary {
            counts,
            cards: entries.len(),
            printed: entries.iter().filter(|e| e.count > 0).count(),
            copies,
            pages,
            spare: pages * PAGE - copies,
            entries,
        }
    }

    /// `10 cards (9 printed) · 23 copies · 3 pages (4 slots spare on the last)`.
    pub fn line(&self) -> String {
        let s = |n: u32| if n == 1 { "" } else { "s" };
        let mut line = format!(
            "{} card{} ({} printed) · {} {} · {} page{}",
            self.cards,
            s(self.cards as u32),
            self.printed,
            self.copies,
            if self.copies == 1 { "copy" } else { "copies" },
            self.pages,
            s(self.pages),
        );
        if self.spare > 0 {
            line.push_str(&format!(" ({} slot{} spare on the last)", self.spare, s(self.spare)));
        }
        line
    }
}

/// The limited default for a pick order file's text and the set's cards:
/// the multipliers from its `[limited]` table (or the defaults).
pub fn plan(text: &str, cards: &[(String, Option<Card>)]) -> Result<LimitedSummary, String> {
    let (order, _) = PickOrder::parse(text)?;
    Ok(LimitedSummary::new(order.limited, limited_entries(cards, &order.limited)))
}

/// `text` with its `cards` replaced by `entries`, comments kept for cards
/// that stay, and a `[limited]` table (with the multipliers in use) added
/// if it has none, so they can be changed.
pub fn apply(text: &str, summary: &LimitedSummary) -> Result<String, String> {
    let text = edit(text, |entries| *entries = summary.entries.clone())?;
    let mut doc: DocumentMut = text.parse().map_err(|err: toml_edit::TomlError| err.to_string())?;
    if doc.get("limited").is_some() {
        return Ok(text);
    }
    let mut out = doc.to_string();
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(&limited_table(&summary.counts));
    doc = out.parse().map_err(|err: toml_edit::TomlError| err.to_string())?;
    Ok(doc.to_string())
}

/// The `[limited]` table as written fresh.
pub(super) fn limited_table(counts: &LimitedCounts) -> String {
    let mut text = String::from(
        "\n# Copies per rarity for \"Limited default\" (docs/pickorder.md).\n[limited]\n",
    );
    for key in LimitedCounts::KEYS {
        text.push_str(&format!("{key} = {}\n", counts.get(key)));
    }
    text
}

#[cfg(test)]
#[path = "pickorder_limited_tests.rs"]
mod tests;
