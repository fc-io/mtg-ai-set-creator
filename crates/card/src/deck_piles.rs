//! Where cards go that the program or the agent adds to a deck area, not a
//! person's own drag: many of a card in piles filled to [`PILE`] before the
//! next begins (20 Islands: 8, 8 and 4), beside the cards there are and never
//! between them. Both deck builders' layouts use it ([`crate::deck_columns`]):
//! columns arranged by hand ([`add`]), sorted ones ([`piled`]) and a
//! constructed deck's free sections ([`add_free`]).
//!
//! Only what is added is placed. Nothing there already moves, and a pile a
//! person made taller stays so.
use crate::deck_columns::{MAX_COLUMNS, Sort, Stack, group_of};
use crate::deck_free::CardSize;
use crate::deck_rows::{self, Cell, MAX_PER_ROW, MAX_ROWS, Spot, starts, wrapped};
use crate::draft::deck::BASICS;
use crate::{Card, stats};
use std::collections::HashMap;
use std::hash::Hash;

/// How many cards a pile is filled to.
pub const PILE: usize = 8;
/// So many of a card, or fewer, always lie together; but for basic lands,
/// which fill their piles.
pub const PLAYSET: usize = 4;

/// How large an area is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drawn {
    /// How many columns show side by side.
    pub columns: usize,
    /// How wide it is, in points at 100%.
    pub points: u32,
    /// How large its cards are; not known: as large as they get.
    pub card: Option<CardSize>,
}

/// Of an area not drawn yet: what fits in a small window.
impl Default for Drawn {
    fn default() -> Self {
        Drawn { columns: 6, points: 800, card: None }
    }
}

/// What a card is to its pile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Spell,
    /// A land that is no basic: these share piles.
    Land,
    /// Each basic land has piles of its own, in columns whichever printings
    /// they are of (a free area's piles are found by card): its place in WUBRG order, `None` for one of another name, whose
    /// piles are its card's.
    Basic(Option<usize>),
}

/// The [`Kind`] of a stack, `card` its card.
pub fn kind_of<S: Stack>(slot: &S, card: Option<&Card>) -> Kind {
    match (slot.basic(), card) {
        (Some(index), _) => Kind::Basic(Some(index % BASICS.len())),
        (None, Some(card)) if stats::is_basic_land(card) => {
            Kind::Basic(BASICS.iter().position(|name| *name == card.name))
        }
        (None, Some(card)) if stats::is_land(card) => Kind::Land,
        _ => Kind::Spell,
    }
}

/// Where the copies of an area are after [`add`]: which one of its card each
/// that was there is now, by which one it was, and the new ones.
#[derive(Clone, Debug, PartialEq)]
pub struct Added<S: Stack> {
    kept: HashMap<(S, usize), usize>,
    new: Vec<(S, usize)>,
    /// Where each column is now.
    pub columns: Vec<usize>,
}

impl<S: Stack> Added<S> {
    /// The copies that were `staying`, then the new ones.
    pub fn follow(&self, staying: &[(S, usize)]) -> Vec<(S, usize)> {
        let stay = staying.iter().filter_map(|copy| Some((copy.0.clone(), *self.kept.get(copy)?)));
        stay.chain(self.new.iter().cloned()).collect()
    }
}

/// A copy in a column, and which of its card it was; `None` for a new one.
#[derive(Clone)]
struct Entry<S>(S, Option<usize>);

/// Whether a column has more of a card than one pile.
pub fn splits<S: Eq + Hash>(column: &[S]) -> bool {
    counts(column.iter()).iter().any(|(_, n)| *n > PILE)
}

/// How many of each card, in their order.
fn counts<'s, S: Eq + Hash + 's>(slots: impl Iterator<Item = &'s S>) -> Vec<(&'s S, usize)> {
    let (mut out, mut at): (Vec<(&S, usize)>, HashMap<&S, usize>) = Default::default();
    for slot in slots {
        let i = *at.entry(slot).or_insert(out.len());
        match out.get_mut(i) {
            Some((_, n)) => *n += 1,
            None => out.push((slot, 1)),
        }
    }
    out
}

