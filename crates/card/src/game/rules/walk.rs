//! Walking a log entry by entry: the table before each one and what the
//! turn has seen so far, which is what an action is judged by.
use super::mana::{self, Colors, MAX_POOL};
use super::*;
use crate::stats::{is_creature, is_land};
use anyhow::Context;
use std::collections::HashSet;

/// What the turn so far has seen.
#[derive(Clone, Debug, Default)]
pub(super) struct Turn {
    /// Lands each seat played from its hand.
    pub lands: [usize; SEATS],
    /// Cards each seat drew.
    pub drawn: [usize; SEATS],
    /// Spells each seat cast.
    pub cast: [usize; SEATS],
    /// The active seat has untapped something.
    pub untapped: bool,
    /// The active seat's permanents that were tapped as the turn began.
    stale: Vec<Id>,
    /// Something happened that may draw cards: a spell, an ability.
    busy: bool,
    /// Once-a-turn hints already given.
    warned: Vec<&'static str>,
    /// Mana each seat tapped since its previous spell and hasn't spent.
    pool: [Vec<Colors>; SEATS],
    /// The seat that cast last, while its taps right after pay for that.
    trailing: Option<usize>,
    /// Creatures tapped in combat or in the run of taps just before an
    /// attack: tapped for attacking, most likely.
    attack_taps: HashSet<Id>,
    run: Vec<Id>,
}

impl Turn {
    fn new(state: &State) -> Turn {
        let stale = state.sides[state.active].battlefield.iter().copied().filter(|&id| state.objects[id].tapped);
        Turn { stale: stale.collect(), ..Turn::default() }
    }

    /// `seat`'s floating mana, when a takeback changed what a spell was paid with ([`Paid`]).
    pub(super) fn set_pool(&mut self, seat: usize, pool: Vec<Colors>) {
        if let Some(p) = self.pool.get_mut(seat) {
            *p = pool;
        }
    }

    /// Roughly how many bytes it holds, to bound the tables a walk keeps.
    pub(super) fn weight(&self) -> usize {
        let ids = self.stale.len() + self.run.len() + self.attack_taps.len();
        256 + 8 * ids + self.pool.iter().map(Vec::len).sum::<usize>()
    }
}

/// Taps by `e`'s seat right after it (talk aside), which pay for a spell
/// `e` casts, as a paper player taps after showing the card. A takeback
/// ends them.
pub(super) fn trail<'a>(e: &Entry, after: impl Iterator<Item = &'a Entry>) -> Vec<Id> {
    taps(e, after.enumerate()).0
}

/// [`trail`], with each tap entry in it: its index, as `after` numbers
/// the entries, and how many IDs the trail holds up to it.
pub(super) fn taps<'a>(e: &Entry, after: impl Iterator<Item = (usize, &'a Entry)>) -> (Vec<Id>, Vec<(usize, usize)>) {
    let (mut ids, mut parts) = (Vec::new(), Vec::new());
    if !matches!(e.action, Action::Move { .. }) {
        return (ids, parts);
    }
    for (index, next) in after {
        match &next.action {
            Action::TakeBack { .. } => break,
            a if a.is_talk() => {}
            Action::Tap { ids: tapped } if next.seat == e.seat => {
                ids.extend(tapped);
                parts.push((index, ids.len()));
            }
            _ => break,
        }
    }
    (ids, parts)
}

/// What the taps after a spell ([`trail`]) paid for it, noted as it is
/// cast: a takeback may undo some of those taps, and the spell then paid
/// with fewer.
#[derive(Clone, Debug)]
pub(super) struct Paid {
    pub seat: usize,
    /// Its caster's floating mana before it.
    before: Vec<Colors>,
    /// The mana each tap added, by its place in the trail, in order.
    gains: Vec<(usize, Vec<Colors>)>,
    /// The cards paid for, in order.
    ids: Vec<Id>,
}

impl Paid {
    /// Only the first `len` IDs of the trail paid.
    pub fn cut(&mut self, len: usize) {
        let keep = self.gains.partition_point(|(at, _)| *at < len);
        self.gains.truncate(keep);
    }

