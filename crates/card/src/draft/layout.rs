//! Where the deck builder draws each card: the main deck and the
//! sideboard as columns of cards, each one's added basics as stacks among
//! them, and how each area was last sorted. The deck itself stays
//! `working.main` (in column order, left to right, top to bottom) and the
//! sideboard the pool minus the main deck (with `working.side_basics`); a layout only adds where each
//! card sits. A layout read from a shared set is untrusted:
//! [`Draft::repair_layout`] makes it show exactly the deck and sideboard.
//!
//! In the draft file it is `"layout": {"main": {"sort": "custom",
//! "columns": [[12, 40], [], ["Plains"]]}, "side": {...}}`: copy IDs, and
//! the English names of added basics.
use super::{Draft, Id, deck::BASICS};
use crate::deck_columns::{self, Stack};
pub use crate::deck_columns::{MAX_COLUMNS, Sort};
use crate::{Card, stats};
use anyhow::{Result, ensure};
use serde::de::IgnoredAny;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::HashSet;

/// A card in a column: a copy from the pool, or the stack of one kind of
/// added basic land (an index into [`BASICS`]) with all its copies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    Card(Id),
    Basic(usize),
}

impl Stack for Slot {
    fn basic(&self) -> Option<usize> {
        match *self {
            Self::Basic(i) => Some(i),
            Self::Card(_) => None,
        }
    }
}

impl Serialize for Slot {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match *self {
            Self::Card(id) => s.serialize_u64(id as u64),
            Self::Basic(i) => s.serialize_str(BASICS[i]),
        }
    }
}

/// Anything else in a column (a negative number, an unknown land, an
/// object) is dropped rather than failing the draft.
#[derive(Deserialize)]
#[serde(untagged)]
enum RawSlot {
    Card(Id),
    Basic(String),
    #[allow(dead_code)]
    Other(IgnoredAny),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Lenient<T> {
    Value(T),
    #[allow(dead_code)]
    Other(IgnoredAny),
}

impl<T: Default> Lenient<T> {
    fn or_default(self) -> T {
        match self {
            Self::Value(value) => value,
            Self::Other(_) => T::default(),
        }
    }
}

#[derive(Deserialize)]
struct RawArea {
    #[serde(default)]
    sort: Option<Lenient<Sort>>,
    #[serde(default)]
    columns: Vec<Vec<RawSlot>>,
}

impl From<RawArea> for Area {
    fn from(raw: RawArea) -> Self {
        let slot = |raw: RawSlot| match raw {
            RawSlot::Card(id) => Some(Slot::Card(id)),
            RawSlot::Basic(name) => BASICS.iter().position(|b| *b == name).map(Slot::Basic),
            RawSlot::Other(_) => None,
        };
        // Limited arranges no area freely: a free one reads as the default.
        let sort = match raw.sort.map(Lenient::or_default).unwrap_or_default() {
            Sort::Free => Sort::default(),
            sort => sort,
        };
        Self { sort, columns: raw.columns.into_iter().map(|col| col.into_iter().filter_map(slot).collect()).collect() }
    }
}

/// One area's columns, left to right, each top to bottom.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "RawArea")]
pub struct Area {
    pub sort: Sort,
    pub columns: Vec<Vec<Slot>>,
}

impl Area {
    fn find(&self, slot: Slot) -> Option<(usize, usize)> {
        deck_columns::find(&self.columns, &slot)
    }
    fn slots(&self) -> impl Iterator<Item = Slot> + '_ {
        self.columns.iter().flatten().copied()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    #[serde(default)]
    pub main: Area,
    #[serde(default, rename = "sideboard")]
    pub side: Area,
}

impl Layout {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
    pub fn area(&self, main: bool) -> &Area {
        if main { &self.main } else { &self.side }
    }
    fn area_mut(&mut self, main: bool) -> &mut Area {
        if main { &mut self.main } else { &mut self.side }
    }
    /// The main deck's copies in column order: `working.main`.
    pub fn main_cards(&self) -> Vec<Id> {
        self.main.slots().filter_map(|s| if let Slot::Card(id) = s { Some(id) } else { None }).collect()
    }
    /// Where `slot` is: in the main deck or not, column and position. An
    /// added basic may be in both: the main deck's.
    pub fn find(&self, slot: Slot) -> Option<(bool, usize, usize)> {
        self.main.find(slot).map(|(c, i)| (true, c, i)).or_else(|| self.side.find(slot).map(|(c, i)| (false, c, i)))
    }

