//! The LLM opponent and helpers, as pure state machines: no I/O, no
//! async. Each AI request is one stateless call the caller makes with
//! whatever transport it has (the app's is `game_llm.rs`): send
//! [`Request::instructions`] as the system prompt and [`Request::input`]
//! (JSON) as the message, then hand back the reply text.
//!
//! # A bot's move ("hand-off")
//!
//! A move is one or more batches, each a [`Turn`]: while a bot seat
//! holds the table's priority marker ([`State::priority`]) and the game
//! is on, begin another.
//!
//! ```ignore
//! while state.priority == seat && state.loser.is_none() {
//!     let (mut turn, mut step) = bot::Turn::begin(&game, seat, &model)?;
//!     loop {
//!         match step {
//!             bot::Step::Ask(request) => {
//!                 let reply = transport(&model, request).await?; // one CLI call
//!                 step = turn.answer(&game, &reply, now_ms())?;
//!             }
//!             bot::Step::Done(outcome) => {
//!                 // Never fails for an unchanged game.
//!                 state = game.record_all(outcome.entries)?;
//!                 break; // outcome.handed_over: false = the bot goes on
//!             }
//!         }
//!     }
//! }
//! ```
//!
//! `game` must not change between `begin` and `Done` (`answer` refuses a
//! moved table; start again). An `Err` from either call ends the batch
//! with nothing recorded: show it and let the player retry, take over or
//! switch to the scripted opponent.
//!
//! A batch that keeps the table ([`Outcome::handed_over`] is `false`) is
//! either the start of the bot's turn or one the tactician ended with
//! `continue` to see what it drew, looked at, rolled or revealed. Both
//! are bounded, so the loop ends: the start of a turn comes once a turn,
//! and the bot plays at most [`MAX_BATCHES`] tactician batches in a row
//! (counted from the log since the table came to it) before one hands
//! over. A batch that ends with `continue` but changes nothing to look at
//! hands over too.
//!
//! At the start of its turn, while it hasn't moved, untapped or drawn,
//! the bot's batch asks nothing: [`Turn::begin`] returns at once a
//! [`Step::Done`] that untaps everything and draws a card (not on the
//! first turn of the seat that started). Its next batch sees that card
//! with its ID. Otherwise a batch runs these roles, each one request:
//!
//! 1. **Strategist**, at the bot's first batch in a turn (the start of
//!    its turn aside): updates its plan (≤ 600 characters), kept in the
//!    batch's first [`Entry::strategy`] ([`Game::strategy`] reads the
//!    latest). A reply that can't be read keeps the old plan.
//! 2. **Tactician**: a batch of table actions and a one-line reason (the
//!    first entry's [`Entry::reason`]), ending with a hand-over: `pass`,
//!    `turn` or `concede` (`pass` is added when missing), or with
//!    `continue` to play on after seeing the result.
//! 3. **Screening**, free and local: unknown or forbidden actions
//!    (`take_back`, `ruling`, `advice`, acting for the other seat, naming
//!    a card it can't see, over 40 actions), what the table can't carry
//!    out and [`rules`] hints at [`Level::Wrong`](rules::Level::Wrong)
//!    are objections without a judge.
//! 4. **Judge**, unless the batch only talks or hands over (`say`,
//!    `pass`, `turn`, `phase`, `concede`): rules on it from the acting
//!    seat's view only, with [`Level::Check`](rules::Level::Check) hints
//!    as notes.
//!
//! On an objection the tactician retries once. A second rejection records
//! the actions before the first illegal one, then `pass`. Every objection
//! is logged after the batch as a private [`Action::Ruling`] (not legal)
//! on the batch's first entry, with the rejected play as the opponent
//! would have seen it: while the game is on only the bot's seat reads it
//! (its next prompts do); the other seat and watchers read "Bo
//! reconsiders a play.", and everyone reads it once the game is over.
//! A ruling asked for with [`judge_reply`] is public. A tactician reply
//! that can't be read counts as its objection (one retry, then an
//! error); a judge reply that can't be read is asked once more, then an
//! error.
//!
//! # On request
//!
//! Each is one request and one reply, recorded by the caller:
//! [`judge_request`]/[`judge_reply`] (a ruling on one recorded entry, from
//! its actor's view at that moment: for a human's play, off by default),
//! [`coach_request`]/[`coach_reply`] ("what would you do here?", an
//! [`Action::Advice`] entry) and [`review_request`]/[`review_reply`] (a
//! post-game [`Review`] for [`Game::reviews`]). [`cost_note`] is the
//! notice to show before a game with a bot starts.
//!
//! Inputs hold only what the seat may know ([`View`], its narration of
//! the log, the gameplay fields of the cards it can see and the set's
//! keywords they mention); every reply string is bounded and no reply
//! text can panic.
use super::*;
use anyhow::Context;
use serde_json::Value;
use std::time::Duration;