/// Takes what is over [`PILE`] of each card out of a column, the last ones.
pub fn cut<S: Stack>(column: &mut Vec<S>) {
    let mut seen: HashMap<S, usize> = HashMap::new();
    column.retain(|slot| {
        let n = seen.entry(slot.clone()).or_default();
        *n += 1;
        *n <= PILE
    });
}

/// Puts `adds`, cards and how many copies of each, into columns arranged by
/// hand, in this order:
///
/// - many of a card (more than [`PLAYSET`], or any basic lands) under its
///   piles with fewer than [`PILE`], the fullest first, then in new piles;
/// - a few of one under its others; a new one under the last spell, or, a
///   land that is no basic, under others of its kind if they are few.
///
/// The new piles go together ([`spot`]). `drawn`: how the area shows, if it
/// does. `held`: the columns that have something this version doesn't know.
pub fn add<S: Stack>(
    columns: &mut Vec<Vec<S>>,
    rows: &mut Option<Vec<usize>>,
    adds: &[(S, usize)],
    drawn: Option<Drawn>,
    kind: impl Fn(&S) -> Kind,
    held: impl Fn(usize) -> bool,
) -> Added<S> {
    let mut nth: HashMap<S, usize> = HashMap::new();
    let mut entries: Vec<Vec<Entry<S>>> = std::mem::take(columns)
        .into_iter()
        .map(|column| {
            let entry = |slot: S| {
                let n = nth.entry(slot.clone()).or_default();
                *n += 1;
                Entry(slot, Some(*n - 1))
            };
            column.into_iter().map(entry).collect()
        })
        .collect();
    let mut merged: Vec<(S, usize)> = Vec::new();
    for (slot, n) in adds.iter().filter(|(_, n)| *n > 0) {
        match merged.iter_mut().find(|(other, _)| other == slot) {
            Some((_, all)) => *all += n,
            None => merged.push((slot.clone(), *n)),
        }
    }
    // The new ones, and whether a few of several cards share it.
    let mut piles: Vec<(Vec<S>, bool)> = Vec::new();
    for (slot, n) in merged {
        let of = kind(&slot);
        // Its own cards; of a basic land, any printing's.
        let same = |other: &S| *other == slot || (matches!(of, Kind::Basic(Some(_))) && kind(other) == of);
        let many = matches!(of, Kind::Basic(_)) || nth.get(&slot).copied().unwrap_or(0) + n > PLAYSET;
        // Its piles: a column, how many of it are there, where the last is.
        let mut own: Vec<(usize, usize, usize)> = Vec::new();
        for (c, column) in entries.iter().enumerate() {
            let lies = || column.iter().enumerate().filter(|(_, entry)| same(&entry.0)).map(|(i, _)| i);
            if let Some(last) = lies().last() {
                own.push((c, lies().count(), last));
            }
        }
        own.sort_by_key(|&(c, n, _)| (std::cmp::Reverse(n), c));
        let new = |n: usize| std::iter::repeat_n(Entry(slot.clone(), None), n);
        if many {
            let mut left = n;
            for (column, n, last) in own.into_iter().filter(|(_, n, _)| *n < PILE) {
                let more = left.min(PILE - n);
                entries[column].splice(last + 1..last + 1, new(more));
                left -= more;
            }
            while left > 0 {
                let more = left.min(PILE);
                piles.push((vec![slot.clone(); more], false));
                left -= more;
            }
            continue;
        }
        if let Some(&(column, _, last)) = own.first() {
            entries[column].splice(last + 1..last + 1, new(n));
            continue;
        }
        let there = match of {
            Kind::Spell => entries.iter().rposition(|column| column.iter().any(|entry| kind(&entry.0) == of)),
            _ => entries.iter().rposition(|column| {
                !column.is_empty() && column.len() + n <= PILE && column.iter().all(|entry| kind(&entry.0) == of)
            }),
        };
        if let Some(column) = there {
            entries[column].extend(new(n));
            continue;
        }
        let shared = piles.iter_mut().find(|(pile, shared)| *shared && kind(&pile[0]) == of && pile.len() + n <= PILE);
        match shared {
            Some((pile, _)) => pile.extend(std::iter::repeat_n(slot, n)),
            None => piles.push((vec![slot; n], true)),
        }
    }
    let piles = piles.into_iter().map(|(pile, _)| pile).collect();
    let now = put(&mut entries, rows, piles, drawn, held);
    let mut seen: HashMap<&S, usize> = HashMap::new();
    let mut added = Added { kept: HashMap::new(), new: Vec::new(), columns: now };
    for Entry(slot, was) in entries.iter().flatten() {
        let n = seen.entry(slot).or_default();
        *n += 1;
        match was {
            Some(was) => drop(added.kept.insert((slot.clone(), *was), *n - 1)),
            None => added.new.push((slot.clone(), *n - 1)),
        }
    }
    *columns = entries.into_iter().map(|column| column.into_iter().map(|entry| entry.0).collect()).collect();
    added
}

