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

/// The same schedule drives live play and validation of recorded picks.
fn position(deal: &Deal, t: usize, seat: usize) -> Option<(usize, usize, usize)> {
    let seats = deal.seats();
    if seat >= seats || t >= deal.picks_per_seat() {
        return None;
    }
    match deal.format {
        Format::Sealed => None,
        Format::Arena => Some((0, t, t * seats + seat)),
        Format::Booster => {
            let (round, number) = (t / deal.size(), t % deal.size());
            let shift = if round % 2 == 0 { SEATS - number % SEATS } else { number % SEATS };
            Some((round, number, round * SEATS + (seat + shift) % SEATS))
        }
    }
}

impl Draft {
    /// A locked seat waits while the others finish this pick.
    pub fn turn(&self, seat: usize) -> Option<Turn> {
        let seats = self.seats();
        let t = self.picks.len() / seats;
        let (round, number, pack) = position(&self.deal, t, seat)?;
        if self.picks[t * seats..].iter().any(|p| p.seat == seat) {
            return None;
        }
        let mut offered = self.deal.packs.get(pack)?.clone();
        if self.deal.format == Format::Booster {
            for p in self.picks[round * self.deal.size() * SEATS..].iter().filter(|p| p.pack == pack) {
                offered.retain(|i| *i != p.chosen);
            }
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
    ensure!(p.offered.contains(&p.chosen), "That copy wasn't offered.");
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
    let seats = deal.seats();
    let count = deal.format.packs_per_seat() * seats;
    ensure!(deal.packs.len() == count, "Expected {count} packs for {}.", deal.format.label());
    if deal.format == Format::Arena {
        if let Some(s) = &deal.arena_sampling {
            ensure!(
                s.strength <= 100
                    && s.evidence.len() == deal.arena_ranked
                    && s.evidence.iter().all(|(stem, o)| {
                        let c = &o.counts;
                        deal.cards.contains_key(stem)
                            && (500..=1500).contains(&o.tickets)
                            && (s.strength != 0 || o.tickets == 1000)
                            && o.samples > 0
                            && c.picked <= c.offered
                            && c.played <= c.built
                            && c.sealed_played <= c.sealed_available
                    }),
                "Invalid Arena sampling evidence."
            );
        }
        ensure!(size == ARENA_CHOICES, "Arena offers must contain three cards.");
        ensure!(deal.arena_ranked <= deal.cards.len() && deal.arena_filter.is_some(), "Invalid Arena ranking source.");
    } else {
        ensure!((1..=MAX_PACK_SIZE).contains(&size), "Invalid booster size.");
        ensure!(
            deal.arena_ranked == 0 && deal.arena_filter.is_none() && deal.arena_sampling.is_none(),
            "Unexpected Arena ranking source."
        );
    }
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
        if deal.format == Format::Arena {
            let stems: HashSet<_> = pack.iter().map(|&id| &deal.copies[id]).collect();
            ensure!(stems.len() == ARENA_CHOICES, "Arena offers must contain three distinct cards.");
        }
    }
    ensure!(d.watched.iter().all(|i| ids.contains(i)), "Invalid watched card.");
    ensure!(d.picks.len() <= deal.picks_per_seat() * seats, "Too many picks.");
    let mut packs = deal.packs.clone();
    for (t, step) in d.picks.chunks(seats).enumerate() {
        let mut locked = [false; SEATS];
        for p in step {
            decision(p)?;
            ensure!(p.seat < seats && !locked[p.seat], "Repeated pick.");
            locked[p.seat] = true;
            ensure!(
                position(deal, t, p.seat) == Some((p.round, p.number, p.pack)) && p.offered == packs[p.pack],
                "The recorded pack doesn't match the deal."
            );
            packs[p.pack].retain(|&i| i != p.chosen);
        }
    }
    ensure!(!d.revealed || d.complete(), "Can't reveal an unfinished draft.");
    ensure!(d.working.seat == 0 && d.working.source == Source::Human, "Wrong working deck owner.");
    let mut pool: HashSet<_> = d.pool(0).into_iter().collect();
    ensure!(
        d.working.main.iter().all(|i| pool.remove(i))
            && d.working.basics.iter().chain(&d.working.side_basics).all(|&n| n <= super::deck::MAX_BASICS),
        "Invalid working deck."
    );
    for b in &d.builds {
        ensure!(d.complete(), "Builds require a completed draft.");
        author(b.seat, &b.source)?;
        ensure!(b.seat < seats, "A build for a seat that wasn't dealt.");
        super::deck::validate(d, b)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_sealed_or_arena_event_deals_only_your_seat_and_takes_no_bot_build() -> Result<()> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
        let deal = supply::sealed(&root, "draft-night", true, None, 0)?;
        assert_eq!((deal.packs.len(), deal.seats()), (6, 1));
        let mut d = Draft { deal, id: store::new_id(), ..Default::default() };
        assert!(d.complete() && !d.has_opponents() && d.turn(0).is_none());
        assert_eq!((d.pool(0).len(), d.pool(1).len()), (90, 0));
        d.working.main = d.pool(0)[..23].to_vec();
        d.working.basics = [4, 4, 3, 3, 3];
        d.builds.push(d.working.clone());
        validate(&d)?;
        let mut bot = d.clone();
        bot.builds.push(Build { seat: 1, source: Source::Local, ..Build::default() });
        assert!(validate(&bot).is_err(), "no seat to build for");

        let deal = supply::arena(&root, "draft-night", true, Some(5), &[], ranking::Filter::Both)?;
        assert_eq!((deal.packs.len(), deal.copies.len(), deal.seats()), (45, 135, 1));
        let mut d = Draft { deal, id: store::new_id(), ..Default::default() };
        for number in 0..45 {
            assert!(!d.complete() && d.turn(1).is_none());
            let t = d.turn(0).unwrap();
            assert_eq!((t.number, t.pack), (number, number));
            let id = t.offered[0];
            d.lock(0, t, id, Source::Human, String::new(), String::new())?;
        }
        assert!(d.complete() && !d.has_opponents());
        assert_eq!(d.pool(0).len(), 45);
        validate(&d)?;

        // Same packs of an event dealt for eight seats: your seat's alone.
        for old in [
            supply::sealed_table(&root, "draft-night", true, Some(3), 0)?,
            supply::arena_table(&root, "draft-night", true, Some(3), &[], ranking::Filter::Both)?,
        ] {
            let mine = Draft { deal: old.clone(), ..Default::default() };
            let solo = Draft { deal: old.only_your_seat(), ..Default::default() };
            assert_eq!(solo.seats(), 1);
            validate(&solo)?;
            let stems = |d: &Draft| {
                d.deal
                    .packs
                    .iter()
                    .step_by(d.seats())
                    .flatten()
                    .map(|&id| d.deal.copies[id].clone())
                    .collect::<Vec<_>>()
            };
            assert_eq!(stems(&solo), stems(&mine));
        }
        let booster = supply::deal(&root, "draft-night", true, Some(3), 0)?;
        assert_eq!(booster.only_your_seat(), booster);
        Ok(())
    }

    /// Sealed as dealt before it was solo, for eight seats: still read.
    #[test]
    fn sealed_opens_six_normal_boosters_and_builds_without_making_or_ranking_picks() -> Result<()> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
        let deal = supply::sealed_table(&root, "draft-night", true, None, 0)?;
        assert_eq!((deal.format, deal.size(), deal.picks_per_seat()), (Format::Sealed, 15, 0));
        assert_eq!(deal.forced_picks_per_seat(), 0);
        let mut d = Draft { deal, id: store::new_id(), ..Default::default() };
        assert!(d.complete());
        let mut seen = HashSet::new();
        for seat in 0..SEATS {
            assert!(d.turn(seat).is_none());
            let pool = d.pool(seat);
            assert_eq!(pool.len(), 90);
            assert!(pool.iter().all(|&id| seen.insert(id)));
            if seat > 0 {
                let build = deck::local_build(&d, seat);
                assert!(build.strategy_review.contains("Sealed"));
                d.builds.push(build);
            }
        }
        assert!(d.pool(SEATS).is_empty());
        d.working.main = vec![d.pool(0)[0]];
        d.working.basics = deck::suggest(&d, &d.working.main);
        d.builds.push(d.working.clone());
        d.revealed = true;
        let dir = tempfile::tempdir()?;
        store::save(dir.path(), &d)?;
        let loaded = store::load(dir.path())?;
        assert_eq!(loaded[0], d);
        assert!(ranking::rank(&loaded, ranking::Filter::Both).is_empty());
        d.picks.push(Pick { offered: vec![0], ..Pick::default() });
        assert!(validate(&d).is_err());
        d.picks.clear();
        d.working.main = vec![d.pool(1)[0]];
        assert!(validate(&d).is_err());
        d.working.main.clear();
        d.deal.packs.pop();
        assert!(validate(&d).is_err());
        Ok(())
    }

