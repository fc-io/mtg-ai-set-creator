//! One bot batch: the free start of its turn, or plan (once per turn),
//! propose, screen locally, judge, retry once, record. See the module
//! docs in [`super`].
use super::super::rules::{self, Level};
use super::super::*;
use super::parse::{self, Objection, Proposal, clip, hands_over, is_talk};
use super::{MAX_BATCHES, Outcome, Request, Role, Step, input};
use anyhow::{Context, bail};
use serde_json::{Value, json};

/// Where a hand-off is.
enum Stage {
    Strategist,
    Tactician,
    /// `last`: a rejection is final (the tactician has had its retry).
    Judge {
        actions: Vec<Action>,
        last: bool,
        request: Request,
    },
    Done,
}

/// An objection to log as a ruling once the batch is recorded.
struct Rejected {
    source: Source,
    rule: String,
    fix: String,
}

/// The pipeline state of one bot hand-off: drive it with
/// [`Turn::begin`], then [`Turn::answer`] for every [`Step::Ask`].
pub struct Turn {
    seat: usize,
    model: String,
    /// The log's length at the start: the batch's rulings name it.
    len: usize,
    /// [`fingerprint`] of the game at the start: the table mustn't move meanwhile.
    table: u64,
    stage: Stage,
    /// The strategist's new plan, if it ran and answered.
    plan: String,
    reason: String,
    /// The last proposal as written, for a retry.
    raw: Value,
    /// The tactician has had its one retry.
    retried: bool,
    judge_retried: bool,
    rejected: Vec<Rejected>,
    requests: usize,
    /// The batch ends with `continue`, and is recorded whole.
    continues: bool,
    /// It may: fewer than [`MAX_BATCHES`] batches since the table came to it.
    may_continue: bool,
}

/// The reason on a bot's start of turn, which tells it apart from a batch
/// the tactician chose.
pub(super) const ROUTINE: &str = "Start of turn: untap and draw.";
/// The reason on a batch whose tactician gave none: the first move of
/// every batch has one, so the log shows where each batch starts.
const NO_REASON: &str = "No reason given.";

fn is_routine(e: &Entry) -> bool {
    matches!(e.source, Source::Llm(_))
        && e.reason == ROUTINE
        && matches!(e.action, Action::UntapAll | Action::Draw { .. })
}

/// Where this turn's moves start: after the last live `turn`, past the
/// opening shuffles and hands.
fn this_turn(game: &Game) -> usize {
    input::turn_start(game, game.log.len()).max(game.setup_len())
}

/// Whether `seat`'s bot hasn't played a batch yet this turn: it then
/// updates its plan first. Talk (its rulings, say) and the start of its
/// turn don't count.
fn needs_plan(game: &Game, seat: usize) -> bool {
    let alive = live(&game.log);
    let mut routine = false;
    for (i, e) in game.log.iter().enumerate().skip(this_turn(game)) {
        if !alive[i] || e.action.is_talk() || e.seat != seat || !matches!(e.source, Source::Llm(_)) {
            continue;
        }
        // A batch's first move carries its reason; the rest are empty.
        if !e.reason.is_empty() {
            routine = is_routine(e);
        }
        if !routine {
            return false;
        }
    }
    true
}

/// The batches `seat`'s bot has played since the table last came to it:
/// its live moves back to the other seat's last move or its own last
/// hand-over, each batch known by the reason on its first move (talk
/// before it doesn't count, and is never all of a batch). The start of
/// its turn isn't one.
fn held(game: &Game, seat: usize) -> usize {
    let alive = live(&game.log);
    let mut batches = 0;
    for (i, e) in game.log.iter().enumerate().skip(game.setup_len()).rev() {
        if !alive[i] || e.action.is_talk() {
            continue;
        }
        if e.seat != seat || hands_over(&e.action) {
            break;
        }
        if matches!(e.source, Source::Llm(_)) && !e.reason.is_empty() && !is_routine(e) {
            batches += 1;
        }
    }
    batches
}

/// What `seat`'s bot does at once, asking nothing, and the reason: it
/// concedes when it has lost by the rules ([`rules::Facts::should_lose`],
/// or it must draw from an empty library), else plays the plain start of
/// its turn while it hasn't moved, untapped or drawn this turn: untap
/// everything, then draw unless it is the first turn of the seat that
/// started. `None` when neither is due.
fn at_once(game: &Game, seat: usize, state: &State) -> Option<(Vec<Action>, String)> {
    let facts = rules::facts(game, state);
    if let Some(why) = facts.should_lose[seat] {
        return Some((vec![Action::Concede], format!("Conceding: {why}.")));
    }
    if state.active != seat {
        return None;
    }
    let alive = live(&game.log);
    let moved = game
        .log
        .iter()
        .enumerate()
        .skip(this_turn(game))
        .any(|(i, e)| alive[i] && e.seat == seat && !e.action.is_talk());
    if moved || facts.untapped || facts.seats[seat].drawn > 0 {
        return None;
    }
    let first = state.turn == 1 && seat == game.first;
    if !first && state.sides[seat].library.is_empty() {
        return Some((vec![Action::Concede], "Conceding: no cards left to draw.".into()));
    }
    let mut actions = vec![Action::UntapAll];
    if !first {
        actions.push(Action::Draw { count: 1 });
    }
    Some((actions, ROUTINE.into()))
}