/// Puts new piles in columns of their own; where each column there was is
/// now.
fn put<S: Stack>(
    entries: &mut Vec<Vec<Entry<S>>>,
    rows: &mut Option<Vec<usize>>,
    piles: Vec<Vec<S>>,
    drawn: Option<Drawn>,
    held: impl Fn(usize) -> bool,
) -> Vec<usize> {
    let mut now: Vec<usize> = (0..entries.len()).collect();
    let mut piles = piles.into_iter().map(|pile| pile.into_iter().map(|slot| Entry(slot, None)).collect::<Vec<_>>());
    if piles.len() == 0 {
        return now;
    }
    // Wrapped to a width not known, or with nothing there: after the last.
    let nothing = entries.iter().all(Vec::is_empty) && !(0..entries.len()).any(&held);
    if nothing {
        entries.clear();
        *rows = None;
    }
    if rows.is_none() && (drawn.is_none() || nothing) && entries.len() + piles.len() <= MAX_COLUMNS {
        entries.extend(piles);
        return now;
    }
    let per_row = drawn.unwrap_or_default().columns.clamp(1, MAX_PER_ROW);
    let rows_now = rows.get_or_insert_with(|| wrapped(entries.len(), drawn.map_or(MAX_COLUMNS, |_| per_row)));
    let across = match drawn {
        Some(_) => per_row,
        None => rows_now.iter().copied().fold(per_row, usize::max),
    };
    let taken = |c: usize| !entries[c].is_empty() || held(c);
    let taken: Vec<Vec<bool>> =
        starts(rows_now).zip(rows_now.iter()).map(|(start, n)| (start..start + n).map(taken).collect()).collect();
    let (mut row, mut column) = spot(&taken, piles.len(), across);
    let mut left = piles.len();
    while left > 0 && row < MAX_ROWS {
        for column in column..(column + left).min(across) {
            let Some(pile) = piles.next() else { break };
            let cell = Spot::Cell(Cell { row: row as i32, column: column as i32, index: 0, per_row });
            let (at, _, moved) = deck_rows::open(entries, rows, cell);
            now.iter_mut().for_each(|c| *c = moved.get(*c).copied().unwrap_or(*c));
            entries[at].extend(pile);
            left -= 1;
        }
        (row, column) = (row + 1, 0);
    }
    // More than an area has rows for.
    if let Some(last) = entries.last_mut() {
        last.extend(piles.flatten());
    }
    now
}

/// Where `n` new columns go, side by side: the row and the first one's
/// column. `rows` says which of each row's columns are taken; `across` show.
/// In the first row with room to the right of all its cards, or else to the
/// left of them; else in the row after the last. Never between cards.
fn spot(rows: &[Vec<bool>], n: usize, across: usize) -> (usize, usize) {
    let free = |row: &Vec<bool>| {
        // An empty row between others is left alone.
        let (first, last) = (row.iter().position(|&taken| taken)?, row.iter().rposition(|&taken| taken)?);
        if last + 1 + n <= across { Some(last + 1) } else { first.checked_sub(n) }
    };
    let there = rows.iter().enumerate().find_map(|(r, row)| Some((r, free(row)?)));
    there.unwrap_or_else(|| (rows.iter().rposition(|row| row.contains(&true)).map_or(0, |last| last + 1), 0))
}

/// A basic land's name, for its piles.
fn land_name<'c, S: Stack>(slot: &S, card: Option<&'c Card>) -> Option<&'c str> {
    let land = |card: &&Card| stats::is_basic_land(card);
    slot.basic().map(|i| BASICS[i % BASICS.len()]).or_else(|| card.filter(land).map(|card| card.name.as_str()))
}

