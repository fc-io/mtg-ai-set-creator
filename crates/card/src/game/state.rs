//! The table after replaying a log. Applying an entry refuses only what
//! has no meaning at a table (an object that isn't there, more cards than
//! the library holds), never a play that merely breaks Magic's rules.
use super::rng::Rng;
use super::*;
use anyhow::{Context, bail};
use std::collections::HashSet;

const MAX_COUNTER: i32 = 1_000_000;
const MAX_KIND: usize = 40;
/// Kinds of counters on one object or player.
const MAX_KINDS: usize = 50;
const MAX_NOTE: usize = 200;
const MAX_TOKENS: usize = 100;
/// Different made-up token cards in one game. The same card made up
/// again reuses its stem.
const MAX_TOKEN_CARDS: usize = 100;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Object {
    pub owner: usize,
    pub controller: usize,
    /// A stem in [`Game::cards`] or [`State::tokens`].
    pub card: String,
    /// `None`: a token that has left play.
    pub zone: Option<Zone>,
    pub tapped: bool,
    pub face_down: bool,
    /// The side showing, for double-faced cards. Zero is the front.
    pub side: usize,
    pub counters: BTreeMap<String, i32>,
    pub attached: Option<Id>,
    pub attacking: bool,
    pub blocking: Option<Id>,
    pub note: String,
    pub token: bool,
    /// Which seats know what this card is. Knowledge sticks until the
    /// card is shuffled into a library, or leaves a hand without being
    /// shown: cards in a hand look alike from behind, so the other seat
    /// then forgets that card and the rest of that hand. A token stays
    /// known after it is gone.
    pub known: [bool; SEATS],
    /// The turn it came to its zone (or changed controller).
    pub turn: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Side {
    pub life: i32,
    pub counters: BTreeMap<String, i32>,
    pub library: Vec<Id>,
    pub hand: Vec<Id>,
    /// What this seat controls, whoever owns it.
    pub battlefield: Vec<Id>,
    pub graveyard: Vec<Id>,
    pub exile: Vec<Id>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub objects: Vec<Object>,
    pub sides: [Side; SEATS],
    pub stack: Vec<Id>,
    /// One-based.
    pub turn: usize,
    pub active: usize,
    /// The seat expected to act next: [`Action::Pass`] hands it over.
    pub priority: usize,
    pub phase: Phase,
    pub loser: Option<usize>,
    /// Cards made up for tokens, by synthetic stem.
    pub tokens: BTreeMap<String, Card>,
}

/// Which entries still count. A takeback kills the moves from its index
/// up to itself; chat, rulings and takebacks are never killed (so a
/// takeback can't be undone), and a takeback itself never changes the
/// table.
///
/// The table forgets what a seat learned in a move that is taken back:
/// a taken-back draw, look or reveal leaves the card as unknown as it
/// was before. A player who takes back a draw at a paper table remembers
/// the card, and so does the narration (the dead line still names it for
/// that seat), but the table doesn't hold them to it.
pub fn live(log: &[Entry]) -> Vec<bool> {
    let mut live = vec![true; log.len()];
    // The lowest index a later takeback reaches back to.
    let mut reach = usize::MAX;
    for (i, e) in log.iter().enumerate().rev() {
        if i >= reach && !e.action.is_talk() {
            live[i] = false;
        }
        if let Action::TakeBack { to } = e.action {
            reach = reach.min(to);
        }
    }
    live
}

fn bump(counters: &mut BTreeMap<String, i32>, kind: &str, delta: i32) -> Result<()> {
    ensure!(!kind.trim().is_empty() && kind.len() <= MAX_KIND, "Name the counter in up to {MAX_KIND} characters.");
    let kind = kind.trim();
    ensure!(counters.contains_key(kind) || counters.len() < MAX_KINDS, "Too many kinds of counters.");
    let n = counters.get(kind).copied().unwrap_or(0).checked_add(delta).context("Too many counters.")?;
    ensure!((0..=MAX_COUNTER).contains(&n), "There aren't that many {kind} counters.");
    if n == 0 {
        counters.remove(kind);
    } else {
        counters.insert(kind.to_owned(), n);
    }
    Ok(())
}

fn distinct(ids: &[Id]) -> Result<()> {
    ensure!(!ids.is_empty(), "Choose at least one card.");
    ensure!(ids.len() <= MAX_OBJECTS, "That's more cards than the game has.");
    let mut seen = HashSet::new();
    ensure!(ids.iter().all(|id| seen.insert(id)), "The same card is listed twice.");
    Ok(())
}

impl Object {
    /// Into another zone: it keeps what it is, whose it is and who knows
    /// it, and forgets its status there.
    fn enter(&mut self, zone: Zone, turn: usize) {
        *self = Object {
            owner: self.owner,
            controller: self.controller,
            card: std::mem::take(&mut self.card),
            token: self.token,
            known: self.known,
            zone: Some(zone),
            turn,
            ..Object::default()
        };
    }
}

impl State {
    /// The table before the first entry: every deck in its library, in
    /// deck order, the last card on top.
    ///
    /// Each seat's cards take the next block of IDs, in an order shuffled
    /// from the seed ([`Rng::ids`], apart from the log's shuffles): decks
    /// list their added basics last, so an ID in deck order would tell
    /// what a face-down or unseen card is. Games saved while IDs went in
    /// deck order never left the tests, so none needs migrating.
    fn new(game: &Game) -> State {
        let mut s = State { turn: 1, active: game.first, priority: game.first, ..State::default() };
        for (seat, p) in game.players.iter().enumerate().take(SEATS) {
            s.sides[seat].life = LIFE;
            let first = s.objects.len();
            let mut ids: Vec<Id> = (first..first + p.deck.len()).collect();
            Rng::ids(game.seed, seat).shuffle(&mut ids);
            s.sides[seat].library = ids;
            s.objects.resize_with(first + p.deck.len(), Object::default);
            for (&id, stem) in s.sides[seat].library.iter().zip(&p.deck) {
                s.objects[id] = Object {
                    owner: seat,
                    controller: seat,
                    card: stem.clone(),
                    zone: Some(Zone::Library),
                    turn: 1,
                    ..Object::default()
                };
            }
        }
        s
    }

    pub fn replay(game: &Game) -> Result<State> {
        Self::replay_to(game, game.log.len())
    }

    /// The table as it was when the log held `len` entries.
    pub fn replay_to(game: &Game, len: usize) -> Result<State> {
        ensure!(game.players.len() == SEATS && game.first < SEATS, "A game has two players.");
        let log = game.log.get(..len).context("The log is shorter than that.")?;
        let live = live(log);
        let mut s = Self::new(game);
        for (i, e) in log.iter().enumerate() {
            if let Action::TakeBack { to } = e.action {
                ensure!(to >= game.setup_len() && to < i, "Nothing to take back at entry {}.", i + 1);
            } else if live[i] {
                s.apply(game, i, e).with_context(|| format!("Entry {}", i + 1))?;
            }
        }
        Ok(s)
    }

    pub fn object(&self, id: Id) -> Result<&Object> {
        self.objects.get(id).filter(|o| o.zone.is_some()).with_context(|| format!("Object {id} isn't in the game."))
    }

    fn object_mut(&mut self, id: Id) -> Result<&mut Object> {
        self.objects.get_mut(id).filter(|o| o.zone.is_some()).with_context(|| format!("Object {id} isn't in the game."))
    }

    fn permanent(&mut self, id: Id) -> Result<&mut Object> {
        let o = self.object_mut(id)?;
        ensure!(o.zone == Some(Zone::Battlefield), "Object {id} isn't on the battlefield.");
        Ok(o)
    }

    /// The frozen card behind an object.
    pub fn card<'a>(&'a self, game: &'a Game, id: Id) -> Option<&'a Card> {
        let stem = &self.objects.get(id)?.card;
        game.cards.get(stem).or_else(|| self.tokens.get(stem))
    }

    /// A seat's list for a zone. The stack is one list for both seats.
    pub fn zone(&self, seat: usize, zone: Zone) -> &[Id] {
        let side = &self.sides[seat % SEATS];
        match zone {
            Zone::Library => &side.library,
            Zone::Hand => &side.hand,
            Zone::Battlefield => &side.battlefield,
            Zone::Graveyard => &side.graveyard,
            Zone::Exile => &side.exile,
            Zone::Stack => &self.stack,
        }
    }

    fn zone_mut(&mut self, seat: usize, zone: Zone) -> &mut Vec<Id> {
        let side = &mut self.sides[seat];
        match zone {
            Zone::Library => &mut side.library,
            Zone::Hand => &mut side.hand,
            Zone::Battlefield => &mut side.battlefield,
            Zone::Graveyard => &mut side.graveyard,
            Zone::Exile => &mut side.exile,
            Zone::Stack => &mut self.stack,
        }
    }

    /// The seat whose list holds an object: its controller on the
    /// battlefield, otherwise its owner (the stack ignores the seat).
    pub fn holder(&self, id: Id) -> Option<usize> {
        let o = self.objects.get(id)?;
        Some(if o.zone? == Zone::Battlefield { o.controller } else { o.owner })
    }

    fn clear_combat(&mut self) {
        for o in &mut self.objects {
            o.attacking = false;
            o.blocking = None;
        }
    }

    fn shuffle(&mut self, game: &Game, index: usize, seat: usize) {
        Rng::new(game.seed, index).shuffle(&mut self.sides[seat].library);
        for i in 0..self.sides[seat].library.len() {
            let id = self.sides[seat].library[i];
            self.objects[id].known = [false; SEATS];
        }
    }

    fn draw(&mut self, seat: usize, count: usize) -> Result<()> {
        let left = self.sides[seat].library.len();
        ensure!(count >= 1, "Draw at least one card.");
        ensure!(count <= left, "Only {left} cards left in that library.");
        for _ in 0..count {
            let id = self.sides[seat].library.pop().context("Empty library.")?;
            let turn = self.turn;
            let o = &mut self.objects[id];
            o.enter(Zone::Hand, turn);
            o.known[seat] = true;
            self.sides[seat].hand.push(id);
        }
        Ok(())
    }

    /// Every listed object to `to`, as if one at a time in order: each
    /// list is rebuilt once, not once per card, so moving a whole
    /// battlefield stays linear.
    fn relocate(
        &mut self,
        seat: usize,
        ids: &[Id],
        to: Zone,
        place: Place,
        face_down: bool,
        controller: Option<usize>,
    ) -> Result<()> {
        // The stack is one list whoever holds it.
        let list = |holder: usize, zone: Zone| if zone == Zone::Stack { (0, zone) } else { (holder, zone) };
        let mut from = Vec::with_capacity(ids.len());
        for &id in ids {
            let zone = self.object(id)?.zone.context("Gone.")?;
            from.push(list(self.holder(id).context("Gone.")?, zone));
        }
        let moving: HashSet<Id> = ids.iter().copied().collect();
        let mut lists = from.clone();
        lists.sort_unstable();
        lists.dedup();
        let mut taken = 0;
        for &(holder, zone) in &lists {
            let list = self.zone_mut(holder, zone);
            let before = list.len();
            list.retain(|id| !moving.contains(id));
            taken += before - list.len();
        }
        ensure!(taken == ids.len(), "A card is missing from its zone.");
        if to != Zone::Battlefield {
            let leaving: HashSet<Id> =
                ids.iter().zip(&from).filter(|(_, (_, zone))| *zone == Zone::Battlefield).map(|(id, _)| *id).collect();
            if !leaving.is_empty() {
                for o in &mut self.objects {
                    if o.attached.is_some_and(|id| leaving.contains(&id)) {
                        o.attached = None;
                    }
                    if o.blocking.is_some_and(|id| leaving.contains(&id)) {
                        o.blocking = None;
                    }
                }
            }
        }
        // A card that leaves a hand unseen can't be told from the cards
        // left there: the other seat forgets which was which. To keep
        // it known, reveal it again where it went.
        if to != Zone::Hand && !(to.public() && !face_down) {
            let mut hands = [false; SEATS];
            for (&id, &(holder, from)) in ids.iter().zip(&from) {
                if from == Zone::Hand {
                    hands[holder] = true;
                    self.objects[id].known = std::array::from_fn(|seat| seat == holder);
                }
            }
            for holder in (0..SEATS).filter(|&seat| hands[seat]) {
                for i in 0..self.sides[holder].hand.len() {
                    let id = self.sides[holder].hand[i];
                    self.objects[id].known = std::array::from_fn(|seat| seat == holder);
                }
            }
        }
        let turn = self.turn;
        let mut placed: BTreeMap<(usize, Zone), Vec<Id>> = BTreeMap::new();
        for (&id, &(_, from)) in ids.iter().zip(&from) {
            let o = &mut self.objects[id];
            if o.token && !matches!(to, Zone::Battlefield | Zone::Stack) {
                *o = Object {
                    owner: o.owner,
                    controller: o.owner,
                    card: std::mem::take(&mut o.card),
                    token: true,
                    known: [true; SEATS],
                    ..Object::default()
                };
                continue;
            }
            if from != to {
                o.enter(to, turn);
            }
            o.face_down = face_down;
            match to {
                Zone::Battlefield | Zone::Stack => {
                    let stays = matches!(from, Zone::Battlefield | Zone::Stack);
                    let next = controller.unwrap_or(if stays { o.controller } else { seat });
                    if next != o.controller {
                        o.turn = turn;
                    }
                    o.controller = next;
                }
                _ => o.controller = o.owner,
            }
            if to == Zone::Hand {
                o.known[o.owner] = true;
            } else if to.public() && !face_down {
                o.known = [true; SEATS];
            } else if face_down && matches!(to, Zone::Battlefield | Zone::Stack) {
                // You may look at face-down spells and permanents you
                // control (rule 708.5); a face-down card in exile stays
                // unseen.
                o.known[o.controller] = true;
            }
            let holder = if to == Zone::Battlefield { o.controller } else { o.owner };
            placed.entry(list(holder, to)).or_default().push(id);
        }
        for ((holder, zone), ids) in placed {
            let list = self.zone_mut(holder, zone);
            match place {
                Place::Top => list.extend(ids),
                Place::Bottom => drop(list.splice(0..0, ids.into_iter().rev())),
            }
        }
        Ok(())
    }

    pub(super) fn apply(&mut self, game: &Game, index: usize, e: &Entry) -> Result<()> {
        let seat = e.seat;
        ensure!(seat < SEATS, "No such seat.");
        ensure!(self.loser.is_none() || e.action.is_talk(), "The game is over.");
        match &e.action {
            Action::Shuffle => self.shuffle(game, index, seat),
            Action::Draw { count } => self.draw(seat, *count)?,
            Action::Mulligan => {
                let turn = self.turn;
                for id in std::mem::take(&mut self.sides[seat].hand) {
                    self.objects[id].enter(Zone::Library, turn);
                    self.sides[seat].library.push(id);
                }
                self.shuffle(game, index, seat);
                self.draw(seat, HAND.min(self.sides[seat].library.len()).max(1))?;
            }
            Action::Move { ids, to, place, face_down, controller } => {
                distinct(ids)?;
                ensure!(controller.is_none_or(|c| c < SEATS), "No such seat.");
                self.relocate(seat, ids, *to, *place, *face_down, *controller)?;
            }
            Action::Tap { ids } | Action::Untap { ids } => {
                distinct(ids)?;
                let tapped = matches!(e.action, Action::Tap { .. });
                for &id in ids {
                    self.permanent(id)?.tapped = tapped;
                }
            }
            Action::UntapAll => {
                for i in 0..self.sides[seat].battlefield.len() {
                    let id = self.sides[seat].battlefield[i];
                    self.objects[id].tapped = false;
                }
            }
            Action::Face { id, down, side } => {
                // The zone first: whether a hidden card has a back is
                // hidden too.
                let zone = self.object(*id)?.zone.context("Gone.")?;
                ensure!(zone.public(), "Only a card in a public zone can be turned.");
                let sides = self.card(game, *id).map_or(1, Card::sides);
                ensure!(*side < sides.max(1), "That card has no such side.");
                let o = self.object_mut(*id)?;
                o.face_down = *down;
                o.side = *side;
                if !down {
                    o.known = [true; SEATS];
                }
            }
            Action::Counter { id, kind, delta } => bump(&mut self.object_mut(*id)?.counters, kind, *delta)?,
            Action::Life { seat: target, delta } => {
                let side = self.sides.get_mut(*target).context("No such seat.")?;
                side.life = side
                    .life
                    .checked_add(*delta)
                    .filter(|n| (-MAX_COUNTER..=MAX_COUNTER).contains(n))
                    .context("Life out of range.")?;
            }
            Action::PlayerCounter { seat: target, kind, delta } => {
                bump(&mut self.sides.get_mut(*target).context("No such seat.")?.counters, kind, *delta)?
            }
            Action::Token { stem, card, count } => {
                ensure!((1..=MAX_TOKENS).contains(count), "Create 1 to {MAX_TOKENS} tokens at a time.");
                ensure!(self.objects.len() + count <= MAX_OBJECTS, "Too many objects in this game.");
                let stem = match (stem, card) {
                    (Some(stem), None) => {
                        ensure!(
                            game.cards.contains_key(stem) || self.tokens.contains_key(stem),
                            "This game has no card {stem}."
                        );
                        stem.clone()
                    }
                    (None, Some(card)) => {
                        ensure!(!card.name.trim().is_empty() && card.name.len() <= MAX_NAME, "Name the token.");
                        if let Some(stem) = self.tokens.iter().find(|(_, c)| *c == &**card).map(|(s, _)| s) {
                            stem.clone()
                        } else {
                            ensure!(self.tokens.len() < MAX_TOKEN_CARDS, "Too many different tokens in this game.");
                            let stem = format!("{SYNTHETIC}token/{index}");
                            self.tokens.insert(stem.clone(), (**card).clone());
                            stem
                        }
                    }
                    _ => bail!("A token is either a copy of a card or a card made up here."),
                };
                for _ in 0..*count {
                    self.sides[seat].battlefield.push(self.objects.len());
                    self.objects.push(Object {
                        owner: seat,
                        controller: seat,
                        card: stem.clone(),
                        zone: Some(Zone::Battlefield),
                        token: true,
                        known: [true; SEATS],
                        turn: self.turn,
                        ..Object::default()
                    });
                }
            }
            Action::Attach { id, to } => {
                if let Some(to) = to {
                    self.permanent(*to)?;
                    // No loops, so following attachments always ends.
                    let mut at = Some(*to);
                    for _ in 0..=self.objects.len() {
                        let Some(next) = at else { break };
                        ensure!(next != *id, "A card can't be attached to itself.");
                        at = self.objects.get(next).and_then(|o| o.attached);
                    }
                }
                self.permanent(*id)?.attached = *to;
            }
            Action::Note { id, text } => {
                ensure!(text.len() <= MAX_NOTE, "Keep the note under {MAX_NOTE} characters.");
                self.object_mut(*id)?.note = text.trim().to_owned();
            }
            Action::Reveal { ids } => {
                distinct(ids)?;
                for &id in ids {
                    self.object_mut(id)?.known = [true; SEATS];
                }
            }
            Action::Look { seat: target, count } => {
                let library = &self.sides.get(*target).context("No such seat.")?.library;
                ensure!(*count >= 1 && *count <= library.len(), "Only {} cards in that library.", library.len());
                for &id in &library[library.len() - count..] {
                    self.objects[id].known[seat] = true;
                }
            }
            Action::Roll { sides } => ensure!((2..=1_000_000).contains(sides), "Roll a die with 2 to 1,000,000 sides."),
            Action::Attack { ids } => {
                distinct(ids)?;
                for &id in ids {
                    self.permanent(id)?.attacking = true;
                }
            }
            Action::Block { id, attacker } => {
                ensure!(self.permanent(*attacker)?.attacking, "Object {attacker} isn't attacking.");
                self.permanent(*id)?.blocking = Some(*attacker);
            }
            Action::Phase { phase } => {
                self.phase = *phase;
                if *phase != Phase::Combat {
                    self.clear_combat();
                }
            }
            Action::Pass => self.priority = Game::opponent(seat),
            Action::Turn => {
                self.active = Game::opponent(self.active);
                self.priority = self.active;
                self.turn += 1;
                self.phase = Phase::Beginning;
                self.clear_combat();
            }
            Action::Say { text } => {
                ensure!(
                    !text.trim().is_empty() && text.len() <= MAX_TEXT,
                    "Say something, in up to {MAX_TEXT} characters."
                )
            }
            Action::Advice { text } => ensure!(text.len() <= 2 * MAX_TEXT, "That advice is too long."),
            Action::Concede => self.loser = Some(seat),
            Action::Ruling { on, rule, fix, .. } => {
                ensure!(*on < index, "A ruling is about an earlier action.");
                ensure!(rule.len() <= MAX_TEXT && fix.len() <= MAX_TEXT, "That ruling is too long.");
            }
            Action::TakeBack { .. } => {}
        }
        Ok(())
    }
}

/// Moves a walk may apply again after takebacks, over a whole log.
const MAX_REPLAYED: usize = 5 * MAX_LOG;
/// Roughly how many bytes of earlier tables a walk keeps.
pub(super) const MAX_KEPT: usize = 64 << 20;
/// A walk keeps the table after every this many moves.
pub(super) const EVERY: usize = 32;

pub(super) fn weight(s: &State) -> usize {
    let objects: usize = s.objects.iter().map(|o| 200 + o.card.len() + o.note.len() + 64 * o.counters.len()).sum();
    objects + 4 * MAX_TEXT * s.tokens.len()
}

/// The log entry by entry, each against the table of its own moment
/// ([`State::replay_to`] its index), which narrating a log and checking
/// one both need. The moves standing form a stack that a takeback cuts,
/// so it goes back to a table kept on the way instead of replaying the
/// whole log again: thousands of takebacks stay linear. A log that would
/// need much more replaying than that is refused.
pub(super) struct Walk<'a> {
    game: &'a Game,
    pub(super) state: State,
    /// Log indices of the moves standing, oldest first. Talk never changes the table.
    moves: Vec<usize>,
    /// The table after the first `n` moves, by increasing `n`, from the opening table.
    kept: Vec<(usize, State)>,
    weight: usize,
    replayed: usize,
}

