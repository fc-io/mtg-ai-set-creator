//! Which basic land a deck gets when one is added by its land alone: a real
//! card of the format's sets when one has it, else the preset
//! ([`Slot::Basic`]).
//!
//! The land icons take one at random of all the printings the sets have
//! ([`BasicLands::random`]). Everything else (Quick add, a list that names no
//! set, Suggest Lands, the agent's "10 Mountain") takes the first of these
//! there is, so that the same deck always gets the same one
//! ([`BasicLands::pick`]):
//!
//! 1. the one the deck has the most copies of;
//! 2. the one of the set its other basic lands are from;
//! 3. the one of the set most of its cards are from;
//! 4. the one of the newest set (a set of one's own has no date and is newer
//!    than any Magic set), then of the format's first.
//!
//! A set with several arts of a land gives the one with the lowest collector
//! number.
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};

use super::{Basics, DeckFile, Part, Slot, split_key, suggest_basics};
use crate::draft::deck::BASICS;
use crate::print_run::sheets::Rng;
use crate::{Card, SetMeta, stats};

/// Which of the five ordinary basic lands `card` is, by its English name: a
/// basic called otherwise ("Snowy Peak") is a card of its own.
pub fn basic_index(card: &Card) -> Option<usize> {
    BASICS.iter().position(|name| *name == card.name).filter(|_| stats::is_basic_land(card))
}

/// Where a printing comes among its set's: by the number in its collector
/// number, then the rest of that (`12`, `12a`), then its key.
fn order<'a>(key: &'a str, card: &'a Card) -> (u32, &'a str, &'a str) {
    let number = card.collector_number.as_deref().unwrap_or_default().trim();
    let digits = number.find(|c: char| !c.is_ascii_digit()).unwrap_or(number.len());
    (number[..digits].parse().unwrap_or(u32::MAX), &number[digits..], key)
}

/// Each basic land's first printing among `cards`, those of one set.
pub fn first_printings<'a>(cards: impl Iterator<Item = (&'a str, &'a Card)>) -> [Option<(&'a str, &'a Card)>; 5] {
    let mut out = [None; 5];
    for (key, card) in cards {
        let Some(index) = basic_index(card) else { continue };
        if out[index].is_none_or(|(old, first)| order(key, card) < order(old, first)) {
            out[index] = Some((key, card));
        }
    }
    out
}

/// The basic lands of a format's sets.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BasicLands {
    /// In the order they are taken in when nothing about the deck says
    /// which: the newest first.
    sets: Vec<SetLands>,
}

#[derive(Clone, Debug, PartialEq)]
struct SetLands {
    code: String,
    /// The keys of each land's printings, the first ([`order`]) first.
    lands: [Vec<String>; 5],
}

impl BasicLands {
    /// Those among `cards` (by key) of the format's `sets`; `metas` are the
    /// sets' settings, by code.
    pub fn new(cards: &BTreeMap<String, Card>, metas: &BTreeMap<String, SetMeta>, sets: &[String]) -> BasicLands {
        let mut by_set: HashMap<&str, Vec<(&str, &Card)>> = HashMap::new();
        for (key, card) in cards {
            if let (Some(_), Some((code, _))) = (basic_index(card), split_key(key)) {
                by_set.entry(code).or_default().push((key, card));
            }
        }
        let mut out: Vec<SetLands> = Vec::new();
        for code in sets {
            let Some(mut own) = by_set.remove(code.as_str()) else { continue };
            own.sort_by(|a, b| order(a.0, a.1).cmp(&order(b.0, b.1)));
            let of = |index| own.iter().filter(move |(_, card)| basic_index(card) == Some(index));
            let lands = std::array::from_fn(|index| of(index).map(|(key, _)| (*key).to_owned()).collect());
            out.push(SetLands { code: code.clone(), lands });
        }
        // `None`, a set of one's own, first; those of a day as the format
        // has them.
        out.sort_by_cached_key(|set| {
            let released = metas.get(&set.code).and_then(crate::magic_set::released);
            (released.is_some(), Reverse(released))
        });
        BasicLands { sets: out }
    }

    fn allows(&self, key: &str) -> bool {
        split_key(key).is_some_and(|(code, _)| self.sets.iter().any(|set| set.code == code))
    }

    /// What `deck` gets for each of the five lands. `cards` are the deck's.
    pub fn picks(&self, deck: &DeckFile, cards: &BTreeMap<String, Card>) -> [Slot; 5] {
        if self.sets.is_empty() {
            return std::array::from_fn(Slot::Basic);
        }
        // The deck's copies of each printing, and of its basic lands and
        // other cards by set.
        let mut held: [Vec<(String, u32)>; 5] = Default::default();
        let (mut basics, mut others) = (HashMap::<String, u32>::new(), HashMap::<String, u32>::new());
        for part in Part::ALL {
            for line in deck.lines(part).0 {
                let key = line.key();
                let Some(code) = line.set else { continue };
                let index = cards.get(&key).and_then(basic_index);
                // Cards of interest aren't in the deck.
                if index.is_some() || part != Part::Interest {
                    *if index.is_some() { &mut basics } else { &mut others }.entry(code).or_default() += line.count;
                }
                if let Some(index) = index.filter(|_| self.allows(&key)) {
                    match held[index].iter_mut().find(|(other, _)| *other == key) {
                        Some((_, n)) => *n += line.count,
                        None => held[index].push((key, line.count)),
                    }
                }
            }
        }
        let of = |counts: &HashMap<String, u32>, set: &SetLands| counts.get(&set.code).copied().unwrap_or(0);
        std::array::from_fn(|index| {
            // By key among as many, whatever order the lists are in.
            let own = held[index].iter().min_by_key(|(key, n)| (Reverse(*n), key.clone()));
            if let Some((key, _)) = own {
                return Slot::Card(key.clone());
            }
            let having = self.sets.iter().filter_map(|set| Some((set, set.lands[index].first()?)));
            // The first of the best.
            let best = having.min_by_key(|(set, _)| Reverse((of(&basics, set), of(&others, set))));
            best.map_or(Slot::Basic(index), |(_, key)| Slot::Card(key.clone()))
        })
    }

