//! Where the deck builder shows each card: a deck file's `[layout]`
//! ([`DeckLayout`]), each area's sort and, when arranged by hand, its
//! columns; repaired against the deck's lists, which stay the truth for
//! what the deck holds and follow the layout's order.

use super::*;
use crate::deck_columns::{self, Stack};
pub use crate::deck_columns::{MAX_COLUMNS, Sort, Spread};
use crate::deck_free::Grid;
use crate::deck_piles::{self, Added, LINE};
pub use crate::deck_piles::{Drawn, PILE};
use crate::deck_rows::{self, Spot};

/// What a card of an area is: a copy of a card, by its pool key
/// ([`Line::key`]), or an added basic of one kind (an index into
/// [`BASICS`]). In a layout as shown ([`DeckFile::shown_layout`]) every
/// copy is an entry of its own, told from the others as the nth one:
/// column by column, top to bottom (in a free area, in its order).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    Card(String),
    Basic(usize),
}

impl Stack for Slot {
    fn basic(&self) -> Option<usize> {
        match self {
            Slot::Basic(index) => Some(*index),
            Slot::Card(_) => None,
        }
    }

    fn name_only(&self) -> bool {
        matches!(self, Slot::Card(key) if name_of(key).is_some())
    }
}

impl Slot {
    /// `"SWE:shock"`, or `{ basic = "Mountain" }`.
    fn to_value(&self) -> toml::Value {
        match self {
            Slot::Card(key) => toml::Value::String(key.clone()),
            Slot::Basic(index) => {
                let name = toml::Value::String(basic_name(*index).to_owned());
                toml::Value::Table(toml::Table::from_iter([("basic".to_owned(), name)]))
            }
        }
    }

    /// A slot as written; anything else (a number, a line with a count,
    /// an unknown land, a kind of a newer version) is `None`: it is kept
    /// where it was and never drawn ([`Area`]).
    fn from_value(value: &toml::Value) -> Option<Slot> {
        match value {
            toml::Value::String(key) => {
                let line = Line::parse(&format!("1 {key}")).ok()?;
                (line.key() == *key).then(|| Slot::Card(key.clone()))
            }
            toml::Value::Table(table) => {
                let name = table.get("basic")?.as_str()?.trim();
                BASICS.iter().position(|basic| basic.eq_ignore_ascii_case(name)).map(Slot::Basic)
            }
            _ => None,
        }
    }
}

/// One area's columns, left to right, each top to bottom.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Area {
    pub sort: Sort,
    /// Whether its cards lie in columns or anywhere.
    pub spread: Spread,
    /// What a custom area keeps; a sorted area's are laid out from its
    /// sort ([`DeckFile::shown_layout`]) and never written. A card named
    /// once stands for all its copies; one whose copies lie apart is named
    /// once for each ([`deck_columns::collapsed`]).
    pub columns: Vec<Vec<Slot>>,
    /// How many of the columns each row of a custom area has
    /// ([`crate::deck_rows`]); `None`, as in files from before rows, wraps
    /// them to the width they are drawn at.
    pub rows: Option<Vec<usize>>,
    /// Fields this version doesn't know are kept as they were.
    extra: toml::Table,
    /// A sort this version doesn't know (a newer one's), as written: the
    /// area shows as [`Sort::Custom`] with its columns, and the sort is
    /// written back until the area is sorted or arranged here.
    unknown_sort: Option<toml::Value>,
    /// Entries of the columns that aren't slots this version knows, each
    /// with its column and its place in it as written: never drawn, and
    /// written back in place until the area is sorted.
    unknown_slots: Vec<(usize, usize, toml::Value)>,
    /// Where each copy of a free area sits ([`Spread::Free`]), in points
    /// from the area's top left at 100% zoom, a later one over an earlier;
    /// repaired, and written, as columns are. A sorted one's are where its
    /// columns would be drawn ([`Area::lie`]), and never written.
    pub places: Vec<(Slot, f32, f32)>,
    /// How wide a free area arranged by hand draws its cards, in points, so
    /// that they lie to each other as they did when they were put there,
    /// whatever the window's width; `None`, as in files from before, goes by
    /// that.
    pub card_width: Option<f32>,
}

/// The farthest a card may be put, any way: left of and above the
/// beginning too.
const FREE_MAX: f32 = 20_000.;
/// How wide a free area's cards may be, in points: as a file may say.
const WIDTHS: (f32, f32) = (40., 400.);
/// The keys of a free area in a file.
const LAYOUT: &str = "layout";
const CARD_WIDTH: &str = "card_width";

