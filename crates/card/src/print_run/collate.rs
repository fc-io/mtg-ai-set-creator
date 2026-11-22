//! Collation: boosters made from print runs' physical copies, each copy
//! used at most once, as a factory's collating machines do
//! (`docs/print-runs.md`, "Collation"; `docs/print-sheets.md`).
//!
//! - Each run is a **pile** in sheet order (striped, so neighbours differ
//!   in card and colour), starting at a point the seed picks, as a run
//!   starts anywhere on its sheet.
//! - A slot takes the next copy of its rarity from its runs
//!   ([`sources_for`]): from the run with the most of its copies left (so
//!   runs feeding one slot, commons A and B, take turns and run out
//!   together), skipping copies of a card already in the booster where
//!   another will do.
//! - Slots whose rarity varies (wildcards, the guest slot, foils) have
//!   their rarities shared out over the whole job ahead by the odds
//!   ([`super::boosters::odds`]) and shuffled by the seed, so how many
//!   copies of each rarity a job takes is known ([`super::sizing`]).
//! - Fixed slots fill first, then the varying ones; boosters print in slot
//!   order, then their extras.
//!
//! With `count = "fill"`, as many complete boosters as the runs fill.

use std::collections::{HashMap, VecDeque};

use crate::faces::CardLayout;

use super::boosters::{self, Class, Slot, apportion, odds, slot_counts};
use super::content::{Copy, RunContent};
use super::rarity::is_basic_land;
use super::sheets::Rng;
use super::{CopyLine, Extra, Group, MAX_BOOSTERS, ProxyCards, ProxyFilter, Recipe, SetCard};

/// The runs feeding `slot`: those `[sources]` lists for it, else the
/// slot's fallbacks: mythic → rare's; guest → common's and special's;
/// wildcard → rare's, uncommon's and common's; foil → wildcard's.
pub fn sources_for(recipe: &Recipe, slot: Slot) -> Vec<String> {
    if let Some(runs) = recipe.listed_sources(slot.key()) {
        return runs.to_vec();
    }
    let union = |slots: &[Slot]| {
        let mut runs: Vec<String> = Vec::new();
        for &s in slots {
            for run in sources_for(recipe, s) {
                if !runs.contains(&run) {
                    runs.push(run);
                }
            }
        }
        runs
    };
    match slot {
        Slot::Mythic => sources_for(recipe, Slot::RareOrMythic),
        Slot::CommonOrGuest => union(&[Slot::Common, Slot::Special]),
        Slot::Wildcard => union(&[Slot::RareOrMythic, Slot::Uncommon, Slot::Common]),
        Slot::FoilWildcard => sources_for(recipe, Slot::Wildcard),
        _ => Vec::new(),
    }
}

/// What collation made, and what it had to do instead.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Collation {
    pub groups: Vec<Group>,
    pub notes: Vec<String>,
}

/// A run's copies not yet used, in sheet order, each with its class.
#[derive(Clone)]
struct Pile {
    copies: VecDeque<(Copy, Class)>,
    initial: usize,
}

impl Pile {
    fn has(&self, classes: &[Class]) -> bool {
        self.copies.iter().any(|(_, class)| classes.contains(class))
    }

    fn left(&self) -> f64 {
        if self.initial == 0 { 0. } else { self.copies.len() as f64 / self.initial as f64 }
    }
}

/// The next copy of one of `classes` from the piles `from`: the pile with
/// the most left first, a card not in `used` if any pile has one.
fn take(piles: &mut [Pile], from: &[usize], classes: &[Class], used: &[String]) -> Option<Copy> {
    let mut order: Vec<usize> = from.iter().copied().filter(|&p| piles[p].has(classes)).collect();
    order.sort_by(|&a, &b| piles[b].left().total_cmp(&piles[a].left()));
    for allow_twice in [false, true] {
        for &p in &order {
            let found = piles[p]
                .copies
                .iter()
                .position(|(copy, class)| classes.contains(class) && (allow_twice || !used.contains(&copy.card)));
            if let Some(ix) = found {
                return piles[p].copies.remove(ix).map(|(copy, _)| copy);
            }
        }
    }
    None
}

/// What one collation of `n` boosters needs, set up once.
struct Setup<'a> {
    recipe: &'a Recipe,
    cards: &'a [SetCard],
    slots: Vec<Slot>,
    /// Each slot kind's piles.
    from: HashMap<Slot, Vec<usize>>,
    piles: Vec<Pile>,
    lands_pile: Option<usize>,
    proxy_pile: Option<usize>,
    /// The set's basics, for land extras not from a run.
    basics: Vec<usize>,
    proxy_list: Vec<usize>,
    proxy_pool: Vec<usize>,
}

