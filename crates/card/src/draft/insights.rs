//! Descriptive draft evidence, never game results or a claim about a player's intent.
use super::{Build, Draft, Format, Id, Pick, ranking::Row};
use crate::stats;
use std::collections::BTreeMap;

pub fn balance_flag(r: &Row) -> Option<&'static str> {
    if r.provisional || r.offered < 20 || r.built < 5 {
        return None;
    }
    let inclusion = r.played as f64 / r.built as f64;
    if r.score >= 0.70 && inclusion >= 0.75 {
        Some("Possibly too strong")
    } else if r.score <= 0.30 && inclusion <= 0.25 {
        Some("Possibly too weak")
    } else {
        None
    }
}

/// The two most frequent spell colors. Stable ties and canonical ordering
/// avoid calling a change in the relative order of two colors a pivot.
pub fn colors(d: &Draft, ids: &[Id], minimum: usize) -> String {
    let mut counts = [0usize; 5];
    for &id in ids {
        let c = d.deal.card(id);
        if !stats::is_land(c) {
            for color in crate::mana::colors(&c.colour_costs()) {
                counts[color as usize] += 1;
            }
        }
    }
    let mut order: Vec<_> = (0..5).filter(|&i| counts[i] >= minimum).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(counts[i]));
    order.truncate(2);
    order.sort_unstable();
    order.into_iter().map(|i| "WUBRG".as_bytes()[i] as char).collect()
}

pub fn archetype(d: &Draft, main: &[Id]) -> String {
    let mut tags = BTreeMap::new();
    for &id in main {
        for tag in &d.deal.card(id).archetype {
            *tags.entry(tag).or_insert(0) += 1;
        }
    }
    let mut label = colors(d, main, 1);
    if label.is_empty() {
        label = "Colorless".into();
    }
    if let Some((tag, n)) = tags.into_iter().max_by_key(|(_, n)| *n) {
        label.push_str(&format!(" · {tag} tag on {n} cards"));
    }
    label
}

#[derive(Debug, PartialEq, Eq)]
pub struct Highlight {
    /// Index among this seat's picks, not the global log.
    pub pos: usize,
    pub card: Id,
    pub label: String,
}

fn priority(strategy: &str) -> Option<&str> {
    strategy.split_once("Look for ").and_then(|(_, s)| s.split_once(" (")).map(|(p, _)| p)
}

/// Work on physical IDs so an identical later copy cannot hide an early cut.
pub fn review(d: &Draft, b: &Build) -> Vec<Highlight> {
    if !d.revealed || d.deal.format == Format::Sealed {
        return vec![];
    }
    let picks: Vec<_> = d.picks.iter().filter(|p| p.seat == b.seat).collect();
    let mut out = vec![];
    let mut pool = vec![];
    let mut base = String::new();
    let mut signals: BTreeMap<(usize, String), BTreeMap<usize, (usize, Id)>> = BTreeMap::new();
    let mut previous = None;
    for (pos, &p) in picks.iter().enumerate() {
        if p.offered.len() == 1 {
            continue;
        }
        let early = if d.deal.format == Format::Arena { pos < 5 } else { p.number < 3 };
        if early && !b.main.contains(&p.chosen) {
            out.push(Highlight { pos, card: p.chosen, label: "Early pick cut".into() });
        }
        pool.push(p.chosen);
        let window = &pool[pool.len().saturating_sub(6)..];
        let leaning = colors(d, window, 2);
        if !leaning.is_empty() && leaning != base {
            let label = if base.is_empty() {
                format!("Leaning {leaning}")
            } else {
                format!("Color shift {base} → {leaning}")
            };
            out.push(Highlight { pos, card: p.chosen, label });
            base = leaning;
        }
        let plan = priority(&p.strategy);
        if plan.is_some() && previous.is_some() && plan != previous {
            out.push(Highlight { pos, card: p.chosen, label: format!("Priority → {}", plan.unwrap_or_default()) });
        } else if matches!(p.source, super::Source::Llm(_)) && signals_change(p) {
            out.push(Highlight { pos, card: p.chosen, label: "Possible strategy shift".into() });
        }
        previous = plan;
        if d.deal.format != Format::Booster || p.number < d.deal.size() / 2 {
            continue;
        }
        // Repeated late, passed opportunities that ended up in other players' main decks.
        for &id in &p.offered {
            if id == p.chosen
                || !(0..super::SEATS).any(|s| s != b.seat && d.latest(s).is_some_and(|deck| deck.main.contains(&id)))
            {
                continue;
            }
            let c = d.deal.card(id);
            let mut tags = c.archetype.clone();
            if tags.is_empty() {
                let color = colors(d, &[id], 1);
                if !color.is_empty() {
                    tags.push(color);
                }
            }
            for tag in tags {
                signals.entry((p.round, tag)).or_default().entry(p.pack).or_insert((pos, id));
            }
        }
    }
    for ((_, tag), packs) in signals {
        if packs.len() < 2 {
            continue;
        }
        let &(pos, card) = packs.values().min().unwrap();
        out.push(Highlight { pos, card, label: format!("Possible missed {tag} signal · {} late packs", packs.len()) });
    }
    out.sort_by_key(|h| h.pos);
    out
}
fn signals_change(p: &Pick) -> bool {
    let s = p.strategy.to_lowercase();
    ["pivot", "switch to", "switching", "moving into", "shift to", "abandon", "splashing", "changing course"]
        .iter()
        .any(|key| s.contains(key))
}

