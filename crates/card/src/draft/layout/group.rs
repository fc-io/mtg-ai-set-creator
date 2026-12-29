//! Several cards of the deck area at once: moved together, as one change.
//! A pool has the cards that were drafted, so a move only says which side
//! each is on: the pool and the number of added basics stay as they were.
use super::*;
use crate::draft::Build;

/// Copy `.2` of the slot `.1` in the main deck (`.0`) or the sideboard, as
/// [`Layout::shown`] has them.
pub type CopyAt = (bool, Slot, usize);

/// The deck area's cards at one moment, for undo ([`crate::steps`]): what
/// is in the deck and where each card lies, not the draft around it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Arranged {
    main: Vec<Id>,
    basics: [usize; 5],
    side_basics: [usize; 5],
    layout: Layout,
}

impl Arranged {
    /// A card drafted to the main deck since: it is there at any step.
    pub fn picked(&mut self, id: Id) {
        self.main.push(id);
    }

    /// Whether the main deck and the added basics are the same as in
    /// `other`, wherever they lie.
    pub fn same_cards(&self, other: &Arranged) -> bool {
        let ids = |at: &Arranged| at.main.iter().copied().collect::<HashSet<Id>>();
        (self.basics, self.side_basics) == (other.basics, other.side_basics) && ids(self) == ids(other)
    }
}

impl Draft {
    /// The deck area's cards now.
    pub fn arranged(&self) -> Arranged {
        let layout = self.layout.repaired(self);
        let Build { basics, side_basics, .. } = self.working;
        Arranged { main: layout.main_cards(), basics, side_basics, layout }
    }

    /// The cards of your pool that weren't in it `at` an earlier moment.
    pub fn drafted_since(&self, at: &Arranged) -> HashSet<Id> {
        let known = [true, false].into_iter().flat_map(|main| at.layout.area(main).slots());
        let known: HashSet<Slot> = known.collect();
        self.pool(0).into_iter().filter(|&id| !known.contains(&Slot::Card(id))).collect()
    }

    /// The cards `at` an earlier moment with those drafted since, on the side
    /// they are now: what a deck was, had they been there.
    pub fn since(&self, at: &Arranged) -> Arranged {
        let new = self.drafted_since(at);
        let mut at = at.clone();
        self.working.main.iter().filter(|id| new.contains(id)).for_each(|&id| at.picked(id));
        let mut d = self.clone();
        d.arrange(at);
        d.arranged()
    }

    /// Puts the deck area's cards as they were `at` a moment.
    pub fn arrange(&mut self, at: Arranged) {
        let Arranged { main, basics, side_basics, layout } = at;
        (self.working.main, self.working.basics, self.working.side_basics) = (main, basics, side_basics);
        self.layout = layout;
        self.repair_layout();
    }

    /// Every copy the main deck or the sideboard shows, in reading order.
    pub fn copies_shown(&self, main: bool) -> Vec<CopyAt> {
        let mut seen: HashMap<Slot, usize> = HashMap::new();
        let copy = |slot| {
            let nth = seen.entry(slot).or_default();
            *nth += 1;
            (main, slot, *nth - 1)
        };
        self.layout.shown(self).area(main).slots().map(copy).collect()
    }

