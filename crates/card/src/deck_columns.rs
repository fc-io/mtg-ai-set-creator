//! What both deck builders' layouts share: a deck area as columns of
//! stacks, sorted by mana value or color or arranged by hand. Limited's
//! (`draft::layout`, a stack being a drafted copy) and a constructed
//! deck's (`decks::layout`, a stack being all of a card's copies) each
//! keep their own file format and rules on top of these.
use crate::{Card, stats};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::hash::Hash;

/// The most columns an area keeps; a longer layout's extra columns are
/// merged into its last.
pub const MAX_COLUMNS: usize = 16;

/// How an area's columns are laid out. Limited offers the first three.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sort {
    /// By mana value, 0 to 6+, then lands.
    #[default]
    Cost,
    /// White, blue, black, red, green, multicolor, colorless, then lands.
    Color,
    /// Arranged by hand in columns: the file keeps the columns.
    Custom,
    /// Arranged anywhere, no columns: the file keeps each stack's place.
    Free,
}

impl Sort {
    pub fn label(self) -> &'static str {
        match self {
            Sort::Cost => "Mana value",
            Sort::Color => "Color",
            Sort::Custom => "Columns",
            Sort::Free => "Free",
        }
    }

    /// The sort as a file writes it.
    pub fn key(self) -> &'static str {
        match self {
            Sort::Cost => "cost",
            Sort::Color => "color",
            Sort::Custom => "custom",
            Sort::Free => "free",
        }
    }

    pub fn from_key(key: &str) -> Option<Sort> {
        [Sort::Cost, Sort::Color, Sort::Custom, Sort::Free].into_iter().find(|sort| sort.key() == key)
    }
}

/// A stack of an area: a card's, or the added basic lands of one kind.
pub trait Stack: Clone + Eq + Hash {
    /// The kind of added basic (an index into `draft::deck::BASICS`), if
    /// the stack is one.
    fn basic(&self) -> Option<usize>;

    /// Whether it is a card with only a name, which has a column of its
    /// own, the last.
    fn name_only(&self) -> bool {
        false
    }
}

/// The column of the cards with only a name.
const NAME_ONLY: usize = 9;

/// Which column of a sort a card goes in: 0–6+ or by color (white 0 to
/// green 4, multicolor 5, colorless 6), lands 7, a card the pool doesn't
/// have 8.
pub fn group(card: Option<&Card>, sort: Sort) -> usize {
    let Some(card) = card else { return 8 };
    if stats::is_land(card) {
        return 7;
    }
    match sort {
        Sort::Color => match crate::mana::colors(&card.colour_costs())[..] {
            [] => 6,
            [color] => color as usize,
            _ => 5,
        },
        _ => card.mana_value().min(6) as usize,
    }
}

/// [`group`] of a stack, `card` its card: added basics are lands.
pub fn group_of<'c, S: Stack>(slot: &S, sort: Sort, card: impl Fn(&S) -> Option<&'c Card>) -> usize {
    match slot.basic() {
        Some(_) => 7,
        None if slot.name_only() => NAME_ONLY,
        None => group(card(slot), sort),
    }
}

/// A sorted column's heading, from its group ([`group`]): "2", "6+",
/// "White", "Multicolor", "Lands", "Not in the pool". A column arranged
/// by hand has none.
pub fn heading(sort: Sort, group: usize) -> Option<String> {
    Some(match (sort, group) {
        (Sort::Custom | Sort::Free, _) => return None,
        (_, NAME_ONLY) => "Only a name".into(),
        (_, 8) => "Not in the pool".into(),
        (_, 7) => "Lands".into(),
        (Sort::Cost, 6) => "6+".into(),
        (Sort::Cost, n) => n.to_string(),
        (Sort::Color, n) => {
            ["White", "Blue", "Black", "Red", "Green", "Multicolor", "Colorless"].get(n).copied()?.into()
        }
    })
}

