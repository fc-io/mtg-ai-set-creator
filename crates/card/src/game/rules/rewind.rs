//! [`check_log`]'s walk: every entry judged against the table of its own
//! moment, as [`check_entry`] judges it, in one pass. As in the table's
//! own walk (`state::Walk`), the moves standing form a stack that a
//! takeback cuts, and the walk goes back to a table it kept on the way
//! instead of replaying the log from the start: a takeback costs a few
//! dozen moves, however long the game.
//!
//! A takeback can change one thing before the moves it undoes. When it
//! undoes some of the taps right after a spell (the spell's [`trail`]),
//! that spell was paid with fewer, and its caster has less mana floating
//! from then on. The taps in between leave that mana alone, so every
//! table kept since the spell gets the mana it has now, worked out from
//! what the spell's step noted ([`Paid`]): nothing is replayed for it.
use super::super::state::{EVERY, MAX_KEPT, weight};
use super::walk::{Paid, Walker, taps};
use super::*;
use anyhow::Context;

/// A move standing, and what a takeback may need of it.
struct Standing {
    index: usize,
    /// The taps after it that pay for a spell it casts ([`trail`]).
    trail: Vec<Id>,
    /// Each tap entry in `trail`: its log index, and how many IDs the
    /// trail holds up to it.
    parts: Vec<(usize, usize)>,
    paid: Option<Paid>,
    /// The latest standing `move` up to this one, by place in the stack:
    /// the only move whose trail may reach past this one.
    owner: Option<usize>,
}

pub(super) struct Rewind<'a> {
    game: &'a Game,
    walker: Walker,
    /// The moves standing, oldest first. Talk never changes the table or
    /// the turn's bookkeeping.
    moves: Vec<Standing>,
    /// The walker after the first `n` moves, by increasing `n`, from the
    /// opening table.
    kept: Vec<(usize, Walker)>,
    weight: usize,
}

fn heft(w: &Walker) -> usize {
    weight(&w.state) + w.turn.weight()
}

impl<'a> Rewind<'a> {
    pub(super) fn new(game: &'a Game) -> Result<Self> {
        let walker = Walker::to(game, 0)?;
        let weight = heft(&walker);
        Ok(Self { game, kept: vec![(0, walker.clone())], walker, moves: Vec::new(), weight })
    }

    /// The hints on log entry `index`, after every entry before it.
    pub(super) fn step(&mut self, index: usize, e: &Entry) -> Result<Vec<Hint>> {
        let game = self.game;
        if let Action::TakeBack { to } = e.action {
            // As `Walker::to` says it.
            ensure!(to >= game.setup_len() && to < index, "Nothing to take back at entry {}.", index + 1);
            self.take_back(to)?;
            return Ok(Vec::new());
        }
        // As `check_entry`: the taps after it in the whole log, up to a takeback.
        let (trail, parts) = taps(e, game.log.iter().enumerate().skip(index + 1));
        let (hints, paid) = self.walker.step_paid(game, index, e, &trail)?;
        if !e.action.is_talk() {
            let owner = match e.action {
                Action::Move { .. } => Some(self.moves.len()),
                _ => self.moves.last().and_then(|m| m.owner),
            };
            self.moves.push(Standing { index, trail, parts, paid, owner });
            if self.moves.len().is_multiple_of(EVERY) {
                self.keep(self.moves.len());
            }
        }
        Ok(hints)
    }

    fn keep(&mut self, n: usize) {
        let weight = heft(&self.walker);
        if self.kept.last().is_some_and(|(at, _)| *at < n) && self.weight + weight <= MAX_KEPT {
            self.weight += weight;
            self.kept.push((n, self.walker.clone()));
        }
    }

    /// Undo the moves from log index `to` on.
    fn take_back(&mut self, to: usize) -> Result<()> {
        let stay = self.moves.partition_point(|m| m.index < to);
        if stay == self.moves.len() {
            // Nothing undone, so no tap of any trail: every one stands.
            return Ok(());
        }
        // The spell whose taps run past `to`, if any, now has only those before it.
        let mut fix = None;
        if let Some(p) = self.moves[..stay].last().and_then(|m| m.owner) {
            let m = &mut self.moves[p];
            let keep = m.parts.partition_point(|(index, _)| *index < to);
            if keep < m.parts.len() {
                let len = keep.checked_sub(1).map_or(0, |k| m.parts[k].1);
                m.parts.truncate(keep);
                m.trail.truncate(len);
                if let Some(paid) = &mut m.paid {
                    paid.cut(len);
                    fix = Some((p, paid.seat, paid.left(self.game, &self.walker.state)));
                }
            }
        }
        self.rewind(stay, fix)
    }

    /// Back to the walker after the first `stay` moves. `fix`: the move
    /// at that place in the stack paid with fewer taps, and left its seat
    /// this floating mana.
    fn rewind(&mut self, stay: usize, fix: Option<(usize, usize, Vec<Colors>)>) -> Result<()> {
        while self.kept.len() > 1 && self.kept.last().is_some_and(|(n, _)| *n > stay) {
            if let Some((_, gone)) = self.kept.pop() {
                self.weight = self.weight.saturating_sub(heft(&gone));
            }
        }
        if let Some((p, seat, pool)) = fix {
            // Kept after it, within its taps: nothing since changed that mana.
            for (_, w) in self.kept.iter_mut().rev().take_while(|(n, _)| *n > p) {
                w.turn.set_pool(seat, pool.clone());
            }
        }
        let (from, walker) = self.kept.last().context("No table to go back to.")?;
        let from = *from;
        self.walker = walker.clone();
        for n in from..stay {
            let m = &self.moves[n];
            let e = self.game.log.get(m.index).context("No such entry.")?;
            let (_, paid) = self
                .walker
                .step_paid(self.game, m.index, e, &m.trail)
                .with_context(|| format!("Entry {}", m.index + 1))?;
            self.moves[n].paid = paid;
            // The next takeback likely reaches a little further back.
            self.keep(n + 1);
        }
        self.moves.truncate(stay);
        Ok(())
    }
}
