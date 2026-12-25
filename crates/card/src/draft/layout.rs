//! Where the deck builder draws each card: the main deck and the
//! sideboard as columns of cards, the added basics' stacks among the main
//! deck's, and how each area was last sorted. The deck itself stays
//! `working.main` (in column order, left to right, top to bottom) and the
//! sideboard the pool minus the main deck; a layout only adds where each
//! card sits. A layout read from a shared set is untrusted:
//! [`Draft::repair_layout`] makes it show exactly the deck and sideboard.
//!
//! In the draft file it is `"layout": {"main": {"sort": "custom",
//! "columns": [[12, 40], [], ["Plains"]]}, "side": {...}}`: copy IDs, and
//! the English names of added basics.
use super::{Draft, Id, deck::BASICS};
use crate::{Card, stats};
use anyhow::{Result, ensure};
use serde::de::IgnoredAny;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::HashSet;

/// The most columns an area keeps; a longer layout's extra columns are
/// merged into its last.
pub const MAX_COLUMNS: usize = 16;

/// How an area's columns were laid out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sort {
    /// By mana value, 0 to 6+, then lands.
    #[default]
    Cost,
    /// White, blue, black, red, green, multicolor, colorless, then lands.
    Color,
    /// Arranged by hand.
    Custom,
}

impl Sort {
    pub fn label(self) -> &'static str {
        match self {
            Self::Cost => "By mana cost",
            Self::Color => "By color",
            Self::Custom => "Custom",
        }
    }
}

/// A card in a column: a copy from the pool, or the stack of one kind of
/// added basic land (an index into [`BASICS`]) with all its copies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    Card(Id),
    Basic(usize),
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
        Self {
            sort: raw.sort.map(Lenient::or_default).unwrap_or_default(),
            columns: raw.columns.into_iter().map(|col| col.into_iter().filter_map(slot).collect()).collect(),
        }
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
        self.columns.iter().enumerate().find_map(|(c, col)| col.iter().position(|s| *s == slot).map(|i| (c, i)))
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
    /// Where `slot` is: in the main deck or not, column and position.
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
        let basics = d.working.basics;
        let mut seen = HashSet::new();
        let mut out = Layout::default();
        for is_main in [true, false] {
            let from = self.area(is_main);
            let mut columns: Vec<Vec<Slot>> = from
                .columns
                .iter()
                .map(|col| {
                    col.iter()
                        .copied()
                        .filter(|&slot| {
                            let fits = match slot {
                                Slot::Card(id) => {
                                    id < d.deal.copies.len()
                                        && if is_main {
                                            main.contains(&id)
                                        } else {
                                            pool.contains(&id) && !main.contains(&id)
                                        }
                                }
                                Slot::Basic(i) => is_main && i < BASICS.len() && basics[i] > 0,
                            };
                            fits && seen.insert(slot)
                        })
                        .collect()
                })
                .collect();
            if columns.len() > MAX_COLUMNS {
                let extra: Vec<Slot> = columns.drain(MAX_COLUMNS..).flatten().collect();
                columns[MAX_COLUMNS - 1].extend(extra);
            }
            *out.area_mut(is_main) = Area { sort: from.sort, columns };
        }
        // Missing cards, in the deck's order, then the pool's.
        let mut missing: Vec<(bool, Slot)> = d.working.main.iter().map(|&id| (true, Slot::Card(id))).collect();
        missing.extend((0..BASICS.len()).filter(|&i| basics[i] > 0).map(|i| (true, Slot::Basic(i))));
        missing.extend(d.pool(0).into_iter().filter(|id| !main.contains(id)).map(|id| (false, Slot::Card(id))));
        for (is_main, slot) in missing {
            if let Slot::Card(id) = slot
                && id >= d.deal.copies.len()
            {
                continue;
            }
            if seen.insert(slot) {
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
        let area = self.area_mut(main);
        let land = |s: &Slot| match *s {
            Slot::Card(id) => stats::is_land(d.deal.card(id)),
            Slot::Basic(_) => true,
        };
        let column = if land(&slot) {
            let lands = area
                .columns
                .iter()
                .position(|col| col.iter().any(|s| matches!(s, Slot::Basic(_))))
                .or_else(|| area.columns.iter().position(|col| !col.is_empty() && col.iter().all(land)));
            if lands.is_none() && area.columns.iter().any(|col| !col.is_empty()) && area.columns.len() < MAX_COLUMNS {
                area.columns.push(Vec::new());
                Some(area.columns.len() - 1)
            } else {
                lands
            }
        } else {
            area.columns.iter().rposition(|col| col.iter().any(|s| !land(s)))
        }
        .or_else(|| area.columns.iter().rposition(|col| !col.is_empty()));
        match column {
            Some(c) => area.columns[c].push(slot),
            None if area.columns.is_empty() => area.columns.push(vec![slot]),
            None => area.columns[0].push(slot),
        }
    }
}

