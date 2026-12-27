//! What both deck builders' layouts share: a deck area as columns of
//! cards, each copy an entry of its own, sorted by mana value or color or arranged by hand. Limited's
//! (`draft::layout`, a stack being a drafted copy) and a constructed
//! deck's (`decks::layout`, a stack being all of a card's copies) each
//! keep their own file format and rules on top of these.
use crate::{Card, stats};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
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

/// What an entry of an area's columns is a copy of: a card, or an added
/// basic land of one kind.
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

/// `columns` with `copies` of each slot, together.
pub fn each_copy<S: Stack>(columns: Vec<Vec<S>>, copies: impl Fn(&S) -> usize) -> Vec<Vec<S>> {
    let all = |col: Vec<S>| {
        col.into_iter()
            .flat_map(|slot| {
                let n = copies(&slot);
                std::iter::repeat_n(slot, n)
            })
            .collect()
    };
    columns.into_iter().map(all).collect()
}

/// Puts the `copies` of a card an area arranged by hand doesn't show yet
/// where they fit, together:
/// a land (`land`) with the lands (a new column at the end if none has
/// only lands), any other card in the last column with a spell.
pub fn place_new<S: Stack>(columns: &mut Vec<Vec<S>>, slot: S, copies: usize, land: impl Fn(&S) -> bool) {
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
    if columns.is_empty() {
        columns.push(Vec::new());
    }
    columns[column.unwrap_or(0)].extend(std::iter::repeat_n(slot, copies));
}

/// The column and position of `slot`'s first copy.
pub fn find<S: PartialEq>(columns: &[Vec<S>], slot: &S) -> Option<(usize, usize)> {
    find_copy(columns, slot, 0)
}

/// The column and position of copy `nth` of `slot` (0 the first, column by
/// column, top to bottom; past the last: the last).
pub fn find_copy<S: PartialEq>(columns: &[Vec<S>], slot: &S, nth: usize) -> Option<(usize, usize)> {
    let places = columns
        .iter()
        .enumerate()
        .flat_map(|(c, col)| col.iter().enumerate().filter(|(_, s)| *s == slot).map(move |(i, _)| (c, i)));
    places.take(nth.saturating_add(1)).last()
}

