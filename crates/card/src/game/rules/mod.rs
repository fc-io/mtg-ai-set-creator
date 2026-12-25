//! Free, local checks of a play against the rules every Magic game
//! shares. They are hints: the table never refuses a play because of
//! them, and a card's own text can make any of them wrong. A bot's
//! proposal is screened with them before a judge is asked.
//!
//! They are quiet by default: an ordinary turn (untap, draw, a land, tap
//! mana and cast, attack, pass) gives none. Each has a stable code:
//!
//! - `table` ([`Level::Wrong`]): the table itself can't carry it out.
//! - `land-drop` (Wrong): a second land from hand in a turn, or a land on
//!   the other seat's turn. Only a Check when something on the table
//!   mentions additional lands.
//! - `mana` (Check): a spell cast from hand, to the stack or straight to
//!   the battlefield, whose mana cost the mana its caster tapped for it
//!   doesn't seem to cover. A spell is paid by the seat's taps since its
//!   previous spell this turn (what that spell didn't need carries over),
//!   plus the taps it makes right after the spell, before any other
//!   action: later in the same checked batch, or later in the log for an
//!   entry already there. See [`pay`] for how costs count.
//! - `sick` (Check): a creature that hasn't been under its controller's
//!   control since their turn began, without haste, attacks or is tapped
//!   while it has a `{T}` ability.
//! - `tapped-attacker`, `tapped-blocker` (Wrong). Creatures tapped during
//!   combat or in the run of taps right before the attack count as tapped
//!   for attacking.
//! - `control` (Wrong): attacking or blocking with a creature the seat
//!   doesn't control, or blocking its own attacker. `turn`: attacking on
//!   the other seat's turn (Wrong), ending the other seat's turn (Check).
//! - `not-creature`, `defender`, `evasion` (Check): attacking or blocking
//!   with a noncreature, attacking with defender, blocking a flier
//!   without flying or reach.
//! - `timing` (Check): a card without flash that isn't an instant, or a
//!   land, played on the other seat's turn, with something on the stack,
//!   or in combat or the end phase.
//! - `untap` (Check, once a turn): the active seat moves to its main
//!   phase, plays or attacks with permanents still tapped from last turn
//!   and hasn't untapped anything.
//! - `draw-step` (Check, once a turn): the active seat casts its first
//!   spell or ends its turn without having drawn, except the starting
//!   player on turn 1. `extra-draw` (Check): drawing more than the draw
//!   step with an empty stack and nothing that might draw having happened
//!   this turn (no spell, ability, counter, token or life change).
//! - `hand-size` (Check): ending the turn with more than seven cards.
//! - `stack` (Check): ending the turn with something on the stack.
//! - `hidden` (Check): looking at the other seat's library, or revealing,
//!   moving or turning up a card of theirs the seat hasn't seen.
//! - `mulligan` (Check): a mulligan after the first turn has begun.
use super::*;
use crate::stats::{CardType, is_creature, is_land};
use std::borrow::Cow;

mod mana;
mod rewind;
mod walk;

use mana::has_word;
pub use mana::{Colors, mana_sources, pay, tap_for};
use walk::{Walker, trail};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// Looks off but a card may allow it: the mana doesn't seem to add up.
    Check,
    /// Almost certainly not allowed: a second land this turn.
    Wrong,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hint {
    /// Which of the checked actions this is about, zero-based.
    pub at: usize,
    pub level: Level,
    /// A stable short name for the check: `table`, `land-drop`, `mana`.
    pub code: &'static str,
    pub text: String,
}

fn table(at: usize, e: &anyhow::Error) -> Hint {
    Hint { at, level: Level::Wrong, code: "table", text: format!("{e:#}") }
}

/// What `seat` is about to do, in order, on top of the game's log. An
/// action the table itself can't carry out is a [`Level::Wrong`] hint
/// with the code `table`, and nothing after it is checked.
pub fn check(game: &Game, seat: usize, actions: &[Action]) -> Vec<Hint> {
    let mut walker = match Walker::to(game, game.log.len()) {
        Ok(w) => w,
        Err(e) => return vec![table(0, &e)],
    };
    let entries: Vec<Entry> = actions.iter().map(|a| Entry::new(seat, Source::Local, a.clone(), 0)).collect();
    let mut hints = Vec::new();
    for (at, e) in entries.iter().enumerate() {
        let index = game.log.len() + at;
        // What `Game::record_all` checks before it replays.
        let result = if let Err(err) = super::entry(e) {
            Err(err)
        } else if index >= MAX_LOG {
            Err(anyhow::anyhow!("This game's log is full."))
        } else if matches!(e.action, Action::TakeBack { .. }) {
            let mut trial = game.clone();
            trial.log.extend_from_slice(&entries[..=at]);
            Walker::to(&trial, trial.log.len()).map(|w| {
                walker = w;
                Vec::new()
            })
        } else {
            walker.step(game, index, e, &trail(e, entries[at + 1..].iter()))
        };
        match result {
            Ok(found) => hints.extend(found.into_iter().map(|h| Hint { at, ..h })),
            Err(err) => {
                hints.push(table(at, &err));
                break;
            }
        }
    }
    hints
}

