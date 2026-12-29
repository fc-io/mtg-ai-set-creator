//! Where the deck builder draws each card: the main deck and the
//! sideboard as columns of cards, added basics among them, and how each area was last sorted. The deck itself stays
//! `working.main` (in column order, left to right, top to bottom) and the
//! sideboard the pool minus the main deck (with `working.side_basics`); a layout only adds where each
//! card sits. A layout read from a shared set is untrusted:
//! [`Draft::repair_layout`] makes it show exactly the deck and sideboard.
//!
//! In the draft file it is `"layout": {"main": {"sort": "custom",
//! "columns": [[12, 40], [], ["Plains"]]}, "side": {...}}`: copy IDs, and
//! the English names of added basics. A basic named once stands for all of
//! its copies in the area; basics lying apart are named once for each
//! ([`Layout::shown`] has every one).
use super::{
    Draft, Id,
    deck::{self, BASICS},
};
use crate::Card;
use crate::deck_columns::{self, Stack};
pub use crate::deck_columns::{MAX_COLUMNS, Sort};
pub use crate::deck_piles::Drawn;
use crate::deck_piles::{self, Added};
use crate::deck_rows::{self, most};
pub use crate::deck_rows::{Cell, Spot};
use anyhow::{Context as _, Result, ensure};
use serde::de::IgnoredAny;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::{HashMap, HashSet};

/// A card in a column: a copy from the pool, or an added basic land of one
/// kind (an index into [`BASICS`]).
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
    #[serde(default)]
    rows: Option<Lenient<Vec<usize>>>,
}

impl From<RawArea> for Area {
    fn from(raw: RawArea) -> Self {
        let slot = |raw: RawSlot| match raw {
            RawSlot::Card(id) => Some(Slot::Card(id)),
            RawSlot::Basic(name) => BASICS.iter().position(|b| *b == name).map(Slot::Basic),
            RawSlot::Other(_) => None,
        };
        // A sort Limited doesn't have (`free`) reads as the default.
        let sort = raw.sort.map(Lenient::or_default).unwrap_or_default();
        let columns = raw.columns.into_iter().map(|col| col.into_iter().filter_map(slot).collect()).collect();
        let rows = match raw.rows {
            Some(Lenient::Value(rows)) if sort == Sort::Custom => Some(rows),
            _ => None,
        };
        Self { sort, columns, rows }
    }
}

/// One area's columns, left to right, each top to bottom.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "RawArea")]
pub struct Area {
    pub sort: Sort,
    pub columns: Vec<Vec<Slot>>,
    /// How many of the columns each row of a custom area has
    /// ([`deck_rows`]); `None`, as in drafts from before rows, wraps them to
    /// the width they are drawn at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<Vec<usize>>,
}