    /// This layout made to show exactly `d`'s working deck, sideboard and
    /// added basics: unknown, repeated or misplaced cards dropped, missing
    /// ones placed as the area's sort would (in a custom area, in the
    /// column they fit best), at most [`MAX_COLUMNS`] columns. A sorted
    /// area is always exactly its sort; a custom one keeps its empty
    /// columns. Never fails on bad input.
    pub fn repaired(&self, d: &Draft) -> Layout {
        let pool: HashSet<Id> = d.pool(0).into_iter().collect();
        let main: HashSet<Id> = d.working.main.iter().copied().collect();
        // By area: a card is in one, an added basic's stack may be in both.
        let mut seen = [HashSet::new(), HashSet::new()];
        let mut out = Layout::default();
        for is_main in [true, false] {
            let from = self.area(is_main);
            let fits = |slot: &Slot| match *slot {
                Slot::Card(id) => {
                    id < d.deal.copies.len()
                        && if is_main { main.contains(&id) } else { pool.contains(&id) && !main.contains(&id) }
                }
                Slot::Basic(i) => i < BASICS.len() && d.working.basics_in(is_main)[i] > 0,
            };
            let columns = deck_columns::kept(&from.columns, fits, &mut seen[usize::from(is_main)]);
            *out.area_mut(is_main) = Area { sort: from.sort, columns };
        }
        // Missing cards, in the deck's order, then the pool's.
        let mut missing: Vec<(bool, Slot)> = d.working.main.iter().map(|&id| (true, Slot::Card(id))).collect();
        let basics = |main: bool| {
            let counts = d.working.basics_in(main);
            (0..BASICS.len()).filter(move |&i| counts[i] > 0).map(move |i| (main, Slot::Basic(i)))
        };
        missing.extend(basics(true));
        missing.extend(d.pool(0).into_iter().filter(|id| !main.contains(id)).map(|id| (false, Slot::Card(id))));
        missing.extend(basics(false));
        for (is_main, slot) in missing {
            if let Slot::Card(id) = slot
                && id >= d.deal.copies.len()
            {
                continue;
            }
            if seen[usize::from(is_main)].insert(slot) {
                out.add(d, is_main, slot);
            }
        }
        for is_main in [true, false] {
            let area = out.area_mut(is_main);
            if area.sort != Sort::Custom {
                area.columns = sorted(d, area.slots().collect(), area.sort);
            }
        }
        out
    }

    /// Put a new `slot` where it fits: a sorted area is sorted again
    /// later; a custom one takes lands to the column of lands (a new one
    /// at the end if there is none), and other cards to the last column
    /// with a spell.
    fn add(&mut self, d: &Draft, main: bool, slot: Slot) {
        let land = |s: &Slot| matches!(*s, Slot::Card(id) if stats::is_land(d.deal.card(id)));
        deck_columns::place_new(&mut self.area_mut(main).columns, slot, land);
    }
}

/// A drafted copy's card; an added basic has none here.
fn card_of<'d>(d: &'d Draft, slot: &Slot) -> Option<&'d Card> {
    match *slot {
        Slot::Card(id) => Some(d.deal.card(id)),
        Slot::Basic(_) => None,
    }
}

/// Which column of a sort a card goes in: 0–6+ or by color, lands last.
#[cfg(test)]
fn group(card: &Card, sort: Sort) -> usize {
    deck_columns::group(Some(card), sort)
}

/// A sorted column's heading, from its first card: "2", "6+", "White",
/// "Multicolor", "Lands". A custom column has none.
pub fn heading(d: &Draft, sort: Sort, first: Slot) -> Option<String> {
    deck_columns::heading(sort, deck_columns::group_of(&first, sort, |s| card_of(d, s)))
}