impl Area {
    fn is_default(&self) -> bool {
        self.sort == Sort::Cost
            && self.spread == Spread::Columns
            && self.extra.is_empty()
            && self.unknown_sort.is_none()
    }

    /// Sorts the area by `sort` or (`Sort::Custom`) marks it arranged by
    /// hand here, in columns or anywhere: a sort or layout of a newer version
    /// is forgotten, and an area without columns of its own keeps neither
    /// entries it didn't know.
    fn set(&mut self, sort: Sort, spread: Spread) {
        (self.sort, self.spread) = (sort, spread);
        self.unknown_sort = None;
        self.extra.remove(LAYOUT);
        if !self.keeps_columns() {
            self.unknown_slots.clear();
            self.rows = None;
        }
        if !self.keeps_places() {
            self.card_width = None;
        }
    }

    /// Whether its cards lie anywhere, sorted or not.
    pub fn is_free(&self) -> bool {
        self.spread == Spread::Free
    }

    /// Arranged by hand in columns: the file has them.
    fn keeps_columns(&self) -> bool {
        self.sort == Sort::Custom && !self.is_free()
    }

    /// Arranged by hand anywhere: the file has each card's place.
    pub fn keeps_places(&self) -> bool {
        self.sort == Sort::Custom && self.is_free()
    }

    /// Lays the cards of a sorted free area out where its columns would be
    /// drawn in an area drawn as `drawn` says; any other area stays as it is.
    pub fn lie(&mut self, drawn: Option<Drawn>) {
        if self.is_free() && self.sort != Sort::Custom {
            self.places = self.places_of_columns(drawn);
        }
    }

    /// Makes `spot` a column there is ([`deck_rows::open`]): which, and the
    /// position in it.
    fn open(&mut self, spot: Spot) -> (usize, usize) {
        let (column, index, now) = deck_rows::open(&mut self.columns, &mut self.rows, spot);
        self.columns_moved(&now);
        (column, index)
    }

    /// Leaves out what is empty after a row's last card ([`deck_rows::trim`]).
    fn trim(&mut self) {
        let Some(rows) = &mut self.rows else { return };
        let unknown = &self.unknown_slots;
        let now = deck_rows::trim(&mut self.columns, rows, |c| unknown.iter().any(|(column, ..)| *column == c));
        self.columns_moved(&now);
    }

    /// The entries not known go with their columns, each `now` where it says.
    fn columns_moved(&mut self, now: &[usize]) {
        for (column, ..) in &mut self.unknown_slots {
            *column = now.get(*column).copied().unwrap_or(*column);
        }
    }

    /// Where each copy of the columns is drawn, in a free area's points,
    /// column by column.
    fn places_of_columns(&self, drawn: Option<Drawn>) -> Vec<(Slot, f32, f32)> {
        let grid = Grid::from(drawn.and_then(|drawn| drawn.card).unwrap_or_default());
        let whole = || deck_rows::wrapped(self.columns.len(), drawn.unwrap_or_default().columns);
        let rows = self.rows.clone().unwrap_or_else(whole);
        let counts: Vec<usize> = self.columns.iter().map(Vec::len).collect();
        let column = |(at, column): ((f32, f32), &Vec<Slot>)| {
            let card = |(i, slot): (usize, &Slot)| {
                let (x, y) = grid.card(at, i);
                (slot.clone(), tenth(x), tenth(y))
            };
            column.iter().enumerate().map(card).collect::<Vec<_>>()
        };
        grid.places(&counts, &rows).into_iter().zip(&self.columns).flat_map(column).collect()
    }

    /// The area as `columns`, keeping what this version didn't know.
    fn with_columns(&self, columns: Vec<Vec<Slot>>) -> Area {
        Area { columns, ..self.clone() }
    }

    /// Where the first copy of `slot` lies in a free area.
    pub fn place_of(&self, slot: &Slot) -> Option<(f32, f32)> {
        self.places.iter().find(|(s, ..)| s == slot).map(|(_, x, y)| (*x, *y))
    }

    /// The index in `places` of copy `nth` of `slot` (past the last: the
    /// last).
    fn nth_place(&self, slot: &Slot, nth: usize) -> Option<usize> {
        let places = self.places.iter().enumerate().filter(|(_, (s, ..))| s == slot);
        places.take(nth.saturating_add(1)).last().map(|(i, _)| i)
    }

    /// Takes copy `nth` of `slot` out.
    fn take(&mut self, slot: &Slot, nth: usize) {
        if let Some((c, i)) = deck_columns::find_copy(&self.columns, slot, nth) {
            self.columns[c].remove(i);
        }
        if let Some(i) = self.nth_place(slot, nth) {
            self.places.remove(i);
        }
    }