mod input;
mod parse;
pub mod prompts;
mod turn;

pub use parse::MAX_ACTIONS;
pub use turn::Turn;

/// The most tactician batches a bot plays in a row before one hands over,
/// counted from the log since the table last came to it; the start of
/// its turn, which asks nothing, isn't one. Only the last can't end with
/// `continue`.
pub const MAX_BATCHES: usize = 3;
/// The most requests one batch ([`Turn`]) can cost: a plan, a proposal
/// and its judge, a judge asked again, a retry and its judge.
pub const MAX_BATCH_REQUESTS: usize = 6;
/// The most requests one bot move ("hand-off": from getting the table to
/// handing it back) can cost: [`MAX_BATCHES`] batches, the plan in only
/// the first.
pub const MAX_REQUESTS: usize = MAX_BATCH_REQUESTS + (MAX_BATCHES - 1) * (MAX_BATCH_REQUESTS - 1);
/// What a bot move usually costs: a proposal and its judge (plus a plan
/// at its first move in a turn; a move that only passes costs one, and
/// each batch it plays on with `continue` about two more).
pub const TYPICAL_REQUESTS: usize = 2;

/// The notice to show before a game with an AI opponent starts.
pub fn cost_note() -> &'static str {
    "Each move of the AI opponent is a few requests to your AI provider: usually 2 (its play and a judge checking it), 1 more at its first move in a turn (a plan update) and 1 when it only passes. Untapping and drawing at the start of its turn costs nothing. When it stops to see what it drew or looked at before playing on, that costs about 2 more, up to 3 plays in a row, so one move costs at most 16 requests; a turn of its own is usually about 5. Asking the coach, asking the judge about your own play and the review after the game are 1 request each."
}

/// The game's AI roles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    Strategist,
    Tactician,
    Judge,
    Coach,
    Reviewer,
}

impl Role {
    pub const ALL: [Role; 5] = [Role::Strategist, Role::Tactician, Role::Judge, Role::Coach, Role::Reviewer];

    /// The fixed instructions, sent as the system prompt.
    pub fn instructions(self) -> &'static str {
        match self {
            Self::Strategist => prompts::STRATEGIST,
            Self::Tactician => prompts::TACTICIAN,
            Self::Judge => prompts::JUDGE,
            Self::Coach => prompts::COACH,
            Self::Reviewer => prompts::REVIEWER,
        }
    }

    /// The id of its entry in Help ▸ AI Prompts.
    pub fn prompt_id(self) -> &'static str {
        match self {
            Self::Strategist => "game-strategist",
            Self::Tactician => "game-tactician",
            Self::Judge => "game-judge",
            Self::Coach => "game-coach",
            Self::Reviewer => "game-review",
        }
    }

    /// For a status line: "The judge is thinking…".
    pub fn label(self) -> &'static str {
        match self {
            Self::Strategist => "strategist",
            Self::Tactician => "tactician",
            Self::Judge => "judge",
            Self::Coach => "coach",
            Self::Reviewer => "reviewer",
        }
    }

    pub fn timeout(self) -> Duration {
        Duration::from_secs(match self {
            Self::Strategist => 90,
            Self::Tactician => 150,
            Self::Judge => 120,
            Self::Coach => 120,
            Self::Reviewer => 300,
        })
    }
}