/// `slots` in the sort's columns, leaving out empty ones. Within a column,
/// by color then name (by cost) or mana value then name (by color); added
/// basics after drafted lands.
fn sorted(d: &Draft, slots: Vec<Slot>, sort: Sort) -> Vec<Vec<Slot>> {
    let tie = |slot: &Slot, card: Option<&Card>| {
        let id = if let Slot::Card(id) = *slot { id } else { 0 };
        (card.map(|card| card.name.clone()).unwrap_or_default(), id)
    };
    deck_columns::sorted(slots, sort, |s| card_of(d, s), tie)
}

impl Draft {
    /// Make the stored layout show exactly the working deck, sideboard and
    /// added basics ([`Layout::repaired`]), and the working deck follow
    /// its order.
    pub fn repair_layout(&mut self) {
        self.layout = self.layout.repaired(self);
        self.working.main = self.layout.main_cards();
    }

    /// Lay out an area by `sort` (not [`Sort::Custom`]): its emptied
    /// columns go.
    pub fn sort_area(&mut self, main: bool, sort: Sort) {
        self.repair_layout();
        if sort == Sort::Custom {
            return;
        }
        let columns = sorted(self, self.layout.area(main).slots().collect(), sort);
        *self.layout.area_mut(main) = Area { sort, columns };
        self.working.main = self.layout.main_cards();
    }

    /// Move `slot` to `main`'s area (or the sideboard's), in column
    /// `column` (one past the last: a new column) before position `index`
    /// (past the end: at the bottom). The area it lands in becomes
    /// custom. An added basic moves its stack within an area, and one land
    /// to the other ([`Self::drop_basic`]).
    pub fn place(&mut self, slot: Slot, main: bool, column: usize, index: usize) -> Result<()> {
        self.repair_layout();
        if let Slot::Basic(i) = slot {
            let from = if self.working.basics_in(main)[i] > 0 { main } else { !main };
            return self.drop_basic(i, Some(from), main, Some((column, index)));
        }
        let (from_main, from_column, from_index) =
            self.layout.find(slot).ok_or_else(|| anyhow::anyhow!("That card isn't in your pool."))?;
        let mut index = index;
        if from_main == main && from_column == column && from_index < index {
            index -= 1;
        }
        self.layout.area_mut(from_main).columns[from_column].remove(from_index);
        let area = self.layout.area_mut(main);
        area.sort = Sort::Custom;
        deck_columns::insert_at(&mut area.columns, slot, column, index);
        let source = self.layout.area(from_main);
        if from_main != main && source.sort != Sort::Custom {
            let columns = sorted(self, source.slots().collect(), source.sort);
            self.layout.area_mut(from_main).columns = columns;
        }
        self.working.main = self.layout.main_cards();
        Ok(())
    }

    /// An added basic of kind `i` dropped on `to`'s area (the main deck,
    /// or the sideboard): from nowhere (`from` is `None`, a land icon) it
    /// is one more; from the other area, one moves; within `to`, its stack
    /// moves. Dropped at `at` (a column and a position, as [`Self::place`]
    /// takes them) the stack lands there and the area becomes custom; else
    /// it goes where the area's sort puts it.
    pub fn drop_basic(&mut self, i: usize, from: Option<bool>, to: bool, at: Option<(usize, usize)>) -> Result<()> {
        self.repair_layout();
        if let Some(from) = from {
            ensure!(self.working.basics_in(from)[i] > 0, "There is no added {} there.", BASICS[i]);
        }
        if from != Some(to) {
            if let Some(from) = from {
                self.working.add_basics(from, i, -1);
            }
            self.working.add_basics(to, i, 1);
        }
        if let Some((column, mut index)) = at {
            let slot = Slot::Basic(i);
            let area = self.layout.area_mut(to);
            if let Some((c, at)) = area.find(slot) {
                area.columns[c].remove(at);
                if c == column && at < index {
                    index -= 1;
                }
            }
            area.sort = Sort::Custom;
            deck_columns::insert_at(&mut area.columns, slot, column, index);
        }
        self.repair_layout();
        Ok(())
    }
}

/// A layout that doesn't parse (a column that isn't a list, a number for
/// the areas) is dropped and laid out again rather than failing the draft.
pub(super) fn lenient<'de, D: Deserializer<'de>>(d: D) -> Result<Layout, D::Error> {
    Ok(Lenient::<Layout>::deserialize(d)?.or_default())
}

#[cfg(test)]
mod tests;
