//! Deterministic fallback, not a model response. Score only this seat's
//! copies and the offered cards. The same preferences guide picks and cuts.
use super::{Build, Curve, Draft, Id, Source, assess, colors, land_sources, pips, suggest};
use crate::draft::Format;
use crate::{Rarity, stats};
use std::cmp::Reverse;
use std::fmt::Write;

// Rough targets for 23 spells: mana value 0–1, 2, 3, 4 and 5+.
const TARGET: [usize; 5] = [2, 6, 6, 5, 4];

fn focus(pips: [usize; 5]) -> Vec<usize> {
    let mut order: Vec<_> = (0..5).filter(|&i| pips[i] > 0).collect();
    order.sort_by_key(|&i| Reverse(pips[i]));
    order.truncate(2);
    order.sort_unstable(); // A shift from 8W/7U to 7W/8U isn't a pivot.
    order
}

struct Candidate {
    id: Id,
    score: i32,
    slot: Option<usize>,
    creature: bool,
    role: &'static str,
    off_color: bool,
}

impl Candidate {
    fn new(d: &Draft, id: Id, seat: usize, base: &[usize]) -> Self {
        let c = d.deal.card(id);
        if stats::is_land(c) {
            let sources = land_sources(c);
            let hits = base.iter().filter(|&&i| sources[i]).count();
            let (score, role) = match hits {
                2 => (10 + 3 * i32::from(seat == 6), "fixing for both main colors"),
                1 => (-5, "a land in a main color"),
                _ => (-10, "a speculative land"),
            };
            return Self { id, slot: None, score, role, creature: false, off_color: hits == 0 && !base.is_empty() };
        }

        let support = std::array::from_fn(|i| usize::from(base.contains(&i)));
        let cost = pips(std::iter::once(c), support);
        let extra = (0..5).filter(|&i| cost[i] > 0 && !base.contains(&i)).count();
        let off_color = extra > 0 && base.len() == 2;
        let slot = Curve::slot(c);
        let creature = stats::is_creature(c);
        let rules = c.rules_text.as_deref().unwrap_or_default().to_ascii_lowercase();
        let removal = ["destroy target", "exile target", "damage to any target", "damage to target creature", "gets -"]
            .iter()
            .any(|text| rules.contains(text));
        let early = slot <= 1;
        let evasive = rules.contains("flying") || rules.contains("menace") || rules.contains("can't be blocked");
        let role = if removal {
            "removal"
        } else if evasive {
            "evasion"
        } else if creature && early {
            "an early creature"
        } else if creature {
            "a creature"
        } else if rules.contains("draw ") {
            "card draw"
        } else if early {
            "a cheap spell"
        } else {
            "a support spell"
        };
        let rarity = match c.rarity() {
            Rarity::Rare | Rarity::Mythic => 4,
            Rarity::Uncommon => 2,
            _ => 0,
        };
        // Approximate the seven seats' styles without assigning colors.
        let preference = match seat {
            1 => early && creature,
            2 => rules.contains("whenever") || rules.contains("for each") || rules.contains("token"),
            3 => rarity > 0 || cost == [0; 5],
            4 => removal || rules.contains("draw "),
            5 => creature && c.toughness.as_deref().and_then(|t| t.parse::<u32>().ok()).is_some_and(|t| t >= 3),
            6 => rules.contains("add ") || rules.contains("basic land") || (off_color && rarity > 0),
            _ => evasive || rules.contains("haste"),
        };
        let fit = if extra == 0 && !base.is_empty() {
            4
        } else if off_color {
            -6
        } else {
            0
        };
        let score = fit + rarity + 3 * i32::from(preference) + 5 * i32::from(removal) + 2 * i32::from(evasive)
            - 2 * extra.saturating_sub(1) as i32;
        Self { id, score, slot: Some(slot), creature, role, off_color }
    }

    fn rank(&self, curve: &Curve) -> i32 {
        let Some(slot) = self.slot else { return self.score };
        let gap = if curve.counts[slot] < TARGET[slot] { 3 } else { -2 };
        let bodies = if self.creature && curve.creatures < 15 { 3 } else { 0 };
        self.score + gap + bodies
    }
}

fn needs(d: &Draft, ids: &[Id]) -> [usize; 5] {
    pips(ids.iter().map(|&id| d.deal.card(id)), [0; 5])
}