    pub fn find(&self, slot: &Slot) -> Option<(usize, usize)> {
        deck_columns::find(&self.columns, slot)
    }

    fn to_value(&self) -> toml::Value {
        let mut table = self.extra.clone();
        let sort = self.unknown_sort.clone().unwrap_or_else(|| match self.keeps_places() {
            true => Spread::Free.key().into(),
            false => self.sort.key().into(),
        });
        table.insert("sort".into(), sort);
        // Free and arranged by hand is a sort of its own in a file, as it was
        // before there were two choices; sorted, a version from then shows
        // its columns.
        if self.is_free() && !self.keeps_places() {
            table.insert(LAYOUT.into(), Spread::Free.key().into());
        }
        if self.keeps_columns() {
            let mut columns: Vec<Vec<toml::Value>> =
                self.columns.iter().map(|col| col.iter().map(Slot::to_value).collect()).collect();
            // Entries this version didn't know go back where they were (a
            // column since merged away: the last).
            for (column, index, value) in &self.unknown_slots {
                if columns.is_empty() {
                    columns.push(Vec::new());
                }
                let col = &mut columns[(*column).min(self.columns.len().max(1) - 1)];
                col.insert((*index).min(col.len()), value.clone());
            }
            let columns = columns.into_iter().map(toml::Value::Array).collect();
            table.insert("columns".into(), toml::Value::Array(columns));
            if let Some(rows) = &self.rows {
                let rows = rows.iter().map(|&n| toml::Value::Integer(n as i64)).collect();
                table.insert("rows".into(), toml::Value::Array(rows));
            }
        }
        if self.keeps_places() {
            if let Some(width) = self.card_width {
                table.insert(CARD_WIDTH.into(), points(width));
            }
            let places = self.places.iter().map(|(slot, x, y)| {
                let mut place = match slot.to_value() {
                    toml::Value::Table(table) => table,
                    card => toml::Table::from_iter([("card".to_owned(), card)]),
                };
                place.insert("x".into(), points(*x));
                place.insert("y".into(), points(*y));
                toml::Value::Table(place)
            });
            table.insert("places".into(), toml::Value::Array(places.collect()));
        }
        toml::Value::Table(table)
    }

    /// Never fails: what doesn't read is left out, and a sort this
    /// version doesn't know shows as arranged by hand, it and the entries
    /// of the columns it doesn't know kept as they were.
    fn from_value(value: toml::Value) -> Area {
        let toml::Value::Table(mut table) = value else { return Area::default() };
        let (sort, mut spread, unknown_sort) = match table.remove("sort") {
            None => (Sort::Cost, Spread::Columns, None),
            Some(value) => match value.as_str() {
                Some(key) if key == Spread::Free.key() => (Sort::Custom, Spread::Free, None),
                key => match key.and_then(Sort::from_key) {
                    Some(sort) => (sort, Spread::Columns, None),
                    None => (Sort::Custom, Spread::Columns, Some(value)),
                },
            },
        };
        // The layout of a sorted area. One arranged by hand says it by its
        // sort: an older version that made columns of it left this behind.
        let known = |value: &toml::Value| value.as_str().and_then(Spread::from_key);
        if let (None, Some(layout)) = (&unknown_sort, table.get(LAYOUT).and_then(known)) {
            table.remove(LAYOUT);
            if sort != Sort::Custom {
                spread = layout;
            }
        }
        let (in_columns, by_hand) = (spread == Spread::Columns, sort == Sort::Custom);
        let mut card_width = None;
        if let (true, Some(width)) = (unknown_sort.is_none(), table.get(CARD_WIDTH).and_then(number)) {
            table.remove(CARD_WIDTH);
            card_width = (by_hand && !in_columns).then_some(width.clamp(WIDTHS.0, WIDTHS.1));
        }
        let (mut columns, mut unknown_slots) = (Vec::new(), Vec::new());
        if let (Some(toml::Value::Array(raw)), true) = (table.remove("columns"), in_columns && by_hand) {
            for entries in raw.iter().filter_map(toml::Value::as_array) {
                let mut column = Vec::new();
                for (index, value) in entries.iter().enumerate() {
                    match Slot::from_value(value) {
                        Some(slot) => column.push(slot),
                        None => unknown_slots.push((columns.len(), index, value.clone())),
                    }
                }
                columns.push(column);
            }
        }
        // Rows that don't read are left as they are, until there are others.
        let read = |rows: &toml::Value| -> Option<Vec<usize>> {
            rows.as_array()?.iter().map(|n| usize::try_from(n.as_integer()?).ok()).collect()
        };
        let rows = table.get("rows").filter(|_| in_columns && by_hand).and_then(read);
        if rows.is_some() {
            table.remove("rows");
        }
        let mut places = Vec::new();
        if let (Some(toml::Value::Array(raw)), false) = (table.remove("places"), in_columns) {
            for place in raw.iter().filter_map(toml::Value::as_table) {
                let number = |key: &str| place.get(key).and_then(number);
                let slot = match place.get("card") {
                    Some(card) => Slot::from_value(card),
                    None => Slot::from_value(&toml::Value::Table(place.clone())),
                };
                if let (Some(slot), Some(x), Some(y)) = (slot, number("x"), number("y")) {
                    places.push((slot, x.clamp(-FREE_MAX, FREE_MAX), y.clamp(-FREE_MAX, FREE_MAX)));
                }
            }
        }
        Area { sort, spread, columns, rows, extra: table, unknown_sort, unknown_slots, places, card_width }
    }
}