/// One booster's cards: a copy and its extra mark.
type Picks = Vec<(Copy, Option<Extra>)>;

/// Collates `recipe`'s boosters from `runs` (each run it uses, read
/// with [`super::content::read_run`]; missing ones are noted and feed
/// nothing).
pub fn collate(recipe: &Recipe, cards: &[SetCard], runs: &[Result<RunContent, String>]) -> Collation {
    let mut notes = Vec::new();
    let class_of: HashMap<&str, Class> = cards.iter().map(|c| (c.name.as_str(), Class::of(&c.card))).collect();
    let mut piles = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut rng = Rng::new(recipe.seed ^ 0x5eed_c011);
    for (stem, run) in recipe.runs_used().iter().zip(runs) {
        let run = match run {
            Ok(run) => run,
            Err(err) => {
                notes.push(format!("{err}: it feeds nothing."));
                continue;
            }
        };
        if !run.saved {
            notes.push(format!("Print run {} isn't generated: collated from what Generate would make.", run.title));
        }
        let mut copies: VecDeque<(Copy, Class)> = VecDeque::new();
        let mut unknown = 0;
        for copy in &run.copies {
            match class_of.get(copy.card.as_str()) {
                Some(&class) => copies.push_back((copy.clone(), class)),
                None => unknown += 1,
            }
        }
        if unknown > 0 {
            notes.push(format!("Print run {}: {unknown} copies of cards not in the set, left out.", run.title));
        }
        // A run starts anywhere on its sheet.
        if !copies.is_empty() {
            let start = rng.below(copies.len());
            copies.rotate_left(start);
        }
        index.insert(stem.clone(), piles.len());
        piles.push(Pile { initial: copies.len(), copies });
    }
    let slots = boosters::slots_for(recipe.kind, &recipe.booster);
    let mut from = HashMap::new();
    for slot in slots.iter().copied().chain([Slot::FoilWildcard]) {
        let runs = sources_for(recipe, slot);
        if runs.is_empty() && slot != Slot::FoilWildcard {
            notes.push(format!("No print run feeds the {} slot: add one under [sources].", slot.key()));
        }
        from.insert(slot, runs.iter().filter_map(|run| index.get(run).copied()).collect::<Vec<_>>());
    }
    let pool: Vec<usize> = (0..cards.len()).filter(|&ix| cards[ix].card.card_layout() != CardLayout::Token).collect();
    let extras = &recipe.extras;
    let mut proxy_list = Vec::new();
    if let ProxyCards::List(names) = &extras.proxy_cards {
        for name in names {
            match cards.iter().position(|c| &c.name == name) {
                Some(ix) => proxy_list.push(ix),
                None => notes.push(format!("Proxy card {name}: no such card.")),
            }
        }
    }
    let proxy_pool = match &extras.proxy_cards {
        ProxyCards::Filter(filter) => pool
            .iter()
            .copied()
            .filter(|&ix| !is_basic_land(&cards[ix].card) && passes(*filter, Class::of(&cards[ix].card)))
            .collect(),
        ProxyCards::List(_) => Vec::new(),
    };
    let basics: Vec<usize> = pool.iter().copied().filter(|&ix| is_basic_land(&cards[ix].card)).collect();
    if extras.basic_lands > 0 && extras.lands_run.is_none() && basics.is_empty() {
        notes.push("Extras ask for basic lands, but the set has none: none added.".into());
    }
    let setup = Setup {
        recipe,
        cards,
        slots,
        from,
        lands_pile: extras.lands_run.as_ref().and_then(|run| index.get(run).copied()),
        proxy_pile: extras.proxy_run.as_ref().and_then(|run| index.get(run).copied()),
        piles,
        basics,
        proxy_list,
        proxy_pool,
    };
    let (boosters, more) = match recipe.booster_count() {
        Some(n) => setup.run(n as usize),
        None => {
            let most = setup.most();
            let found = (0..=most).rev().map(|n| (n, setup.run(n))).find(|(_, (b, _))| b.iter().all(|(_, full)| *full));
            match found {
                Some((0, _)) | None => {
                    notes.push("The runs don't fill a single complete booster.".into());
                    (Vec::new(), Vec::new())
                }
                Some((_, result)) => result,
            }
        }
    };
    notes.extend(more);
    let groups = boosters
        .into_iter()
        .enumerate()
        .map(|(ix, (picks, _))| Group {
            label: recipe.booster_label(ix),
            cards: picks.into_iter().map(|(copy, extra)| CopyLine { extra, ..copy.line() }).collect(),
        })
        .collect();
    Collation { groups, notes }
}

