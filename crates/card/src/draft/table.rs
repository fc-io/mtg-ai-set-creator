//! The pack handed to a seat is determined by the deal and turn alone.
//! Seat replies can arrive in any order. Never pass until all eight lock.
use super::*;
use anyhow::{Result, ensure};
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Turn {
    pub round: usize,
    pub number: usize,
    pub pack: usize,
    pub offered: Vec<Id>,
}

fn pack_at(round: usize, number: usize, seat: usize) -> usize {
    let shift = if round % 2 == 0 { SEATS - number % SEATS } else { number % SEATS };
    round * SEATS + (seat + shift) % SEATS
}

impl Draft {
    /// A locked seat waits while the others finish this pick.
    pub fn turn(&self, seat: usize) -> Option<Turn> {
        let t = self.picks.len() / SEATS;
        let size = self.deal.size();
        if size == 0 || seat >= SEATS || self.picks[t * SEATS..].iter().any(|p| p.seat == seat) {
            return None;
        }
        let (round, number) = (t / size, t % size);
        let pack = pack_at(round, number, seat);
        let mut offered = self.deal.packs.get(pack)?.clone();
        for p in self.picks[round * size * SEATS..].iter().filter(|p| p.pack == pack) {
            offered.retain(|i| *i != p.chosen);
        }
        Some(Turn { round, number, pack, offered })
    }

    pub fn lock(
        &mut self,
        seat: usize,
        turn: Turn,
        chosen: Id,
        source: Source,
        reason: String,
        strategy: String,
    ) -> Result<()> {
        ensure!(self.turn(seat).as_ref() == Some(&turn), "This pick is already locked or the pack has moved.");
        let p = Pick {
            seat,
            round: turn.round,
            number: turn.number,
            pack: turn.pack,
            offered: turn.offered,
            chosen,
            source,
            reason,
            strategy,
        };
        decision(&p)?;
        self.picks.push(p);
        Ok(())
    }
}

fn author(seat: usize, source: &Source) -> Result<()> {
    ensure!(seat < SEATS && (seat == 0) == matches!(source, Source::Human), "Wrong author for this draft seat.");
    if let Source::Llm(model) = source {
        ensure!(!model.trim().is_empty(), "Missing draft model.");
    }
    Ok(())
}
fn decision(p: &Pick) -> Result<()> {
    author(p.seat, &p.source)?;
    ensure!(p.offered.contains(&p.chosen), "That copy isn't in this booster.");
    ensure!(
        p.seat == 0 || (!p.reason.trim().is_empty() && !p.strategy.trim().is_empty()),
        "The bot must explain its choice and update its strategy."
    );
    Ok(())
}

/// Rebuild the table from the log when opening a draft from disk. Don't
/// trust copy indices, pack contents or deck membership from a shared set.
pub fn validate(d: &Draft) -> Result<()> {
    let deal = &d.deal;
    let size = deal.size();
    ensure!(deal.packs.len() == 3 * SEATS && (1..=100).contains(&size), "Expected 24 complete draft boosters.");
    ensure!(
        deal.copies.len() == deal.packs.len() * size && deal.copies.iter().all(|s| deal.cards.contains_key(s)),
        "Missing cards in the draft."
    );
    let mut ids = HashSet::new();
    for pack in &deal.packs {
        ensure!(
            pack.len() == size && pack.iter().all(|&id| id < deal.copies.len() && ids.insert(id)),
            "Uneven packs or duplicate draft copies."
        );
    }
    ensure!(d.watched.iter().all(|i| ids.contains(i)), "Invalid watched card.");
    ensure!(d.picks.len() <= ids.len(), "Too many picks.");
    let mut packs = deal.packs.clone();
    for (t, step) in d.picks.chunks(SEATS).enumerate() {
        let mut locked = [false; SEATS];
        for p in step {
            decision(p)?;
            ensure!(!locked[p.seat] && (p.round, p.number) == (t / size, t % size), "Repeated or out-of-order pick.");
            locked[p.seat] = true;
            ensure!(
                p.pack == pack_at(p.round, p.number, p.seat) && p.offered == packs[p.pack],
                "The recorded pack doesn't match the deal."
            );
            packs[p.pack].retain(|&i| i != p.chosen);
        }
    }
    ensure!(!d.revealed || d.complete(), "Can't reveal an unfinished draft.");
    ensure!(d.working.seat == 0 && d.working.source == Source::Human, "Wrong working deck owner.");
    let mut pool: HashSet<_> = d.pool(0).into_iter().collect();
    ensure!(
        d.working.main.iter().all(|i| pool.remove(i)) && d.working.basics.iter().all(|&n| n <= 100),
        "Invalid working deck."
    );
    for b in &d.builds {
        ensure!(d.complete(), "Builds require a completed draft.");
        author(b.seat, &b.source)?;
        super::deck::validate(d, b)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotations_wrap_and_late_picks_cannot_change_a_saved_table() -> Result<()> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
        let mut d =
            Draft { deal: super::super::supply::deal(&root, "draft-night", true, None, 0)?, ..Default::default() };
        let first = d.turn(0).unwrap();
        let mut chosen = HashSet::new();
        for turn in 0..45 {
            let human = d.turn(0).unwrap();
            match turn {
                0 => assert_eq!(human.pack, 0),
                1 => assert_eq!(human.pack, 7),
                8 => assert_eq!(human.pack, 0),
                16 => assert_eq!(human.pack, 9),
                31 => assert_eq!(human.pack, 23),
                _ => (),
            }
            assert_eq!(human.offered.len(), 15 - turn % 15);
            for s in [3, 0, 2, 7, 5, 4, 1, 6] {
                let t = d.turn(s).unwrap();
                let id = t.offered[0];
                assert!(chosen.insert(id));
                let who = if s == 0 { Source::Human } else { Source::Local };
                if s != 0 {
                    assert!(d.lock(s, t.clone(), id, who.clone(), "".into(), "New plan".into()).is_err());
                }
                d.lock(s, t, id, who, "Mana curve".into(), "Stay open".into())?;
                if s != 6 {
                    assert!(d.turn(s).is_none());
                }
            }
            assert!(d.lock(0, first.clone(), first.offered[0], Source::Human, String::new(), String::new()).is_err());
        }
        validate(&d)?;
        assert_eq!(chosen.len(), 360);
        assert!(d.complete());
        assert!(d.turn(0).is_none());
        d.picks[1].source = Source::Local;
        assert!(validate(&d).is_err());
        d.picks[1].source = Source::Human;
        d.picks[3].pack = usize::MAX;
        assert!(validate(&d).is_err());
        Ok(())
    }
}