/// Where the deck preview shows each card: `[layout.main]`,
/// `[layout.sideboard]` and `[layout.interest]`, each with its sort and, when arranged by hand,
/// its columns of card keys (`"SWE:shock"`) and added basics
/// (`{ basic = "Mountain" }`). Only where each stack sits: a layout that
/// names cards the deck doesn't hold, or leaves some out, is repaired
/// ([`DeckFile::shown_layout`]), never an error, and one that doesn't
/// read at all is laid out again by mana cost.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeckLayout {
    pub main: Area,
    pub sideboard: Area,
    pub interest: Area,
    /// Fields this version doesn't know are kept as they were.
    extra: toml::Table,
}

impl DeckLayout {
    /// Both areas by mana cost, nothing else: the file leaves it out.
    pub fn is_empty(&self) -> bool {
        self.main.is_default() && self.sideboard.is_default() && self.interest.is_default() && self.extra.is_empty()
    }

    /// [`Area::lie`] of `part`, for one that shows it.
    pub fn lie(&mut self, part: Part, drawn: Drawn) {
        self.area_mut(part).lie(Some(drawn));
    }

    pub fn area(&self, part: Part) -> &Area {
        match part {
            Part::Main => &self.main,
            Part::Sideboard => &self.sideboard,
            Part::Interest => &self.interest,
        }
    }

    fn area_mut(&mut self, part: Part) -> &mut Area {
        match part {
            Part::Main => &mut self.main,
            Part::Sideboard => &mut self.sideboard,
            Part::Interest => &mut self.interest,
        }
    }

    /// Puts the stack `to` where `from` is in `part`; with `to` there
    /// already, `from` is only left out.
    pub(super) fn relink(&mut self, part: Part, from: &Slot, to: &Slot) {
        let area = self.area_mut(part);
        let known = area.find(to).is_some() || area.place_of(to).is_some();
        for column in &mut area.columns {
            if known {
                column.retain(|slot| slot != from);
            }
            column.iter_mut().filter(|slot| *slot == from).for_each(|slot| *slot = to.clone());
        }
        if known {
            area.places.retain(|(slot, ..)| slot != from);
        }
        area.places.iter_mut().filter(|(slot, ..)| slot == from).for_each(|(slot, ..)| *slot = to.clone());
    }

    /// What the file keeps: a sorted area's columns left out, copies that
    /// lie together named once.
    fn stored(mut self) -> DeckLayout {
        for part in Part::ALL {
            let area = self.area_mut(part);
            area.columns = match area.keeps_columns() {
                true => deck_columns::collapsed(&area.columns),
                false => Vec::new(),
            };
            // A sorted area may have had more than an area keeps without rows.
            if area.rows.is_none() && area.columns.len() > MAX_COLUMNS {
                area.rows = Some(deck_rows::wrapped(area.columns.len(), MAX_COLUMNS));
            }
            if !area.keeps_columns() {
                area.rows = None;
            }
            area.places = match area.keeps_places() {
                true => collapsed_places(&area.places),
                false => Vec::new(),
            };
        }
        self
    }

    fn to_value(&self) -> toml::Value {
        let mut table = self.extra.clone();
        for (name, area) in [("main", &self.main), ("sideboard", &self.sideboard), ("interest", &self.interest)] {
            if !area.is_default() {
                table.insert(name.into(), area.to_value());
            }
        }
        toml::Value::Table(table)
    }

