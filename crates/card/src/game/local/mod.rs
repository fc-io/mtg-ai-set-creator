//! The scripted opponent that needs no AI provider ([`Control::Local`]):
//! a simple player that keeps to the rules [`rules`] checks.
//!
//! On its turn it untaps, draws, plays a land, casts the permanents it
//! can pay for (largest first, tapping the fewest-color sources), attacks
//! when that looks safe and hands over so the other seat can block. Given
//! the move back in combat, it works out combat damage by power and
//! toughness, moves the dead to graveyards, discards down to seven and
//! ends the turn. On the other seat's turn it blocks when a block kills
//! the attacker and survives, or when lethal damage is coming, and passes
//! back. It concedes when it has lost by the rules.
//!
//! It never carries out card text: it casts no instants, sorceries or
//! Auras, nothing with `{X}` or an additional cost, and leaves triggered
//! and activated abilities alone. A spell or ability of the other seat's
//! on the stack is theirs to resolve: it passes back.
use super::rules::{self, Facts};
use super::*;
use crate::stats::{is_creature, is_land};

mod combat;

pub use combat::power_toughness;

/// What `seat` does when it holds priority, as entries ready for
/// [`Game::record_all`], each with a short reason. Always ends with a
/// hand-over: [`Action::Pass`], [`Action::Turn`] or [`Action::Concede`].
pub fn turn(game: &Game, seat: usize, at: i64) -> Result<Vec<Entry>> {
    ensure!(seat < SEATS, "No such seat.");
    ensure!(!game.closed, "This game is closed: reopen it first.");
    let state = game.state()?;
    ensure!(state.loser.is_none(), "The game is over.");
    ensure!(state.priority == seat, "It isn't {}'s move.", game.players[seat].name);
    let facts = rules::facts(game, &state);
    let mut bot = Bot { game, seat, other: Game::opponent(seat), at, state, facts, entries: Vec::new() };
    if let Some(why) = bot.facts.should_lose[seat] {
        bot.push(Action::Concede, format!("Conceding: {why}."))?;
    } else if bot.state.active == seat {
        bot.own_turn()?;
    } else {
        bot.respond()?;
    }
    Ok(bot.entries)
}

/// A card it casts: a permanent with a mana cost and no `{X}`, no Aura
/// or battle, no additional cost, and a creature with toughness.
fn castable(card: &Card) -> bool {
    let cost = card.mana_cost.as_deref().unwrap_or_default();
    let symbols = crate::mana::symbols(cost);
    let types = card.type_line.as_deref().unwrap_or_default().to_lowercase();
    let text = card.rules_text.as_deref().unwrap_or_default().to_lowercase();
    let toughness = card.toughness.as_deref().and_then(|t| t.trim().parse::<i32>().ok()).unwrap_or(0);
    rules::is_permanent(card)
        && !is_land(card)
        && !symbols.is_empty()
        && !symbols.iter().any(|s| matches!(s.kind(), crate::mana::SymbolKind::Variable(_)))
        && !types.contains("aura")
        && !types.contains("battle")
        && !text.contains("additional cost")
        && (!is_creature(card) || toughness > 0)
}

struct Bot<'a> {
    game: &'a Game,
    seat: usize,
    other: usize,
    at: i64,
    state: State,
    facts: Facts,
    entries: Vec<Entry>,
}

