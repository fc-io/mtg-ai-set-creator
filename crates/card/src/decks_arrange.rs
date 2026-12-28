//! What a section's Sort and Layout dropdowns do ([`DeckFile::arrange`]):
//! any sort in columns or anywhere, the cards staying where they are drawn
//! as well as the one can have what the other had.
use super::*;
use crate::deck_free::{CardSize, snap};

/// Copies a change of layout counts otherwise: which one of its slot each was
/// (`.1`) and is now (`.2`).
pub type Moved = Vec<(Slot, usize, usize)>;

impl DeckFile {
    /// Sorts `part`, in the layout it has; [`Sort::Custom`] keeps it as it
    /// shows now, to arrange by hand.
    pub fn sort_area(&mut self, part: Part, sort: Sort, cards: &BTreeMap<String, Card>) {
        self.arrange(part, Some(sort), None, None, cards);
    }

    /// Lays `part` out by another sort, on another surface, or both; what is
    /// `None` stays as it is. `drawn`: how it shows, if it does.
    ///
    /// - A sorted area is laid out by its sort, in either layout.
    /// - One arranged by hand from now on keeps every card where it is drawn:
    ///   in columns those columns and rows, free each card's place, and how
    ///   wide it is.
    /// - From free to columns, by hand, the cards get the columns and rows
    ///   that keep their placement best ([`snap`]): which copy each is then is
    ///   told, where that isn't the same.
    pub fn arrange(
        &mut self,
        part: Part,
        sort: Option<Sort>,
        spread: Option<Spread>,
        drawn: Option<Drawn>,
        cards: &BTreeMap<String, Card>,
    ) -> Moved {
        let mut shown = self.shown_layout(cards);
        let area = shown.area_mut(part);
        area.lie(drawn);
        let (sort, spread) = (sort.unwrap_or(area.sort), spread.unwrap_or(area.spread));
        let mut moved = Moved::new();
        match (sort, spread) {
            (Sort::Custom, Spread::Columns) if area.keeps_places() => {
                let size = area.card_width.map(CardSize::of_width).or(drawn.and_then(|drawn| drawn.card));
                let at: Vec<(f32, f32)> = area.places.iter().map(|(_, x, y)| (*x, *y)).collect();
                let (columns, rows) = snap(&at, size.unwrap_or_default().into());
                moved = area.recounted(columns.iter().flatten().copied());
                let column = |cards: Vec<usize>| cards.into_iter().map(|i| area.places[i].0.clone()).collect();
                area.columns = columns.into_iter().map(column).collect();
                area.set(sort, spread);
                area.rows = Some(rows);
            }
            (Sort::Custom, Spread::Columns) => {
                let sorted = area.sort != Sort::Custom;
                area.set(sort, spread);
                if let (true, Some(drawn)) = (sorted, drawn) {
                    area.rows = Some(deck_rows::wrapped(area.columns.len(), drawn.columns));
                }
            }
            (Sort::Custom, Spread::Free) => {
                if !area.keeps_places() {
                    area.places = area.places_of_columns(drawn);
                    area.card_width = drawn.and_then(|drawn| drawn.card).map(|card| tenth(card.width()));
                }
                area.set(sort, spread);
            }
            _ => area.set(sort, spread),
        }
        self.layout = shown.stored();
        self.repair_layout(cards);
        moved
    }
}

impl Area {
    /// Which copy of its slot each card of `places` is, taken in `order`
    /// (every index once), where it is another.
    fn recounted(&self, order: impl Iterator<Item = usize>) -> Moved {
        let count = |order: &mut dyn Iterator<Item = usize>| {
            let mut seen: HashMap<&Slot, usize> = HashMap::new();
            let mut nth = vec![0; self.places.len()];
            for i in order {
                let n = seen.entry(&self.places[i].0).or_default();
                nth[i] = *n;
                *n += 1;
            }
            nth
        };
        let was = count(&mut (0..self.places.len()));
        let is = count(&mut order.into_iter());
        let cards = self.places.iter().zip(was.into_iter().zip(is));
        cards.filter(|(_, (was, is))| was != is).map(|((slot, ..), (was, is))| (slot.clone(), was, is)).collect()
    }
}

#[cfg(test)]
#[path = "decks_arrange_tests.rs"]
mod tests;