    fn from_value(value: toml::Value) -> DeckLayout {
        let toml::Value::Table(mut table) = value else { return DeckLayout::default() };
        let mut area = |name: &str| table.remove(name).map(Area::from_value).unwrap_or_default();
        let (main, sideboard, interest) = (area("main"), area("sideboard"), area("interest"));
        DeckLayout { main, sideboard, interest, extra: table }
    }
}

impl Serialize for DeckLayout {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.to_value().serialize(s)
    }
}

impl<'de> Deserialize<'de> for DeckLayout {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(DeckLayout::from_value(toml::Value::deserialize(d)?))
    }
}

/// A number of a file, whole or not.
fn number(value: &toml::Value) -> Option<f32> {
    match value {
        toml::Value::Integer(n) => Some(*n as f32),
        toml::Value::Float(n) if n.is_finite() => Some(*n as f32),
        _ => None,
    }
}

/// `at` as a file has it.
fn tenth(at: f32) -> f32 {
    (at * 10.).round() / 10.
}

/// A place to the tenth of a point, so that a card read again lies where
/// it was dropped; a whole one as a whole number.
fn points(at: f32) -> toml::Value {
    let tenths = (f64::from(at) * 10.).round();
    match tenths % 10. == 0. {
        true => toml::Value::Integer((tenths / 10.) as i64),
        false => toml::Value::Float(tenths / 10.),
    }
}

/// `n` copies of `slot`, together from `x`, `y` down, each one's name
/// showing.
fn pile(slot: &Slot, (x, y): (f32, f32), n: usize) -> impl Iterator<Item = (Slot, f32, f32)> + '_ {
    (0..n).map(move |i| (slot.clone(), x, y + i as f32 * LINE))
}

/// A free area's places for `wanted` (its cards, and how many of each):
/// those it has, one of a card named once standing for all of them (`whole`),
/// and what is missing where [`deck_piles::add_free`] puts it.
fn free_places(
    have: &[(Slot, f32, f32)],
    wanted: &[(Slot, usize)],
    (drawn, whole): (Option<Drawn>, bool),
    cards: &BTreeMap<String, Card>,
) -> Vec<(Slot, f32, f32)> {
    let held: HashMap<&Slot, usize> = wanted.iter().map(|(slot, n)| (slot, *n)).collect();
    let mut named: HashMap<&Slot, usize> = HashMap::new();
    for (slot, ..) in have {
        *named.entry(slot).or_default() += 1;
    }
    let mut seen: HashMap<&Slot, usize> = HashMap::new();
    let mut places: Vec<(Slot, f32, f32)> = Vec::new();
    for (slot, x, y) in have {
        let held = held.get(slot).copied().unwrap_or(0);
        let copies = if whole && named[slot] == 1 { held } else { 1 };
        let seen = seen.entry(slot).or_default();
        let copies = copies.min(held - *seen);
        *seen += copies;
        places.extend(pile(slot, (*x, *y), copies));
    }
    let missing = |(slot, n): &(Slot, usize)| (slot.clone(), n - seen.get(slot).copied().unwrap_or(0));
    let adds: Vec<(Slot, usize)> = wanted.iter().map(missing).collect();
    deck_piles::add_free(&mut places, &adds, drawn, |slot| kind(cards, slot));
    places
}

/// A free area's places as the file keeps them: a card whose copies all
/// lie together as [`pile`] puts them is named once.
fn collapsed_places(places: &[(Slot, f32, f32)]) -> Vec<(Slot, f32, f32)> {
    let mut of: HashMap<&Slot, Vec<usize>> = HashMap::new();
    for (i, (slot, ..)) in places.iter().enumerate() {
        of.entry(slot).or_default().push(i);
    }
    let together: HashMap<&Slot, bool> = of
        .iter()
        .map(|(slot, of)| {
            let (_, x, y) = places[of[0]];
            let as_piled = pile(slot, (x, y), of.len()).zip(of).enumerate().all(|(nth, ((_, px, py), &i))| {
                let (_, x, y) = places[i];
                i == of[0] + nth && (px - x).abs() < 0.05 && (py - y).abs() < 0.05
            });
            (*slot, as_piled)
        })
        .collect();
    let named = places.iter().enumerate().filter(|(i, (slot, ..))| of[slot][0] == *i || !together[slot]);
    named.map(|(_, place)| place.clone()).collect()
}

/// A stack's card in the pool, `cards`; an added basic has none here.
fn card_of<'c>(cards: &'c BTreeMap<String, Card>, slot: &Slot) -> Option<&'c Card> {
    match slot {
        Slot::Card(key) => cards.get(key),
        Slot::Basic(_) => None,
    }
}

