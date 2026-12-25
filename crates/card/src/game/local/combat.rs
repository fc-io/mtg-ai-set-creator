//! Creatures in a fight for the scripted player: their size and combat
//! keywords, a fight worked out by power and toughness, and which attacks
//! and blocks look good.
use super::*;
use crate::game::rules::{self, has_keyword};
use std::collections::HashSet;

/// `+1/+1`, `-1/-1`, `+2/+0`: what a counter kind or a note's word adds.
fn modifier(text: &str) -> Option<(i64, i64)> {
    let (p, t) = text.split_once('/')?;
    if !p.starts_with(['+', '-']) || !t.starts_with(['+', '-']) {
        return None;
    }
    Some((p.parse().ok()?, t.parse().ok()?))
}

/// A creature's power and toughness: its card's (`*` or other text
/// counts as 0), plus counters such as `+1/+1` and `-1/-1`, plus `+N/+N`
/// in its note ("+3/+3 until end of turn").
pub fn power_toughness(game: &Game, state: &State, id: Id) -> (i32, i32) {
    let Some(card) = rules::shown(game, state, id) else { return (0, 0) };
    let number = |v: &Option<String>| v.as_deref().and_then(|s| s.trim().parse::<i64>().ok()).unwrap_or(0);
    let (mut power, mut toughness) = (number(&card.power), number(&card.toughness));
    if let Some(o) = state.objects.get(id) {
        for (kind, n) in &o.counters {
            if let Some((p, t)) = modifier(kind.trim()) {
                power += p * i64::from(*n);
                toughness += t * i64::from(*n);
            }
        }
        for word in o.note.split_whitespace() {
            let word = word.trim_matches(|c: char| !(c.is_ascii_digit() || matches!(c, '+' | '-' | '/')));
            if let Some((p, t)) = modifier(word) {
                power += p;
                toughness += t;
            }
        }
    }
    let clamp = |n: i64| n.clamp(-1_000_000, 1_000_000) as i32;
    (clamp(power), clamp(toughness))
}

#[derive(Clone, Debug, Default)]
pub(super) struct Body {
    pub id: Id,
    pub controller: usize,
    pub power: i32,
    pub toughness: i32,
    pub flying: bool,
    pub reach: bool,
    pub first: bool,
    pub double: bool,
    pub deathtouch: bool,
    pub trample: bool,
    pub lifelink: bool,
    pub indestructible: bool,
    pub vigilance: bool,
    pub menace: bool,
    pub defender: bool,
}

impl Body {
    /// Damage it deals unblocked.
    fn hits(&self) -> i32 {
        self.power.max(0) * if self.double { 2 } else { 1 }
    }

    fn size(&self) -> i32 {
        self.power + self.toughness
    }

    fn can_block(&self, attacker: &Body) -> bool {
        !attacker.flying || self.flying || self.reach
    }
}

pub(super) fn body(game: &Game, state: &State, id: Id) -> Option<Body> {
    let o = state.objects.get(id).filter(|o| o.zone == Some(Zone::Battlefield))?;
    let card = rules::shown(game, state, id)?;
    if !crate::stats::is_creature(&card) {
        return None;
    }
    let note = o.note.to_lowercase();
    let has = |word: &str| has_keyword(&card, word) || note.contains(word);
    let (power, toughness) = power_toughness(game, state, id);
    let text = card.rules_text.as_deref().unwrap_or_default().to_lowercase();
    Some(Body {
        id,
        controller: o.controller,
        power,
        toughness,
        flying: has("flying"),
        reach: has("reach"),
        first: has("first strike"),
        double: has("double strike"),
        deathtouch: has("deathtouch"),
        trample: has("trample"),
        lifelink: has("lifelink"),
        indestructible: has("indestructible"),
        vigilance: has("vigilance"),
        menace: has("menace"),
        defender: has("defender") || text.contains("can't attack"),
    })
}