/// Only compare matching gameplay revisions. Show latest observed revision first;
/// draft_index is relative to store::load's newest-first order.
pub struct Comparisons<'a> {
    pub preferences: Vec<(&'a Row, &'a Row)>,
    pub revisions: Vec<(&'a Row, &'a Row)>,
}
pub fn compare<'a>(human: &'a [Row], llm: &'a [Row], filtered: &'a [Row]) -> Comparisons<'a> {
    let lookup: BTreeMap<_, _> = llm.iter().map(|r| ((&r.stem, &r.revision), r)).collect();
    let mut preferences: Vec<_> =
        human.iter().filter_map(|r| lookup.get(&(&r.stem, &r.revision)).map(|&other| (r, other))).collect();
    let mut versions: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for r in filtered {
        versions.entry(&r.stem).or_default().push(r);
    }
    let mut revisions = vec![];
    for mut rows in versions.into_values() {
        rows.sort_by_key(|r| r.draft_index);
        for pair in rows.windows(2) {
            revisions.push((pair[1], pair[0]));
        }
    }
    for group in [&mut preferences, &mut revisions] {
        group.sort_by(|(a, b), (x, y)| {
            (a.provisional || b.provisional)
                .cmp(&(x.provisional || y.provisional))
                .then_with(|| (x.score - y.score).abs().total_cmp(&(a.score - b.score).abs()))
        });
    }
    Comparisons { preferences, revisions }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn flags_need_main_deck_evidence_and_pairs_match_only_same_revision() {
        let mut r = Row {
            stem: "A".into(),
            revision: "v1".into(),
            score: 0.9,
            offered: 40,
            built: 4,
            played: 4,
            draft_index: 1,
            ..Default::default()
        };
        assert_eq!(balance_flag(&r), None);
        r.built = 5;
        assert!(balance_flag(&r).is_some());
        let mut latest = r.clone();
        latest.revision = "v2".into();
        latest.draft_index = 0;
        latest.score = 0.1;
        latest.played = 1;
        assert_eq!(balance_flag(&latest), Some("Possibly too weak"));
        let rows = [r.clone(), latest.clone()];
        let c = compare(&rows[..1], &rows[1..], &rows);
        assert!(c.preferences.is_empty());
        assert_eq!(c.revisions, vec![(&r, &latest)]);
        assert_eq!(compare(&rows, &rows[1..], &[]).preferences.len(), 1);
    }
    #[test]
    fn duplicate_copies_and_late_packs_link_to_exact_replay_indices() {
        let mut d = Draft::default();
        d.deal.copies = vec!["A".into(); 12];
        d.deal.packs = vec![vec![0, 1, 2, 3, 4, 5]];
        d.deal.cards.insert("A".into(), crate::Card { archetype: vec!["WU".into()], ..crate::Card::named("A") });
        for i in 0..5 {
            d.picks.push(Pick { number: i, pack: i, offered: vec![i, i + 5], chosen: i, ..Default::default() });
        }
        let b = Build { main: vec![1, 2], ..Default::default() };
        d.builds.push(Build { seat: 1, main: vec![8, 9], ..Default::default() });
        assert!(review(&d, &b).is_empty());
        d.revealed = true;
        let h = review(&d, &b);
        assert_eq!((h[0].pos, h[0].card), (0, 0));
        assert_eq!((h[1].pos, h[1].card), (3, 8));
        d.deal.format = Format::Arena;
        assert!(!review(&d, &b).iter().any(|h| h.label.contains("signal")));
        d.deal.format = Format::Sealed;
        assert!(review(&d, &b).is_empty());
    }
}