/// A sorted area's `columns`, one to a group, every copy an entry: the
/// lands in piles of [`PILE`], a basic land's its own, a card's few copies
/// together; and of more than [`PILE`] of any other card piles of its own,
/// after the group's others.
pub fn piled<'c, S: Stack>(columns: Vec<Vec<S>>, sort: Sort, card: impl Fn(&S) -> Option<&'c Card>) -> Vec<Vec<S>> {
    let mut out = Vec::with_capacity(columns.len());
    for column in columns {
        let Some(first) = column.first() else { continue };
        if column.len() <= PILE && group_of(first, sort, &card) != 7 {
            out.push(column);
            continue;
        }
        if group_of(first, sort, &card) != 7 {
            let many: Vec<(S, usize)> =
                counts(column.iter()).into_iter().filter(|(_, n)| *n > PILE).map(|(s, n)| (s.clone(), n)).collect();
            let rest: Vec<S> = column.into_iter().filter(|slot| many.iter().all(|(own, _)| own != slot)).collect();
            out.extend(Some(rest).filter(|rest| !rest.is_empty()));
            for (slot, n) in many {
                out.extend((0..n).step_by(PILE).map(|from| vec![slot.clone(); PILE.min(n - from)]));
            }
            continue;
        }
        // One basic land after another, and each other land's copies.
        let same = |a: &S, b: &S| match (land_name(a, card(a)), land_name(b, card(b))) {
            (None, None) => a == b,
            (a, b) => a == b,
        };
        let mut open = false;
        for run in column.chunk_by(same) {
            let shares = land_name(&run[0], card(&run[0])).is_none() && run.len() <= PILE;
            match out.last_mut() {
                Some(pile) if shares && open && pile.len() + run.len() <= PILE => pile.extend(run.iter().cloned()),
                _ => out.extend(run.chunks(PILE).map(<[S]>::to_vec)),
            }
            open = shares;
        }
    }
    out
}

/// A free area's card, as large as one is ever drawn there, in points.
const CARD: (f32, f32) = (165., 231.);
/// Between its piles.
const GAP: f32 = 8.;
/// How far below a card the next one of its pile lies: its name's line shows.
pub const LINE: f32 = 24.;

/// A card's edges in a free area: left, top, right, bottom.
type Edges = (f32, f32, f32, f32);

fn edges(x: f32, y: f32) -> Edges {
    (x, y, x + CARD.0, y + CARD.1)
}

fn meet(a: Edges, b: Edges) -> bool {
    a.0 < b.2 && b.0 < a.2 && a.1 < b.3 && b.1 < a.3
}

/// The piles of `slot` in a free area: its copies one below another, each
/// showing a name's line at the most, as their places from the top.
pub fn free_piles<S: Stack>(places: &[(S, f32, f32)], slot: &S) -> Vec<Vec<usize>> {
    let mut own: Vec<usize> = (0..places.len()).filter(|&i| places[i].0 == *slot).collect();
    own.sort_by(|&a, &b| places[a].1.total_cmp(&places[b].1).then(places[a].2.total_cmp(&places[b].2)));
    let next = |&a: &usize, &b: &usize| {
        let (across, down) = (places[b].1 - places[a].1, places[b].2 - places[a].2);
        across.abs() < 0.5 && down > 0. && down < LINE + 0.5
    };
    own.chunk_by(next).map(<[usize]>::to_vec).collect()
}

/// One more of each of `copies` (as the nth of `slot`) in a free area, at the
/// bottom of its pile. The new places go last; which copies they are, or
/// `None`, and nothing done, if one of `copies` isn't there.
pub fn double_free<S: Stack>(places: &mut Vec<(S, f32, f32)>, slot: &S, copies: &[usize]) -> Option<Vec<usize>> {
    let own: Vec<usize> = (0..places.len()).filter(|&i| places[i].0 == *slot).collect();
    let picked: Vec<usize> = copies.iter().map(|&nth| own.get(nth).copied()).collect::<Option<_>>()?;
    let mut new = 0;
    for pile in free_piles(places, slot) {
        let n = pile.iter().filter(|i| picked.contains(i)).count();
        let Some(&last) = pile.last() else { continue };
        let (x, y) = (places[last].1, places[last].2);
        places.extend((1..=n).map(|i| (slot.clone(), x, y + LINE * i as f32)));
        new += n;
    }
    Some((own.len()..own.len() + new).collect())
}