fn passes(filter: ProxyFilter, class: Class) -> bool {
    match filter {
        ProxyFilter::All => true,
        ProxyFilter::UncommonPlus => class != Class::Common,
        ProxyFilter::RarePlus => matches!(class, Class::Rare | Class::Mythic),
        ProxyFilter::Mythic => class == Class::Mythic,
    }
}

/// The classes a slot takes when its rarity came out as `class`: a rare
/// wildcard takes a rare or a mythic.
fn classes(class: Class) -> &'static [Class] {
    match class {
        Class::Rare => &[Class::Rare, Class::Mythic],
        Class::Mythic => &[Class::Mythic],
        Class::Uncommon => &[Class::Uncommon],
        Class::Common => &[Class::Common],
        Class::Special => &[Class::Special],
        Class::Basic => &[Class::Basic],
    }
}

/// How many boosters of `n` get each varying slot's each rarity, as a
/// list of `n` classes shuffled by `rng`. The guest slot is always a
/// common when its runs have no special cards.
fn shares(slot: Slot, n: usize, has_special: bool, rng: &mut Rng) -> Vec<Class> {
    let odds: Vec<(Class, u32)> =
        odds(slot).iter().copied().filter(|(class, _)| has_special || *class != Class::Special).collect();
    let counts = apportion(n as u32, &odds.iter().map(|(_, share)| *share).collect::<Vec<_>>());
    let mut out: Vec<Class> =
        odds.iter().zip(counts).flat_map(|((class, _), k)| std::iter::repeat_n(*class, k as usize)).collect();
    rng.shuffle(&mut out);
    out
}

/// The varying slots' classes per booster: for each booster, its slots
/// (one with a foil for `foil_one_in` has its last common a foil) and the
/// class each varying slot takes. Shared by collation and sizing.
pub fn plan_slots(recipe: &Recipe, slots: &[Slot], n: usize, has_special: bool, seed: u64) -> Vec<Vec<(Slot, Class)>> {
    let mut rng = Rng::new(seed ^ 0x0dd5);
    let mut per_booster: Vec<Vec<(Slot, Class)>> = vec![Vec::new(); n];
    // Each varying slot of the booster, occurrence by occurrence.
    let mut columns: Vec<Vec<Class>> = Vec::new();
    for &slot in slots {
        columns.push(if slot.varies() { shares(slot, n, has_special, &mut rng) } else { Vec::new() });
    }
    let foil = recipe.booster.foil_one_in as usize;
    let foiled: Vec<bool> = if foil > 0 && slots.contains(&Slot::Common) {
        let f = (n + foil / 2) / foil;
        let mut order: Vec<usize> = (0..n).collect();
        rng.shuffle(&mut order);
        let mut on = vec![false; n];
        for &b in &order[..f.min(n)] {
            on[b] = true;
        }
        on
    } else {
        vec![false; n]
    };
    let mut foils = shares(Slot::FoilWildcard, foiled.iter().filter(|f| **f).count(), false, &mut rng).into_iter();
    for (b, booster) in per_booster.iter_mut().enumerate() {
        let last_common = if foiled[b] { slots.iter().rposition(|s| *s == Slot::Common) } else { None };
        for (ix, &slot) in slots.iter().enumerate() {
            let entry = if Some(ix) == last_common {
                (Slot::FoilWildcard, foils.next().unwrap_or(Class::Common))
            } else if slot.varies() {
                (slot, columns[ix][b])
            } else {
                (slot, slot.takes()[0])
            };
            booster.push(entry);
        }
    }
    per_booster
}

