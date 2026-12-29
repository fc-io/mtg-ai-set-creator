//! Between a deck area's columns and cards placed anywhere: where the cards
//! of columns are drawn ([`Grid`]), so that they stay there when the area
//! becomes free, and the columns and rows that keep the placement of cards
//! lying about as well as columns can ([`snap`]). Cards of columns that
//! nobody moved come back as the same columns and rows, empty ones too.
use crate::deck_rows::{MAX_PER_ROW, MAX_ROWS, starts};
use serde::{Deserialize, Serialize};

/// Between columns, and between rows, in points.
pub const GAP: f32 = 8.;
/// The heading over a column, in points.
pub const HEADING: f32 = 24.;
/// Under a column's last card, in name lines.
pub const FOOT: f32 = 0.75;
/// A card's height to its width.
const HIGH: f32 = 1.4;
/// Cards overlapping by less than this share of their height don't lie on
/// each other: one put a little too high under another is under it.
const TOUCH: f32 = 0.1;

/// How large an area draws its cards, in hundredths of a point: how wide
/// and high, and how much of one shows above the next in its column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardSize {
    pub width: u32,
    pub height: u32,
    pub line: u32,
}

/// As large as one is ever drawn.
impl Default for CardSize {
    fn default() -> Self {
        CardSize { width: 16_500, height: 23_100, line: 2_400 }
    }
}

impl CardSize {
    pub fn new(width: f32, height: f32, line: f32) -> CardSize {
        let hundredths = |points: f32| (points.max(1.) * 100.).round() as u32;
        CardSize { width: hundredths(width), height: hundredths(height), line: hundredths(line) }
    }

    /// Of cards `width` wide, when nothing else is known.
    pub fn of_width(width: f32) -> CardSize {
        CardSize::new(width, width * HIGH, (width * 0.15).max(15.))
    }

    pub fn width(self) -> f32 {
        self.width as f32 / 100.
    }
}

/// Where an area draws its columns' cards, in points.
#[derive(Clone, Copy, Debug)]
pub struct Grid {
    width: f32,
    height: f32,
    line: f32,
}

impl From<CardSize> for Grid {
    fn from(size: CardSize) -> Self {
        let points = |n: u32| n.max(100) as f32 / 100.;
        Grid { width: points(size.width), height: points(size.height), line: points(size.line) }
    }
}

impl Grid {
    /// From a column to the next.
    pub fn step(&self) -> f32 {
        self.width + GAP
    }

    /// How high an empty row is: as one is with a card, so that a card
    /// dropped there moves nothing.
    fn empty(&self) -> f32 {
        HEADING + self.height + self.line * FOOT
    }

    /// From an empty row to the next.
    fn empty_row(&self) -> f32 {
        self.empty() + GAP
    }

    /// Where card `index` of a column that begins at `.0`, `.1` lies.
    pub fn card(&self, (x, y): (f32, f32), index: usize) -> (f32, f32) {
        (x, y + index as f32 * self.line)
    }

    /// Where each column's first card lies, `counts` being how many cards
    /// the columns have.
    pub fn places(&self, counts: &[usize], rows: &[usize]) -> Vec<(f32, f32)> {
        let (mut places, mut top) = (Vec::with_capacity(counts.len()), 0f32);
        for (start, n) in starts(rows).zip(rows) {
            let row = counts.iter().skip(start).take(*n);
            let mut high = self.empty();
            for (i, count) in row.enumerate() {
                places.push((i as f32 * self.step(), top + HEADING));
                let cards = count.saturating_sub(1) as f32 * self.line + self.height;
                high = high.max(HEADING + cards + self.line * FOOT);
            }
            top += high + GAP;
        }
        places
    }
}

/// Cards lying on each other, one below another.
struct Pile {
    /// Which cards, from the top.
    cards: Vec<usize>,
    /// The first one's left, and the last one's.
    first: f32,
    last: f32,
    top: f32,
    bottom: f32,
    /// The middle of its cards' lefts.
    x: f32,
}