impl Bot<'_> {
    fn push(&mut self, action: Action, reason: impl Into<String>) -> Result<()> {
        let mut e = Entry::new(self.seat, Source::Local, action, self.at);
        e.reason = reason.into();
        self.state.apply(self.game, self.game.log.len() + self.entries.len(), &e)?;
        self.entries.push(e);
        Ok(())
    }

    fn card(&self, id: Id) -> Option<&Card> {
        self.state.card(self.game, id)
    }

    fn names(&self, ids: &[Id]) -> String {
        let name = |id: Id| self.card(id).map_or("a card", |c| c.name.as_str());
        ids.iter().map(|&id| name(id)).collect::<Vec<_>>().join(", ")
    }

    fn mine(&self, zone: Zone) -> Vec<Id> {
        self.state.zone(self.seat, zone).to_vec()
    }

    fn own_turn(&mut self) -> Result<()> {
        while let Some(&top) = self.state.stack.last() {
            if self.state.objects[top].controller != self.seat {
                return self.push(Action::Pass, "Your spell or ability is on the stack: carry it out, then pass back.");
            }
            let to = if self.card(top).is_some_and(rules::is_permanent) { Zone::Battlefield } else { Zone::Graveyard };
            let name = self.names(&[top]);
            self.push(
                Action::Move { ids: vec![top], to, place: Place::Top, face_down: false, controller: None },
                format!("{name} resolves."),
            )?;
        }
        match self.state.phase {
            Phase::Beginning => {
                if self.begin()? {
                    self.main()?;
                }
                Ok(())
            }
            Phase::Main => self.main(),
            Phase::Combat => {
                self.damage()?;
                self.end()
            }
            Phase::Main2 | Phase::End => self.end(),
        }
    }

    /// Untap and draw. `false`: it can't draw, and has conceded.
    fn begin(&mut self) -> Result<bool> {
        let tapped = self.mine(Zone::Battlefield).iter().any(|&id| self.state.objects[id].tapped);
        if tapped && !self.facts.untapped {
            self.push(Action::UntapAll, "Untap step.")?;
        }
        let first_turn = self.state.turn == 1 && self.seat == self.game.first;
        if self.facts.seats[self.seat].drawn == 0 && !first_turn {
            if self.state.sides[self.seat].library.is_empty() {
                self.push(Action::Concede, "No cards left to draw.")?;
                return Ok(false);
            }
            self.push(Action::Draw { count: 1 }, "Draw step.")?;
        }
        self.push(Action::Phase { phase: Phase::Main }, "Main phase.")?;
        Ok(true)
    }

    fn main(&mut self) -> Result<()> {
        self.land()?;
        self.cast()?;
        if !self.attack()? {
            self.end()?;
        }
        Ok(())
    }

    /// Untapped mana sources it may tap now, with what they make.
    fn sources(&self) -> Vec<(Id, Vec<rules::Colors>)> {
        let (game, state) = (self.game, &self.state);
        self.mine(Zone::Battlefield)
            .into_iter()
            .filter(|&id| !state.objects[id].tapped && !rules::is_sick(game, state, id))
            .filter_map(|id| Some((id, rules::mana_sources(rules::shown(game, state, id)?.as_ref()))))
            .filter(|(_, made)| !made.is_empty())
            .collect()
    }

    /// One land a turn: one that makes a color its spells need and its
    /// sources lack, else one that makes any color they need.
    fn land(&mut self) -> Result<()> {
        if self.facts.lands_played > 0 {
            return Ok(());
        }
        let hand = self.mine(Zone::Hand);
        let lands: Vec<Id> = hand.iter().copied().filter(|&id| self.card(id).is_some_and(is_land)).collect();
        if lands.is_empty() {
            return Ok(());
        }
        let colors = |cost: &str| {
            crate::mana::colors(cost).into_iter().fold(rules::Colors::NONE, |a, c| a.union(rules::Colors::of(c)))
        };
        let need = hand
            .iter()
            .filter_map(|&id| self.card(id))
            .filter(|c| castable(c))
            .fold(rules::Colors::NONE, |a, c| a.union(colors(c.mana_cost.as_deref().unwrap_or_default())));
        let have =
            self.sources().iter().flat_map(|(_, made)| made.iter()).fold(rules::Colors::NONE, |a, m| a.union(*m));
        let makes = |id: Id| {
            self.card(id).map_or(rules::Colors::NONE, |c| {
                rules::mana_sources(c).iter().fold(rules::Colors::NONE, |a, m| a.union(*m))
            })
        };
        let missing = rules::Colors(need.0 & !have.0);
        let pick = lands
            .iter()
            .copied()
            .find(|&id| makes(id).meets(missing))
            .or_else(|| lands.iter().copied().find(|&id| makes(id).meets(need)))
            .unwrap_or(lands[0]);
        let name = self.names(&[pick]);
        let play = Action::Move {
            ids: vec![pick],
            to: Zone::Battlefield,
            place: Place::Top,
            face_down: false,
            controller: None,
        };
        self.push(play, format!("Land for the turn: {name}."))
    }

    /// Cast what it can pay for, largest first, creatures before other
    /// permanents of the same size.
    fn cast(&mut self) -> Result<()> {
        loop {
            let sources = self.sources();
            let mut spells: Vec<(Id, &Card)> = self
                .mine(Zone::Hand)
                .into_iter()
                .filter_map(|id| Some((id, self.state.card(self.game, id)?)))
                .filter(|(_, c)| castable(c))
                .collect();
            spells.sort_by_key(|(id, c)| (std::cmp::Reverse(c.mana_value()), !is_creature(c), *id));
            let pick = spells.iter().find_map(|(id, c)| {
                rules::tap_for(c.mana_cost.as_deref().unwrap_or_default(), &sources)
                    .map(|taps| (*id, taps, (*c).clone()))
            });
            let Some((id, taps, card)) = pick else { return Ok(()) };
            let name = card.name.clone();
            if !taps.is_empty() {
                self.push(Action::Tap { ids: taps }, format!("Mana for {name}."))?;
            }
            let to =
                |zone| Action::Move { ids: vec![id], to: zone, place: Place::Top, face_down: false, controller: None };
            self.push(to(Zone::Stack), format!("Cast {name}."))?;
            self.push(to(Zone::Battlefield), format!("{name} resolves."))?;
            let loyalty = card.loyalty.as_deref().and_then(|l| l.trim().parse::<i32>().ok()).unwrap_or(0);
            if loyalty > 0 && card.type_line.as_deref().is_some_and(|t| t.to_lowercase().contains("planeswalker")) {
                let counter = Action::Counter { id, kind: "loyalty".into(), delta: loyalty.min(100) };
                self.push(counter, format!("{name} enters with {loyalty} loyalty."))?;
            }
        }
    }

    /// Attack if that looks safe, and hand over for blocks.
    fn attack(&mut self) -> Result<bool> {
        let ids = combat::attackers(self.game, &self.state, self.seat);
        if ids.is_empty() {
            return Ok(false);
        }
        let names = self.names(&ids);
        self.push(Action::Phase { phase: Phase::Combat }, "Combat.")?;
        self.push(Action::Attack { ids: ids.clone() }, format!("Attack with {names}."))?;
        let tap: Vec<Id> = ids
            .into_iter()
            .filter(|&id| !combat::body(self.game, &self.state, id).is_some_and(|b| b.vigilance))
            .collect();
        if !tap.is_empty() {
            self.push(Action::Tap { ids: tap }, "Attackers tap.")?;
        }
        self.push(Action::Pass, "Declare your blockers, then pass back.")?;
        Ok(true)
    }

    /// Combat damage for its attackers, then the second main phase.
    fn damage(&mut self) -> Result<()> {
        let (life, dead) = combat::damage(self.game, &self.state, self.seat);
        for seat in [self.other, self.seat] {
            if life[seat] != 0 {
                let why = if seat == self.seat { "Lifelink." } else { "Combat damage." };
                self.push(Action::Life { seat, delta: life[seat] }, why)?;
            }
        }
        if !dead.is_empty() {
            let names = self.names(&dead);
            let die =
                Action::Move { ids: dead, to: Zone::Graveyard, place: Place::Top, face_down: false, controller: None };
            self.push(die, format!("{names} died in combat."))?;
        }
        self.push(Action::Phase { phase: Phase::Main2 }, "Second main phase.")
    }

    /// Discard down to seven, then end the turn.
    fn end(&mut self) -> Result<()> {
        let mut hand = self.mine(Zone::Hand);
        if hand.len() > HAND {
            let lands = self.mine(Zone::Battlefield).iter().filter(|&&id| self.card(id).is_some_and(is_land)).count();
            let keep = |id: &Id| match self.card(*id) {
                Some(c) if castable(c) => 30 - c.mana_value().min(20) as i32,
                Some(c) if is_land(c) => {
                    if lands >= 6 {
                        5
                    } else {
                        40
                    }
                }
                _ => 0,
            };
            hand.sort_by_key(keep);
            hand.truncate(hand.len() - HAND);
            let names = self.names(&hand);
            let discard =
                Action::Move { ids: hand, to: Zone::Graveyard, place: Place::Top, face_down: false, controller: None };
            self.push(discard, format!("Discard down to seven: {names}."))?;
        }
        self.push(Action::Turn, "End of turn.")
    }

    /// The other seat's turn: block if it attacks, then pass back.
    fn respond(&mut self) -> Result<()> {
        if !self.state.stack.is_empty() {
            return self.push(Action::Pass, "No response.");
        }
        let attacked = self.state.sides[self.other].battlefield.iter().any(|&id| self.state.objects[id].attacking);
        if !attacked {
            return self.push(Action::Pass, "Your move.");
        }
        let blocking = self.mine(Zone::Battlefield).iter().any(|&id| self.state.objects[id].blocking.is_some());
        let blocks = if blocking { Vec::new() } else { combat::blocks(self.game, &self.state, self.seat) };
        for &(id, attacker) in &blocks {
            let text = format!("Block {} with {}.", self.names(&[attacker]), self.names(&[id]));
            self.push(Action::Block { id, attacker }, text)?;
        }
        let why = if blocks.is_empty() && !blocking { "No blocks." } else { "Blocks are set." };
        self.push(Action::Pass, why)
    }
}

#[cfg(test)]
mod tests;
