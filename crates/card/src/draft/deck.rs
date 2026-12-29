//! Finished decks, counted lists and offline draft helpers. Only cards
//! from the deal have copy IDs. The sideboard is the pool minus the main.
use super::{Build, Draft, Id, SEATS, Source};
use crate::mana::{self, SymbolKind};
use crate::{Card, stats};
use anyhow::{Context, Result, ensure};
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashSet};
use std::fmt::Write;

mod local;
pub use local::{Cut, GuideUse, cuts, guide_use, local_build, local_pick};

#[cfg(test)]
mod tests;

pub const BASICS: [&str; 5] = ["Plains", "Island", "Swamp", "Mountain", "Forest"];
const COLORS: [&str; 5] = ["white", "blue", "black", "red", "green"];
/// The most added basics of one kind a deck or sideboard being built holds.
pub const MAX_BASICS: usize = 100;
const DECK_SIZE: usize = 40;
const SPELLS: usize = 23;

/// Check a proposed finished deck, not an in-progress layout. Deleting
/// from the set rejects both foreign picks and a second use of one copy.
pub fn validate(d: &Draft, b: &Build) -> Result<()> {
    ensure!(b.seat < SEATS && (b.seat == 0) == (b.source == Source::Human), "Wrong deck owner.");
    if let Source::Llm(model) = &b.source {
        ensure!(!model.trim().is_empty(), "Missing draft model.");
    }
    if b.seat != 0 {
        ensure!(!b.assessment.trim().is_empty(), "The bot must assess its deck.");
        ensure!(!b.strategy_review.trim().is_empty(), "The bot must review its strategy.");
    }
    validate_pool(d, b)
}

pub(super) fn validate_pool(d: &Draft, b: &Build) -> Result<()> {
    // Guard untrusted counts before adding them. No four-copy limit or
    // inventory check applies to basics added outside the draft.
    let basics = b
        .basics
        .into_iter()
        .try_fold(0usize, usize::checked_add)
        .filter(|&n| n <= MAX_BASICS)
        .context("Too many added basic lands.")?;
    ensure!(b.side_basics.iter().all(|&n| n <= MAX_BASICS), "Too many added basic lands.");
    ensure!(b.main.len() + basics >= DECK_SIZE, "A finished deck needs at least 40 cards.");
    let mut pool: HashSet<_> = d.pool(b.seat).into_iter().collect();
    for &id in &b.main {
        ensure!(
            pool.remove(&id) && d.deal.copies.get(id).is_some_and(|key| d.deal.cards.contains_key(key)),
            "Copy {id} is repeated or not in this seat's pool."
        );
    }
    Ok(())
}

/// A plain counted deck list, including drafted and added basics in the
/// same totals, each in its section. One double-faced card still makes just one line.
pub fn list(d: &Draft, b: &Build) -> String {
    list_with_names(d, b, |id| d.deal.card(id).full_name(), BASICS.map(String::from))
}

/// Display labels may differ from the English names used for export.
pub fn list_with_names(d: &Draft, b: &Build, name: impl Fn(Id) -> String, basics: [String; 5]) -> String {
    let main: HashSet<_> = b.main.iter().copied().collect();
    let (mut deck, mut side) = (BTreeMap::new(), BTreeMap::new());
    // Keep distinct cards separate even when their translations coincide.
    // A drafted basic and an added one still share a single count.
    for id in d.pool(b.seat) {
        let section = if main.contains(&id) { &mut deck } else { &mut side };
        section.entry(d.deal.card(id).full_name()).or_insert_with(|| (name(id), 0)).1 += 1;
    }
    for (section, counts) in [(&mut deck, b.basics), (&mut side, b.side_basics)] {
        for ((key, name), count) in BASICS.into_iter().zip(&basics).zip(counts) {
            if count > 0 {
                section.entry(key.to_string()).or_insert((name.clone(), 0)).1 += count;
            }
        }
    }
    let mut text = String::new();
    for (heading, counts) in [("Deck", deck), ("\nSideboard", side)] {
        writeln!(text, "{heading}").unwrap();
        for (name, count) in counts.into_values() {
            writeln!(text, "{count} {name}").unwrap();
        }
    }
    text
}

// Look for basic land types and the output of mana abilities, not colored
// activation costs. This estimates land sources, not every possible fixer.
fn land_sources(card: &Card) -> [bool; 5] {
    let types = card.type_line.as_deref().unwrap_or_default();
    let mut sources = BASICS.map(|name| {
        types.split_whitespace().any(|t| t.eq_ignore_ascii_case(name)) || card.name.eq_ignore_ascii_case(name)
    });
    let rules = card.rules_text.as_deref().unwrap_or_default().to_ascii_lowercase();
    for sentence in rules.split(['.', '\n']) {
        if let Some((_, output)) = sentence.split_once("add ") {
            if output.contains("any color") || output.contains("any one color") {
                return [true; 5];
            }
            for color in mana::colors(output) {
                sources[color as usize] = true;
            }
        }
    }
    sources
}