/// The columns and rows that keep how the cards at `places`, drawn as `grid`
/// says, lie: cards lying on each other from the top down are a column, the
/// columns go in their order from left to right, and a column that begins
/// below the end of another is in a later row. Columns and rows as far apart
/// as if there were empty ones between them get those. Each column has the
/// indexes of its cards; every card is in one. At most [`MAX_PER_ROW`]
/// columns in a row and [`MAX_ROWS`] rows: empty ones go first, then the
/// last takes what is left.
pub fn snap(places: &[(f32, f32)], grid: Grid) -> (Vec<Vec<usize>>, Vec<usize>) {
    let mut rows = in_rows(piles(places, grid), grid);
    if rows.len() > MAX_ROWS {
        let rest: Vec<usize> = rows.drain(MAX_ROWS - 1..).flatten().flat_map(|pile| pile.cards).collect();
        rows.push(beside(places, rest, grid));
    }
    let columns = squeezed_columns(columns_of(&rows, grid), &mut rows, places);
    let down = squeezed(&rows_of(&rows, grid), MAX_ROWS);

    let (mut out, mut lengths) = (Vec::new(), Vec::new());
    for ((row, columns), down) in rows.into_iter().zip(columns).zip(down) {
        lengths.resize(down, 0);
        let start = out.len();
        for (pile, column) in row.into_iter().zip(columns) {
            out.resize(start + column, Vec::new());
            out.push(pile.cards);
        }
        lengths.push(out.len() - start);
    }
    (out, lengths)
}

/// The cards in reading order of a column: from the top, then the left; one
/// over another at the same place after it.
fn downward(places: &[(f32, f32)], cards: &mut [usize]) {
    cards.sort_by(|&a, &b| {
        let ((ax, ay), (bx, by)) = (places[a], places[b]);
        ay.total_cmp(&by).then(ax.total_cmp(&bx)).then(a.cmp(&b))
    });
}

fn piles(places: &[(f32, f32)], grid: Grid) -> Vec<Pile> {
    let mut order: Vec<usize> = (0..places.len()).collect();
    downward(places, &mut order);
    let mut piles: Vec<Pile> = Vec::new();
    for card in order {
        let (x, y) = places[card];
        // On the last card of the nearest pile, which may lean, but not as
        // far as to the next column.
        let on = |pile: &&mut Pile| {
            y < pile.bottom - grid.height * TOUCH
                && (x - pile.last).abs() < grid.width * 0.5
                && (x - pile.first).abs() < grid.width * 0.9
        };
        let near = |a: &&mut Pile, b: &&mut Pile| (x - a.last).abs().total_cmp(&(x - b.last).abs());
        match piles.iter_mut().filter(on).min_by(near) {
            Some(pile) => {
                pile.cards.push(card);
                (pile.last, pile.bottom) = (x, y + grid.height);
            }
            None => piles.push(Pile { cards: vec![card], first: x, last: x, top: y, bottom: y + grid.height, x }),
        }
    }
    for pile in &mut piles {
        pile.x = middle(places, &pile.cards);
    }
    piles
}

fn middle(places: &[(f32, f32)], cards: &[usize]) -> f32 {
    (cards.iter().map(|&card| f64::from(places[card].0)).sum::<f64>() / cards.len().max(1) as f64) as f32
}

/// The piles, from the top one down, in rows, each from left to right.
fn in_rows(piles: Vec<Pile>, grid: Grid) -> Vec<Vec<Pile>> {
    let mut rows: Vec<Vec<Pile>> = Vec::new();
    let mut end = f32::MIN;
    for pile in piles {
        // They come by their tops.
        if pile.top >= end - grid.height * TOUCH || rows.is_empty() {
            rows.push(Vec::new());
            end = f32::MAX;
        }
        end = end.min(pile.bottom);
        rows.last_mut().expect("a row was pushed").push(pile);
    }
    for row in &mut rows {
        row.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.top.total_cmp(&b.top)));
    }
    rows
}

/// `cards` as one row, those above each other in one column, however far
/// apart: what is left for the last row there may be.
fn beside(places: &[(f32, f32)], mut cards: Vec<usize>, grid: Grid) -> Vec<Pile> {
    cards.sort_by(|&a, &b| places[a].0.total_cmp(&places[b].0).then(a.cmp(&b)));
    let mut row: Vec<Vec<usize>> = Vec::new();
    for card in cards {
        match row.last_mut() {
            Some(column) if places[card].0 - places[column[0]].0 < grid.width * 0.5 => column.push(card),
            _ => row.push(vec![card]),
        }
    }
    let pile = |mut cards: Vec<usize>| {
        downward(places, &mut cards);
        let (top, bottom) = (places[cards[0]].1, places[cards[cards.len() - 1]].1 + grid.height);
        let x = middle(places, &cards);
        Pile { cards, first: x, last: x, top, bottom, x }
    };
    row.into_iter().map(pile).collect()
}