/// Whether recording `actions` changes anything the bot could look at
/// next: the table, or a roll it hasn't seen.
fn changes(game: &Game, seat: usize, actions: &[Action]) -> Result<bool> {
    let before = game.state()?;
    let mut after = before.clone();
    for (i, action) in actions.iter().enumerate() {
        if matches!(action, Action::Roll { .. }) {
            return Ok(true);
        }
        after.apply(game, game.log.len() + i, &Entry::new(seat, Source::Local, action.clone(), 0))?;
    }
    Ok(after != before)
}

/// Which game and which moment of it: its identity, whether it is
/// closed, the log's length and its last entry. The log only grows, so a
/// caller that passes the game it began with, or an unchanged copy, gets
/// the same value; another game, a recorded entry or a rewritten last one
/// changes it. Cheap: it never reads the whole log.
fn fingerprint(game: &Game) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    (&game.id, game.seed, game.first, game.closed, game.players.len(), game.log.len()).hash(&mut h);
    serde_json::to_vec(&game.log.last()).unwrap_or_default().hash(&mut h);
    h.finish()
}

/// The objects an action names.
pub(super) fn named(action: &Action) -> Vec<Id> {
    match action {
        Action::Move { ids, .. }
        | Action::Tap { ids }
        | Action::Untap { ids }
        | Action::Reveal { ids }
        | Action::Attack { ids } => ids.clone(),
        Action::Face { id, .. } | Action::Counter { id, .. } | Action::Note { id, .. } => vec![*id],
        Action::Attach { id, to } => [Some(*id), *to].into_iter().flatten().collect(),
        Action::Block { id, attacker } => vec![*id, *attacker],
        _ => Vec::new(),
    }
}

/// A play that names a card the seat can't see or makes the other
/// player's choice.
fn foreign(state: &State, seat: usize, at: usize, action: &Action) -> Option<Objection> {
    let seen =
        |id: Id| state.objects.get(id).is_some_and(|o| o.zone.is_some_and(|z| z.public() || o.known[seat % SEATS]));
    if !named(action).into_iter().all(seen) {
        let rule = "That names a card you can't see: use the IDs in your view.";
        let fix = "A card you draw in a batch gets its ID in your next one: end this batch with continue to see it.";
        return Some(Objection::new(at, rule, fix));
    }
    let mine = |id: &Id| state.objects.get(*id).is_some_and(|o| o.controller == seat);
    let theirs = match action {
        Action::Attack { ids } => !ids.iter().all(mine),
        Action::Block { id, .. } | Action::Face { id, .. } => !mine(id),
        _ => false,
    };
    theirs.then(|| Objection::new(at, "That is your opponent's choice to make.", "Act only for yourself."))
}

/// What [`screen`] finds: the first objection, and the hints for the judge
/// by action index.
type Screened = (Option<Objection>, Vec<(usize, String)>);

/// The free local checks: the first objection, and the hints for the
/// judge (by action index).
fn screen(game: &Game, seat: usize, actions: &[Action]) -> Result<Screened> {
    let mut state = game.state()?;
    let len = game.log.len();
    let mut bad = None;
    for (at, action) in actions.iter().enumerate() {
        if let Some(objection) = foreign(&state, seat, at, action) {
            bad = Some(objection);
            break;
        }
        if let Err(e) = state.apply(game, len + at, &Entry::new(seat, Source::Local, action.clone(), 0)) {
            let fix = "Name objects where your view has them.";
            bad = Some(Objection {
                public: "The table can't carry that out.".into(),
                ..Objection::new(at, format!("{e:#}"), fix)
            });
            break;
        }
    }
    let limit = bad.as_ref().map_or(actions.len(), |o| o.at);
    let mut notes = Vec::new();
    for hint in rules::check(game, seat, &actions[..limit]) {
        if hint.level == Level::Check {
            notes.push((hint.at, hint.text));
        } else if bad.as_ref().is_none_or(|b| hint.at < b.at) {
            bad = Some(Objection::new(hint.at, hint.text, ""));
        }
    }
    Ok((bad, notes))
}