/// A sorted column's heading, from its first stack: "2", "6+", "White",
/// "Multicolor", "Lands", "Not in the pool". A custom column has none.
pub fn heading(sort: Sort, first: &Slot, cards: &BTreeMap<String, Card>) -> Option<String> {
    deck_columns::heading(sort, deck_columns::group_of(first, sort, |s| card_of(cards, s)))
}

/// `slots` in the sort's columns, empty ones left out. Within a column,
/// by color then name (by cost) or mana value then name (by color), names
/// in any case alike; the added basics after the other lands.
fn sorted(slots: Vec<Slot>, sort: Sort, cards: &BTreeMap<String, Card>) -> Vec<Vec<Slot>> {
    let tie = |slot: &Slot, card: Option<&Card>| {
        let key = if let Slot::Card(key) = slot { key.clone() } else { String::new() };
        (card.map(|card| card.name.to_lowercase()).unwrap_or_default(), key)
    };
    deck_columns::sorted(slots, sort, |s| card_of(cards, s), tie)
}

fn kind(cards: &BTreeMap<String, Card>, slot: &Slot) -> deck_piles::Kind {
    deck_piles::kind_of(slot, card_of(cards, slot))
}

impl DeckFile {
    /// The cards an area holds, in list order, the added basics last: each
    /// once, with how many copies the preview draws ([`MAX_DRAWN`]).
    ///
    /// [`MAX_DRAWN`]: deck_columns::MAX_DRAWN
    fn stacks(&self, part: Part) -> Vec<(Slot, usize)> {
        let lines = self.lines(part).0.into_iter().map(|line| (Slot::Card(line.key()), line.count as usize));
        let mut stacks: Vec<(Slot, usize)> = lines.collect();
        let counts = self.basics_of(part).counts();
        stacks.extend((0..BASICS.len()).filter(|&i| counts[i] > 0).map(|i| (Slot::Basic(i), counts[i] as usize)));
        let most = deck_columns::most_drawn(stacks.iter().map(|(_, n)| *n));
        stacks.iter_mut().for_each(|(_, n)| *n = (*n).min(most));
        stacks
    }

    /// How many copies of `slot` `part` holds.
    pub fn stack_count(&self, part: Part, slot: &Slot) -> u32 {
        match slot {
            Slot::Card(key) => self.count_of(part, key),
            Slot::Basic(index) => self.basics_of(part).counts()[index % BASICS.len()],
        }
    }

    /// The layout as the deck builder shows it, `cards` being the pool
    /// ([`pool`]): every copy of each area's cards in exactly one place. A
    /// sorted area is laid out by its sort, a card's copies together, but in
    /// piles of [`PILE`] ([`deck_piles::piled`]); a
    /// custom one as arranged, with the copies it no longer holds left out
    /// from the end, more copies of a card named once with it, others put
    /// where they fit ([`deck_piles::add`]), its empty columns kept (in rows, those before a row's last
    /// card) and at most [`deck_rows::most`] columns. Never fails.
    pub fn shown_layout(&self, cards: &BTreeMap<String, Card>) -> DeckLayout {
        self.laid(&self.layout, cards, [None; 3], true).0
    }

