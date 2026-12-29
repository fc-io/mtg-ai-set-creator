//! Cards put in a column and row of a section by name rather than by
//! hand ([`DeckFile::place_cards`]): what the agent does when asked for
//! "removal in column 3". As a drag does, it makes the section one arranged
//! in columns, and everything not named stays where it lies.
use super::*;
use crate::deck_rows::{Cell, MAX_PER_ROW, MAX_ROWS};

impl DeckFile {
    /// The cards `part` shows, row by row, each row's columns left to right
    /// and each column top to bottom. `across`: the columns a row is drawn
    /// with, for a part that keeps no rows of its own (none: one row). A free
    /// part has none.
    pub fn rows_shown(&self, part: Part, across: Option<usize>, cards: &BTreeMap<String, Card>) -> Vec<Vec<Vec<Slot>>> {
        let shown = self.shown_layout(cards);
        let area = shown.area(part);
        if area.is_free() {
            return Vec::new();
        }
        let rows = area.rows_across(across);
        deck_rows::starts(&rows).zip(&rows).map(|(start, n)| area.columns[start..start + n].to_vec()).collect()
    }

    /// Sees to it that the cards of each of `places` lie in its column and
    /// row of `part`, under what is there: where each is now, and whether
    /// any card had to move for it. Those there already stay, those an
    /// earlier place got are left to it (two of four in one column, two in
    /// another), and every card not named keeps its place. A row past the
    /// last is the one after it. Never makes or takes a copy; an error
    /// changes nothing. `across`: as in [`Self::rows_shown`].
    pub fn place_cards(
        &mut self,
        part: Part,
        places: &[Place],
        across: Option<usize>,
        cards: &BTreeMap<String, Card>,
    ) -> Result<Vec<Placed>> {
        let mut deck = self.clone();
        let mut settled: Settled = HashMap::new();
        let placed = places.iter().map(|place| deck.place_one(part, place, across, &mut settled, cards));
        let placed = placed.collect::<Result<Vec<_>>>()?;
        if placed.iter().any(|placed| placed.moved) {
            *self = deck;
        }
        Ok(placed)
    }

    fn place_one(
        &mut self,
        part: Part,
        place: &Place,
        across: Option<usize>,
        settled: &mut Settled,
        cards: &BTreeMap<String, Card>,
    ) -> Result<Placed> {
        let title = part.title();
        let many_rows = || format!("{title} has at most {MAX_ROWS} rows");
        let many_columns = || format!("{title} has at most {MAX_PER_ROW} columns in a row");
        ensure!(place.row < MAX_ROWS, many_rows());
        ensure!(place.column.is_none_or(|column| column < MAX_PER_ROW), many_columns());
        ensure!(!self.layout.area(part).is_free(), "{title} is arranged freely, so it has no columns");
        let rows = self.rows_shown(part, across, cards);
        let row = place.row.min(rows.len());
        ensure!(row < MAX_ROWS, many_rows());
        let own: &[Vec<Slot>] = rows.get(row).map_or(&[], Vec::as_slice);
        let free = || own.iter().rposition(|column| !column.is_empty()).map_or(0, |last| last + 1);
        let column = place.column.unwrap_or_else(free);
        let here = |at: (usize, usize)| at.0 == row && place.column.is_none_or(|column| at.1 == column);
        let mut moving = Vec::new();
        for (slot, count) in &place.cards {
            let name = match slot {
                Slot::Card(key) => key.as_str(),
                Slot::Basic(index) => basic_name(*index),
            };
            let held = self.stack_count(part, slot);
            ensure!(held > 0, "{title} has no {name}");
            ensure!(*count != Some(0), "a count of {name} is at least 1");
            let asked = count.unwrap_or(held);
            ensure!(asked <= held, "{title} has {held} {name}, not {asked}");
            // Where each copy lies, in the order they are counted, but
            // those an earlier place got.
            let taken = settled.entry(slot.clone()).or_default();
            let mut left = if count.is_some() { taken.clone() } else { HashMap::new() };
            let mut copies: Vec<(usize, (usize, usize))> = Vec::new();
            let lying = rows.iter().enumerate().flat_map(|(r, row)| {
                row.iter().enumerate().flat_map(move |(c, col)| col.iter().map(move |slot| ((r, c), slot)))
            });
            for (nth, (at, _)) in lying.filter(|(_, lies)| *lies == slot).enumerate() {
                match left.get_mut(&at).filter(|n| **n > 0) {
                    Some(n) => *n -= 1,
                    None => copies.push((nth, at)),
                }
            }
            if count.is_none() {
                taken.clear();
            }
            let wanted = count.map_or(copies.len(), |count| count as usize);
            ensure!(wanted <= copies.len(), "{title} has {held} {name}, too few for every place they are put in");
            let (stay, others): (Vec<_>, Vec<_>) = copies.into_iter().partition(|(_, at)| here(*at));
            for (_, at) in stay.iter().take(wanted) {
                *taken.entry(*at).or_default() += 1;
            }
            // The last ones: a pile keeps its top.
            let missing = wanted.saturating_sub(stay.len());
            *taken.entry((row, column)).or_default() += missing;
            let from = others.into_iter().rev().take(missing).rev();
            moving.extend(from.map(|(nth, _)| CopyAt { part, slot: slot.clone(), nth }));
        }
        let moved = !moving.is_empty();
        if moved {
            ensure!(column < MAX_PER_ROW, many_columns());
            let per_row = across.unwrap_or(MAX_PER_ROW);
            self.move_copies(
                &moving,
                part,
                To::Cell(Cell { row: row as i32, column: column as i32, index: usize::MAX, per_row }),
                cards,
            )?;
        }
        Ok(Placed { row, column, moved })
    }
}

/// Cards for a column and row of a section, both from 0, each with how many
/// copies (every one for `None`). Without a column, those in the row stay
/// and the others go together in a column after its last card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub cards: Vec<(Slot, Option<u32>)>,
    pub row: usize,
    pub column: Option<usize>,
}

/// Where the cards of a [`Place`] are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    pub row: usize,
    pub column: usize,
    /// Whether any had to move.
    pub moved: bool,
}

/// How many copies of each card the places so far got, by row and column.
type Settled = HashMap<Slot, HashMap<(usize, usize), usize>>;

impl Area {
    /// How many columns each row has, drawn with `across` to a row when it
    /// keeps none.
    fn rows_across(&self, across: Option<usize>) -> Vec<usize> {
        self.rows.clone().unwrap_or_else(|| deck_rows::wrapped(self.columns.len(), across.unwrap_or(MAX_PER_ROW)))
    }
}

#[cfg(test)]
#[path = "decks_place_tests.rs"]
mod tests;