/// Pick from a nonempty pack. A forced pick gets a strategy update, but
/// its explanation never suggests that the seat preferred it to a rival.
pub fn local_pick(d: &Draft, seat: usize, offered: &[Id]) -> (Id, String, String) {
    let mut pool = d.pool(seat);
    let base = focus(needs(d, &pool));
    let mut curve = Curve::of(d, &pool);
    let pick = offered
        .iter()
        .map(|&id| Candidate::new(d, id, seat, &base))
        .max_by_key(|option| {
            let guide = d.guide.iter().position(|key| key == &d.deal.copies[option.id]).unwrap_or(usize::MAX);
            (option.rank(&curve), Reverse(guide))
        })
        .expect("a draft turn has a nonempty pack");
    let card = d.deal.card(pick.id);
    let fit = if pick.off_color {
        "outside the main colors; likely a sideboard card"
    } else if pick.slot.is_none() {
        "competing with free basic lands"
    } else if pick.slot.is_some_and(|s| curve.counts[s] < TARGET[s]) {
        "in a gap on the curve"
    } else {
        "in a crowded part of the curve"
    };
    let prefix = if offered.len() == 1 { "Forced pick: " } else { "" };
    let reason = format!("{prefix}{} offers {} {fit}.", card.name, pick.role);
    pool.push(pick.id);
    curve.add(card);
    let updated = focus(needs(d, &pool));
    let plan = if updated.is_empty() {
        "stay open".to_owned()
    } else if updated == base {
        format!("stay in {}", colors(&updated))
    } else {
        format!("lean toward {}", colors(&updated))
    };
    let priority = if curve.early() < 6 {
        "cheap plays"
    } else if curve.creatures < 14 {
        "creatures"
    } else {
        "interaction"
    };
    let strategy = format!(
        "Local plan: {plan}. Look for {priority} ({} early plays, {} creatures so far).",
        curve.early(),
        curve.creatures
    );
    (pick.id, reason, strategy)
}

/// Build for 23 spells, preferring the pool's two deepest colors. Off-color
/// spells are insurance for a thin pool, not reasons to stretch a good one.
pub fn local_build(d: &Draft, seat: usize) -> Build {
    let pool = d.pool(seat);
    let base = focus(needs(d, &pool));
    let mut spells: Vec<_> = pool
        .iter()
        .copied()
        .filter(|&id| !stats::is_land(d.deal.card(id)))
        .map(|id| Candidate::new(d, id, seat, &base))
        .collect();
    let mut b = Build { seat, source: Source::Local, ..Build::default() };
    let mut curve = Curve::default();
    let mut cut = "All spells in the pool made the deck.".to_owned();
    while let Some((index, next)) = spells.iter().enumerate().max_by_key(|(_, s)| (!s.off_color, s.rank(&curve))) {
        if b.main.len() == 23 {
            let why = if next.off_color {
                "would stretch the mana"
            } else if next.slot.is_some_and(|s| curve.counts[s] >= TARGET[s]) {
                "competes in a crowded part of the curve"
            } else {
                "would leave less room for lands"
            };
            cut = format!("Hardest cut: {} {why}.", d.deal.card(next.id).name);
            break;
        }
        b.main.push(next.id);
        curve.add(d.deal.card(next.id));
        spells.remove(index);
    }
    let demand = needs(d, &b.main);
    // Dual lands get slots before free basics. Don't fill the deck with
    // drafted basics of the wrong color just because they were forced.
    for &id in &pool {
        let c = d.deal.card(id);
        if stats::is_land(c) && b.main.len() < 40 {
            let sources = land_sources(c);
            if (0..5).filter(|&i| demand[i] > 0 && sources[i]).count() >= 2 {
                b.main.push(id);
            }
        }
    }
    b.basics = suggest(d, &b.main);
    b.assessment = format!("{} {cut}", assess(d, &b));
    let finish = colors(&focus(demand));
    b.strategy_review = if d.deal.format == Format::Sealed {
        format!(
            "The deepest colors in the Sealed pool were {}. Built {finish} with {} of {} cards plus basic lands.",
            colors(&base),
            b.main.len(),
            pool.len()
        )
    } else {
        review(d, &b, &finish)
    };
    b
}

fn review(d: &Draft, b: &Build, finish: &str) -> String {
    let (forced, choices): (Vec<_>, Vec<_>) =
        d.picks.iter().filter(|p| p.seat == b.seat).partition(|p| p.offered.len() == 1);
    let opening: Vec<_> = choices.iter().take(5).map(|p| p.chosen).collect();
    let start = colors(&focus(needs(d, &opening)));
    let mut text = if let Some(first) = opening.first() {
        let name = &d.deal.card(*first).name;
        let result = if b.main.contains(first) { "made the deck" } else { "went to the sideboard" };
        let change = if start == finish {
            format!("Kept the opening {finish} plan.")
        } else {
            format!("Shifted from {start} in the opening picks to {finish} for more playables.")
        };
        format!("{change} First choice: {name} {result}.")
    } else {
        format!("No choices to steer the draft; the deck ended up {finish}.")
    };
    if !forced.is_empty() {
        let kept = forced.iter().filter(|p| b.main.contains(&p.chosen)).count();
        write!(text, " Forced picks in the main deck: {kept}/{}.", forced.len()).unwrap();
    }
    text
}