    /// `layout` with the cards the deck has, each area drawn as `drawn` says,
    /// and where its copies are now, of those arranged by hand. `whole`: a
    /// card named once stands for all its copies, as in a file; else every
    /// copy is named.
    fn laid(
        &self,
        layout: &DeckLayout,
        cards: &BTreeMap<String, Card>,
        drawn: [Option<Drawn>; 3],
        whole: bool,
    ) -> (DeckLayout, [Option<Added<Slot>>; 3]) {
        let mut out = DeckLayout { extra: layout.extra.clone(), ..DeckLayout::default() };
        let mut moved = [None, None, None];
        for part in Part::ALL {
            let from = layout.area(part);
            let drawn = drawn[part as usize];
            let wanted = self.stacks(part);
            let held: HashMap<&Slot, usize> = wanted.iter().map(|(slot, n)| (slot, *n)).collect();
            let held = |slot: &Slot| held.get(slot).copied().unwrap_or(0);
            let mut rows = from.rows.clone().filter(|_| from.keeps_columns());
            let mut added = None;
            let columns = if from.keeps_columns() {
                let mut seen = HashMap::new();
                let mut columns = deck_columns::kept(&from.columns, deck_rows::most(rows.as_ref()), held, &mut seen);
                if let Some(rows) = &mut rows {
                    *rows = deck_rows::fitted(rows, columns.len());
                }
                if whole {
                    let mut once = seen.clone();
                    once.retain(|_, n| *n == 1);
                    columns = deck_columns::join(columns, &deck_columns::missing(&once, held));
                    for slot in once.into_keys() {
                        let all = held(&slot);
                        seen.insert(slot, all);
                    }
                }
                let adds: Vec<(Slot, usize)> = wanted
                    .iter()
                    .map(|(slot, n)| (slot.clone(), n.saturating_sub(seen.get(slot).copied().unwrap_or(0))))
                    .filter(|(_, n)| *n > 0)
                    .collect();
                if !whole || !adds.is_empty() {
                    let unknown = |c: usize| from.unknown_slots.iter().any(|(column, ..)| *column == c);
                    let kind = |slot: &Slot| kind(cards, slot);
                    added = Some(deck_piles::add(&mut columns, &mut rows, &adds, drawn, kind, unknown));
                }
                columns
            } else {
                // Those of a free area arranged by hand are by cost, for
                // whatever needs columns (how large its cards are goes by how
                // many), so not in piles; the places are what shows.
                let free = from.keeps_places();
                let sort = if free { Sort::Cost } else { from.sort };
                let slots = wanted.iter().map(|(slot, _)| slot.clone()).collect();
                let columns = deck_columns::each_copy(sorted(slots, sort, cards), held);
                if free { columns } else { deck_piles::piled(columns, sort, |slot| card_of(cards, slot)) }
            };
            let mut area = Area { rows, ..from.with_columns(columns) };
            if let Some(added) = &added {
                area.columns_moved(&added.columns);
            }
            area.trim();
            if from.keeps_places() {
                area.places = free_places(&from.places, &wanted, (drawn, whole), cards);
            }
            area.lie(drawn);
            *out.area_mut(part) = area;
            moved[part as usize] = added;
        }
        (out, moved)
    }

    /// Lays out what the deck's lists have more than those of `before`, the
    /// same deck until the program or the agent added cards to them: piles
    /// ([`deck_piles`]), each area drawn as `drawn` says. Everything there
    /// already stays where it lies.
    pub fn lay_added(&mut self, before: &DeckFile, drawn: [Option<Drawn>; 3], cards: &BTreeMap<String, Card>) {
        let shown = before.shown_layout(cards);
        let (shown, _) = self.laid(&shown, cards, drawn, false);
        self.keep_layout(shown);
    }

    /// Splits what is over [`PILE`] of each card off column `column` of
    /// `part`, as if it were just added.
    pub fn split_piles(
        &mut self,
        part: Part,
        column: usize,
        drawn: Option<Drawn>,
        cards: &BTreeMap<String, Card>,
    ) -> Result<()> {
        let mut shown = self.shown_layout(cards);
        let area = shown.area_mut(part);
        ensure!(area.keeps_columns(), "The {} isn't arranged in columns.", part.title());
        deck_piles::cut(area.columns.get_mut(column).context("There is no such column.")?);
        let (shown, _) = self.laid(&shown, cards, [drawn; 3], false);
        self.keep_layout(shown);
        Ok(())
    }

    /// Keeps `shown` (a layout from [`Self::shown_layout`]) and puts the
    /// lists in its column order. Lines of the same card stay as they
    /// were written, side by side; lines that don't read go last.
    fn keep_layout(&mut self, shown: DeckLayout) {
        for part in Part::ALL {
            let mut order: HashMap<&str, usize> = HashMap::new();
            let cards = shown.area(part).columns.iter().flatten().filter_map(|slot| match slot {
                Slot::Card(key) => Some(key.as_str()),
                Slot::Basic(_) => None,
            });
            for key in cards {
                let next = order.len();
                order.entry(key).or_insert(next);
            }
            let rank = |text: &String| match Line::parse(text) {
                Ok(line) => order.get(line.key().as_str()).copied().unwrap_or(order.len()),
                Err(_) => usize::MAX,
            };
            let mut list = self.list(part).clone();
            list.sort_by_cached_key(rank);
            *self.list_mut(part) = list;
        }
        self.layout = shown.stored();
    }

    /// Makes the layout show exactly the deck ([`Self::shown_layout`]) and
    /// the lists follow it: after every edit.
    pub fn repair_layout(&mut self, cards: &BTreeMap<String, Card>) {
        let shown = self.shown_layout(cards);
        self.keep_layout(shown);
    }

    /// Puts copy `nth` of `slot` at `x`, `y` of `to`, which becomes free
    /// and arranged by hand: a copy `to` has, one moved from the part `from`,
    /// or (`None`) one more.
    pub fn place_free(
        &mut self,
        from: Option<Part>,
        (slot, nth): (&Slot, usize),
        to: Part,
        (x, y): (f32, f32),
        cards: &BTreeMap<String, Card>,
    ) -> Result<()> {
        let to_free = To::Free { x, y, held: 0, drawn: None };
        self.put_copies(vec![(from, slot.clone(), nth)], to, to_free, cards).map(drop)
    }