/// The same checks for the entry at `index`, already in the log, judged
/// against the table of its own moment ([`State::replay_to`]). Every
/// hint's `at` is 0.
pub fn check_entry(game: &Game, index: usize) -> Vec<Hint> {
    let Some(e) = game.log.get(index) else { return Vec::new() };
    if matches!(e.action, Action::TakeBack { .. }) {
        return Vec::new();
    }
    let result =
        Walker::to(game, index).and_then(|mut w| w.step(game, index, e, &trail(e, game.log[index + 1..].iter())));
    result.unwrap_or_else(|err| vec![table(0, &err)])
}

/// [`check_entry`] for every entry in one pass, with `at` the log index.
/// A takeback goes back to a table kept on the way, so a long game full
/// of takebacks costs about one replay.
pub fn check_log(game: &Game) -> Vec<Hint> {
    let mut hints = Vec::new();
    let mut walk = match rewind::Rewind::new(game) {
        Ok(w) => w,
        Err(e) => return vec![table(0, &e)],
    };
    for (index, e) in game.log.iter().enumerate() {
        match walk.step(index, e) {
            Ok(found) => hints.extend(found.into_iter().map(|h| Hint { at: index, ..h })),
            Err(err) => {
                hints.push(table(index, &err));
                break;
            }
        }
    }
    hints
}

/// One seat's side of [`Facts`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SeatFacts {
    pub untapped_lands: usize,
    /// What its untapped mana sources could make, by kind (W, U, B, R, G,
    /// colorless): how many sources could make each. A dual land counts
    /// under both colors. Summoning-sick creatures don't count.
    pub mana: [usize; 6],
    /// How much mana those sources make in all.
    pub mana_total: usize,
    /// It has cards in hand and an untapped mana source.
    pub can_respond: bool,
    /// Its creatures that can't attack or use `{T}` abilities yet.
    pub sick: Vec<Id>,
    /// Cards it drew this turn, the opening hand and mulligans aside.
    pub drawn: usize,
    /// Spells it cast from hand this turn.
    pub cast: usize,
}

/// Turn bookkeeping for the screen and bot prompts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    pub turn: usize,
    pub active: usize,
    /// Lands the active seat has played from its hand this turn.
    pub lands_played: usize,
    /// The active seat has untapped something this turn.
    pub untapped: bool,
    pub seats: [SeatFacts; SEATS],
    /// Why a seat has lost by the rules, which the table never decides
    /// by itself: no life left, or ten poison counters.
    pub should_lose: [Option<&'static str>; SEATS],
}

/// The game's bookkeeping now; `state` is its table (`game.state()`).
pub fn facts(game: &Game, state: &State) -> Facts {
    let turn = Walker::to(game, game.log.len()).map(|w| w.turn).unwrap_or_default();
    let mut facts = Facts {
        turn: state.turn,
        active: state.active,
        lands_played: turn.lands[state.active],
        untapped: turn.untapped,
        ..Facts::default()
    };
    for (seat, f) in facts.seats.iter_mut().enumerate() {
        let side = &state.sides[seat];
        for &id in &side.battlefield {
            let (Some(o), Some(card)) = (state.objects.get(id), shown(game, state, id)) else { continue };
            let sick = is_sick(game, state, id);
            if sick {
                f.sick.push(id);
            }
            if o.tapped {
                continue;
            }
            f.untapped_lands += usize::from(is_land(&card));
            let made = mana_sources(&card);
            if sick || made.is_empty() {
                continue;
            }
            f.mana_total += made.len();
            let any = made.iter().fold(Colors::NONE, |a, m| a.union(*m));
            for (i, n) in f.mana.iter_mut().enumerate() {
                *n += usize::from(any.has(i));
            }
        }
        f.can_respond = !side.hand.is_empty() && f.mana_total > 0;
        f.drawn = turn.drawn[seat];
        f.cast = turn.cast[seat];
        let poison =
            side.counters.iter().filter(|(k, _)| k.eq_ignore_ascii_case("poison")).map(|(_, n)| *n).sum::<i32>();
        facts.should_lose[seat] = if side.life <= 0 {
            Some("no life left")
        } else if poison >= 10 {
            Some("ten poison counters")
        } else {
            None
        };
    }
    facts
}

