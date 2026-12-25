//! What one seat may know: the table without the other hand, either
//! library's order or face-down cards it hasn't seen. A bot's prompt is
//! built from this, and so is what a remote player would be sent. Hidden
//! cards carry no ID, so an ID seen earlier can't be followed into a
//! library or a hand. A seat past the last one watches: it knows only
//! what both seats know.
//!
//! A note ([`Action::Note`]) is as public as the table: on an object in a
//! public zone, face down or not, everyone reads it, as a sticky note on
//! the table; on a card in a hand or library, only the seats that know
//! that card read it (and in the log, the seat that wrote it), and the
//! others read only that a note was written.
//!
//! Known limits: the table refuses what has no meaning, and a refusal can
//! tell a little. Turning the other seat's face-down permanent with
//! `side: 1` works only if it is double-faced, and making a token by
//! `stem` works only if that card is in the game, so either probe answers
//! yes or no. The seed predicts every shuffle and roll, so never send a
//! [`Game`] to a remote seat: send it its [`View`] and [`narrate`]d lines.
use super::state::Walk;
use super::*;
use serde::Serialize;

/// Whether `seat` knows what `o` is.
fn knows(o: &Object, seat: usize) -> bool {
    o.known.get(seat).copied().unwrap_or_else(|| o.known.iter().all(|&k| k))
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Seen {
    pub id: Id,
    /// `None`: face down and never shown to this seat.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<String>,
    pub owner: usize,
    pub controller: usize,
    pub tapped: bool,
    pub face_down: bool,
    /// Zero for a card this seat doesn't know: a back is a secret too.
    pub side: usize,
    pub counters: BTreeMap<String, i32>,
    pub attached: Option<Id>,
    pub attacking: bool,
    pub blocking: Option<Id>,
    /// Empty for a card in a hand or library this seat doesn't know.
    pub note: String,
    pub token: bool,
    pub turn: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct SideView {
    pub life: i32,
    pub counters: BTreeMap<String, i32>,
    pub library: usize,
    /// Cards this seat knows in that library, with their depth (0 is the top).
    pub library_known: Vec<(usize, Seen)>,
    pub hand: usize,
    /// For the seat's own hand, all of it.
    pub hand_known: Vec<Seen>,
    pub battlefield: Vec<Seen>,
    pub graveyard: Vec<Seen>,
    pub exile: Vec<Seen>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct View {
    pub seat: usize,
    pub turn: usize,
    pub active: usize,
    pub priority: usize,
    pub phase: Phase,
    pub loser: Option<usize>,
    pub sides: [SideView; SEATS],
    pub stack: Vec<Seen>,
}

impl State {
    fn seen(&self, seat: usize, id: Id) -> Seen {
        let o = &self.objects[id];
        let known = knows(o, seat);
        Seen {
            id,
            card: known.then(|| o.card.clone()),
            owner: o.owner,
            controller: o.controller,
            tapped: o.tapped,
            face_down: o.face_down,
            side: if known { o.side } else { 0 },
            counters: o.counters.clone(),
            attached: o.attached,
            attacking: o.attacking,
            blocking: o.blocking,
            note: if known || o.zone.is_some_and(Zone::public) { o.note.clone() } else { String::new() },
            token: o.token,
            turn: o.turn,
        }
    }

    pub fn view(&self, seat: usize) -> View {
        let all = |ids: &[Id]| ids.iter().map(|&id| self.seen(seat, id)).collect::<Vec<_>>();
        let known = |ids: &[Id]| {
            ids.iter().filter(|&&id| knows(&self.objects[id], seat)).map(|&id| self.seen(seat, id)).collect::<Vec<_>>()
        };
        let side = |s: &Side| SideView {
            life: s.life,
            counters: s.counters.clone(),
            library: s.library.len(),
            library_known: s
                .library
                .iter()
                .rev()
                .enumerate()
                .filter(|(_, id)| knows(&self.objects[**id], seat))
                .map(|(depth, &id)| (depth, self.seen(seat, id)))
                .collect(),
            hand: s.hand.len(),
            hand_known: known(&s.hand),
            battlefield: all(&s.battlefield),
            graveyard: all(&s.graveyard),
            exile: all(&s.exile),
        };
        View {
            seat,
            turn: self.turn,
            active: self.active,
            priority: self.priority,
            phase: self.phase,
            loser: self.loser,
            sides: [side(&self.sides[0]), side(&self.sides[1])],
            stack: all(&self.stack),
        }
    }
}

/// One log entry as a seat may read it.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub index: usize,
    pub seat: usize,
    /// `false`: taken back since.
    pub live: bool,
    pub text: String,
}

fn count(n: usize, one: &str) -> String {
    if n == 1 { format!("{n} {one}") } else { format!("{n} {one}s") }
}

/// What a line needs from the table just before its entry: the turn, and
/// where the objects it names were and which side they showed. What a
/// seat knew before never names a card it no longer knows after: a card
/// that left a hand unseen must not be named by what was known of it
/// there.
struct Before {
    turn: usize,
    objects: BTreeMap<Id, (Option<Zone>, usize)>,
}

impl Before {
    fn new(s: &State, action: &Action) -> Self {
        let mut named = Vec::new();
        match action {
            Action::Move { ids, .. }
            | Action::Tap { ids }
            | Action::Untap { ids }
            | Action::Attack { ids }
            | Action::Reveal { ids } => {
                // A longer list is refused before it is told.
                if ids.len() <= MAX_OBJECTS {
                    named.extend(ids);
                }
            }
            Action::Face { id, .. } | Action::Counter { id, .. } | Action::Note { id, .. } => named.push(*id),
            Action::Attach { id, to } => named.extend(std::iter::once(*id).chain(*to)),
            Action::Block { id, attacker } => named.extend([*id, *attacker]),
            _ => {}
        }
        let objects =
            named.into_iter().filter_map(|id| Some((id, s.objects.get(id).map(|o| (o.zone, o.side))?))).collect();
        Self { turn: s.turn, objects }
    }

    fn zone(&self, id: Id) -> Option<Zone> {
        self.objects.get(&id).and_then(|(zone, _)| *zone)
    }
}

struct Teller<'a> {
    game: &'a Game,
    viewer: Option<usize>,
    name: &'a dyn Fn(&Card) -> String,
    /// The game is over now, so the coach's words are no secret.
    over: bool,
}

impl Teller<'_> {
    /// Name a card the viewer knows after the action. (A token that is
    /// gone stays known.)
    fn card(&self, after: &State, id: Id) -> String {
        let known = after.objects.get(id).is_some_and(|o| self.viewer.is_none_or(|v| knows(o, v)));
        if !known {
            return "a card".into();
        }
        after.card(self.game, id).map_or_else(|| "a card".into(), |c| (self.name)(c))
    }

    fn cards(&self, after: &State, ids: &[Id]) -> String {
        let names: Vec<_> = ids.iter().map(|&id| self.card(after, id)).collect();
        if !names.is_empty() && names.iter().all(|n| n == "a card") {
            return if names.len() == 1 { "a card".into() } else { format!("{} cards", names.len()) };
        }
        names.join(", ")
    }

    fn who(&self, seat: usize) -> &str {
        self.game.players.get(seat).map_or("?", |p| p.name.as_str())
    }

    /// `undone`: the moves a takeback undid.
    fn tell(&self, before: &Before, after: &State, index: usize, e: &Entry, undone: usize) -> String {
        let me = self.who(e.seat);
        let cards = |ids: &[Id]| self.cards(after, ids);
        let from = |id: Id| before.zone(id).map_or("play", Zone::label);
        match &e.action {
            Action::Shuffle => format!("{me} shuffles their library."),
            Action::Draw { count: n } => match self.viewer {
                Some(v) if v != e.seat => format!("{me} draws {}.", count(*n, "card")),
                _ => {
                    let hand = after.sides.get(e.seat).map_or(&[][..], |s| &s.hand);
                    format!("{me} draws {}.", cards(&hand[hand.len().saturating_sub(*n)..]))
                }
            },
            Action::Mulligan => format!("{me} takes a mulligan."),
            Action::Move { ids, to, place, face_down, .. } => {
                let source = ids.first().map_or("play", |&id| from(id));
                let mixed = ids.iter().any(|&id| from(id) != source);
                let origin = if mixed { String::new() } else { format!(" from the {source}") };
                let target = match (to, place) {
                    (Zone::Library, Place::Top) => "on top of the library".to_owned(),
                    (Zone::Library, Place::Bottom) => "on the bottom of the library".to_owned(),
                    (Zone::Hand, _) => "to hand".to_owned(),
                    (zone, _) => format!("to the {}", zone.label()),
                };
                let down = if *face_down { " face down" } else { "" };
                format!("{me} moves {}{origin} {target}{down}.", cards(ids))
            }
            Action::Tap { ids } => format!("{me} taps {}.", cards(ids)),
            Action::Untap { ids } => format!("{me} untaps {}.", cards(ids)),
            Action::UntapAll => format!("{me} untaps everything."),
            Action::Face { id, down: true, .. } => format!("{me} turns {} face down.", self.card(after, *id)),
            Action::Face { id, side, .. } => {
                let turned = before.objects.get(id).is_some_and(|(_, was)| was != side);
                let how = if turned { "over" } else { "face up" };
                format!("{me} turns {} {how}.", self.card(after, *id))
            }
            Action::Counter { id, kind, delta } => {
                let n = count(delta.unsigned_abs() as usize, &format!("{kind} counter"));
                let card = self.card(after, *id);
                if *delta < 0 { format!("{me} removes {n} from {card}.") } else { format!("{me} puts {n} on {card}.") }
            }
            Action::Life { seat, delta } => {
                let life = after.sides.get(*seat).map_or(0, |s| s.life);
                format!("{}: {delta:+} life ({life}).", self.who(*seat))
            }
            Action::PlayerCounter { seat, kind, delta } => {
                let total = after.sides.get(*seat).and_then(|s| s.counters.get(kind.trim())).copied().unwrap_or(0);
                format!("{}: {delta:+} {kind} ({total}).", self.who(*seat))
            }
            Action::Token { count: n, .. } => {
                let name = after.objects.len().checked_sub(1).map(|id| self.card(after, id)).unwrap_or_default();
                format!("{me} creates {}.", count(*n, &format!("{name} token")))
            }
            Action::Attach { id, to: Some(to) } => {
                format!("{me} attaches {} to {}.", self.card(after, *id), self.card(after, *to))
            }
            Action::Attach { id, to: None } => format!("{me} unattaches {}.", self.card(after, *id)),
            Action::Note { id, text } => {
                let public = before.zone(*id).is_some_and(Zone::public);
                let known = after.objects.get(*id).is_some_and(|o| self.viewer.is_none_or(|v| knows(o, v)));
                if public || known || self.viewer == Some(e.seat) {
                    format!("{me} notes on {}: {text}", self.card(after, *id))
                } else {
                    format!("{me} notes on a card.")
                }
            }
            Action::Reveal { ids } => format!("{me} reveals {}.", cards(ids)),
            Action::Look { seat, count: n } => {
                let whose = if *seat == e.seat { "their".to_owned() } else { format!("{}'s", self.who(*seat)) };
                format!("{me} looks at the top {} of {whose} library.", count(*n, "card"))
            }
            Action::Roll { sides: 2 } => {
                let side = if roll(self.game.seed, index, 2) == 1 { "heads" } else { "tails" };
                format!("{me} flips a coin: {side}.")
            }
            Action::Roll { sides } => format!("{me} rolls a d{sides}: {}.", roll(self.game.seed, index, *sides)),
            Action::Attack { ids } => format!("{me} attacks with {}.", cards(ids)),
            Action::Block { id, attacker } => {
                format!("{me} blocks {} with {}.", self.card(after, *attacker), self.card(after, *id))
            }
            Action::Phase { phase } => format!("{me} moves to {}.", phase.label().to_lowercase()),
            Action::Pass => format!("{me} passes to {}.", self.who(Game::opponent(e.seat))),
            Action::Turn => {
                format!("{me} ends turn {}. {}'s turn {}.", before.turn, self.who(after.active), after.turn)
            }
            Action::Say { text } => format!("{me}: {text}"),
            Action::TakeBack { .. } => format!("{me} takes back {}.", count(undone, "action")),
            // Hidden from the other seat until the game is over, judged
            // now: advice given after a concession that was taken back
            // is hidden again.
            Action::Advice { text } => match self.viewer {
                Some(v) if v != e.seat && !self.over => format!("{me} asks the coach."),
                _ => format!("Coach to {me}: {text}"),
            },
            Action::Concede => format!("{me} concedes."),
            // A play that was never made is the seat's own business until
            // the game is over, judged now as advice is.
            Action::Ruling { private: true, .. } if self.viewer.is_some_and(|v| v != e.seat) && !self.over => {
                format!("{me} reconsiders a play.")
            }
            Action::Ruling { on, legal, rule, fix, .. } => {
                let verdict = if *legal { "legal" } else { "not legal" };
                let fix = if fix.is_empty() { String::new() } else { format!(" Fix: {fix}") };
                format!("Judge on #{}: {verdict}. {rule}{fix}", on + 1)
            }
        }
    }
}

/// The whole log as text for one seat (`None`: everything, for a replay
/// after the game). `name` labels a card, so the app can localize it.
/// Each entry reads against the table of its own moment, which a later
/// takeback may have discarded.
pub fn narrate(game: &Game, viewer: Option<usize>, name: &dyn Fn(&Card) -> String) -> Result<Vec<Line>> {
    let over = State::replay(game)?.loser.is_some();
    let teller = Teller { game, viewer, name, over };
    let alive = live(&game.log);
    let mut walk = Walk::new(game)?;
    let mut lines = Vec::with_capacity(game.log.len());
    for (index, e) in game.log.iter().enumerate() {
        let before = Before::new(&walk.state, &e.action);
        let undone = walk.step(index, e)?;
        let text = teller.tell(&before, &walk.state, index, e, undone);
        lines.push(Line { index, seat: e.seat, live: alive[index], text });
    }
    Ok(lines)
}