    /// Moves `copies` to the main deck (`to`) or the sideboard, together:
    /// to a place in its columns, or (`None`) where the area puts them, drawn
    /// as `drawn` says. Where they are then.
    pub fn move_copies(
        &mut self,
        copies: &[CopyAt],
        to: bool,
        at: Option<Spot>,
        drawn: Option<Drawn>,
    ) -> Result<Vec<CopyAt>> {
        let mut d = self.clone();
        d.repair_layout();
        let mut shown = d.layout.shown(&d);
        let mut once = HashSet::new();
        let mut copies: Vec<CopyAt> = copies.iter().copied().filter(|copy| once.insert(*copy)).collect();
        for (from, slot, nth) in &copies {
            let there = deck_columns::find_copy(&shown.area(*from).columns, slot, 0).is_some();
            let enough = match slot {
                Slot::Card(_) => *nth == 0,
                Slot::Basic(i) => *nth < d.working.basics_in(*from)[*i],
            };
            ensure!(there && enough, "That card isn't there any more.");
        }
        // Those there already stay where the area has them.
        let staying: Vec<(Slot, usize)> = match at {
            None => copies.extract_if(.., |copy| copy.0 == to).map(|(_, slot, nth)| (slot, nth)).collect(),
            Some(_) => Vec::new(),
        };
        let at = at.map(|spot| shown.area_mut(to).open(spot));
        let before = at.map_or(0, |(column, index)| {
            let here = copies.iter().filter(|copy| copy.0 == to);
            let places = here.filter_map(|(_, s, nth)| deck_columns::find_copy(&shown.area(to).columns, s, *nth));
            places.filter(|&(c, i)| c == column && i < index).count()
        });
        for from in [true, false] {
            let gone: HashSet<(Slot, usize)> =
                copies.iter().filter(|copy| copy.0 == from).map(|&(_, slot, nth)| (slot, nth)).collect();
            deck_columns::take_copies(&mut shown.area_mut(from).columns, &gone);
        }
        for &(from, slot, _) in copies.iter().filter(|copy| copy.0 != to) {
            match slot {
                Slot::Card(id) if to => d.working.main.push(id),
                Slot::Card(id) => d.working.main.retain(|&other| other != id),
                Slot::Basic(i) => {
                    let sum = |d: &Draft| d.working.basics[i] + d.working.side_basics[i];
                    let was = sum(&d);
                    d.working.add_basics(from, i, -1);
                    d.working.add_basics(to, i, 1);
                    ensure!(sum(&d) == was, "There is no room for more {} there.", BASICS[i]);
                }
            }
        }
        let slots: Vec<Slot> = copies.iter().map(|copy| copy.1).collect();
        let area = shown.area_mut(to);
        let put = at.map(|(column, index)| {
            area.sort = Sort::Custom;
            deck_columns::insert_run(&mut area.columns, &slots, column, index.saturating_sub(before))
        });
        if put.is_none() {
            area.trim();
        }
        let old = area.columns.clone();
        d.layout = shown;
        let put = put.unwrap_or_else(|| {
            let (now, added) = d.layout.laid(&d, drawn, false);
            let put = match &added[usize::from(!to)] {
                Some(added) => added.follow(&staying),
                None => deck_columns::follow(&old, &now.area(to).columns, &staying),
            };
            d.layout = now;
            put
        });
        d.repair_layout();
        *self = d;
        Ok(put.into_iter().map(|(slot, nth)| (to, slot, nth)).collect())
    }

    /// One more of each added basic land among `copies`, below it as
    /// [`Self::add_basic`] puts one; where the new ones are. The pool's cards
    /// are as many as were drafted, so there is never one more of them.
    pub fn duplicate_basics(&mut self, copies: &[CopyAt]) -> Result<Vec<CopyAt>> {
        let mut d = self.clone();
        d.layout = d.layout.shown(&d);
        let mut now = Vec::new();
        for main in [true, false] {
            for i in 0..deck::BASICS.len() {
                let slot = Slot::Basic(i);
                let of = copies.iter().filter(|copy| (copy.0, copy.1) == (main, slot));
                let all: Vec<usize> = of.map(|copy| copy.2).collect();
                let new = deck_columns::double(&mut d.layout.area_mut(main).columns, &slot, &all);
                let new = new.context("That card isn't there any more.")?;
                let room = deck::MAX_BASICS.saturating_sub(d.working.basics_in(main)[i]);
                ensure!(new.len() <= room, "At most {} of a basic land can be added.", deck::MAX_BASICS);
                d.working.add_basics(main, i, new.len() as i32);
                now.extend(new.into_iter().map(|nth| (main, slot, nth)));
            }
        }
        ensure!(!now.is_empty(), "Only added basic lands can be duplicated: the other cards are your pool's.");
        d.repair_layout();
        *self = d;
        Ok(now)
    }

    /// Takes `copies` out of the deck: added basics go, the main deck's
    /// cards go to the sideboard (the pool keeps what was drafted), the
    /// sideboard's stay.
    pub fn remove_copies(&mut self, copies: &[CopyAt]) -> Result<()> {
        let mut d = self.clone();
        let (basics, cards): (Vec<CopyAt>, Vec<CopyAt>) =
            copies.iter().copied().partition(|copy| matches!(copy.1, Slot::Basic(_)));
        // From the last, so that none before it changes its number.
        let mut basics = basics;
        basics.sort_by_key(|copy| std::cmp::Reverse(copy.2));
        basics.dedup();
        for (main, slot, nth) in basics {
            if let Slot::Basic(i) = slot {
                ensure!(nth < d.working.basics_in(main)[i], "That card isn't there any more.");
                d.remove_basic(main, i, nth);
            }
        }
        d.move_copies(&cards, false, None, None)?;
        *self = d;
        Ok(())
    }
}

#[cfg(test)]
#[path = "group_tests.rs"]
mod tests;