/// One stateless AI call: `instructions` as the system prompt, `input`
/// (JSON) as the message, within `timeout`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub role: Role,
    pub instructions: &'static str,
    pub input: String,
    pub timeout: Duration,
}

impl Request {
    fn new(role: Role, input: Value) -> Self {
        Self { role, instructions: role.instructions(), input: input.to_string(), timeout: role.timeout() }
    }
}

#[derive(Debug)]
pub enum Step {
    /// Send this and pass the reply to [`Turn::answer`].
    Ask(Request),
    Done(Outcome),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    /// The bot's batch, then its rulings. `game.record_all(entries)`
    /// succeeds on the game the batch began with.
    pub entries: Vec<Entry>,
    /// How many requests the batch took: none for the start of its turn.
    pub requests: usize,
    /// The batch ends with `pass`, `turn` or `concede`. `false`: the bot
    /// still holds the table (the start of its turn, or a batch that
    /// ended with `continue`), so begin another [`Turn`].
    pub handed_over: bool,
}

/// Rule on the action at log `index` (a human's, on request), from its
/// actor's view just before it.
pub fn judge_request(game: &Game, index: usize) -> Result<Request> {
    let e = game.log.get(index).context("No such action.")?;
    ensure!(index >= game.setup_len(), "The opening shuffles and hands need no ruling.");
    ensure!(!e.action.is_talk(), "There is nothing to rule on in talk.");
    let mut before = game.clone();
    before.log.truncate(index);
    let notes: Vec<String> =
        rules::check(&before, e.seat, std::slice::from_ref(&e.action)).into_iter().map(|h| h.text).collect();
    Ok(Request::new(Role::Judge, input::judge_one(game, index, &notes)?))
}

/// The judge's reply as a ruling on log `index`, by its actor's seat.
pub fn judge_reply(game: &Game, index: usize, model: &str, reply: &str, at: i64) -> Result<Entry> {
    let e = game.log.get(index).context("No such action.")?;
    let v = parse::verdict(reply, 1).context("The judge's reply couldn't be read.")?;
    let ruling = Action::Ruling { on: index, legal: v.legal, rule: v.rule, fix: v.fix, private: false };
    Ok(Entry::new(e.seat, Source::Llm(model.to_owned()), ruling, at))
}

/// "What would you do here?" for `seat`, from its view now.
pub fn coach_request(game: &Game, seat: usize) -> Result<Request> {
    ensure!(seat < SEATS, "No such seat.");
    Ok(Request::new(Role::Coach, input::coach(game, seat)?))
}

/// The coach's reply as advice to `seat`.
pub fn coach_reply(game: &Game, seat: usize, model: &str, reply: &str, at: i64) -> Result<Entry> {
    ensure!(seat < SEATS && game.players.len() == SEATS, "No such seat.");
    let text =
        parse::field(reply, "advice", parse::ADVICE, 2 * MAX_TEXT).context("The coach's reply couldn't be read.")?;
    Ok(Entry::new(seat, Source::Llm(model.to_owned()), Action::Advice { text }, at))
}

/// A look back at the whole game, every hidden card included.
pub fn review_request(game: &Game) -> Result<Request> {
    Ok(Request::new(Role::Reviewer, input::review(game)?))
}

/// The reviewer's reply as a review for [`Game::reviews`].
pub fn review_reply(model: &str, reply: &str, at: i64) -> Result<Review> {
    let text = parse::review(reply).context("The review couldn't be read.")?;
    Ok(Review { source: Source::Llm(model.to_owned()), at, text, ..Review::default() })
}

#[cfg(test)]
mod tests;
