//! The LLM opponent at the table. While its seat holds priority and the
//! game is on, it runs [`bot::Turn`] (`card::game::bot`): each
//! [`Step::Ask`] goes through the view's [`Transport`] off the main
//! thread, and the finished batch is recorded one entry at a time, about
//! 350 ms apart, through the table's one save path. A batch that keeps
//! the table ([`Outcome::handed_over`] `false`: the free untap and draw
//! at the start of its turn, or one that ended with `continue`) is
//! followed by the next, at most [`MAX_BATCHES`] in a row: the pipeline
//! bounds them itself, this is the backstop.
//!
//! It never spends a request nobody asked for: a reopened game starts
//! paused, a failure waits for Retry (or the Non-LLM bot) and Pause stops
//! after the reply in flight, keeping the move to go on from there. Bots
//! playing each other stop after [`MAX_MOVES`] moves without a person
//! and wait for Resume. Every seat is driven alike: two LLM seats, each
//! on its own model, pause, fail and resume as one opponent does. A
//! takeback, a person's move that changes the table, leaving the table
//! or closing the game drops the reply in flight (the epoch); talk (chat,
//! the judge, the coach) doesn't. A move dropped for any reason but Close
//! leaves the bots held ([`Why::Interrupted`]): going on would pay for it
//! again, so that is the person's click.
use super::*;
use crate::game_llm::Transport;
use card::game::bot::{self, Outcome, Request, Role, Step, Turn};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Batches in a row without anyone else acting before the opponent stops,
/// above the pipeline's own bound (its tactician batches and the start
/// of its turn): a bug can never loop requests.
pub(crate) const MAX_BATCHES: usize = bot::MAX_BATCHES + 2;

/// Bot moves (a seat's batches until it hands over), LLM or Non-LLM, since
/// a person last acted or pressed Resume, before every bot waits: what
/// bots playing each other may spend without a click is this many moves,
/// at most [`bot::MAX_REQUESTS`] each.
pub(crate) const MAX_MOVES: usize = 5;

/// Why the bots wait, when it isn't a plain Pause or a reopened game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Why {
    /// They played [`MAX_MOVES`] moves without a person.
    Moves,
    /// An LLM move was dropped (the person acted, left the table, …):
    /// going on would pay for it again.
    Interrupted,
}

/// A move stopped by Pause between two requests.
struct Parked {
    seat: usize,
    turn: Turn,
    request: Request,
    snapshot: Arc<Game>,
}

/// The LLM opponent's state, and the transport every AI request of the
/// table goes through.
pub(crate) struct Ai {
    pub transport: Rc<dyn Transport>,
    /// Don't start requests: a reopened game, or Pause.
    pub held: bool,
    /// Pause was pressed with a request in flight.
    pub pausing: bool,
    parked: Option<Parked>,
    /// What the opponent waits for, and since when.
    pub thinking: Option<(Role, Instant)>,
    /// Why it stopped; Retry or the Non-LLM bot go on.
    pub failure: Option<String>,
    /// The table's turn number and the requests sent in it.
    pub turn_requests: (usize, usize),
    /// The seat whose batches ran in a row in its move, and how many.
    batches: (usize, usize),
    /// Bot moves since a person acted or pressed Resume.
    pub moves: usize,
    /// Why they wait, said in the strip.
    pub why: Option<Why>,
    /// An LLM move is under way: its requests are spent or in flight.
    pub live: bool,
    ticker: Option<Task<()>>,
}

impl Ai {
    pub(crate) fn new(transport: Rc<dyn Transport>) -> Self {
        Self {
            transport,
            held: false,
            pausing: false,
            parked: None,
            thinking: None,
            failure: None,
            turn_requests: (0, 0),
            batches: (0, 0),
            moves: 0,
            why: None,
            live: false,
            ticker: None,
        }
    }

    /// A game opened: nothing in flight, nothing counted this turn.
    pub(crate) fn reset(&mut self, held: bool) {
        self.held = held;
        self.pausing = false;
        self.parked = None;
        self.thinking = None;
        self.failure = None;
        self.turn_requests = (0, 0);
        self.batches = (0, 0);
        self.moves = 0;
        self.why = None;
        self.live = false;
    }

