//! The judge, the coach and the reviewer: one request each, only when a
//! person asks (or turned on the judge's comments), one at a time in the
//! order asked. Their answers are ordinary entries (a public ruling,
//! advice private to its seat) or a review on the game, saved through
//! the table's save paths. Nothing here waits on them or is refused by
//! them.
use super::*;
use card::game::bot::{self, Role};
use std::collections::VecDeque;
use std::time::Instant;

/// One request someone asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ask {
    /// A ruling on the log entry; `true`: one of the judge's comments;
    /// the seat that asked, whose view the judge gets (the viewer when
    /// asked: the table may turn before the reply).
    Judge(usize, bool, usize),
    /// "What would you do?" for the seat.
    Coach(usize),
    Review,
}

impl Ask {
    fn role(self) -> Role {
        match self {
            Self::Judge(..) => Role::Judge,
            Self::Coach(_) => Role::Coach,
            Self::Review => Role::Reviewer,
        }
    }
}

#[derive(Default)]
pub(crate) struct Assist {
    pub queue: VecDeque<Ask>,
    /// The request in flight, and since when.
    pub asking: Option<(Ask, Instant)>,
    job: Option<Task<()>>,
    /// The game the requests are about changed: drop their replies.
    epoch: u64,
}

impl Assist {
    /// Forget every request of the game that was open.
    pub(crate) fn drop_all(&mut self) {
        self.queue.clear();
        self.asking = None;
        self.job = None;
        self.epoch += 1;
    }

    pub(crate) fn waiting(&self, ask: Ask) -> bool {
        self.asking.is_some_and(|(a, _)| a == ask) || self.queue.contains(&ask)
    }
}

/// Whether the judge comments on this entry of a person's by itself: a
/// play that puts a card on the stack or the battlefield, attacks or
/// blocks, that the free local hints said nothing about.
pub(crate) fn worth_a_comment(entry: &Entry, hinted: bool) -> bool {
    let play = match &entry.action {
        Action::Move { to, .. } => matches!(to, Zone::Stack | Zone::Battlefield),
        Action::Attack { .. } | Action::Block { .. } => true,
        _ => false,
    };
    entry.source == Source::Human && play && !hinted
}

impl GameView {
    /// The model the judge, coach and reviewer use: the game's LLM seat's,
    /// else the one connected now. `None`: no AI is connected.
    pub(crate) fn assistant_model(&self) -> Option<String> {
        self.ai.transport.model()?;
        self.llm_seat().map(|(_, model)| model).or_else(|| self.ai.transport.model())
    }

    pub(super) fn count_request(&mut self) {
        self.prefs.requests += 1;
        self.save_prefs();
    }

    /// Queue a request and start it if none is in flight.
    pub(crate) fn ask_for(&mut self, ask: Ask, cx: &mut Context<Self>) -> Result<()> {
        ensure!(self.game.is_some(), "Open a game first.");
        ensure!(!self.closed(), "This game is closed: reopen it to play on.");
        ensure!(ask != Ask::Review || self.state.loser.is_some(), "A game is reviewed once it is over.");
        ensure!(self.assistant_model().is_some(), "Connect an AI to use the judge, the coach or the review.");
        if !self.assist.waiting(ask) {
            self.assist.queue.push_back(ask);
        }
        self.next_ask(cx);
        Ok(())
    }

    /// Ask the judge about log entry `index` (a person's play, usually).
    pub(crate) fn ask_judge(&mut self, index: usize, cx: &mut Context<Self>) -> Result<()> {
        let game = self.game.as_ref().context("Open a game first.")?;
        ensure!(index >= game.setup_len(), "The opening shuffles and hands need no ruling.");
        ensure!(game.log.get(index).is_some_and(|e| !e.action.is_talk()), "There is nothing to rule on in talk.");
        self.ask_for(Ask::Judge(index, false, self.viewer), cx)
    }

    /// Turn the judge's comments on or off, remembered for the game. Off
    /// drops the comments still queued: nothing more is sent for them.
    pub(crate) fn set_judge_comments(&mut self, on: bool) {
        self.prefs.judge = on;
        if !on {
            let queued = self.assist.queue.len();
            self.assist.queue.retain(|ask| !matches!(ask, Ask::Judge(_, true, _)));
            self.prefs.comments -= (queued - self.assist.queue.len()).min(self.prefs.comments);
        }
        self.save_prefs();
    }

