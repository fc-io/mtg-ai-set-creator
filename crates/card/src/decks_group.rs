//! Several copies of a deck's cards at once ([`CopyAt`]): moved, added or
//! removed together, as one change. They keep their order, and in a free
//! area how they lie to each other. A move holds the same copies before
//! and after, or fails and changes nothing.
use super::*;
pub use crate::deck_rows::Cell;
use std::collections::HashSet;

/// Copy `nth` of `slot` in `part`, as [`DeckFile::shown_layout`] has them.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CopyAt {
    pub part: Part,
    pub slot: Slot,
    pub nth: usize,
}

/// Where in a part copies are put.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum To {
    /// Where the part puts them, drawn so large if it shows: with their
    /// others, in piles of their own ([`deck_piles`]), or where its sort does.
    Own(Option<Drawn>),
    /// Together, before position `.1` of column `.0` (past the end: at the
    /// bottom; past the last column: a new one).
    Column(usize, usize),
    /// Together, at a place in the rows, as drawn.
    Cell(Cell),
    /// The `held`th of them at `x`, `y` of a free area, the others as they
    /// lie to it. An area that was sorted or in columns becomes one arranged
    /// by hand and free, every other card where it was `drawn`.
    Free { x: f32, y: f32, held: usize, drawn: Option<Drawn> },
}

/// Where a copy lies in a free area, in its points.
fn spot(area: &Area, slot: &Slot, nth: usize) -> (f32, f32) {
    area.nth_place(slot, nth).map(|i| (area.places[i].1, area.places[i].2)).unwrap_or_default()
}

impl Area {
    /// Takes `copies` (as the nth of their slot) out.
    fn take_all(&mut self, copies: &HashSet<(Slot, usize)>) {
        deck_columns::take_copies(&mut self.columns, copies);
        let mut seen: HashMap<Slot, usize> = HashMap::new();
        self.places.retain(|(slot, ..)| {
            let nth = seen.entry(slot.clone()).or_default();
            *nth += 1;
            !copies.contains(&(slot.clone(), *nth - 1))
        });
    }
}

