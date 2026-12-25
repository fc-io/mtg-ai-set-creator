//! Derive pick order and Arena scores from frozen choices, never the current set or sheets.
use super::{Build, Draft, Format, SEATS, Source, deck};
use crate::Card;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Filter {
    Human,
    Llm,
    Both,
    /// A separate diagnostic view; fallback decisions never enter Both.
    Local,
}

impl Filter {
    fn group(self, source: &Source, model: Option<&str>) -> Option<usize> {
        match (source, self) {
            (Source::Human, Self::Human | Self::Both) => Some(0),
            (Source::Llm(m), Self::Llm | Self::Both) if model.is_none_or(|name| name == m) => Some(1),
            (Source::Local, Self::Local) => Some(2),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    /// Index in the supplied history of the snapshot that provided `name`.
    /// The UI can show its translation without changing scores or tie breaks.
    pub draft_index: usize,
    pub stem: String,
    pub name: String,
    pub revision: String,
    pub score: f64,
    /// Counts of decisions with a real choice, not physical copies.
    pub offered: usize,
    pub picked: usize,
    pub passed: usize,
    /// One-based pick within a round, or zero if always passed.
    pub average: f64,
    /// Copies in the main deck / copies drafted by seats with a final
    /// build. These count forced copies too, but never added basics.
    pub played: usize,
    pub built: usize,
    /// Number of offers behind each group's score.
    pub human: usize,
    pub llm: usize,
    pub local: usize,
    /// At least one contributing group saw the card fewer than five times.
    pub provisional: bool,
}

#[derive(Debug, Default, PartialEq)]
pub(super) struct ArenaScore {
    pub(super) stem: String,
    pub(super) revision: String,
    pub(super) score: f64,
    /// Sample size of the smallest contributing group.
    pub(super) samples: usize,
    pub(super) counts: ArenaCounts,
}

/// Raw rates for display only. Scoring still balances groups and adjusts for pool size.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArenaCounts {
    pub picked: usize,
    pub offered: usize,
    pub played: usize,
    pub built: usize,
    pub sealed_played: usize,
    pub sealed_available: usize,
}

#[derive(Default)]
struct Votes {
    samples: usize,
    wins: f64,
    losses: f64,
}

#[derive(Default)]
struct Tally {
    row: Row,
    evidence: ArenaCounts,
    votes: [Votes; 3], // Human, LLM, local
}

impl Tally {
    fn score(&self) -> Option<(f64, usize)> {
        let mut score = 0.0;
        let mut samples = usize::MAX;
        let mut groups = 0;
        for v in self.votes.iter().filter(|v| v.samples > 0) {
            groups += 1;
            score += v.wins / (v.wins + v.losses);
            samples = samples.min(v.samples);
        }
        (groups > 0).then(|| (score / groups as f64, samples))
    }