    /// The floating mana its caster has after it: [`Judge::cast`]'s, on
    /// any table that has its cards.
    pub fn left(&self, game: &Game, s: &State) -> Vec<Colors> {
        let mut pool = self.before.clone();
        for (_, made) in &self.gains {
            pool.extend(made.iter().copied());
        }
        pay_for(game, s, &self.ids, pool, |_, _| {})
    }
}

/// Pay for the cards `ids` in order from `pool`, each with what the ones
/// before it left; what's left at the end, at most [`MAX_POOL`]. `unpaid`
/// hears of each card the pool couldn't pay for, with that pool, which
/// is then spent.
fn pay_for(
    game: &Game,
    s: &State,
    ids: &[Id],
    mut pool: Vec<Colors>,
    mut unpaid: impl FnMut(&Card, &[Colors]),
) -> Vec<Colors> {
    for &id in ids {
        let Some(card) = s.card(game, id) else { continue };
        match mana::pay_card(card, &pool) {
            Some(left) => pool = left,
            None => {
                unpaid(card, &pool);
                pool.clear();
            }
        }
    }
    pool.truncate(MAX_POOL);
    pool
}

#[derive(Clone)]
pub(super) struct Walker {
    pub state: State,
    pub turn: Turn,
}

impl Walker {
    /// The table and the turn after the first `len` entries, as
    /// [`State::replay_to`] has them.
    pub fn to(game: &Game, len: usize) -> Result<Walker> {
        let mut w = Walker { state: State::replay_to(game, 0)?, turn: Turn::default() };
        let log = game.log.get(..len).context("The log is shorter than that.")?;
        let alive = live(log);
        for (i, e) in log.iter().enumerate() {
            if let Action::TakeBack { to } = e.action {
                ensure!(to >= game.setup_len() && to < i, "Nothing to take back at entry {}.", i + 1);
            } else if alive[i] {
                let after = log[i + 1..].iter().zip(&alive[i + 1..]).filter(|(_, l)| **l).map(|(e, _)| e);
                let trail = trail(e, after);
                w.step(game, i, e, &trail).with_context(|| format!("Entry {}", i + 1))?;
            }
        }
        Ok(w)
    }

    /// Judge `e`, at log index `index`, against the table before it, then
    /// carry it out. `trail` are the taps that may pay for a spell it casts.
    pub fn step(&mut self, game: &Game, index: usize, e: &Entry, trail: &[Id]) -> Result<Vec<Hint>> {
        self.step_paid(game, index, e, trail).map(|(hints, _)| hints)
    }

    /// [`Walker::step`], and what its `trail` paid for the spell it cast.
    pub fn step_paid(
        &mut self,
        game: &Game,
        index: usize,
        e: &Entry,
        trail: &[Id],
    ) -> Result<(Vec<Hint>, Option<Paid>)> {
        let (hints, paid) = if index < game.setup_len() || e.action.is_talk() || e.seat >= SEATS {
            (Vec::new(), None)
        } else {
            let mut judge = Judge {
                game,
                s: &self.state,
                t: &mut self.turn,
                seat: e.seat,
                other: Game::opponent(e.seat),
                hints: vec![],
                paid: None,
            };
            judge.action(&e.action, trail);
            (judge.hints, judge.paid)
        };
        self.state.apply(game, index, e)?;
        if matches!(e.action, Action::Turn) {
            self.turn = Turn::new(&self.state);
        }
        Ok((hints, paid))
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 { one.to_owned() } else { many.to_owned() }
}

struct Judge<'a> {
    game: &'a Game,
    s: &'a State,
    t: &'a mut Turn,
    seat: usize,
    other: usize,
    hints: Vec<Hint>,
    /// A spell cast with taps after it, noted.
    paid: Option<Paid>,
}

impl<'a> Judge<'a> {
    fn hint(&mut self, level: Level, code: &'static str, text: String) {
        self.hints.push(Hint { at: 0, level, code, text });
    }

    /// A [`Level::Check`] hint given once a turn.
    fn once(&mut self, code: &'static str, text: String) {
        if !self.t.warned.contains(&code) {
            self.t.warned.push(code);
            self.hint(Level::Check, code, text);
        }
    }