impl DeckFile {
    /// Every copy `part` shows, in reading order: column by column, top to
    /// bottom; in a free area arranged by hand row by row.
    pub fn copies_shown(&self, part: Part, cards: &BTreeMap<String, Card>) -> Vec<CopyAt> {
        let shown = self.shown_layout(cards);
        let area = shown.area(part);
        let mut seen: HashMap<&Slot, usize> = HashMap::new();
        let mut copy = |slot| {
            let nth = seen.entry(slot).or_default();
            *nth += 1;
            CopyAt { part, slot: slot.clone(), nth: *nth - 1 }
        };
        if !area.keeps_places() {
            return area.columns.iter().flatten().map(copy).collect();
        }
        let mut lying: Vec<_> = area.places.iter().map(|(slot, x, y)| ((*y, *x), copy(slot))).collect();
        lying.sort_by(|(a, _), (b, _)| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        lying.into_iter().map(|(_, copy)| copy).collect()
    }

    /// Moves `copies` to `to`, together; where they are then, in their
    /// order.
    pub fn move_copies(
        &mut self,
        copies: &[CopyAt],
        to: Part,
        at: To,
        cards: &BTreeMap<String, Card>,
    ) -> Result<Vec<CopyAt>> {
        let copies = copies.iter().map(|copy| (Some(copy.part), copy.slot.clone(), copy.nth)).collect();
        self.put_copies(copies, to, at, cards)
    }

    /// Adds a copy of each of `slots` to `to`, together; where they are
    /// then.
    pub fn add_copies(
        &mut self,
        slots: &[Slot],
        to: Part,
        at: To,
        cards: &BTreeMap<String, Card>,
    ) -> Result<Vec<CopyAt>> {
        self.put_copies(slots.iter().map(|slot| (None, slot.clone(), 0)).collect(), to, at, cards)
    }

    /// One copy more of each of `copies`, in its section, below it as
    /// [`Self::add_copy`] puts one; where the new ones are. All, or none if
    /// one of them has no room.
    pub fn duplicate_copies(&mut self, copies: &[CopyAt], cards: &BTreeMap<String, Card>) -> Result<Vec<CopyAt>> {
        let mut deck = self.clone();
        let mut shown = deck.shown_layout(cards);
        let mut stacks: Vec<(Part, &Slot, Vec<usize>)> = Vec::new();
        for CopyAt { part, slot, nth } in copies {
            match stacks.iter_mut().find(|(p, s, _)| p == part && *s == slot) {
                Some((.., all)) if all.contains(nth) => {}
                Some((.., all)) => all.push(*nth),
                None => stacks.push((*part, slot, vec![*nth])),
            }
        }
        let mut now = Vec::new();
        for (part, slot, all) in stacks {
            let (had, n) = (deck.stack_count(part, slot), all.len() as u32);
            let most = MAX_COUNT.saturating_sub(had);
            ensure!(n <= most, "The {} can't have more than {MAX_COUNT} copies of a card.", part.title());
            let area = shown.area_mut(part);
            let new = if area.keeps_places() {
                let new = deck_piles::double_free(&mut area.places, slot, &all);
                area.places.iter_mut().for_each(|place| place.2 = place.2.min(FREE_MAX));
                new
            } else {
                deck_columns::double(&mut area.columns, slot, &all)
            };
            let new = new.context("That card isn't in this part of the deck.")?;
            deck.add_slot(part, slot, n as i32);
            ensure!(deck.stack_count(part, slot) == had + n, "The {} has no room for more cards.", part.title());
            now.extend(new.into_iter().map(|nth| CopyAt { part, slot: slot.clone(), nth }));
        }
        deck.layout = shown.stored();
        deck.repair_layout(cards);
        *self = deck;
        Ok(now)
    }

    /// Takes `copies` out; the others stay where they lie.
    pub fn remove_copies(&mut self, copies: &[CopyAt], cards: &BTreeMap<String, Card>) -> Result<()> {
        let mut deck = self.clone();
        let mut shown = deck.shown_layout(cards);
        let copies: Vec<_> = copies.iter().map(|copy| (Some(copy.part), copy.slot.clone(), copy.nth)).collect();
        deck.take_out(&copies, None, &mut shown)?;
        deck.layout = shown.stored();
        deck.repair_layout(cards);
        *self = deck;
        Ok(())
    }

    /// Takes the copies that are in a part out of `shown`, and out of its
    /// list unless it is `home`, where they stay.
    fn take_out(
        &mut self,
        copies: &[(Option<Part>, Slot, usize)],
        home: Option<Part>,
        shown: &mut DeckLayout,
    ) -> Result<()> {
        for part in Part::ALL {
            let from: Vec<_> = copies.iter().filter(|(from, ..)| *from == Some(part)).collect();
            let gone: HashSet<(Slot, usize)> = from.iter().map(|(_, slot, nth)| (slot.clone(), *nth)).collect();
            let mut counts: HashMap<&Slot, u32> = HashMap::new();
            gone.iter().for_each(|(slot, _)| *counts.entry(slot).or_default() += 1);
            for (slot, n) in counts {
                ensure!(self.stack_count(part, slot) >= n, "That card isn't in this part of the deck.");
                if home != Some(part) {
                    self.add_slot(part, slot, -(n as i32));
                }
            }
            shown.area_mut(part).take_all(&gone);
        }
        Ok(())
    }

    pub(super) fn put_copies(
        &mut self,
        mut copies: Vec<(Option<Part>, Slot, usize)>,
        to: Part,
        at: To,
        cards: &BTreeMap<String, Card>,
    ) -> Result<Vec<CopyAt>> {
        let mut deck = self.clone();
        // Which copy of `to` each is once its layout is the one asked for.
        let mut now: HashMap<(Slot, usize), usize> = HashMap::new();
        match at {
            To::Free { drawn, .. } if !deck.layout.area(to).keeps_places() => {
                deck.arrange(to, Some(Sort::Custom), Some(Spread::Free), drawn, cards);
            }
            To::Column(..) | To::Cell(_) if deck.layout.area(to).is_free() => {
                for (slot, was, is) in deck.arrange(to, None, Some(Spread::Columns), None, cards) {
                    now.insert((slot, was), is);
                }
            }
            _ => {}
        }
        let mut shown = deck.shown_layout(cards);
        // Past a card's last copy is its last; each once.
        let mut once = HashSet::new();
        for (from, slot, nth) in &mut copies {
            if let Some(from) = *from {
                let drawn = shown.area(from).columns.iter().flatten().filter(|s| *s == slot).count();
                ensure!(drawn > 0, "That card isn't in this part of the deck.");
                *nth = (*nth).min(drawn - 1);
                if from == to {
                    *nth = now.get(&(slot.clone(), *nth)).copied().unwrap_or(*nth);
                }
            }
        }
        copies.retain(|copy| copy.0.is_none() || once.insert(copy.clone()));
        // Those there already stay where the part has them.
        let staying: Vec<(Slot, usize)> = match at {
            To::Own(_) => copies.extract_if(.., |copy| copy.0 == Some(to)).map(|(_, slot, nth)| (slot, nth)).collect(),
            _ => Vec::new(),
        };
        let spots = spots(&copies, at, &shown);
        // A place in the columns, made if it isn't there yet.
        let spot = match at {
            To::Column(column, index) => Some(Spot::Flat(column, index)),
            To::Cell(cell) => Some(Spot::Cell(cell)),
            To::Own(_) | To::Free { .. } => None,
        };
        let spot = spot.map(|spot| shown.area_mut(to).open(spot));
        let before = match spot {
            Some((column, index)) => {
                let moved = |(c, i): (usize, usize)| c == column && i < index;
                let here = copies.iter().filter(|(from, ..)| *from == Some(to));
                let columns = &shown.area(to).columns;
                here.filter_map(|(_, slot, nth)| deck_columns::find_copy(columns, slot, *nth))
                    .filter(|&p| moved(p))
                    .count()
            }
            _ => 0,
        };
        deck.take_out(&copies, Some(to), &mut shown)?;
        let mut coming: Vec<(&Slot, u32)> = Vec::new();
        for (_, slot, _) in copies.iter().filter(|(from, ..)| *from != Some(to)) {
            match coming.iter_mut().find(|(s, _)| *s == slot) {
                Some((_, n)) => *n += 1,
                None => coming.push((slot, 1)),
            }
        }
        for (slot, n) in coming {
            let room = MAX_COUNT.saturating_sub(deck.stack_count(to, slot));
            ensure!(n <= room, "The {} can't have more than {MAX_COUNT} copies of a card.", to.title());
            deck.add_slot(to, slot, n as i32);
            ensure!(deck.stack_count(to, slot) >= n, "The {} has no room for more cards.", to.title());
        }
        let slots: Vec<Slot> = copies.into_iter().map(|(_, slot, _)| slot).collect();
        let area = shown.area_mut(to);
        let put = match at {
            To::Column(..) | To::Cell(_) => {
                let (column, index) = spot.unwrap_or_default();
                area.set(Sort::Custom, Spread::Columns);
                deck_columns::insert_run(&mut area.columns, &slots, column, index.saturating_sub(before))
            }
            To::Free { .. } => {
                for (slot, (x, y)) in slots.iter().zip(spots) {
                    area.places.push((slot.clone(), x.clamp(-FREE_MAX, FREE_MAX), y.clamp(-FREE_MAX, FREE_MAX)));
                }
                let places: Vec<&Slot> = area.places.iter().map(|(slot, ..)| slot).collect();
                let new = places.len() - slots.len();
                let nth = |i: usize| places[..i].iter().filter(|slot| **slot == places[i]).count();
                (new..places.len()).map(|i| (places[i].clone(), nth(i))).collect()
            }
            To::Own(_) => {
                area.trim();
                Vec::new()
            }
        };
        let put = match at {
            To::Own(drawn) => {
                let old = shown.area(to).columns.clone();
                let mut areas = [None; 3];
                areas[to as usize] = drawn;
                let (now, added) = deck.laid(&shown, cards, areas, false);
                let put = match &added[to as usize] {
                    Some(added) => added.follow(&staying),
                    None => deck_columns::follow(&old, &now.area(to).columns, &staying),
                };
                deck.keep_layout(now);
                put
            }
            _ => {
                deck.layout = shown.stored();
                deck.repair_layout(cards);
                put
            }
        };
        *self = deck;
        Ok(put.into_iter().map(|(slot, nth)| CopyAt { part: to, slot, nth }).collect())
    }
}

/// Where each of `copies` goes in a free area: as it lies to the held one
/// in their own part; those of other parts, and new ones, below it.
fn spots(copies: &[(Option<Part>, Slot, usize)], at: To, shown: &DeckLayout) -> Vec<(f32, f32)> {
    let To::Free { x, y, held, drawn } = at else { return Vec::new() };
    let mut shown = shown.clone();
    for part in Part::ALL {
        let area = shown.area_mut(part);
        if !area.keeps_places() {
            area.places = area.places_of_columns(drawn);
        }
    }
    let Some((home, slot, nth)) = copies.get(held).or(copies.first()) else { return Vec::new() };
    let lies = |from: Part, slot: &Slot, nth: usize| spot(shown.area(from), slot, nth);
    let origin = home.map(|home| lies(home, slot, *nth)).unwrap_or_default();
    let mut below = 0.;
    copies
        .iter()
        .enumerate()
        .map(|(i, (from, slot, nth))| match from {
            Some(from) if Some(*from) == *home => {
                let (a, b) = lies(*from, slot, *nth);
                (x + (a - origin.0), y + (b - origin.1))
            }
            _ if i == held => (x, y),
            _ => {
                below += LINE;
                (x, y + below)
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "decks_group_tests.rs"]
mod tests;