/// Puts `adds` in a free area, as [`add`] does in columns: under a card's
/// piles with room, where no other card lies, or in piles of their own to the
/// right of the cards, to the left of them, or below them all. The new places
/// go last.
pub fn add_free<S: Stack>(
    places: &mut Vec<(S, f32, f32)>,
    adds: &[(S, usize)],
    drawn: Option<Drawn>,
    kind: impl Fn(&S) -> Kind,
) {
    let mut piles: Vec<(S, usize)> = Vec::new();
    for (slot, n) in adds.iter().filter(|(_, n)| *n > 0) {
        let of = kind(slot);
        let mut own = free_piles(places, slot);
        let all: usize = own.iter().map(Vec::len).sum();
        own.sort_by_key(|pile| std::cmp::Reverse(pile.len()));
        let many = matches!(of, Kind::Basic(_)) || all + n > PLAYSET;
        let mut left = *n;
        for pile in &own {
            let room = if many { PILE.saturating_sub(pile.len()) } else { left };
            let Some(&last) = pile.last() else { continue };
            let (_, x, y) = places[last];
            let there: Vec<usize> = (0..places.len()).filter(|i| !pile.contains(i)).collect();
            for i in 1..=room.min(left) {
                let at = (x, y + i as f32 * LINE);
                // Not over a card the pile doesn't lie on already.
                let lies = |&&o: &&usize| {
                    let other = edges(places[o].1, places[o].2);
                    meet(edges(at.0, at.1), other) && !meet(edges(x, y), other)
                };
                if many && there.iter().any(|o| lies(&o)) {
                    break;
                }
                places.push((slot.clone(), at.0, at.1));
                left -= 1;
            }
        }
        while left > 0 {
            let more = if many { left.min(PILE) } else { left };
            piles.push((slot.clone(), more));
            left -= more;
        }
    }
    if piles.is_empty() {
        return;
    }
    let step = CARD.0 + GAP;
    let points = drawn.unwrap_or_default().points as f32;
    let height = |n: usize| (n.max(1) - 1) as f32 * LINE + CARD.1;
    let mut lying: Vec<Edges> = places.iter().map(|(_, x, y)| edges(*x, *y)).collect();
    lying.sort_by(|a, b| a.1.total_cmp(&b.1));
    // The cards in rows: those beside each other.
    let mut bands: Vec<Edges> = Vec::new();
    for card in &lying {
        match bands.last_mut() {
            Some(band) if card.1 < band.3 => {
                *band = (band.0.min(card.0), band.1, band.2.max(card.2), band.3.max(card.3));
            }
            _ => bands.push(*card),
        }
    }
    let wide = piles.len() as f32 * step;
    let clear = |x: f32, y: f32| {
        let mut at = piles.iter().enumerate().map(|(i, (_, n))| {
            let x = x + i as f32 * step;
            (x, y, x + CARD.0, y + height(*n))
        });
        at.all(|pile| lying.iter().all(|card| !meet(pile, *card)))
    };
    let beside = bands.iter().find_map(|band| {
        let (right, left) = ((band.2 + GAP).max(0.), band.0 - wide);
        let fits = right + wide - GAP <= points;
        let right = Some((right, band.1)).filter(|&(x, y)| fits && clear(x, y));
        right.or(Some((left, band.1)).filter(|&(x, y)| x >= 0. && clear(x, y)))
    });
    let below = bands.last().map_or(0., |_| bands.iter().map(|band| band.3).fold(f32::MIN, f32::max) + GAP);
    let (left, mut top) = beside.unwrap_or((0., below));
    let per_row = match beside {
        Some(_) => piles.len(),
        None => ((points + GAP) / step).floor().max(1.) as usize,
    };
    for row in piles.chunks(per_row) {
        for (i, (slot, n)) in row.iter().enumerate() {
            let x = left + i as f32 * step;
            places.extend((0..*n).map(|down| (slot.clone(), x, top + down as f32 * LINE)));
        }
        top += row.iter().map(|(_, n)| height(*n)).fold(0., f32::max) + GAP;
    }
}

#[cfg(test)]
#[path = "deck_piles_tests.rs"]
mod tests;