// Count colored symbols, not cards. Assign each hybrid to just one of its
// colors, preferring other requirements or a source already in the deck.
// Phyrexian and two-brid costs needn't introduce another color.
fn pips<'a>(cards: impl Iterator<Item = &'a Card>, sources: [usize; 5]) -> [usize; 5] {
    let mut demand = [0; 5];
    let mut hybrid = Vec::new();
    for card in cards {
        for symbol in mana::symbols(&card.colour_costs()) {
            match symbol.kind() {
                SymbolKind::Color(c) => demand[c as usize] += 1,
                SymbolKind::Hybrid(a, b) => hybrid.push((a as usize, b as usize)),
                _ => {}
            }
        }
    }
    for (a, b) in hybrid {
        let i = if (demand[a], sources[a]) >= (demand[b], sources[b]) { a } else { b };
        demand[i] += 1;
    }
    demand
}

fn mana_base(d: &Draft, main: &[Id], mut sources: [usize; 5]) -> ([usize; 5], [usize; 5]) {
    let cards = main.iter().map(|&id| d.deal.card(id));
    for land in cards.clone().filter(|c| stats::is_land(c)) {
        for (count, produces) in sources.iter_mut().zip(land_sources(land)) {
            *count += usize::from(produces);
        }
    }
    (pips(cards, sources), sources)
}

/// Fill the remaining slots up to 40. Cover missing colors first, then
/// allocate by pip share relative to sources, including drafted lands.
pub fn suggest(d: &Draft, main: &[Id]) -> [usize; 5] {
    let (demand, mut sources) = mana_base(d, main, [0; 5]);
    let mut basics = [0; 5];
    for _ in main.len()..DECK_SIZE {
        // Largest priority pips / (sources + 1/2), with WUBRG ties.
        let i = (0..5)
            .filter(|&i| demand[i] > 0)
            .max_by_key(|&i| (sources[i] == 0, demand[i] * 1000 / (2 * sources[i] + 1), Reverse(i)))
            .unwrap_or(0);
        sources[i] += 1;
        basics[i] += 1;
    }
    basics
}

#[derive(Default)]
struct Curve {
    counts: [usize; 5],
    creatures: usize,
}

impl Curve {
    fn slot(c: &Card) -> usize {
        c.mana_value().clamp(1, 5) as usize - 1
    }

    fn add(&mut self, c: &Card) {
        if !stats::is_land(c) {
            self.counts[Self::slot(c)] += 1;
            self.creatures += usize::from(stats::is_creature(c));
        }
    }

    fn of(d: &Draft, ids: &[Id]) -> Self {
        let mut curve = Self::default();
        for &id in ids {
            curve.add(d.deal.card(id));
        }
        curve
    }

    fn early(&self) -> usize {
        self.counts[0] + self.counts[1]
    }
}

fn colors(indices: &[usize]) -> String {
    if indices.is_empty() {
        return "colorless".to_owned();
    }
    indices.iter().map(|&i| COLORS[i]).collect::<Vec<_>>().join("/")
}

/// A short local assessment of just the selected main deck. A missing
/// source is a playability warning, not a legality failure.
pub fn assess(d: &Draft, b: &Build) -> String {
    let curve = Curve::of(d, &b.main);
    let spells: usize = curve.counts.iter().sum();
    let lands = b.main.len() - spells + b.basics.iter().sum::<usize>();
    let early = curve.early();
    let creatures = curve.creatures;
    let plan = if creatures >= 15 && early >= 8 {
        "Curve out with cheap creatures and press the attack."
    } else if creatures >= 13 {
        "Trade early, then win on the board with creatures."
    } else {
        "Light on creatures; check that the other spells can control the board and close the game."
    };
    let mut text =
        format!("{spells} spells, {creatures} creatures, {early} plays at two mana or less, {lands} lands. {plan}");
    if early < 5 {
        text.push_str(" Few early plays could leave the deck behind.");
    }
    if lands * 3 < spells * 2 {
        text.push_str(" Consider adding lands for more reliable mana.");
    } else if lands > spells {
        text.push_str(" More lands than spells: watch for mana flood.");
    }
    let (demand, sources) = mana_base(d, &b.main, b.basics);
    let missing: Vec<_> = (0..5).filter(|&i| demand[i] > 0 && sources[i] == 0).collect();
    if !missing.is_empty() {
        write!(text, " Missing land sources for {}.", colors(&missing)).unwrap();
    }
    text
}