    /// The judge's comments on the entries from `from` on, if they're on.
    pub(super) fn comment_on(&mut self, from: usize, cx: &mut Context<Self>) {
        if !self.prefs.judge || self.assistant_model().is_none() {
            return;
        }
        let Some(game) = &self.game else { return };
        let picked: Vec<usize> = (from.max(game.setup_len())..game.log.len())
            .filter(|&i| worth_a_comment(&game.log[i], self.hint_map.contains_key(&i)))
            .collect();
        for index in picked {
            self.prefs.comments += 1;
            self.assist.queue.push_back(Ask::Judge(index, true, self.viewer));
        }
        self.next_ask(cx);
    }

    /// Send the next queued request.
    fn next_ask(&mut self, cx: &mut Context<Self>) {
        if self.assist.asking.is_some() {
            return;
        }
        let Some(ask) = self.assist.queue.pop_front() else { return };
        let (Some(game), Some(model)) = (self.game.clone(), self.assistant_model()) else {
            self.assist.queue.clear();
            return;
        };
        // A play taken back since it was asked about: nothing to rule on.
        if let Ask::Judge(index, comment, _) = ask
            && !game::live(&game.log).get(index).copied().unwrap_or(false)
        {
            if comment {
                self.prefs.comments = self.prefs.comments.saturating_sub(1);
            }
            return self.next_ask(cx);
        }
        let request = match ask {
            Ask::Judge(index, _, asker) => bot::judge_request_as(&game, index, asker),
            Ask::Coach(seat) => bot::coach_request(&game, seat),
            Ask::Review => bot::review_request(&game),
        };
        let request = match request {
            Ok(request) => request,
            Err(e) => {
                self.error = Some(format!("{e:#}"));
                return self.next_ask(cx);
            }
        };
        self.count_request();
        self.assist.asking = Some((ask, Instant::now()));
        self.tick(cx);
        let future = self.ai.transport.ask(&model, request);
        let epoch = self.assist.epoch;
        self.assist.job = Some(cx.spawn(async move |this, cx| {
            let reply = cx.background_spawn(future).await;
            this.update(cx, |v, cx| {
                if v.assist.epoch != epoch {
                    return;
                }
                v.assist.asking = None;
                v.assist.job = None;
                let result = reply.and_then(|text| v.take_answer(ask, &model, &text, cx));
                // A game deleted meanwhile says so on its table instead.
                if let Err(e) = result
                    && !v.gone
                {
                    v.error = Some(format!("The {} couldn’t answer: {e:#}", ask.role().label()));
                }
                v.next_ask(cx);
                cx.notify();
            })
            .ok();
        }));
    }

    /// Record an answer: a ruling, advice or a review.
    fn take_answer(&mut self, ask: Ask, model: &str, text: &str, cx: &mut Context<Self>) -> Result<()> {
        let game = self.game.as_ref().context("The game was closed.")?;
        let at = now_ms();
        match ask {
            Ask::Judge(index, _, asker) => {
                let entry = bot::judge_reply_as(game, index, asker, model, text, at)?;
                self.commit(vec![entry], cx)
            }
            Ask::Coach(seat) => {
                let entry = bot::coach_reply(game, seat, model, text, at)?;
                self.commit(vec![entry], cx)
            }
            Ask::Review => {
                let review = bot::review_reply(model, text, at)?;
                self.add_review(review, cx)?;
                self.review_open = true;
                Ok(())
            }
        }
    }

    /// What the judge, coach or reviewer is doing, for the status line.
    pub(crate) fn assist_status(&self) -> Option<String> {
        let (ask, since) = self.assist.asking?;
        let what = match ask {
            Ask::Judge(index, ..) => format!("The judge is looking at #{}", index + 1),
            Ask::Coach(_) => "The coach is thinking".to_owned(),
            Ask::Review => "The reviewer is reading the game".to_owned(),
        };
        let queued = match self.assist.queue.len() {
            0 => String::new(),
            n => format!(" · {n} more asked"),
        };
        Some(format!("{what} · {} s{queued}", since.elapsed().as_secs()))
    }
}