    /// Any printing of the land `index` the sets have, each as likely.
    pub fn random(&self, index: usize, rng: &mut Rng) -> Slot {
        let index = index % BASICS.len();
        let all: Vec<&String> = self.sets.iter().flat_map(|set| &set.lands[index]).collect();
        if all.is_empty() { Slot::Basic(index) } else { Slot::Card(all[rng.below(all.len())].clone()) }
    }

    /// What `deck` gets for the land `index`.
    pub fn pick(&self, deck: &DeckFile, index: usize, cards: &BTreeMap<String, Card>) -> Slot {
        let [w, u, b, r, g] = self.picks(deck, cards);
        [w, u, b, r, g].into_iter().nth(index % BASICS.len()).unwrap_or(Slot::Basic(index))
    }
}

impl DeckFile {
    /// Makes the presets of a deck just read from a list, which named no set
    /// for them, what `lands` has for each ([`BasicLands::picks`]).
    pub fn presets_to(&mut self, lands: &[Slot; 5]) {
        for part in Part::ALL {
            let mut counts = self.basics_of(part).counts();
            for (count, to) in counts.iter_mut().zip(lands) {
                if let (Slot::Card(key), true) = (to, *count > 0) {
                    self.add(part, key, *count as i32);
                    *count = 0;
                }
            }
            self.set_basics(part, Basics::from_counts(counts));
        }
    }

    /// The stacks of the basic land `index` in `part`, with their copies:
    /// the preset's first, then each printing's as the list has them.
    pub fn land_stacks(&self, part: Part, index: usize, cards: &BTreeMap<String, Card>) -> Vec<(Slot, u32)> {
        let preset = (Slot::Basic(index), self.basics_of(part).counts()[index % BASICS.len()]);
        let lines = self.lines(part).0.into_iter().map(|line| (line.key(), line.count));
        let printed = lines.filter(|(key, _)| cards.get(key).and_then(basic_index) == Some(index));
        let printed = printed.map(|(key, n)| (Slot::Card(key), n));
        std::iter::once(preset).chain(printed).filter(|(_, n)| *n > 0).collect()
    }

    /// How many of each basic land `part` has, presets and printings.
    pub fn land_counts(&self, part: Part, cards: &BTreeMap<String, Card>) -> [u32; 5] {
        let mut counts = self.basics_of(part).counts();
        for line in self.lines(part).0 {
            if let Some(index) = cards.get(&line.key()).and_then(basic_index) {
                counts[index] = counts[index].saturating_add(line.count);
            }
        }
        counts
    }

    /// What makes `count` of the land `index` in `part`, each stack that
    /// changes with its new count: more are copies of `to`; for fewer, those
    /// of other printings go first. Presets become `to` when that is a card.
    pub fn lands_set(
        &self,
        part: Part,
        index: usize,
        count: u32,
        to: &Slot,
        cards: &BTreeMap<String, Card>,
    ) -> Vec<(Slot, u32)> {
        let stacks = self.land_stacks(part, index, cards);
        let own = stacks.iter().find(|(slot, _)| slot == to).map_or(0, |(_, n)| *n);
        let mut left = count - own.min(count);
        let mut out = Vec::new();
        for (slot, n) in stacks.iter().filter(|(slot, _)| slot != to) {
            let keep = if matches!(slot, Slot::Basic(_)) { 0 } else { left.min(*n) };
            left -= keep;
            if keep != *n {
                out.push((slot.clone(), keep));
            }
        }
        let now = own.min(count) + left;
        if now != own {
            out.push((to.clone(), now));
        }
        out
    }

    /// Which copies go when `count` of the land `index` leave `part`, by
    /// stack: presets first, then the printings but `to`, then `to`.
    pub fn lands_taken(
        &self,
        part: Part,
        index: usize,
        count: u32,
        to: &Slot,
        cards: &BTreeMap<String, Card>,
    ) -> Vec<(Slot, u32)> {
        let mut stacks = self.land_stacks(part, index, cards);
        stacks.sort_by_key(|(slot, _)| slot == to);
        let mut left = count;
        stacks.retain_mut(|(_, n)| {
            *n = left.min(*n);
            left -= *n;
            *n > 0
        });
        stacks
    }

    /// Suggest Lands: the basic lands that make the main deck `size` cards
    /// ([`suggest_basics`]), `lands` being what the deck gets for each
    /// ([`BasicLands::picks`]). One that can't come to that size (too many
    /// other cards, no colors to go by) only loses what it has too many.
    pub fn suggest_lands(&mut self, cards: &BTreeMap<String, Card>, size: usize, lands: &[Slot; 5]) {
        let (had, counts) = (self.land_counts(Part::Main, cards), suggest_basics(self, cards, size).counts());
        if had == counts && self.main_count() != size {
            return;
        }
        for (index, to) in lands.iter().enumerate() {
            for (slot, count) in self.lands_set(Part::Main, index, counts[index], to, cards) {
                match &slot {
                    Slot::Card(key) => self.set_count(Part::Main, key, count),
                    Slot::Basic(index) => {
                        let mut basics = self.basics.counts();
                        basics[*index] = count;
                        self.basics = Basics::from_counts(basics);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "decks_lands_tests.rs"]
mod tests;