#[derive(Debug, Default)]
pub(super) struct Fight {
    pub dead: Vec<Id>,
    /// Trample damage to the defending player.
    pub to_player: i32,
    /// Life gained by each seat (lifelink).
    pub gained: [i32; SEATS],
}

fn dies(body: &Body, damage: i32, touched: bool) -> bool {
    body.toughness <= 0 || !body.indestructible && (damage >= body.toughness || touched && damage > 0)
}

/// One attacker and its blockers, in their order: first strike and double
/// strike in a step of their own, deathtouch, trample (lethal damage to
/// each blocker first), lifelink and indestructible.
pub(super) fn fight(a: &Body, blockers: &[Body]) -> Fight {
    let mut out = Fight::default();
    let n = blockers.len();
    let (mut a_damage, mut a_touched, mut a_dead) = (0, false, false);
    let (mut b_damage, mut b_touched, mut b_dead) = (vec![0; n], vec![false; n], vec![false; n]);
    let early = a.first || a.double || blockers.iter().any(|b| b.first || b.double);
    let steps: &[bool] = if early { &[true, false] } else { &[false] };
    let strikes = |b: &Body, first_step: bool| if first_step { b.first || b.double } else { !b.first || b.double };
    for &step in steps {
        if !a_dead && strikes(a, step) {
            let mut left = a.power.max(0);
            let alive: Vec<usize> = (0..n).filter(|&i| !b_dead[i]).collect();
            let mut dealt = 0;
            for (k, &i) in alive.iter().enumerate() {
                let need = if a.deathtouch { 1 } else { (blockers[i].toughness - b_damage[i]).max(0) };
                let give = if k + 1 == alive.len() && !a.trample { left } else { left.min(need) };
                b_damage[i] += give;
                b_touched[i] |= a.deathtouch && give > 0;
                left -= give;
                dealt += give;
            }
            if a.trample && left > 0 {
                out.to_player += left;
                dealt += left;
            }
            if a.lifelink {
                out.gained[a.controller % SEATS] += dealt;
            }
        }
        for (i, b) in blockers.iter().enumerate() {
            if !b_dead[i] && strikes(b, step) {
                let p = b.power.max(0);
                a_damage += p;
                a_touched |= b.deathtouch && p > 0;
                if b.lifelink {
                    out.gained[b.controller % SEATS] += p;
                }
            }
        }
        a_dead |= dies(a, a_damage, a_touched);
        for (i, b) in blockers.iter().enumerate() {
            b_dead[i] |= dies(b, b_damage[i], b_touched[i]);
        }
    }
    if a_dead {
        out.dead.push(a.id);
    }
    out.dead.extend(blockers.iter().zip(&b_dead).filter(|(_, d)| **d).map(|(b, _)| b.id));
    out
}

/// Combat damage for `seat`'s attackers: life changes by seat, and the
/// creatures that die.
pub(super) fn damage(game: &Game, state: &State, seat: usize) -> ([i32; SEATS], Vec<Id>) {
    let other = Game::opponent(seat);
    let (mut life, mut dead) = ([0; SEATS], Vec::new());
    for &id in &state.sides[seat].battlefield {
        if !state.objects[id].attacking {
            continue;
        }
        let Some(a) = body(game, state, id) else { continue };
        let blockers: Vec<Body> = (0..state.objects.len())
            .filter(|&b| state.objects[b].blocking == Some(id))
            .filter_map(|b| body(game, state, b))
            .collect();
        if blockers.is_empty() {
            life[other] -= a.hits();
            if a.lifelink {
                life[seat] += a.hits();
            }
            continue;
        }
        let f = fight(&a, &blockers);
        life[other] -= f.to_player;
        for (s, gained) in f.gained.iter().enumerate() {
            life[s] += gained;
        }
        // A blocker blocks one attacker, so no creature dies twice.
        dead.extend(f.dead);
    }
    (life, dead)
}