    #[test]
    fn arena_locks_each_offer_once_and_rejects_malformed_deals_and_logs() -> Result<()> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
        // As dealt before Arena was solo, for eight seats: still read.
        let deal = supply::arena_table(&root, "draft-night", true, None, &[], ranking::Filter::Both)?;
        assert_eq!((deal.format, deal.size(), deal.picks_per_seat()), (Format::Arena, 3, 45));
        // Every offer has a choice: no forced picks.
        assert!(deal.packs.iter().all(|offer| offer.len() == 3));
        assert_eq!(deal.forced_picks_per_seat(), 0);
        assert_eq!((deal.packs.len(), deal.copies.len()), (360, 1080));
        let mut d = Draft { deal, id: store::new_id(), ..Default::default() };
        let dir = tempfile::tempdir()?;
        for number in 0..45 {
            for seat in (0..SEATS).rev() {
                assert!(!d.complete());
                let t = d.turn(seat).unwrap();
                assert_eq!((t.round, t.number, t.pack), (0, number, number * SEATS + seat));
                assert_eq!(t.offered, d.deal.packs[t.pack]);
                let id = t.offered[0];
                let who = if seat == 0 { Source::Human } else { Source::Local };
                d.lock(seat, t, id, who, "Efficient".into(), "Stay open".into())?;
                if seat != 0 {
                    assert!(d.turn(seat).is_none());
                }
                if d.picks.len() == 25 {
                    store::save(dir.path(), &d)?;
                    d = store::read(dir.path(), &d.id)?;
                }
            }
        }
        assert!(d.complete());
        assert!(d.turn(0).is_none());
        assert_eq!(d.pool(0).len(), 45);
        d.builds.push(deck::local_build(&d, 1));
        store::save(dir.path(), &d)?;
        assert_eq!(store::read(dir.path(), &d.id)?, d);
        let wrong = |edit: fn(&mut Draft)| {
            let mut bad = d.clone();
            edit(&mut bad);
            assert!(validate(&bad).is_err());
        };
        wrong(|d| d.deal.copies[1] = d.deal.copies[0].clone());
        wrong(|d| d.deal.packs[1][0] = 0);
        wrong(|d| d.deal.packs[1][0] = usize::MAX);
        wrong(|d| d.deal.arena_ranked = usize::MAX);
        wrong(|d| d.picks[0].pack = usize::MAX);
        wrong(|d| d.picks[0].seat = usize::MAX);
        wrong(|d| d.picks[0].round = 1);
        wrong(|d| d.picks[0].number = 1);
        wrong(|d| d.picks[0].offered.swap(1, 2));
        wrong(|d| d.picks.push(d.picks[0].clone()));
        wrong(|d| d.working.main.push(d.deal.packs[0][1]));
        Ok(())
    }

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
