//! Derive pick order and Arena scores from frozen choices, never the current set or sheets.
use super::{Build, Draft, Format, SEATS, Source, deck};
use crate::Card;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Filter {
    Human,
    Llm,
    /// People before LLMs. Within each group, unfinished drafts only
    /// break ties between cards left level by completed drafts.
    Both,
    /// Non-LLM bots alone, for diagnosing the bots: their picks follow
    /// fixed rules, so they never enter Both or any order shown as the set's.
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

/// A pick tells less about a card the more its drafter already held: the
/// first pick of a draft is made with no colors to stay in, later ones
/// lean on what was taken before. A pick's weight halves toward
/// [`WEIGHT_FLOOR`] every this many cards held.
pub const WEIGHT_HALF_LIFE: f64 = 8.0;
/// What a pick still counts with a full pool behind it.
pub const WEIGHT_FLOOR: f64 = 0.25;

/// How much a pick counts, by the cards its seat held when making it (in
/// Booster the picks of earlier packs too; in Arena the earlier offers):
/// 1 for the first pick of the draft, about 0.66 for the eighth, 0.45 for
/// the first pick of a second 15-card pack, 0.31 for the first of a third.
pub fn pick_weight(held: usize) -> f64 {
    WEIGHT_FLOOR + (1.0 - WEIGHT_FLOOR) * 0.5f64.powf(held as f64 / WEIGHT_HALF_LIFE)
}

/// Within any tier, no evidence is level with as many wins as losses.
pub const NEUTRAL: f64 = 0.5;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    /// Index in the supplied history of the snapshot that provided `name`.
    /// The UI can show its translation without changing scores or tie breaks.
    pub draft_index: usize,
    pub stem: String,
    pub name: String,
    pub revision: String,
    /// Wins over wins plus losses, each pick weighted by [`pick_weight`].
    /// In the combined order, people's picks in completed drafts alone.
    /// A single-source view instead reports all that group's picks.
    pub score: f64,
    /// The LLMs' completed score in the combined order, else [`NEUTRAL`].
    pub tiebreak: f64,
    /// Only in the combined order: separate tie-breaks, never blended
    /// into either completed score. None means the card wasn't offered.
    pub unfinished_human: Option<f64>,
    pub unfinished_llm: Option<f64>,
    /// Counts of decisions with a real choice, not physical copies. Raw
    /// counts: an early pick counts once here too.
    pub offered: usize,
    pub picked: usize,
    pub passed: usize,
    /// One-based pick within a round, or zero if always passed.
    pub average: f64,
    /// Times it was the first pick of a draft, with a real choice.
    pub first: usize,
    /// Copies in the main deck / copies drafted by seats with a final
    /// build. These count forced copies too, but never added basics.
    pub played: usize,
    pub built: usize,
    /// Number of offers behind each group's score (only completed drafts
    /// in the combined order). `offered` always counts all four tiers.
    pub human: usize,
    pub llm: usize,
    pub local: usize,
    /// Fewer than five offers behind the primary score.
    pub provisional: bool,
}

#[derive(Debug, Default, PartialEq)]
pub(super) struct ArenaScore {
    pub(super) stem: String,
    pub(super) revision: String,
    pub(super) score: f64,
    /// Offers and Sealed pools behind the score.
    pub(super) samples: usize,
    pub(super) counts: ArenaCounts,
}

/// Raw rates for display only. Scoring still weights picks and adjusts for pool size.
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

impl Votes {
    fn score(&self) -> Option<f64> {
        (self.samples > 0).then(|| self.wins / (self.wins + self.losses))
    }
}

#[derive(Default)]
struct Tally {
    row: Row,
    evidence: ArenaCounts,
    votes: [Votes; 3],      // Human, LLM, local
    unfinished: [Votes; 2], // Human, LLM in the combined order only
}

impl Tally {
    fn bucket(&mut self, group: usize, separate: bool) -> &mut Votes {
        if separate { &mut self.unfinished[group] } else { &mut self.votes[group] }
    }

    fn single_group(&self) -> Option<&Votes> {
        self.votes.iter().find(|v| v.samples > 0)
    }