    /// An LLM move was under way and is dropped: hold the bots, so the
    /// person decides whether to pay for it again.
    pub(crate) fn interrupt(&mut self) {
        if std::mem::take(&mut self.live) {
            self.held = true;
            self.why = Some(Why::Interrupted);
        }
    }

    /// A person acted: the bots' count of moves starts over.
    pub(crate) fn person_acted(&mut self) {
        self.batches = (0, 0);
        self.moves = 0;
    }

    /// A bot handed the table over: one move more.
    pub(crate) fn end_move(&mut self) {
        self.batches = (0, 0);
        self.moves += 1;
    }

    /// Count a batch of `seat`'s; `false` once it has had [`MAX_BATCHES`]
    /// in a row.
    pub(crate) fn note_batch(&mut self, seat: usize) -> bool {
        let count = if self.batches.0 == seat { self.batches.1 } else { 0 };
        if count >= MAX_BATCHES {
            return false;
        }
        self.batches = (seat, count + 1);
        true
    }
}

/// A batch's entries as they are recorded: one at a time, the last
/// action (its hand-over) together with the rulings after it, so a
/// person's move can't come between them.
fn chunks(entries: Vec<Entry>) -> Vec<Vec<Entry>> {
    let rulings = entries.iter().rev().take_while(|e| matches!(e.action, Action::Ruling { .. })).count();
    let cut = entries.len().saturating_sub(rulings + 1);
    let mut out = vec![];
    let mut rest = vec![];
    for (i, entry) in entries.into_iter().enumerate() {
        if i < cut { out.push(vec![entry]) } else { rest.push(entry) }
    }
    if !rest.is_empty() {
        out.push(rest);
    }
    out
}

impl GameView {
    /// The seat to act and its model, while it is an LLM seat and the
    /// game is on: the one Pause, Retry and the failure strip are about.
    pub(crate) fn acting_llm(&self) -> Option<(usize, String)> {
        let game = self.game.as_ref()?;
        let seat = self.state.priority;
        match &game.players.get(seat)?.control {
            Control::Llm(model) if self.state.loser.is_none() => Some((seat, model.clone())),
            _ => None,
        }
    }

    /// Whether the table shows the bots' Pause and Resume: an LLM seat
    /// (requests to stop), or nobody but bots (they wait every few moves).
    pub(crate) fn has_bots(&self) -> bool {
        self.game.as_ref().is_some_and(|g| {
            g.players.iter().any(|p| matches!(p.control, Control::Llm(_)))
                || g.players.iter().all(|p| p.control != Control::Human)
        })
    }

    /// A person plays a seat of the open game.
    pub(crate) fn has_person(&self) -> bool {
        self.game.as_ref().is_some_and(|g| g.players.iter().any(|p| p.control == Control::Human))
    }

    /// The bots have played [`MAX_MOVES`] moves without a person: every
    /// one of them waits for Resume.
    pub(super) fn hold_bots(&mut self) {
        self.ai.held = true;
        self.ai.why = Some(Why::Moves);
    }

    /// The first LLM seat's model: the judge, coach and reviewer use it.
    pub(crate) fn llm_seat(&self) -> Option<(usize, String)> {
        let game = self.game.as_ref()?;
        (0..SEATS).find_map(|seat| match &game.players[seat].control {
            Control::Llm(model) => Some((seat, model.clone())),
            _ => None,
        })
    }

    /// One request went out: count it and show who is thinking.
    pub(super) fn sent(&mut self, role: Role, cx: &mut Context<Self>) {
        let turn = self.state.turn;
        if self.ai.turn_requests.0 != turn {
            self.ai.turn_requests = (turn, 0);
        }
        self.ai.turn_requests.1 += 1;
        self.count_request();
        self.ai.thinking = Some((role, Instant::now()));
        self.tick(cx);
    }