    fn who(&self, seat: usize) -> &'a str {
        let game = self.game;
        game.players.get(seat).map_or("?", |p| p.name.as_str())
    }

    fn active(&self) -> bool {
        self.s.active == self.seat
    }

    /// The starting player's first turn has no draw.
    fn skips_draw(&self) -> bool {
        self.s.turn == 1 && self.s.active == self.game.first
    }

    /// Cards by name where the acting seat knows them.
    fn names(&self, ids: &[Id]) -> String {
        let s = self.s;
        let name = |id: Id| {
            let known = s.objects.get(id).is_some_and(|o| o.known[self.seat]);
            shown(self.game, s, id).filter(|_| known).map_or_else(|| "a card".to_owned(), |c| c.name.clone())
        };
        ids.iter().map(|&id| name(id)).collect::<Vec<_>>().join(", ")
    }

    /// Whether a permanent `seat` controls says `text` (lowercase).
    fn controls_text(&self, seat: usize, text: &str) -> bool {
        let s = self.s;
        s.sides[seat]
            .battlefield
            .iter()
            .any(|&id| shown(self.game, s, id).is_some_and(|c| super::text(self.game, &c).contains(text)))
    }

    fn action(&mut self, action: &Action, trail: &[Id]) {
        if !matches!(action, Action::Tap { .. }) || self.t.trailing != Some(self.seat) {
            self.t.trailing = None;
        }
        if !matches!(action, Action::Tap { .. } | Action::Attack { .. } | Action::Phase { .. }) {
            self.t.run.clear();
        }
        match action {
            Action::Move { ids, to, face_down, .. } => self.moved(ids, *to, *face_down, trail),
            Action::Tap { ids } => self.tap(ids),
            Action::Untap { .. } | Action::UntapAll => self.t.untapped |= self.active(),
            Action::Draw { count } => self.draw(*count),
            Action::Mulligan => self.mulligan(),
            Action::Attack { ids } => self.attack(ids),
            Action::Block { id, attacker } => self.block(*id, *attacker),
            Action::Phase { phase: Phase::Main } => self.untap_hint(),
            Action::Turn => self.end_turn(),
            Action::Look { seat, .. } if *seat != self.seat => {
                let text = format!("{} looks at {}'s library.", self.who(self.seat), self.who(*seat));
                self.hint(Level::Check, "hidden", text);
            }
            Action::Reveal { ids } => self.unseen(ids, false),
            Action::Face { id, down: false, .. } => self.unseen(&[*id], true),
            _ => {}
        }
        let quiet = matches!(
            action,
            Action::Move { .. }
                | Action::Tap { .. }
                | Action::Untap { .. }
                | Action::UntapAll
                | Action::Draw { .. }
                | Action::Phase { .. }
                | Action::Pass
                | Action::Turn
                | Action::Shuffle
                | Action::Mulligan
        );
        self.t.busy |= !quiet;
    }

    /// Cards in the other seat's hand or library (or, `anywhere`, face
    /// down in its zones) the acting seat hasn't seen.
    fn unseen(&mut self, ids: &[Id], anywhere: bool) {
        let s = self.s;
        let hidden = ids.iter().any(|&id| {
            s.objects.get(id).is_some_and(|o| {
                let private = o.zone.is_some_and(|z| anywhere || !z.public());
                private && s.holder(id) != Some(self.seat) && !o.known[self.seat]
            })
        });
        if hidden {
            let text =
                format!("{} handles a card of {}'s they haven't seen.", self.who(self.seat), self.who(self.other));
            self.hint(Level::Check, "hidden", text);
        }
    }

    fn untap_hint(&mut self) {
        if !self.active() || self.t.untapped {
            return;
        }
        let s = self.s;
        let still = self
            .t
            .stale
            .iter()
            .filter(|&&id| {
                s.objects
                    .get(id)
                    .is_some_and(|o| o.tapped && o.zone == Some(Zone::Battlefield) && o.controller == self.seat)
            })
            .count();
        if still > 0 {
            let what = plural(still, "permanent is", "permanents are");
            let text = format!("{} hasn't untapped: {still} {what} still tapped from last turn.", self.who(self.seat));
            self.once("untap", text);
        }
    }

    fn moved(&mut self, ids: &[Id], to: Zone, face_down: bool, trail: &[Id]) {
        let (s, seat) = (self.s, self.seat);
        let (mut lands, mut casts) = (0, Vec::new());
        self.unseen(ids, false);
        for &id in ids {
            let Some(o) = s.objects.get(id) else { continue };
            if o.zone != Some(Zone::Hand) || o.owner != seat || !matches!(to, Zone::Battlefield | Zone::Stack) {
                continue;
            }
            let Some(card) = s.card(self.game, id) else { continue };
            if to == Zone::Battlefield && plays_as_land(card) {
                lands += 1;
            } else if !is_land(card) {
                casts.push(id);
            }
        }
        self.t.busy |= lands < ids.len();
        if lands > 0 {
            self.land(lands);
        }
        if !casts.is_empty() {
            self.cast(&casts, face_down, trail);
        }
    }

    fn land(&mut self, n: usize) {
        let me = self.who(self.seat);
        let played = self.t.lands[self.seat];
        if !self.active() {
            let text = format!("It's {}'s turn: {me} plays lands only on their own turn.", self.who(self.other));
            self.hint(Level::Wrong, "land-drop", text);
        } else if played + n > 1 {
            let level = if self.extra_lands() { Level::Check } else { Level::Wrong };
            let text = if played > 0 {
                format!("{me} has already played a land this turn.")
            } else {
                format!("{me} plays {n} lands at once: one a turn is the limit.")
            };
            self.hint(level, "land-drop", text);
        } else if !self.s.stack.is_empty() || matches!(self.s.phase, Phase::Combat | Phase::End) {
            let text = format!("{me} plays a land outside a main phase with an empty stack.");
            self.hint(Level::Check, "timing", text);
        }
        self.t.lands[self.seat] += n;
        self.untap_hint();
    }

    /// Something that lets a seat play more lands this turn.
    fn extra_lands(&self) -> bool {
        let s = self.s;
        let recent = |&&id: &&Id| s.objects.get(id).is_some_and(|o| o.turn == s.turn);
        let says =
            |&id: &Id| shown(self.game, s, id).is_some_and(|c| super::text(self.game, &c).contains("additional land"));
        self.controls_text(self.seat, "additional land")
            || s.stack.iter().any(says)
            || s.sides[self.seat].graveyard.iter().filter(recent).any(says)
    }

    /// An instant, a card with flash, or flash from a permanent.
    fn instant_speed(&self, card: &Card) -> bool {
        let instant = |t: Option<&String>| t.is_some_and(|t| t.to_lowercase().contains("instant"));
        instant(card.type_line.as_ref())
            || card.faces.iter().any(|f| instant(f.type_line.as_ref()))
            || mentions(self.game, card, "flash")
            || self.controls_text(self.seat, "flash")
    }

    fn cast(&mut self, ids: &[Id], face_down: bool, trail: &[Id]) {
        let (s, game, seat) = (self.s, self.game, self.seat);
        let me = self.who(seat);
        if self.active() {
            if self.t.drawn[seat] == 0 && self.t.cast[seat] == 0 && !self.skips_draw() {
                self.once("draw-step", format!("{me} casts a spell without having drawn a card this turn."));
            }
            self.untap_hint();
        }
        for &id in ids {
            let Some(card) = s.card(game, id) else { continue };
            if self.instant_speed(card) {
                continue;
            }
            let when = if !self.active() {
                format!("on {}'s turn", self.who(self.other))
            } else if !s.stack.is_empty() {
                "while the stack isn't empty".to_owned()
            } else if matches!(s.phase, Phase::Combat | Phase::End) {
                format!("in the {} phase", s.phase.label().to_lowercase())
            } else {
                continue;
            };
            let text =
                format!("{} is cast {when}: without flash it waits for a main phase with an empty stack.", card.name);
            self.hint(Level::Check, "timing", text);
        }
        let mut pool = std::mem::take(&mut self.t.pool[seat]);
        let before = (!trail.is_empty()).then(|| pool.clone());
        let mut gains = Vec::new();
        let mut seen = HashSet::new();
        for (at, &id) in trail.iter().enumerate() {
            let Some(o) = s.objects.get(id) else { continue };
            if seen.insert(id) && o.zone == Some(Zone::Battlefield) && o.controller == seat && !o.tapped {
                let made = shown(game, s, id).map(|c| mana::mana_sources(&c)).unwrap_or_default();
                pool.extend(made.iter().copied());
                if !made.is_empty() {
                    gains.push((at, made));
                }
            }
        }
        let paying = if face_down { Vec::new() } else { ids.to_vec() };
        let mut unpaid = Vec::new();
        let pool = pay_for(game, s, &paying, pool, |card, pool| {
            let cost = mana::costs(card).join(" or ");
            unpaid.push(format!("{me} casts {} ({cost}) with {} tapped for it.", card.name, mana::describe(pool)));
        });
        for text in unpaid {
            self.hint(Level::Check, "mana", text);
        }
        self.t.pool[seat] = pool;
        self.paid = before.map(|before| Paid { seat, before, gains, ids: paying });
        self.t.cast[seat] += ids.len();
        self.t.trailing = Some(seat);
    }

    fn tap(&mut self, ids: &[Id]) {
        let (s, game, seat) = (self.s, self.game, self.seat);
        let trailing = self.t.trailing == Some(seat);
        let mut sick = Vec::new();
        for &id in ids {
            let Some(o) = s.objects.get(id) else { continue };
            if o.zone != Some(Zone::Battlefield) || o.tapped || o.controller != seat {
                continue;
            }
            let Some(card) = shown(game, s, id) else { continue };
            let made = mana::mana_sources(&card);
            self.t.busy |= made.is_empty();
            if !trailing && self.t.pool[seat].len() + made.len() <= MAX_POOL {
                self.t.pool[seat].extend(made);
            }
            if is_creature(&card) {
                self.t.run.push(id);
                if s.phase == Phase::Combat {
                    self.t.attack_taps.insert(id);
                }
                let ability = card.rules_text.as_deref().is_some_and(|t| t.to_lowercase().contains("{t}"));
                if ability && is_sick(game, s, id) {
                    sick.push(id);
                }
            }
        }
        if !sick.is_empty() {
            let text = format!("{} can't use {{T}} abilities yet: summoning sick, without haste.", self.names(&sick));
            self.hint(Level::Check, "sick", text);
        }
    }

    fn draw(&mut self, count: usize) {
        let seat = self.seat;
        let me = self.who(seat);
        let expected = usize::from(self.active() && !self.skips_draw());
        if !self.t.busy && self.s.stack.is_empty() && self.t.drawn[seat] + count > expected {
            let text = if self.active() && self.skips_draw() {
                "The player who goes first skips the draw on their first turn.".to_owned()
            } else if !self.active() {
                format!("{me} draws on {}'s turn, and nothing that draws has happened.", self.who(self.other))
            } else if self.t.drawn[seat] > 0 {
                format!("{me} has already drawn this turn, and nothing that draws has happened.")
            } else {
                format!("{me} draws {count} cards: the draw step is one.")
            };
            self.hint(Level::Check, "extra-draw", text);
        }
        self.t.drawn[seat] += count;
    }

    fn mulligan(&mut self) {
        let t = &self.t;
        let started = t.lands.iter().chain(&t.drawn).chain(&t.cast).sum::<usize>() > 0;
        if self.s.turn > 1 || started {
            self.hint(Level::Check, "mulligan", "Mulligans come before the first turn begins.".into());
        }
    }

    fn attack(&mut self, ids: &[Id]) {
        let (s, game, seat) = (self.s, self.game, self.seat);
        if !self.active() {
            let text = format!("It's {}'s turn: only the player whose turn it is attacks.", self.who(self.other));
            self.hint(Level::Wrong, "turn", text);
        }
        let (mut theirs, mut tapped, mut sick, mut odd, mut walls) = (vec![], vec![], vec![], vec![], vec![]);
        for &id in ids {
            let Some(o) = s.objects.get(id).filter(|o| o.zone == Some(Zone::Battlefield)) else { continue };
            let Some(card) = shown(game, s, id) else { continue };
            if o.controller != seat {
                theirs.push(id);
                continue;
            }
            if o.tapped && !self.t.attack_taps.contains(&id) && !self.t.run.contains(&id) {
                tapped.push(id);
            }
            if !is_creature(&card) {
                odd.push(id);
            } else if is_sick(game, s, id) {
                sick.push(id);
            }
            if has_keyword(&card, "defender") {
                walls.push(id);
            }
        }
        let me = self.who(seat);
        if !theirs.is_empty() {
            self.hint(
                Level::Wrong,
                "control",
                format!("{me} attacks with {}, which they don't control.", self.names(&theirs)),
            );
        }
        if !tapped.is_empty() {
            self.hint(
                Level::Wrong,
                "tapped-attacker",
                format!("{} is tapped: tapped creatures can't attack.", self.names(&tapped)),
            );
        }
        if !odd.is_empty() {
            self.hint(Level::Check, "not-creature", format!("{} isn't a creature.", self.names(&odd)));
        }
        if !sick.is_empty() {
            let text = format!("{} can't attack yet: summoning sick, without haste.", self.names(&sick));
            self.hint(Level::Check, "sick", text);
        }
        if !walls.is_empty() {
            self.hint(Level::Check, "defender", format!("{} has defender: it can't attack.", self.names(&walls)));
        }
        self.untap_hint();
    }

    fn block(&mut self, id: Id, attacker: Id) {
        let (s, game, seat) = (self.s, self.game, self.seat);
        let (Some(b), Some(a)) = (s.objects.get(id), s.objects.get(attacker)) else { return };
        let me = self.who(seat);
        if b.controller != seat {
            self.hint(
                Level::Wrong,
                "control",
                format!("{me} blocks with {}, which they don't control.", self.names(&[id])),
            );
        }
        if a.controller == seat {
            self.hint(Level::Wrong, "control", format!("{} is {me}'s own attacker.", self.names(&[attacker])));
        }
        if b.tapped {
            self.hint(
                Level::Wrong,
                "tapped-blocker",
                format!("{} is tapped: tapped creatures can't block.", self.names(&[id])),
            );
        }
        let (Some(blocker), Some(attacking)) = (shown(game, s, id), shown(game, s, attacker)) else { return };
        if !is_creature(&blocker) {
            self.hint(Level::Check, "not-creature", format!("{} isn't a creature.", self.names(&[id])));
        }
        let reaches = |word: &str| mentions(game, &blocker, word) || has_word(&b.note.to_lowercase(), word);
        if has_keyword(&attacking, "flying") && !reaches("flying") && !reaches("reach") {
            let text = format!("{} has flying: only creatures with flying or reach can block it.", attacking.name);
            self.hint(Level::Check, "evasion", text);
        }
    }

    fn end_turn(&mut self) {
        let s = self.s;
        let a = s.active;
        let who = self.who(a);
        if self.seat != a {
            self.hint(Level::Check, "turn", format!("It's {who}'s turn: {} ends it for them.", self.who(self.seat)));
        }
        if self.t.drawn[a] == 0 && !self.skips_draw() {
            let text = if s.sides[a].library.is_empty() {
                format!("{who}'s library is empty: a player who must draw from an empty library loses.")
            } else {
                format!("{who} ends the turn without having drawn a card.")
            };
            self.once("draw-step", text);
        }
        let hand = s.sides[a].hand.len();
        if hand > HAND && !self.controls_text(a, "no maximum hand size") {
            let text = format!("{who} ends the turn with {hand} cards in hand: discard down to seven.");
            self.hint(Level::Check, "hand-size", text);
        }
        if !s.stack.is_empty() {
            let text = format!("{} still on the stack as the turn ends.", self.names(&s.stack));
            self.hint(Level::Check, "stack", text);
        }
    }
}

/// A land, or a card with a land face played as one.
fn plays_as_land(card: &Card) -> bool {
    is_land(card)
        || card.faces.iter().any(|f| f.type_line.as_deref().is_some_and(|t| t.to_lowercase().contains("land")))
}