    fn finish(self, combined: bool) -> Option<Row> {
        if self.evidence.offered == 0 {
            return None;
        }
        let primary = if combined { &self.votes[0] } else { self.single_group()? };
        let score = primary.score().unwrap_or(NEUTRAL);
        let provisional = primary.samples < 5;
        let mut row = self.row;
        if combined {
            row.unfinished_human = self.unfinished[0].score();
            row.unfinished_llm = self.unfinished[1].score();
        }
        row.tiebreak = if combined { self.votes[1].score().unwrap_or(NEUTRAL) } else { NEUTRAL };
        [row.human, row.llm, row.local] = self.votes.map(|v| v.samples);
        row.score = score;
        row.provisional = provisional;
        row.offered = self.evidence.offered;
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
    let combined = filter == Filter::Both;
    let mut rows: Vec<_> =
        tallies(drafts, filter, model, false).into_iter().filter_map(|t| t.finish(combined)).collect();
    rows.sort_by(order);
    rows
}

/// Scores closer than this are level. Weighted picks added up in another
/// order differ in their last bits, and that must not decide a place or
/// keep the tie-break from being asked.
const LEVEL: f64 = 1e-9;

fn level(score: f64) -> i64 {
    (score / LEVEL).round() as i64
}

/// Compare each tier independently: no number of lower-priority picks
/// can overturn a difference higher up. Break a four-way tie by name.
fn order(a: &Row, b: &Row) -> std::cmp::Ordering {
    let scores = |r: &Row| {
        [r.score, r.unfinished_human.unwrap_or(NEUTRAL), r.tiebreak, r.unfinished_llm.unwrap_or(NEUTRAL)].map(level)
    };
    scores(b).cmp(&scores(a)).then_with(|| (&a.name, &a.stem, &a.revision).cmp(&(&b.name, &b.stem, &b.revision)))
}

/// Only Arena sampling mixes Sealed builds into each group's pick evidence.
/// Offers are weighted, not ordered, so there are no ties for the LLMs to
/// break: the combined history is people's alone.
pub(super) fn arena_scores(drafts: &[Draft], filter: Filter) -> Vec<ArenaScore> {
    let filter = if filter == Filter::Both { Filter::Human } else { filter };
    tallies(drafts, filter, None, true)
        .into_iter()
        .filter_map(|t| {
            let votes = t.single_group()?;
            let (score, samples) = (votes.score()?, votes.samples);
            let counts = ArenaCounts { picked: t.row.picked, played: t.row.played, built: t.row.built, ..t.evidence };
            Some(ArenaScore { stem: t.row.stem, revision: t.row.revision, score, samples, counts })
        })
        .collect()
}

fn tallies(drafts: &[Draft], filter: Filter, model: Option<&str>, arena: bool) -> Vec<Tally> {
    let mut seen = HashSet::new();
    let mut index = BTreeMap::new();
    let mut tallies = Vec::<Tally>::new();
    for (draft_index, d) in drafts.iter().enumerate() {
        // Arena's sampling weights are not a pick order: they still use
        // completed, unaided events and can include Sealed builds.
        if arena && (!d.complete() || !d.guide.is_empty()) || !arena && d.deal.format == Format::Sealed {
            continue;
        }
        if d.closed || d.excluded || !seen.insert(&d.id) {
            continue;
        }
        let separate = filter == Filter::Both && !d.complete();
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
            // One win for the winner, a fraction of a loss for each distinct
            // alternative, both scaled by when in the draft the pick was made.
            // Arena freezes every eligible stem, not just cards actually
            // seen. Date revisions by the latest real comparison instead.
            if winner.evidence.offered == 0 {
                winner.row.draft_index = draft_index;
            }
            let held = p.round * d.deal.size() + p.number;
            let vote = pick_weight(held);
            winner.row.picked += 1;
            winner.row.first += usize::from(held == 0);
            winner.evidence.offered += 1;
            winner.row.average += p.number as f64 + 1.0;
            let votes = winner.bucket(group, separate);
            votes.samples += 1;
            votes.wins += vote;
            let weight = vote / others.len() as f64;
            for i in others {
                if tallies[i].evidence.offered == 0 {
                    tallies[i].row.draft_index = draft_index;
                }
                tallies[i].evidence.offered += 1;
                let votes = tallies[i].bucket(group, separate);
                votes.samples += 1;
                votes.losses += weight;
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