    /// Redraw every second while anyone waits for a reply.
    pub(super) fn tick(&mut self, cx: &mut Context<Self>) {
        if self.ai.ticker.is_some() {
            return;
        }
        self.ai.ticker = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let waiting = this
                    .update(cx, |v, cx| {
                        cx.notify();
                        let waiting = v.ai.thinking.is_some() || v.assist.asking.is_some();
                        if !waiting {
                            v.ai.ticker = None;
                        }
                        waiting
                    })
                    .unwrap_or(false);
                if !waiting {
                    break;
                }
            }
        }));
    }

    /// The opponent stopped: say why and wait for the person.
    pub(super) fn llm_failed(&mut self, why: String) {
        self.busy = false;
        self.job = None;
        self.ai.live = false;
        self.ai.thinking = None;
        self.ai.pausing = false;
        self.ai.failure = Some(why);
    }

    /// Let the LLM seat act if it holds priority: from a parked move if
    /// the table is as it was, else a new [`Turn`]. [`Self::drive`] has
    /// checked that the bots may play.
    pub(super) fn drive_llm(&mut self, seat: usize, model: String, cx: &mut Context<Self>) {
        let Some(game) = self.game.clone() else { return };
        if !self.ai.note_batch(seat) {
            self.ai.failure = Some(format!(
                "The LLM opponent moved {MAX_BATCHES} times in a row without handing over, so it stopped."
            ));
            return;
        }
        let parked = self.ai.parked.take().filter(|p| p.seat == seat && p.snapshot.log == game.log);
        self.busy = true;
        self.ai.live = true;
        self.notice.clear();
        let epoch = self.epoch;
        self.job = Some(cx.spawn(async move |this, cx| {
            let snap_len = parked.as_ref().map_or(game.log.len(), |p| p.snapshot.log.len());
            let outcome = match think(&this, cx, epoch, seat, &model, parked, game).await {
                Ok(Some(outcome)) => outcome,
                Ok(None) => return,
                Err(e) => {
                    this.update(cx, |v, cx| {
                        if epoch == v.epoch {
                            v.llm_failed(format!("{e:#}"));
                            cx.notify();
                        }
                    })
                    .ok();
                    return;
                }
            };
            let handed_over = outcome.handed_over;
            let mut base = None;
            for chunk in chunks(outcome.entries) {
                cx.background_executor().timer(jobs::STEP).await;
                let ok = this.update(cx, |v, cx| {
                    if epoch != v.epoch {
                        return false;
                    }
                    let len = v.game.as_ref().map_or(0, |g| g.log.len());
                    let base = *base.get_or_insert(len);
                    let chunk: Vec<Entry> = chunk
                        .into_iter()
                        .map(|mut e| {
                            // Chat or a ruling may have come in meanwhile:
                            // the batch's rulings name its first entry.
                            if let Action::Ruling { on, .. } = &mut e.action
                                && *on == snap_len
                            {
                                *on = base;
                            }
                            e
                        })
                        .collect();
                    let result = if chunk.iter().all(|e| e.seat == seat) {
                        v.commit(chunk, cx)
                    } else {
                        Err(anyhow!("The LLM opponent answered for the wrong seat."))
                    };
                    // A game deleted meanwhile says so on its table, and
                    // the move goes nowhere: not a failure of the move.
                    if let Err(e) = result
                        && !v.gone
                    {
                        v.llm_failed(format!("The LLM opponent’s move didn’t fit the table: {e:#}"));
                    }
                    cx.notify();
                    v.busy
                });
                if !matches!(ok, Ok(true)) {
                    return;
                }
            }
            this.update(cx, |v, cx| {
                if epoch != v.epoch {
                    return;
                }
                v.busy = false;
                v.job = None;
                v.ai.live = false;
                if handed_over {
                    v.ai.end_move();
                }
                let holds = v.state.priority == seat && v.state.loser.is_none();
                if std::mem::take(&mut v.ai.pausing) {
                    v.ai.held = true;
                } else if handed_over && holds && v.has_person() {
                    // Handed over to itself: wait for the person. With
                    // nobody but bots it plays on, within the cap on moves.
                    v.ai.held = true;
                    v.notice = "The LLM opponent is done. Your move.".into();
                } else {
                    // It plays on (`continue`, or after its untap and
                    // draw), or the other seat is a bot too.
                    v.drive(cx);
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// Pause every bot: an LLM seat's move in flight stops after its reply
    /// (and goes on from there at Resume), a Non-LLM bot after its move.
    pub(crate) fn pause_llm(&mut self) {
        self.ai.held = true;
        if self.busy && self.acting_llm().is_some() {
            self.ai.pausing = true;
        }
    }

    /// Resume (or Retry): the bots go on, from a parked move if the table
    /// is as it left it, with their count of moves started over.
    pub(crate) fn resume_llm(&mut self, cx: &mut Context<Self>) {
        self.ai.held = false;
        self.ai.pausing = false;
        self.ai.failure = None;
        self.ai.why = None;
        self.ai.person_acted();
        self.error = None;
        self.drive(cx);
    }

    /// "Let the Non-LLM bot take this move": the scripted opponent plays
    /// the acting LLM seat's move once, recorded as its own.
    pub(crate) fn local_move(&mut self, cx: &mut Context<Self>) -> Result<()> {
        let (seat, _) = self.acting_llm().context("It isn’t an LLM bot’s move.")?;
        self.stop();
        self.ai.failure = None;
        self.ai.parked = None;
        self.play_local(seat, true, cx);
        Ok(())
    }
}

/// Run one batch's requests. `Ok(None)`: cancelled, or parked by Pause.
async fn think(
    this: &WeakEntity<GameView>,
    cx: &mut AsyncApp,
    epoch: u64,
    seat: usize,
    model: &str,
    parked: Option<Parked>,
    game: Game,
) -> Result<Option<Outcome>> {
    let (mut turn, mut step, snapshot) = match parked {
        Some(p) => (p.turn, Step::Ask(p.request), p.snapshot),
        None => {
            let snapshot = Arc::new(game);
            let (s, m) = (snapshot.clone(), model.to_owned());
            let (turn, step) = cx.background_spawn(async move { Turn::begin(&s, seat, &m) }).await?;
            (turn, step, snapshot)
        }
    };
    loop {
        let request = match step {
            Step::Done(outcome) => return Ok(Some(outcome)),
            Step::Ask(request) => request,
        };
        let sent = this.update(cx, |v, cx| {
            if epoch != v.epoch {
                return None;
            }
            v.sent(request.role, cx);
            cx.notify();
            Some(v.ai.transport.ask(model, request.clone()))
        })?;
        let Some(future) = sent else { return Ok(None) };
        let reply = cx.background_spawn(future).await;
        let pausing = this.update(cx, |v, cx| {
            if epoch != v.epoch {
                return None;
            }
            v.ai.thinking = None;
            cx.notify();
            Some(v.ai.pausing)
        })?;
        let Some(pausing) = pausing else { return Ok(None) };
        let reply = reply?;
        let (s, at) = (snapshot.clone(), now_ms());
        let (back, next) = cx
            .background_spawn(async move {
                let next = turn.answer(&s, &reply, at);
                (turn, next)
            })
            .await;
        turn = back;
        step = next?;
        if let (true, Step::Ask(request)) = (pausing, &step) {
            let request = request.clone();
            this.update(cx, |v, cx| {
                if epoch == v.epoch {
                    v.ai.parked = Some(Parked { seat, turn, request, snapshot });
                    v.ai.pausing = false;
                    v.ai.held = true;
                    v.ai.live = false;
                    v.busy = false;
                    v.job = None;
                    cx.notify();
                }
            })?;
            return Ok(None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // `super::*` brings in gpui's `test` macro; `#[test]` must stay the built-in one.
    use std::prelude::v1::test;

    fn entry(action: Action) -> Entry {
        Entry::new(1, Source::Llm("m".into()), action, 0)
    }

    #[test]
    fn a_batch_is_recorded_one_entry_at_a_time_with_its_rulings_beside_the_hand_over() {
        let ruling = Action::Ruling { on: 9, legal: false, rule: "No.".into(), fix: String::new(), private: true };
        let batch =
            vec![entry(Action::UntapAll), entry(Action::Draw { count: 1 }), entry(Action::Pass), entry(ruling.clone())];
        let lens: Vec<usize> = chunks(batch).iter().map(Vec::len).collect();
        assert_eq!(lens, [1, 1, 2]);
        assert_eq!(chunks(vec![entry(Action::Pass)]).len(), 1);
        assert!(chunks(vec![]).is_empty());
    }
}