impl Area {
    fn find(&self, slot: Slot) -> Option<(usize, usize)> {
        deck_columns::find(&self.columns, &slot)
    }
    /// Makes `spot` a column there is: which, and the position in it.
    fn open(&mut self, spot: Spot) -> (usize, usize) {
        let (column, index, _) = deck_rows::open(&mut self.columns, &mut self.rows, spot);
        (column, index)
    }
    /// Leaves out what is empty after a row's last card.
    fn trim(&mut self) {
        if let Some(rows) = &mut self.rows {
            deck_rows::trim(&mut self.columns, rows, |_| false);
        }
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

    /// This layout made to name exactly `d`'s working deck, sideboard and
    /// added basics, as the draft file keeps it ([`Self::shown`], basics
    /// that lie together named once).
    pub fn repaired(&self, d: &Draft) -> Layout {
        let mut out = self.shown(d);
        for main in [true, false] {
            let area = out.area_mut(main);
            area.columns = deck_columns::collapsed(&area.columns);
            // A sorted area may have had more than an area keeps without rows.
            if area.sort == Sort::Custom && area.rows.is_none() && area.columns.len() > MAX_COLUMNS {
                area.rows = Some(deck_rows::wrapped(area.columns.len(), MAX_COLUMNS));
            }
        }
        out
    }

    /// Every card of `d`'s working deck, sideboard and added basics where
    /// it is drawn, each added basic an entry of its own: unknown, repeated or misplaced cards dropped, missing
    /// ones placed as the area's sort would (in a custom area, where they
    /// fit: [`deck_piles::add`]), at most [`MAX_COLUMNS`] columns. A sorted
    /// area is always exactly its sort; a custom one keeps its empty
    /// columns. Never fails on bad input.
    pub fn shown(&self, d: &Draft) -> Layout {
        self.laid(d, None, true).0
    }

    /// [`Self::shown`], both areas drawn as `drawn` says, and where the
    /// copies of the main deck and of the sideboard are now, if arranged by
    /// hand. `whole`: a basic named once stands for all its copies, as in a
    /// file; else every copy is named.
    fn laid(&self, d: &Draft, drawn: Option<Drawn>, whole: bool) -> (Layout, [Option<Added<Slot>>; 2]) {
        let pool: HashSet<Id> = d.pool(0).into_iter().collect();
        let main: HashSet<Id> = d.working.main.iter().copied().collect();
        // By area: a card is in one, added basics may be in both.
        let mut seen = [HashMap::new(), HashMap::new()];
        // How many basics of a kind each area draws.
        let shown = [false, true].map(|main| {
            let counts = d.working.basics_in(main);
            let most = deck_columns::most_drawn(counts.iter().copied());
            counts.map(|n| n.min(most))
        });
        let mut out = Layout::default();
        for is_main in [true, false] {
            let from = self.area(is_main);
            let held = |slot: &Slot| match *slot {
                Slot::Card(id) => usize::from(
                    id < d.deal.copies.len()
                        && if is_main { main.contains(&id) } else { pool.contains(&id) && !main.contains(&id) },
                ),
                Slot::Basic(i) => shown[usize::from(is_main)].get(i).copied().unwrap_or(0),
            };
            let seen = &mut seen[usize::from(is_main)];
            let mut rows = from.rows.clone().filter(|_| from.sort == Sort::Custom);
            let columns = deck_columns::kept(&from.columns, most(rows.as_ref()), held, seen);
            if let Some(rows) = &mut rows {
                *rows = deck_rows::fitted(rows, columns.len());
            }
            let columns = if whole {
                let mut once = seen.clone();
                once.retain(|_, n| *n == 1);
                let columns = deck_columns::join(columns, &deck_columns::missing(&once, held));
                for slot in once.into_keys() {
                    seen.insert(slot, held(&slot));
                }
                columns
            } else {
                columns
            };
            *out.area_mut(is_main) = Area { sort: from.sort, columns, rows };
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
        let mut adds: [Vec<(Slot, usize)>; 2] = Default::default();
        for (is_main, slot) in missing {
            let copies = match slot {
                Slot::Card(id) => usize::from(id < d.deal.copies.len()),
                Slot::Basic(i) => shown[usize::from(is_main)][i],
            };
            let seen = seen[usize::from(is_main)].entry(slot).or_default();
            if copies > *seen {
                adds[usize::from(!is_main)].push((slot, copies - *seen));
                *seen = copies;
            }
        }
        let mut moved = [None, None];
        for (i, is_main) in [true, false].into_iter().enumerate() {
            let area = out.area_mut(is_main);
            if area.sort == Sort::Custom {
                // A drafted basic land isn't in the added ones' piles.
                let kind = |slot: &Slot| match (deck_piles::kind_of(slot, card_of(d, slot)), slot) {
                    (deck_piles::Kind::Basic(_), Slot::Card(_)) => deck_piles::Kind::Basic(None),
                    (kind, _) => kind,
                };
                let added = deck_piles::add(&mut area.columns, &mut area.rows, &adds[i], drawn, kind, |_| false);
                moved[i] = Some(added);
            } else {
                let missing = adds[i].iter().flat_map(|&(slot, n)| std::iter::repeat_n(slot, n));
                area.columns = sorted(d, area.slots().chain(missing).collect(), area.sort);
            }
            area.trim();
        }
        (out, moved)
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
    deck_piles::piled(deck_columns::sorted(slots, sort, |s| card_of(d, s), tie), sort, |s| card_of(d, s))
}

impl Draft {
    /// Make the stored layout show exactly the working deck, sideboard and
    /// added basics ([`Layout::repaired`]), and the working deck follow
    /// its order.
    pub fn repair_layout(&mut self) {
        self.layout = self.layout.repaired(self);
        self.working.main = self.layout.main_cards();
    }

    /// Changes the deck as `change` does, and puts what it adds in piles
    /// ([`deck_piles`]), the areas drawn as `drawn` says; everything there
    /// already stays where it lies.
    pub fn adding<T>(&mut self, drawn: Option<Drawn>, change: impl FnOnce(&mut Draft) -> T) -> T {
        self.layout = self.layout.shown(self);
        let out = change(self);
        self.layout = self.layout.laid(self, drawn, false).0;
        self.repair_layout();
        out
    }

    /// Lay out an area by `sort` (not [`Sort::Custom`]): its emptied
    /// columns go.
    pub fn sort_area(&mut self, main: bool, sort: Sort) {
        self.repair_layout();
        if sort == Sort::Custom {
            return;
        }
        let columns = sorted(self, self.layout.area(main).slots().collect(), sort);
        *self.layout.area_mut(main) = Area { sort, columns, rows: None };
        self.working.main = self.layout.main_cards();
    }

    /// Move `slot` to `main`'s area (or the sideboard's), in column
    /// `column` (one past the last: a new column) before position `index`
    /// (past the end: at the bottom), as [`Layout::shown`] has them. The
    /// area it lands in becomes custom. Of added basics the last one moves,
    /// within the area, or from the other ([`Self::drop_basic`]).
    pub fn place(&mut self, slot: Slot, main: bool, column: usize, index: usize) -> Result<()> {
        if let Slot::Basic(i) = slot {
            let from = if self.working.basics_in(main)[i] > 0 { main } else { !main };
            return self.drop_basic(i, Some((from, usize::MAX)), main, Some((column, index).into()), None);
        }
        self.repair_layout();
        self.layout = self.layout.shown(self);
        let (from_main, from_column, from_index) =
            self.layout.find(slot).ok_or_else(|| anyhow::anyhow!("That card isn't in your pool."))?;
        let mut index = index;
        if from_main == main && from_column == column && from_index < index {
            index -= 1;
        }
        self.layout.area_mut(from_main).columns[from_column].remove(from_index);
        let area = self.layout.area_mut(main);
        area.sort = Sort::Custom;
        let (column, index) = area.open((column, index).into());
        deck_columns::insert_at(&mut area.columns, slot, column, index);
        self.working.main = self.layout.main_cards();
        self.repair_layout();
        Ok(())
    }

    /// An added basic of kind `i` dropped on `to`'s area (the main deck,
    /// or the sideboard): from nowhere (`from` is `None`, a land icon) it
    /// is one more; the nth one of an area (`from`) moves here. Dropped at
    /// `at` it
    /// lands there and the area becomes custom; else it goes with its
    /// others, or where the area's sort puts it, drawn as `drawn` says.
    pub fn drop_basic(
        &mut self,
        i: usize,
        from: Option<(bool, usize)>,
        to: bool,
        at: Option<Spot>,
        drawn: Option<Drawn>,
    ) -> Result<()> {
        self.repair_layout();
        let slot = Slot::Basic(i);
        if let Some((from, nth)) = from {
            ensure!(self.working.basics_in(from)[i] > 0, "There is no added {} there.", BASICS[i]);
            if from == to {
                if let Some(at) = at {
                    self.layout = self.layout.shown(self);
                    let area = self.layout.area_mut(to);
                    let (column, index) = area.open(at);
                    if let Some(place) = deck_columns::find_copy(&area.columns, &slot, nth) {
                        deck_columns::move_entry(&mut area.columns, place, column, index);
                    }
                    area.sort = Sort::Custom;
                    self.repair_layout();
                }
                return Ok(());
            }
            self.remove_basic(from, i, nth);
        }
        if let Some(at) = at {
            self.layout = self.layout.shown(self);
            let area = self.layout.area_mut(to);
            area.sort = Sort::Custom;
            let (column, index) = area.open(at);
            deck_columns::insert_at(&mut area.columns, slot, column, index);
            self.working.add_basics(to, i, 1);
        } else {
            self.adding(drawn, |d| d.working.add_basics(to, i, 1));
        }
        self.repair_layout();
        Ok(())
    }

    /// Takes the nth added basic of kind `i` out of an area; the others
    /// stay where they lie.
    pub fn remove_basic(&mut self, main: bool, i: usize, nth: usize) {
        self.layout = self.layout.shown(self);
        let area = self.layout.area_mut(main);
        let drawn = area.slots().filter(|slot| *slot == Slot::Basic(i)).count();
        if drawn == self.working.basics_in(main)[i]
            && let Some((column, index)) = deck_columns::find_copy(&area.columns, &Slot::Basic(i), nth)
        {
            area.columns[column].remove(index);
        }
        self.working.add_basics(main, i, -1);
        self.repair_layout();
    }

    /// Whether column `column` of an area has more of a basic land than a
    /// pile, to split ([`Self::split_piles`]).
    pub fn splits(&self, main: bool, column: usize) -> bool {
        let shown = self.layout.shown(self);
        let area = shown.area(main);
        area.sort == Sort::Custom && area.columns.get(column).is_some_and(|column| deck_piles::splits(column))
    }

    /// Splits what is over a pile of each basic land off a column, as if it
    /// were just added.
    pub fn split_piles(&mut self, main: bool, column: usize, drawn: Option<Drawn>) -> Result<()> {
        ensure!(self.splits(main, column), "There is nothing to split in that column.");
        self.layout = self.layout.shown(self);
        deck_piles::cut(&mut self.layout.area_mut(main).columns[column]);
        self.layout = self.layout.laid(self, drawn, false).0;
        self.repair_layout();
        Ok(())
    }

    /// One added basic of kind `i` more in an area, under the nth one.
    pub fn add_basic(&mut self, main: bool, i: usize, nth: usize) {
        self.layout = self.layout.shown(self);
        let area = self.layout.area_mut(main);
        if let Some((column, index)) = deck_columns::find_copy(&area.columns, &Slot::Basic(i), nth) {
            area.columns[column].insert(index, Slot::Basic(i));
        }
        self.working.add_basics(main, i, 1);
        self.repair_layout();
    }
}

/// A layout that doesn't parse (a column that isn't a list, a number for
/// the areas) is dropped and laid out again rather than failing the draft.
pub(super) fn lenient<'de, D: Deserializer<'de>>(d: D) -> Result<Layout, D::Error> {
    Ok(Lenient::<Layout>::deserialize(d)?.or_default())
}

mod group;
pub use group::{Arranged, CopyAt};

#[cfg(test)]
mod tests;