/// Moves the entry at `from` before position `index` of column `column`,
/// both as before the move ([`insert_at`]).
pub fn move_entry<S>(columns: &mut Vec<Vec<S>>, from: (usize, usize), column: usize, index: usize) {
    let slot = columns[from.0].remove(from.1);
    let index = if from.0 == column && from.1 < index { index - 1 } else { index };
    insert_at(columns, slot, column, index);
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

/// Takes `copies` (each a slot and which of its copies, as [`find_copy`]
/// counts them) out of `columns`; an emptied column stays.
pub fn take_copies<S: Stack>(columns: &mut [Vec<S>], copies: &HashSet<(S, usize)>) {
    let mut seen: HashMap<S, usize> = HashMap::new();
    for column in columns {
        column.retain(|slot| {
            let nth = seen.entry(slot.clone()).or_default();
            *nth += 1;
            !copies.contains(&(slot.clone(), *nth - 1))
        });
    }
}

/// Puts `slots` together in column `column` before position `index`, as
/// [`insert_at`] puts one; which copy of its slot each is then.
pub fn insert_run<S: Stack>(columns: &mut Vec<Vec<S>>, slots: &[S], column: usize, index: usize) -> Vec<(S, usize)> {
    let column = column.min(columns.len()).min(MAX_COLUMNS - 1);
    if column == columns.len() {
        columns.push(Vec::new());
    }
    let index = index.min(columns[column].len());
    columns[column].splice(index..index, slots.iter().cloned());
    let before = |i: usize| columns[..column].iter().flatten().chain(&columns[column][..i]);
    let run = index..index + slots.len();
    run.zip(slots).map(|(i, slot)| (slot.clone(), before(i).filter(|s| *s == slot).count())).collect()
}

/// An area's columns were `old` and are `new`, with copies more: which
/// copies of their slots those are now that were `staying`, then the new
/// ones. In a sorted area (not `custom`) a slot's copies lie together, the
/// new ones last.
pub fn follow<S: Stack>(old: &[Vec<S>], new: &[Vec<S>], custom: bool, staying: &[(S, usize)]) -> Vec<(S, usize)> {
    let mut had: HashMap<&S, usize> = HashMap::new();
    if !custom {
        old.iter().flatten().for_each(|slot| *had.entry(slot).or_default() += 1);
    }
    let (mut was, mut is): (HashMap<&S, usize>, HashMap<&S, usize>) = Default::default();
    let (mut kept, mut added) = (HashMap::new(), Vec::new());
    for (c, column) in new.iter().enumerate() {
        let mut left = old.get(c).filter(|_| custom).into_iter().flatten().peekable();
        for slot in column {
            let now = is.entry(slot).or_default();
            *now += 1;
            let known = match custom {
                true => left.next_if(|old| *old == slot).is_some(),
                false => *now <= had.get(slot).copied().unwrap_or(0),
            };
            if known {
                let before = was.entry(slot).or_default();
                *before += 1;
                kept.insert((slot, *before - 1), *now - 1);
            } else {
                added.push((slot.clone(), *now - 1));
            }
        }
    }
    let stay = staying.iter().filter_map(|(slot, nth)| Some((slot.clone(), *kept.get(&(slot, *nth))?)));
    stay.chain(added).collect()
}

/// An area's columns as arranged, each entry a copy: of a card there are
/// `held` copies of, the first `held` entries stay and the rest go, across
/// every call with the same `seen` (how many of each were kept); empty
/// columns kept, at most [`MAX_COLUMNS`] (the rest merged into the last).
pub fn kept<S: Stack>(columns: &[Vec<S>], held: impl Fn(&S) -> usize, seen: &mut HashMap<S, usize>) -> Vec<Vec<S>> {
    let mut keep = |slot: &S| {
        let held = held(slot);
        if held == 0 {
            return false;
        }
        let seen = seen.entry(slot.clone()).or_default();
        *seen += 1;
        *seen <= held
    };
    let mut columns: Vec<Vec<S>> =
        columns.iter().map(|col| col.iter().filter(|slot| keep(slot)).cloned().collect()).collect();
    if columns.len() > MAX_COLUMNS {
        let extra: Vec<S> = columns.drain(MAX_COLUMNS..).flatten().collect();
        columns[MAX_COLUMNS - 1].extend(extra);
    }
    columns
}

/// The runs of `columns`: each card's copies side by side in a column, as
/// the slot, its column, its first position and how many.
fn runs<S: Stack>(columns: &[Vec<S>]) -> Vec<(&S, usize, usize, usize)> {
    let mut runs: Vec<(&S, usize, usize, usize)> = Vec::new();
    for (c, col) in columns.iter().enumerate() {
        for (i, slot) in col.iter().enumerate() {
            match runs.last_mut() {
                Some((last, column, _, n)) if *column == c && *last == slot => *n += 1,
                _ => runs.push((slot, c, i, 1)),
            }
        }
    }
    runs
}

/// How many copies more than the `seen` ones of each card there are.
pub fn missing<S: Stack>(seen: &HashMap<S, usize>, held: impl Fn(&S) -> usize) -> HashMap<S, usize> {
    let missing = seen.iter().map(|(slot, &n)| (slot, held(slot).saturating_sub(n)));
    missing.filter(|(_, n)| *n > 0).map(|(slot, n)| (slot.clone(), n)).collect()
}

/// Copies the columns don't name yet, `missing` of each card, join its
/// others: under its largest pile (the first of several). An entry named
/// once stands for all copies that way, as files from before copies were
/// drawn apart have it. Linear in the entries.
pub fn join<S: Stack>(columns: Vec<Vec<S>>, missing: &HashMap<S, usize>) -> Vec<Vec<S>> {
    if missing.is_empty() {
        return columns;
    }
    let mut piles: HashMap<&S, (usize, usize, usize)> = HashMap::new();
    for (slot, column, start, n) in runs(&columns) {
        let pile = piles.entry(slot).or_insert((column, start + n - 1, n));
        if n > pile.2 {
            *pile = (column, start + n - 1, n);
        }
    }
    let ends: HashMap<(usize, usize), usize> =
        piles.into_iter().filter_map(|(slot, (column, end, _))| Some(((column, end), *missing.get(slot)?))).collect();
    let joined = |c: usize, col: Vec<S>| {
        let mut out = Vec::with_capacity(col.len());
        for (i, slot) in col.into_iter().enumerate() {
            let more = ends.get(&(c, i)).copied().unwrap_or(0);
            out.extend(std::iter::repeat_n(slot, more + 1));
        }
        out
    };
    columns.into_iter().enumerate().map(|(c, col)| joined(c, col)).collect()
}

/// The columns as a file keeps them: a card whose copies all lie together
/// is named once, one whose copies were split up once for each copy
/// ([`kept`] and [`join`] read both).
pub fn collapsed<S: Stack>(columns: &[Vec<S>]) -> Vec<Vec<S>> {
    let runs = runs(columns);
    let mut piles: HashMap<&S, usize> = HashMap::new();
    for (slot, ..) in &runs {
        *piles.entry(*slot).or_default() += 1;
    }
    let mut out: Vec<Vec<S>> = columns.iter().map(|_| Vec::new()).collect();
    for (slot, column, _, n) in &runs {
        let times = if piles[slot] == 1 { 1 } else { *n };
        out[*column].extend(std::iter::repeat_n((*slot).clone(), times));
    }
    out
}

/// The most copies an area draws one by one: more than any deck, but a
/// file may say 250 of each of 500 cards.
pub const MAX_DRAWN: usize = 400;

/// How many copies of one card an area with `counts` copies of its cards
/// draws at most: all, unless they are more than [`MAX_DRAWN`] together.
/// Every card shows at least once.
pub fn most_drawn(counts: impl Iterator<Item = usize> + Clone) -> usize {
    let drawn = |most: usize| counts.clone().map(|n| n.min(most)).sum::<usize>();
    let top = counts.clone().max().unwrap_or(0);
    if drawn(top) <= MAX_DRAWN {
        return usize::MAX;
    }
    (1..top).rev().find(|&most| drawn(most) <= MAX_DRAWN).unwrap_or(1)
}