impl<'a> Walk<'a> {
    pub(super) fn new(game: &'a Game) -> Result<Self> {
        ensure!(game.players.len() == SEATS && game.first < SEATS, "A game has two players.");
        let state = State::new(game);
        let weight = weight(&state);
        Ok(Self { game, kept: vec![(0, state.clone())], state, moves: Vec::new(), weight, replayed: 0 })
    }

    /// The whole log; the table after it.
    pub(super) fn all(game: &'a Game) -> Result<State> {
        let mut walk = Self::new(game)?;
        for (index, e) in game.log.iter().enumerate() {
            walk.step(index, e)?;
        }
        Ok(walk.state)
    }

    fn keep(&mut self, n: usize) {
        let weight = weight(&self.state);
        if self.kept.last().is_some_and(|(at, _)| *at < n) && self.weight + weight <= MAX_KEPT {
            self.weight += weight;
            self.kept.push((n, self.state.clone()));
        }
    }

    /// Log entry `index`, after every entry before it. Returns how many
    /// standing moves a takeback undid.
    pub(super) fn step(&mut self, index: usize, e: &Entry) -> Result<usize> {
        if let Action::TakeBack { to } = e.action {
            ensure!(to >= self.game.setup_len() && to < index, "Nothing to take back at entry {}.", index + 1);
            let stay = self.moves.partition_point(|&j| j < to);
            let undone = self.moves.len() - stay;
            if undone > 0 {
                self.rewind(stay)?;
            }
            return Ok(undone);
        }
        self.state.apply(self.game, index, e).with_context(|| format!("Entry {}", index + 1))?;
        if !e.action.is_talk() {
            self.moves.push(index);
            if self.moves.len().is_multiple_of(EVERY) {
                self.keep(self.moves.len());
            }
        }
        Ok(0)
    }

    /// Back to the table after the first `stay` moves.
    fn rewind(&mut self, stay: usize) -> Result<()> {
        while self.kept.len() > 1 && self.kept.last().is_some_and(|(at, _)| *at > stay) {
            if let Some((_, gone)) = self.kept.pop() {
                self.weight = self.weight.saturating_sub(weight(&gone));
            }
        }
        let (from, table) = self.kept.last().context("No table to go back to.")?;
        let from = *from;
        self.state = table.clone();
        for n in from..stay {
            ensure!(self.replayed < MAX_REPLAYED, "This game takes back too much to replay.");
            self.replayed += 1;
            let j = self.moves[n];
            let e = self.game.log.get(j).context("No such entry.")?;
            self.state.apply(self.game, j, e).with_context(|| format!("Entry {}", j + 1))?;
            // The next takeback likely reaches a little further back.
            self.keep(n + 1);
        }
        self.moves.truncate(stay);
        Ok(())
    }
}