impl Setup<'_> {
    /// Whether the slot's runs have a special card (for the guest slot).
    fn has_special(&self) -> bool {
        self.from
            .get(&Slot::CommonOrGuest)
            .is_some_and(|from| from.iter().any(|&p| self.piles[p].has(&[Class::Special])))
    }

    /// The most boosters the fixed slots could fill, each counted alone.
    fn most(&self) -> usize {
        let mut most = MAX_BOOSTERS as usize;
        for (slot, k) in slot_counts(&self.slots) {
            if slot.varies() {
                continue;
            }
            let from = &self.from[&slot];
            let have: usize = from
                .iter()
                .map(|&p| self.piles[p].copies.iter().filter(|(_, c)| slot.takes().contains(c)).count())
                .sum();
            most = most.min(have / k);
        }
        let all: usize = self.piles.iter().map(|p| p.copies.len()).sum();
        most.min(all / self.slots.len().max(1))
    }

    /// `n` boosters, each with whether it is complete, and notes.
    fn run(&self, n: usize) -> (Vec<(Picks, bool)>, Vec<String>) {
        let mut piles = self.piles.clone();
        let mut rng = Rng::new(self.recipe.seed);
        let plan = plan_slots(self.recipe, &self.slots, n, self.has_special(), self.recipe.seed);
        let extras = &self.recipe.extras;
        let mut fallbacks = 0;
        let mut out = Vec::with_capacity(n);
        for (b, slots) in plan.into_iter().enumerate() {
            let mut filled: Vec<Option<Copy>> = vec![None; slots.len()];
            let mut used: Vec<String> = Vec::new();
            // Fixed slots first, then those whose rarity varies.
            let mut order: Vec<usize> = (0..slots.len()).collect();
            order.sort_by_key(|&ix| slots[ix].0.varies());
            for ix in order {
                let (slot, class) = slots[ix];
                let from = &self.from[&slot];
                let wanted = if slot.varies() { classes(class) } else { slot.takes() };
                let mut copy = take(&mut piles, from, wanted, &used);
                if copy.is_none() && slot == Slot::Land {
                    // A set without basic lands: a common in the land slot.
                    copy = take(&mut piles, from, &[Class::Common], &used);
                }
                if copy.is_none() && slot.varies() {
                    copy = take(&mut piles, from, slot.takes(), &used);
                    fallbacks += usize::from(copy.is_some());
                }
                if let Some(mut copy) = copy {
                    copy.foil |= slot == Slot::FoilWildcard;
                    used.push(copy.card.clone());
                    filled[ix] = Some(copy);
                }
            }
            let mut full = filled.iter().all(Option::is_some);
            let mut picks: Picks = filled.into_iter().flatten().map(|copy| (copy, None)).collect();
            for i in 0..extras.basic_lands as usize {
                let land = match self.lands_pile {
                    Some(p) => {
                        let used: Vec<String> = picks.iter().map(|(c, _)| c.card.clone()).collect();
                        take(&mut piles, &[p], &[Class::Basic], &used)
                    }
                    None if !self.basics.is_empty() => {
                        let n = extras.basic_lands as usize;
                        Some(self.plain(self.basics[(b * n + i) % self.basics.len()]))
                    }
                    None => continue,
                };
                full &= land.is_some();
                picks.extend(land.map(|copy| (copy, Some(Extra::Land))));
            }
            for i in 0..extras.proxies as usize {
                let used: Vec<String> = picks.iter().map(|(c, _)| c.card.clone()).collect();
                let proxy = match self.proxy_pile {
                    Some(p) => {
                        let all =
                            [Class::Mythic, Class::Rare, Class::Uncommon, Class::Common, Class::Special, Class::Basic];
                        let copy = take(&mut piles, &[p], &all, &used);
                        full &= copy.is_some();
                        copy
                    }
                    None if !self.proxy_list.is_empty() => {
                        let n = extras.proxies as usize;
                        Some(self.plain(self.proxy_list[(b * n + i) % self.proxy_list.len()]))
                    }
                    None => {
                        let left: Vec<usize> = self
                            .proxy_pool
                            .iter()
                            .copied()
                            .filter(|&ix| !used.contains(&self.cards[ix].name))
                            .collect();
                        (!left.is_empty()).then(|| self.plain(left[rng.below(left.len())]))
                    }
                };
                picks.extend(proxy.map(|copy| (copy, Some(Extra::Proxy))));
            }
            out.push((picks, full));
        }
        let mut notes = Vec::new();
        if fallbacks > 0 {
            notes.push(format!(
                "{fallbacks} wildcard{} took another rarity: the runs had none of the one drawn left.",
                if fallbacks == 1 { "" } else { "s" }
            ));
        }
        (out, notes)
    }

    /// A copy of the set's card `ix` not from a run: its art left to the
    /// printed art.
    fn plain(&self, ix: usize) -> Copy {
        Copy { card: self.cards[ix].name.clone(), art: None, back_art: None, foil: false }
    }
}