    fn finish(self) -> Option<Row> {
        let (score, samples) = self.score()?;
        let mut row = self.row;
        [row.human, row.llm, row.local] = self.votes.map(|v| v.samples);
        row.score = score;
        row.provisional = samples < 5;
        row.offered = row.human + row.llm + row.local;
        row.passed = row.offered - row.picked;
        if row.picked > 0 {
            row.average /= row.picked as f64;
        }
        Some(row)
    }
}

/// Rank validated logs, such as those returned by [`super::store::load`].
pub fn rank(drafts: &[Draft], filter: Filter) -> Vec<Row> {
    rank_for_model(drafts, filter, None)
}

/// Restrict just the LLM side of a ranking to a particular model/version.
/// The caller can select drafts/formats by passing a subset of the history.
pub fn rank_for_model(drafts: &[Draft], filter: Filter, model: Option<&str>) -> Vec<Row> {
    let mut rows: Vec<_> = tallies(drafts, filter, model, false).into_iter().filter_map(Tally::finish).collect();
    rows.sort_by(|a, b| {
        b.score.total_cmp(&a.score).then_with(|| (&a.name, &a.stem, &a.revision).cmp(&(&b.name, &b.stem, &b.revision)))
    });
    rows
}

/// Only Arena sampling mixes Sealed builds into each group's pick evidence.
pub(super) fn arena_scores(drafts: &[Draft], filter: Filter) -> Vec<ArenaScore> {
    tallies(drafts, filter, None, true)
        .into_iter()
        .filter_map(|t| {
            let (score, samples) = t.score()?;
            let counts = ArenaCounts { picked: t.row.picked, played: t.row.played, built: t.row.built, ..t.evidence };
            Some(ArenaScore { stem: t.row.stem, revision: t.row.revision, score, samples, counts })
        })
        .collect()
}

fn tallies(drafts: &[Draft], filter: Filter, model: Option<&str>, include_sealed: bool) -> Vec<Tally> {
    let mut seen = HashSet::new();
    let mut index = BTreeMap::new();
    let mut tallies = Vec::<Tally>::new();
    for (draft_index, d) in drafts.iter().enumerate() {
        if !include_sealed && d.deal.format == Format::Sealed {
            continue;
        }
        if !d.complete() || d.excluded || !d.guide.is_empty() || !seen.insert(&d.id) {
            continue;
        }
        // Resolve physical IDs to the same tally for every copy of a
        // revision. Compute revisions once per card, not once per offer.
        let mut cards = BTreeMap::new();
        for (stem, card) in &d.deal.cards {
            let rev = revision(card, &d.deal.keywords);
            let i = index.entry((stem, rev.clone())).or_insert_with(|| {
                let row =
                    Row { draft_index, stem: stem.clone(), name: card.full_name(), revision: rev, ..Row::default() };
                tallies.push(Tally { row, ..Tally::default() });
                tallies.len() - 1
            });
            cards.insert(stem, *i);
        }
        let copies: Vec<_> = d.deal.copies.iter().map(|stem| cards[stem]).collect();
        let builds: [_; SEATS] = std::array::from_fn(|seat| d.latest(seat).filter(|b| deck::validate(d, b).is_ok()));
        if d.deal.format == Format::Sealed {
            for b in builds.into_iter().flatten() {
                if let Some(group) = filter.group(&b.source, model) {
                    sealed_votes(d, b, &copies, group, &mut tallies);
                }
            }
            continue;
        }
        for p in &d.picks {
            let Some(group) = filter.group(&p.source, model) else { continue };
            let chosen = copies[p.chosen];
            let winner = &mut tallies[chosen];
            if let Some(b) = builds[p.seat] {
                winner.row.built += 1;
                winner.row.played += usize::from(b.main.contains(&p.chosen));
            }
            let mut others: BTreeSet<_> = p.offered.iter().map(|&id| copies[id]).collect();
            others.remove(&chosen);
            if others.is_empty() {
                continue;
            }
            // One win for the winner, a fraction of a loss for each distinct alternative.
            // Arena freezes every eligible stem, not just cards actually
            // seen. Date revisions by the latest real comparison instead.
            if winner.evidence.offered == 0 {
                winner.row.draft_index = draft_index;
            }
            winner.row.picked += 1;
            winner.evidence.offered += 1;
            winner.row.average += p.number as f64 + 1.0;
            winner.votes[group].samples += 1;
            winner.votes[group].wins += 1.0;
            let weight = 1.0 / others.len() as f64;
            for i in others {
                if tallies[i].evidence.offered == 0 {
                    tallies[i].row.draft_index = draft_index;
                }
                tallies[i].evidence.offered += 1;
                tallies[i].votes[group].samples += 1;
                tallies[i].votes[group].losses += weight;
            }
        }
    }
    tallies
}

fn sealed_votes(d: &Draft, b: &Build, copies: &[usize], group: usize, tallies: &mut [Tally]) {
    let pool = d.pool(b.seat);
    if b.main.is_empty() || b.main.len() == pool.len() {
        return; // No comparison between main deck and sideboard.
    }
    let r = b.main.len() as f64 / pool.len() as f64;
    let mut counts = BTreeMap::new();
    for id in pool {
        let (available, played) = counts.entry(copies[id]).or_insert((0usize, 0usize));
        *available += 1;
        *played += usize::from(b.main.contains(&id));
    }
    // One sample per stem, with equal win and loss mass at this pool's inclusion rate.
    for (i, (available, played)) in counts {
        let x = played as f64 / available as f64;
        tallies[i].evidence.sealed_played += played;
        tallies[i].evidence.sealed_available += available;
        let votes = &mut tallies[i].votes[group];
        votes.samples += 1;
        votes.wins += x * (1.0 - r);
        votes.losses += (1.0 - x) * r;
    }
}

/// Stable across machines. Include all faces and only the custom keywords
/// used on them; a new illustration or collector number isn't a new card.
pub fn revision(card: &Card, keywords: &BTreeMap<String, String>) -> String {
    let faces = card.face_cards();
    let text: Vec<_> = faces
        .iter()
        .map(|f| {
            (
                &f.mana_cost,
                &f.color,
                &f.type_line,
                &f.rules_text,
                &f.power,
                &f.toughness,
                &f.loyalty,
                &f.defense,
                f.counter_value(0),
            )
        })
        .collect();
    let used: Vec<_> = keywords
        .iter()
        .filter(|(name, _)| {
            let keyword = crate::keywords::Keyword { name: (*name).clone(), ..Default::default() };
            crate::keywords::preview::uses(card, &keyword)
        })
        .collect();
    let fields = (&card.layout, &card.split_kind, &card.meld_with, &card.melds_into, text, used);
    // FNV-1a, as for print run changes. JSON keeps field boundaries distinct.
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in serde_json::to_vec(&fields).expect("gameplay text") {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

#[cfg(test)]
mod tests;