fn creatures(game: &Game, state: &State, seat: usize) -> Vec<Body> {
    state.sides[seat].battlefield.iter().filter_map(|&id| body(game, state, id)).collect()
}

/// Attacks that look safe: no untapped creature of the other seat's
/// could block and kill it while surviving, or trade with it while worth
/// less. Everything stays home when the other seat's creatures could
/// kill `seat` next turn, unless the unblockable damage is lethal.
pub(super) fn attackers(game: &Game, state: &State, seat: usize) -> Vec<Id> {
    let other = Game::opponent(seat);
    let mine: Vec<Body> = creatures(game, state, seat)
        .into_iter()
        .filter(|b| b.power > 0 && !b.defender && !state.objects[b.id].tapped && !rules::is_sick(game, state, b.id))
        .collect();
    let theirs = creatures(game, state, other);
    let blockers: Vec<&Body> = theirs.iter().filter(|b| !state.objects[b.id].tapped).collect();
    let safe = |a: &Body| {
        blockers.iter().filter(|b| b.can_block(a)).all(|b| {
            let f = fight(a, &[(*b).clone()]);
            !f.dead.contains(&a.id) || f.dead.contains(&b.id) && b.size() >= a.size()
        })
    };
    let unblockable: i32 = mine.iter().filter(|a| !blockers.iter().any(|b| b.can_block(a))).map(Body::hits).sum();
    let lethal = unblockable >= state.sides[other].life;
    let threat: i32 = theirs.iter().filter(|b| !b.defender).map(Body::hits).sum();
    let exposed = threat >= state.sides[seat].life;
    mine.iter().filter(|a| lethal || safe(a) && (!exposed || a.vigilance)).map(|a| a.id).collect()
}

/// `(blocker, attacker)` pairs: blocks that kill the attacker and
/// survive, then, while the damage coming is lethal, blocks of the
/// biggest attackers left, trading where possible, else chumping with the
/// smallest creature.
pub(super) fn blocks(game: &Game, state: &State, seat: usize) -> Vec<(Id, Id)> {
    let other = Game::opponent(seat);
    let mut attackers: Vec<Body> =
        creatures(game, state, other).into_iter().filter(|b| state.objects[b.id].attacking).collect();
    attackers.sort_by_key(|a| std::cmp::Reverse(a.hits()));
    let mut free: Vec<Body> = creatures(game, state, seat)
        .into_iter()
        .filter(|b| !state.objects[b.id].tapped && state.objects[b.id].blocking.is_none())
        .collect();
    let mut incoming: i32 = attackers.iter().map(Body::hits).sum();
    let life = state.sides[seat].life;
    let (mut out, mut blocked) = (Vec::new(), HashSet::new());
    let stops = |a: &Body, b: &Body| if a.trample { a.hits().min(b.toughness.max(0)) } else { a.hits() };
    for a in attackers.iter().filter(|a| !a.menace) {
        let good = free
            .iter()
            .enumerate()
            .filter(|(_, b)| b.can_block(a))
            .filter(|(_, b)| {
                let f = fight(a, &[(*b).clone()]);
                f.dead.contains(&a.id) && !f.dead.contains(&b.id)
            })
            .min_by_key(|(_, b)| b.size())
            .map(|(i, _)| i);
        if let Some(i) = good {
            let b = free.remove(i);
            incoming -= stops(a, &b);
            out.push((b.id, a.id));
            blocked.insert(a.id);
        }
    }
    for a in attackers.iter().filter(|a| !a.menace && !blocked.contains(&a.id)) {
        if incoming < life {
            break;
        }
        let pick = free
            .iter()
            .enumerate()
            .filter(|(_, b)| b.can_block(a))
            .max_by_key(|(_, b)| (fight(a, &[(*b).clone()]).dead.contains(&a.id), -b.size()))
            .map(|(i, _)| i);
        if let Some(i) = pick {
            let b = free.remove(i);
            incoming -= stops(a, &b);
            out.push((b.id, a.id));
        }
    }
    out
}