/// `slots` in the sort's columns, empty ones left out. Within a column,
/// by color (by cost) or mana value (by color), then by `tie` (the name,
/// say); the added basics after the other lands, in their order.
pub fn sorted<'c, S: Stack, T: Ord>(
    mut slots: Vec<S>,
    sort: Sort,
    card: impl Fn(&S) -> Option<&'c Card>,
    tie: impl Fn(&S, Option<&Card>) -> T,
) -> Vec<Vec<S>> {
    let key = |slot: &S| -> (usize, bool, usize, Option<T>) {
        match slot.basic() {
            Some(index) => (7, true, index, None),
            None => {
                let card = card(slot);
                let other = match card {
                    Some(card) if sort == Sort::Color => card.mana_value().min(6) as usize,
                    card => group(card, Sort::Color),
                };
                let column = if slot.name_only() { NAME_ONLY } else { group(card, sort) };
                (column, false, other, Some(tie(slot, card)))
            }
        }
    };
    slots.sort_by_cached_key(key);
    let mut columns: Vec<Vec<S>> = Vec::new();
    let mut last = None;
    for slot in slots {
        let group = group_of(&slot, sort, &card);
        if last != Some(group) {
            columns.push(Vec::new());
            last = Some(group);
        }
        columns.last_mut().expect("a column was pushed").push(slot);
    }
    columns
}

/// Puts a stack an area arranged by hand doesn't show yet where it fits:
/// a land (`land`) with the lands (a new column at the end if none has
/// only lands), any other card in the last column with a spell.
pub fn place_new<S: Stack>(columns: &mut Vec<Vec<S>>, slot: S, land: impl Fn(&S) -> bool) {
    let land = |slot: &S| slot.basic().is_some() || land(slot);
    let column = if land(&slot) {
        let lands = columns
            .iter()
            .position(|col| col.iter().any(|s| s.basic().is_some()))
            .or_else(|| columns.iter().position(|col| !col.is_empty() && col.iter().all(land)));
        if lands.is_none() && columns.iter().any(|col| !col.is_empty()) && columns.len() < MAX_COLUMNS {
            columns.push(Vec::new());
            Some(columns.len() - 1)
        } else {
            lands
        }
    } else {
        columns.iter().rposition(|col| col.iter().any(|s| !land(s)))
    }
    .or_else(|| columns.iter().rposition(|col| !col.is_empty()));
    match column {
        Some(c) => columns[c].push(slot),
        None if columns.is_empty() => columns.push(vec![slot]),
        None => columns[0].push(slot),
    }
}

/// The column and position of `slot`.
pub fn find<S: PartialEq>(columns: &[Vec<S>], slot: &S) -> Option<(usize, usize)> {
    columns.iter().enumerate().find_map(|(c, col)| col.iter().position(|s| s == slot).map(|i| (c, i)))
}

/// Puts `slot` in column `column` (past the last: a new column, up to
/// [`MAX_COLUMNS`]) before position `index` (past the end: at the bottom).
pub fn insert_at<S>(columns: &mut Vec<Vec<S>>, slot: S, column: usize, index: usize) {
    let column = column.min(columns.len()).min(MAX_COLUMNS - 1);
    if column == columns.len() {
        columns.push(Vec::new());
    }
    let col = &mut columns[column];
    col.insert(index.min(col.len()), slot);
}

/// An area's columns as arranged, keeping only the stacks that `fits`,
/// each once across every call with the same `seen`; empty columns kept,
/// at most [`MAX_COLUMNS`] (the rest merged into the last).
pub fn kept<S: Stack>(columns: &[Vec<S>], fits: impl Fn(&S) -> bool, seen: &mut HashSet<S>) -> Vec<Vec<S>> {
    let mut columns: Vec<Vec<S>> = columns
        .iter()
        .map(|col| col.iter().filter(|slot| fits(slot) && seen.insert((*slot).clone())).cloned().collect())
        .collect();
    if columns.len() > MAX_COLUMNS {
        let extra: Vec<S> = columns.drain(MAX_COLUMNS..).flatten().collect();
        columns[MAX_COLUMNS - 1].extend(extra);
    }
    columns
}