impl Turn {
    /// Start `seat`'s next batch. It must hold the table's priority marker.
    /// At the start of its turn this is at once a [`Step::Done`] that
    /// untaps and draws, asks nothing and keeps the table; when the seat
    /// has lost by the rules, at once one that concedes.
    pub fn begin(game: &Game, seat: usize, model: &str) -> Result<(Turn, Step)> {
        ensure!(seat < SEATS, "No such seat.");
        ensure!(!model.trim().is_empty(), "Missing game model.");
        ensure!(!game.closed, "This game is closed: reopen it first.");
        let state = game.state()?;
        ensure!(state.loser.is_none(), "The game is over.");
        ensure!(state.priority == seat, "It isn't this seat's move.");
        let now = at_once(game, seat, &state);
        let mut turn = Turn {
            seat,
            model: model.to_owned(),
            len: game.log.len(),
            table: fingerprint(game),
            stage: Stage::Done,
            plan: String::new(),
            reason: String::new(),
            raw: Value::Null,
            retried: false,
            judge_retried: false,
            rejected: Vec::new(),
            requests: 0,
            continues: false,
            may_continue: held(game, seat) + 1 < MAX_BATCHES,
        };
        if let Some((actions, reason)) = now {
            // `begin` has no clock: the time of the entry before it.
            let at = game.log.last().map_or(0, |e| e.at);
            let source = Source::Llm(model.to_owned());
            let handed_over = actions.last().is_some_and(hands_over);
            let mut entries: Vec<Entry> =
                actions.into_iter().map(|a| Entry::new(seat, source.clone(), a, at)).collect();
            entries[0].reason = reason;
            game.clone().record_all(entries.clone()).context("The AI opponent's move doesn't fit the table.")?;
            return Ok((turn, Step::Done(Outcome { entries, requests: 0, handed_over })));
        }
        let step = if needs_plan(game, seat) {
            turn.stage = Stage::Strategist;
            turn.ask(Request::new(Role::Strategist, input::strategist(game, seat)?))
        } else {
            turn.ask_tactician(game, None)?
        };
        Ok((turn, step))
    }

    /// The reply to the last [`Step::Ask`], with `game` as it was at
    /// [`Turn::begin`]. A reply that can't be read gets one more try,
    /// then fails the move; a strategist's keeps the old plan instead.
    pub fn answer(&mut self, game: &Game, reply: &str, at: i64) -> Result<Step> {
        let same = game.log.len() == self.len && fingerprint(game) == self.table;
        ensure!(same, "The table changed while the AI opponent was thinking.");
        match std::mem::replace(&mut self.stage, Stage::Done) {
            Stage::Strategist => {
                if let Some(plan) = parse::field(reply, "plan", parse::PLAN, MAX_TEXT) {
                    self.plan = plan;
                }
                self.ask_tactician(game, None)
            }
            Stage::Tactician => match parse::proposal(reply, self.seat) {
                Ok(p) => self.propose(game, p, at),
                Err(why) if !self.retried => {
                    self.retried = true;
                    self.raw = json!(clip(reply, 500, 2_000));
                    let fix = r#"Reply with one JSON object: {"actions":[...],"reason":"..."}."#;
                    self.ask_tactician(game, Some(&Objection::new(0, why, fix)))
                }
                Err(why) => bail!("The AI opponent's reply couldn't be read: {why}"),
            },
            Stage::Judge { actions, last, request } => match parse::verdict(reply, actions.len()) {
                Some(v) if v.legal => self.finish(game, actions, at),
                Some(v) => {
                    let objection = Objection::new(v.at, v.rule, v.fix);
                    self.reject(game, &actions, &objection, Source::Llm(self.model.clone()));
                    if last {
                        self.continues = false;
                        self.finish(game, actions[..objection.at].to_vec(), at)
                    } else {
                        self.retried = true;
                        self.ask_tactician(game, Some(&objection))
                    }
                }
                None if !self.judge_retried => {
                    self.judge_retried = true;
                    self.stage = Stage::Judge { actions, last, request: request.clone() };
                    Ok(self.ask(request))
                }
                None => bail!("The judge's reply couldn't be read."),
            },
            Stage::Done => bail!("This move is already decided."),
        }
    }

    fn ask(&mut self, request: Request) -> Step {
        self.requests += 1;
        Step::Ask(request)
    }

    fn ask_tactician(&mut self, game: &Game, objection: Option<&Objection>) -> Result<Step> {
        let plan = if self.plan.is_empty() { game.strategy(self.seat) } else { &self.plan };
        let input = input::tactician(game, self.seat, plan, self.may_continue, objection.map(|o| (o, &self.raw)))?;
        self.stage = Stage::Tactician;
        Ok(self.ask(Request::new(Role::Tactician, input)))
    }

