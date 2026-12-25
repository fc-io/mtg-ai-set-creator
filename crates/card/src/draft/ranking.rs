//! Derive a pick order from the frozen choices, never the current set or sheets.
use super::{Draft, SEATS, Source, deck};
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

/// One vote per choice: a whole win for the winner, a fraction of a loss
/// for each distinct alternative. Unchosen cards never beat each other.
#[derive(Default)]
struct Votes {
    offers: usize,
    wins: usize,
    losses: f64,
}

#[derive(Default)]
struct Tally {
    row: Row,
    votes: [Votes; 3], // Human, LLM, local
}

impl Tally {
    fn finish(self) -> Option<Row> {
        let mut row = self.row;
        [row.human, row.llm, row.local] = self.votes.each_ref().map(|v| v.offers);
        let mut groups = 0;
        for v in self.votes.into_iter().filter(|v| v.offers > 0) {
            groups += 1;
            row.score += v.wins as f64 / (v.wins as f64 + v.losses);
            row.offered += v.offers;
            row.picked += v.wins;
            row.provisional |= v.offers < 5;
        }
        if groups == 0 {
            return None; // No comparison: unranked, not a score of zero.
        }
        row.score /= groups as f64;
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
    let mut seen = HashSet::new();
    let mut index = BTreeMap::new();
    let mut tallies = Vec::<Tally>::new();
    for (draft_index, d) in drafts.iter().enumerate() {
        if d.picks.is_empty() || !d.complete() || d.excluded || !d.guide.is_empty() || !seen.insert(&d.id) {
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
        for p in &d.picks {
            let group = match (&p.source, filter) {
                (Source::Human, Filter::Human | Filter::Both) => 0,
                (Source::Llm(m), Filter::Llm | Filter::Both) if model.is_none_or(|name| name == m) => 1,
                (Source::Local, Filter::Local) => 2,
                _ => continue,
            };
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
            winner.row.average += p.number as f64 + 1.0;
            winner.votes[group].offers += 1;
            winner.votes[group].wins += 1;
            let weight = 1.0 / others.len() as f64;
            for i in others {
                tallies[i].votes[group].offers += 1;
                tallies[i].votes[group].losses += weight;
            }
        }
    }
    let mut rows: Vec<_> = tallies.into_iter().filter_map(Tally::finish).collect();
    rows.sort_by(|a, b| {
        b.score.total_cmp(&a.score).then_with(|| (&a.name, &a.stem, &a.revision).cmp(&(&b.name, &b.stem, &b.revision)))
    });
    rows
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