/// The face an object shows: its card, the side it's turned to, or for a
/// face-down permanent a nameless 2/2 creature.
pub fn shown<'a>(game: &'a Game, state: &'a State, id: Id) -> Option<Cow<'a, Card>> {
    let o = state.objects.get(id)?;
    if o.face_down && o.zone.is_some_and(Zone::public) {
        let blank = Card {
            type_line: Some("Creature".into()),
            power: Some("2".into()),
            toughness: Some("2".into()),
            ..Card::named("Face-down card")
        };
        return Some(Cow::Owned(blank));
    }
    let card = state.card(game, id)?;
    if o.side == 0 {
        return Some(Cow::Borrowed(card));
    }
    Some(card.face(o.side).map_or(Cow::Borrowed(card), Cow::Owned))
}

/// A creature, artifact, enchantment, planeswalker, land or battle: not
/// an instant or sorcery, by its front face.
pub fn is_permanent(card: &Card) -> bool {
    let types = CardType::all_of(card);
    card.type_line.as_deref().is_some_and(|t| !t.trim().is_empty())
        && !types.contains(&CardType::Instant)
        && !types.contains(&CardType::Sorcery)
}

fn strip_reminders(line: &str) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    for c in line.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            c if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out
}

/// Whether the card has the keyword ability `word` (`flying`, `first
/// strike`) on a line of keywords, as `Flying, vigilance` or `Ward {2}`,
/// on any face. Reminder text is ignored, and so is running text such as
/// "creatures you control have haste": see [`mentions`] for that.
pub fn has_keyword(card: &Card, word: &str) -> bool {
    let word = word.trim().to_lowercase();
    if word.is_empty() {
        return false;
    }
    let texts = std::iter::once(card.rules_text.as_deref()).chain(card.faces.iter().map(|f| f.rules_text.as_deref()));
    texts.flatten().any(|text| {
        text.to_lowercase().lines().any(|line| {
            strip_reminders(line).split([',', ';']).any(|item| {
                let item = item.trim().trim_end_matches('.').trim();
                item == word
                    || item.strip_prefix(&word).and_then(|rest| rest.strip_prefix(' ')).is_some_and(|rest| {
                        rest.starts_with(['{', '—', '-'])
                            || rest.starts_with(|c: char| c.is_ascii_digit())
                            || rest.starts_with("from ")
                    })
            })
        })
    })
}

/// A card's rules text, every face, lowercase, followed by the reminder
/// text of the set's keywords it names.
fn text(game: &Game, card: &Card) -> String {
    let mut text = std::iter::once(card.rules_text.as_deref())
        .chain(card.faces.iter().map(|f| f.rules_text.as_deref()))
        .flatten()
        .collect::<Vec<_>>()
        .join("\n")
        .to_lowercase();
    let named: Vec<String> = game
        .keywords
        .iter()
        .filter(|(name, _)| has_word(&text, &name.to_lowercase()))
        .map(|(_, reminder)| reminder.to_lowercase())
        .collect();
    for reminder in named {
        text.push('\n');
        text.push_str(&reminder);
    }
    text
}

/// Whether `word` appears anywhere in the card's text or the reminder of a
/// set keyword it has: looser than [`has_keyword`], to keep hints quiet.
pub fn mentions(game: &Game, card: &Card, word: &str) -> bool {
    has_word(&text(game, card), &word.to_lowercase())
}

/// Haste from the creature's text or note, or a permanent its controller
/// controls that gives it ("creatures you control have haste").
fn hasty(game: &Game, state: &State, id: Id) -> bool {
    let Some(o) = state.objects.get(id) else { return false };
    let gives = |other: &Id| {
        *other != id
            && shown(game, state, *other).is_some_and(|c| {
                let text = text(game, &c);
                ["have haste", "has haste", "gain haste", "gains haste"].iter().any(|g| text.contains(g))
            })
    };
    shown(game, state, id).is_some_and(|c| mentions(game, &c, "haste"))
        || has_word(&o.note.to_lowercase(), "haste")
        || state.sides[o.controller].battlefield.iter().any(gives)
}

/// A creature on the battlefield that hasn't been under its controller's
/// control since the start of their most recent turn, without haste: it
/// can't attack or use `{T}` abilities yet.
pub fn is_sick(game: &Game, state: &State, id: Id) -> bool {
    let Some(o) = state.objects.get(id).filter(|o| o.zone == Some(Zone::Battlefield)) else { return false };
    if !shown(game, state, id).is_some_and(|c| is_creature(&c)) {
        return false;
    }
    let recent = if state.active == o.controller { state.turn } else { state.turn.saturating_sub(1) };
    o.turn >= recent && !hasty(game, state, id)
}

#[cfg(test)]
pub(super) mod tests;