    fn propose(&mut self, game: &Game, p: Proposal, at: i64) -> Result<Step> {
        self.reason = p.reason;
        self.raw = p.raw;
        self.continues = p.continues;
        let actions = p.actions;
        let (local, notes) = screen(game, self.seat, &actions)?;
        let objection = match (p.bad, local) {
            (Some(a), Some(b)) => Some(if b.at < a.at { b } else { a }),
            (a, b) => a.or(b),
        };
        let Some(objection) = objection else {
            let notes = notes.into_iter().map(|(_, text)| text).collect();
            return self.judge(game, actions, notes, self.retried, at);
        };
        self.reject(game, &actions, &objection, Source::Local);
        if !self.retried {
            self.retried = true;
            return self.ask_tactician(game, Some(&objection));
        }
        let cut = objection.at.min(actions.len());
        self.continues = false;
        let notes = notes.into_iter().filter(|(i, _)| *i < cut).map(|(_, text)| text).collect();
        self.judge(game, actions[..cut].to_vec(), notes, true, at)
    }

    /// Ask the judge about a batch that does more than talk.
    fn judge(&mut self, game: &Game, actions: Vec<Action>, notes: Vec<String>, last: bool, at: i64) -> Result<Step> {
        if actions.iter().all(is_talk) {
            return self.finish(game, actions, at);
        }
        let input = input::judge(game, self.seat, &actions, &self.reason, &notes)?;
        let request = Request::new(Role::Judge, input);
        self.stage = Stage::Judge { actions, last, request: request.clone() };
        Ok(self.ask(request))
    }

    /// Log an objection. The play reads as the opponent would have seen
    /// it, so a ruling never names a card they couldn't.
    fn reject(&mut self, game: &Game, actions: &[Action], objection: &Objection, source: Source) {
        let at = objection.at;
        let mut play = None;
        if let Some(action) = actions.get(at) {
            let mut trial = game.clone();
            let entries = actions[..=at].iter().map(|a| Entry::new(self.seat, Source::Local, a.clone(), 0)).collect();
            if trial.record_all(entries).is_ok() {
                let lines = narrate(&trial, Some(Game::opponent(self.seat)), &input::plain).unwrap_or_default();
                play = lines.last().map(|l| l.text.clone());
            }
            play = play.or_else(|| Some(format!("a \"{}\" action.", kind(&serde_json::to_value(action).ok()))));
        }
        let play = play.unwrap_or_else(|| format!("a \"{}\" action.", kind(&self.raw.get(at).cloned())));
        let rule = clip(&format!("Rejected: {play} {}", objection.public), parse::RULING, MAX_TEXT);
        self.rejected.push(Rejected { source, rule, fix: objection.fix.clone() });
    }

    /// Record the batch: it hands over (`pass` added when missing) unless
    /// it ends with `continue`, may, and changes something to look at.
    fn finish(&mut self, game: &Game, mut actions: Vec<Action>, at: i64) -> Result<Step> {
        let open = !actions.last().is_some_and(hands_over);
        let holds = open && self.continues && self.may_continue && changes(game, self.seat, &actions)?;
        if open && !holds {
            actions.push(Action::Pass);
        }
        let source = Source::Llm(self.model.clone());
        let mut entries: Vec<Entry> =
            actions.into_iter().map(|action| Entry::new(self.seat, source.clone(), action, at)).collect();
        // On its first move, not on talk before it: talk survives a
        // takeback of the batch, and the counts above skip it. A batch
        // that keeps the table changed it, so it has a move; one that
        // hands over ends with one.
        let first = entries.iter().position(|e| !e.action.is_talk()).unwrap_or(0);
        let reason = std::mem::take(&mut self.reason);
        entries[first].reason = if reason.is_empty() || reason == ROUTINE { NO_REASON.into() } else { reason };
        entries[first].strategy = std::mem::take(&mut self.plan);
        for r in self.rejected.drain(..) {
            let ruling = Action::Ruling { on: self.len, legal: false, rule: r.rule, fix: r.fix, private: true };
            entries.push(Entry::new(self.seat, r.source, ruling, at));
        }
        // The caller's record_all must not fail: try it here first.
        game.clone().record_all(entries.clone()).context("The AI opponent's move doesn't fit the table.")?;
        self.stage = Stage::Done;
        Ok(Step::Done(Outcome { entries, requests: self.requests, handed_over: !holds }))
    }
}

fn kind(value: &Option<Value>) -> String {
    let kind = value.as_ref().and_then(|v| v.get("do")).and_then(Value::as_str).unwrap_or("unknown");
    clip(kind, 40, 160)
}