/// The column of each pile of each row, from the area's left edge, below 0
/// for one left of it. The row with the most piles says how far from each
/// other they are, so that columns wider apart than drawn ones aren't taken
/// for having empty ones between them; the piles of the others go under
/// its.
fn columns_of(rows: &[Vec<Pile>], grid: Grid) -> Vec<Vec<i64>> {
    let step = grid.step();
    let Some(most) = rows.iter().rev().max_by_key(|row| row.len()) else { return Vec::new() };
    let mut known: Vec<(f32, i64)> = Vec::with_capacity(most.len());
    for pile in most {
        let column = match known.last() {
            Some((x, column)) => column + (((pile.x - x) / step).round() as i64).max(1),
            None => (pile.x / step).round() as i64,
        };
        known.push((pile.x, column));
    }
    let at = |x: f32| -> f32 {
        let next = known.partition_point(|(known, _)| *known <= x);
        match (next.checked_sub(1).map(|i| known[i]), known.get(next)) {
            (Some((left, a)), Some(&(right, b))) => a as f32 + (x - left) / (right - left) * (b - a) as f32,
            (Some((near, column)), None) | (None, Some(&(near, column))) => column as f32 + (x - near) / step,
            (None, None) => 0.,
        }
    };
    let own = |row: &Vec<Pile>| {
        if std::ptr::eq(row, most) {
            return known.iter().map(|(_, column)| *column).collect();
        }
        let mut last = i64::MIN;
        let column = |pile: &Pile| {
            last = (at(pile.x).round() as i64).max(last.saturating_add(1));
            last
        };
        row.iter().map(column).collect()
    };
    rows.iter().map(own).collect()
}

/// `columns` from 0 on and within [`MAX_PER_ROW`], in line from row to row
/// as long as that holds them.
fn squeezed_columns(columns: Vec<Vec<i64>>, rows: &mut [Vec<Pile>], places: &[(f32, f32)]) -> Vec<Vec<usize>> {
    let mut used: Vec<i64> = columns.iter().flatten().copied().collect();
    used.sort_unstable();
    used.dedup();
    let left = used.first().copied().unwrap_or(0).min(0);
    used.iter_mut().for_each(|column| *column -= left);
    if used.len() <= MAX_PER_ROW {
        let now = squeezed(&used, MAX_PER_ROW);
        let at = |column: &i64| now[used.binary_search(&(column - left)).unwrap_or(0)];
        return columns.iter().map(|row| row.iter().map(at).collect()).collect();
    }
    let own = |row: &mut Vec<Pile>| {
        if row.len() > MAX_PER_ROW {
            let rest: Vec<usize> = row.drain(MAX_PER_ROW..).flat_map(|pile| pile.cards).collect();
            let last = &mut row[MAX_PER_ROW - 1].cards;
            last.extend(rest);
            downward(places, last);
        }
        (0..row.len()).collect()
    };
    rows.iter_mut().map(own).collect()
}

/// Which row each of `rows` is, with the empty ones there is room for
/// above and between them.
fn rows_of(rows: &[Vec<Pile>], grid: Grid) -> Vec<i64> {
    let empty = |room: f32| ((room / grid.empty_row()).round() as i64).max(0);
    // From a row's lowest card to the next one's first.
    let between = grid.line * FOOT + GAP + HEADING;
    let mut out = Vec::with_capacity(rows.len());
    let mut before: Option<(i64, f32)> = None;
    for row in rows {
        let top = row.iter().map(|pile| pile.top).fold(f32::MAX, f32::min);
        let at = match before {
            None => empty(top - HEADING),
            Some((row, bottom)) => row + 1 + empty(top - bottom - between),
        };
        before = Some((at, row.iter().map(|pile| pile.bottom).fold(f32::MIN, f32::max)));
        out.push(at);
    }
    out
}

/// `used`, places in ascending order, all below `most` (which is at least
/// as many): the widest gaps between them get smaller until they are.
fn squeezed(used: &[i64], most: usize) -> Vec<usize> {
    let gap = |i: usize| used[i] - if i == 0 { 0 } else { used[i - 1] + 1 };
    let gaps: Vec<i64> = (0..used.len()).map(gap).collect();
    let room = most.saturating_sub(used.len()) as i64;
    let mut cap = gaps.iter().copied().max().unwrap_or(0);
    while cap > 0 && gaps.iter().map(|gap| (*gap).min(cap)).sum::<i64>() > room {
        cap -= 1;
    }
    let mut next = 0;
    let place = |gap: &i64| {
        let at = next + (*gap).min(cap) as usize;
        next = at + 1;
        at
    };
    gaps.iter().map(place).collect()
}

#[cfg(test)]
#[path = "deck_free_tests.rs"]
mod tests;