    /// Moves copy `nth` of `slot` in `part` to column `column` (one past
    /// the last: a new column) before position `index` (past the end: at
    /// the bottom). The area becomes custom.
    pub fn place(
        &mut self,
        part: Part,
        (slot, nth): (&Slot, usize),
        column: usize,
        index: usize,
        cards: &BTreeMap<String, Card>,
    ) -> Result<()> {
        self.put_copies(vec![(Some(part), slot.clone(), nth)], part, To::Column(column, index), cards).map(drop)
    }

    /// One copy of `slot` more (`delta` 1) or fewer (-1) in `part`; where
    /// it goes, or which one does, is the layout's ([`Self::shown_layout`]).
    pub fn add_slot(&mut self, part: Part, slot: &Slot, delta: i32) {
        match slot {
            Slot::Card(key) => self.add(part, key, delta),
            Slot::Basic(index) => {
                let mut counts = self.basics_of(part).counts();
                let count = &mut counts[index % BASICS.len()];
                *count = count.saturating_add_signed(delta).min(MAX_COUNT);
                *self.basics_mut(part) = Basics::from_counts(counts);
            }
        }
    }

    /// Takes copy `nth` of `slot` out of `part`; the others stay where they
    /// lie.
    pub fn remove_copy(&mut self, part: Part, slot: &Slot, nth: usize, cards: &BTreeMap<String, Card>) {
        // A card with more copies than are drawn keeps its place.
        let mut shown = self.shown_layout(cards);
        let drawn = shown.area(part).columns.iter().flatten().filter(|s| *s == slot).count();
        if drawn as u32 == self.stack_count(part, slot) {
            shown.area_mut(part).take(slot, nth);
            self.layout = shown.stored();
        }
        self.add_slot(part, slot, -1);
        self.repair_layout(cards);
    }

    /// One copy more of `slot` in `part`, under copy `nth`.
    pub fn add_copy(&mut self, part: Part, slot: &Slot, nth: usize, cards: &BTreeMap<String, Card>) {
        if self.stack_count(part, slot) >= MAX_COUNT {
            return;
        }
        let mut shown = self.shown_layout(cards);
        let area = shown.area_mut(part);
        if area.keeps_places() {
            let own = area.nth_place(slot, nth);
            let pile =
                deck_piles::free_piles(&area.places, slot).into_iter().find(|p| own.is_some_and(|i| p.contains(&i)));
            if let Some(&last) = pile.as_ref().and_then(|pile| pile.last()) {
                let (_, x, y) = area.places[last];
                area.places.push((slot.clone(), x, (y + LINE).min(FREE_MAX)));
            }
            self.layout = shown.stored();
        } else if let Some((column, index)) = deck_columns::find_copy(&area.columns, slot, nth) {
            area.columns[column].insert(index, slot.clone());
            self.layout = shown.stored();
        }
        self.add_slot(part, slot, 1);
        self.repair_layout(cards);
    }

    /// Copy `nth` of `slot` dropped on `to`: from the pool (`from` is
    /// `None`) it is one copy more; from another part, it moves here;
    /// within `to`, it moves. Dropped at `at` (a column and a position, as
    /// [`Self::place`] takes them), it lands there and the area becomes
    /// custom; else it goes where the area puts it: with its others, or
    /// where the area's sort does.
    pub fn drop_copy(
        &mut self,
        from: Option<Part>,
        (slot, nth): (&Slot, usize),
        to: Part,
        at: Option<(usize, usize)>,
        cards: &BTreeMap<String, Card>,
    ) -> Result<()> {
        let at = at.map_or(To::Own(None), |(column, index)| To::Column(column, index));
        self.put_copies(vec![(from, slot.clone(), nth)], to, at, cards).map(drop)
    }
}

#[path = "decks_group.rs"]
mod group;
pub use group::{CopyAt, To};
#[path = "decks_place.rs"]
mod place;
pub use place::{Place, Placed};
#[path = "decks_arrange.rs"]
mod arrange;
pub use crate::deck_free::CardSize;
pub use arrange::Moved;

#[cfg(test)]
#[path = "decks_piles_tests.rs"]
mod piles_tests;
#[cfg(test)]
#[path = "decks_rows_tests.rs"]
mod rows_tests;

/// The last copy of a card, as the nth one.
pub const LAST: usize = usize::MAX;