/// Which column of a sort a card goes in: 0–6+ or by color, lands last.
fn group(card: &Card, sort: Sort) -> usize {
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

/// A sorted column's heading, from its first card: "2", "6+", "White",
/// "Multicolor", "Lands". A custom column has none.
pub fn heading(d: &Draft, sort: Sort, first: Slot) -> Option<String> {
    let group = match first {
        Slot::Basic(_) => 7,
        Slot::Card(id) => group(d.deal.card(id), sort),
    };
    Some(match (sort, group) {
        (Sort::Custom, _) => return None,
        (_, 7) => "Lands".into(),
        (Sort::Cost, 6) => "6+".into(),
        (Sort::Cost, n) => n.to_string(),
        (Sort::Color, n) => {
            ["White", "Blue", "Black", "Red", "Green", "Multicolor", "Colorless"].get(n).copied()?.into()
        }
    })
}

/// `slots` in the sort's columns, leaving out empty ones. Within a column,
/// by color then name (by cost) or mana value then name (by color); added
/// basics after drafted lands.
fn sorted(d: &Draft, mut slots: Vec<Slot>, sort: Sort) -> Vec<Vec<Slot>> {
    let key = |slot: &Slot| -> (usize, bool, usize, String, usize) {
        match *slot {
            Slot::Card(id) => {
                let card = d.deal.card(id);
                let other =
                    if sort == Sort::Color { card.mana_value().min(6) as usize } else { group(card, Sort::Color) };
                (group(card, sort), false, other, card.name.clone(), id)
            }
            Slot::Basic(i) => (7, true, i, String::new(), 0),
        }
    };
    slots.sort_by_cached_key(key);
    let mut columns: Vec<Vec<Slot>> = Vec::new();
    let mut last = None;
    for slot in slots {
        let g = key(&slot).0;
        if last != Some(g) {
            columns.push(Vec::new());
            last = Some(g);
        }
        columns.last_mut().unwrap().push(slot);
    }
    columns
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
    /// custom; an added basic stays in the main deck.
    pub fn place(&mut self, slot: Slot, main: bool, column: usize, index: usize) -> Result<()> {
        self.repair_layout();
        let (from_main, from_column, from_index) =
            self.layout.find(slot).ok_or_else(|| anyhow::anyhow!("That card isn't in your pool."))?;
        ensure!(main || !matches!(slot, Slot::Basic(_)), "Added basic lands stay in the main deck.");
        let mut index = index;
        if from_main == main && from_column == column && from_index < index {
            index -= 1;
        }
        self.layout.area_mut(from_main).columns[from_column].remove(from_index);
        let area = self.layout.area_mut(main);
        area.sort = Sort::Custom;
        let column = column.min(area.columns.len()).min(MAX_COLUMNS - 1);
        if column == area.columns.len() {
            area.columns.push(Vec::new());
        }
        let col = &mut area.columns[column];
        col.insert(index.min(col.len()), slot);
        let source = self.layout.area(from_main);
        if from_main != main && source.sort != Sort::Custom {
            let columns = sorted(self, source.slots().collect(), source.sort);
            self.layout.area_mut(from_main).columns = columns;
        }
        self.working.main = self.layout.main_cards();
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
