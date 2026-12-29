//! A game is two frozen decks, a seed and an append-only log. The table
//! is that log replayed ([`State::replay`]). It knows zones and objects,
//! not Magic's rules: nothing a player could do with paper cards is
//! refused. Seats are zero-based. An object ID names one physical card or
//! token for the whole game. The decks' cards come first, seat by seat,
//! each seat's numbered in an order shuffled from the seed, so an ID says
//! nothing about a card's place in its deck list; tokens take the next
//! IDs as they are made. A game ends with a concession, or the players
//! close it without a result ([`Game::closed`]) and may reopen it.
use crate::Card;
use crate::draft::Source;
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub mod bot;
pub mod insights;
pub mod local;
mod rng;
pub mod rules;
pub mod setup;
mod state;
pub mod store;
mod view;

pub use rng::roll;
pub use state::{Object, Side, State, live};
pub use view::{Line, Seen, SideView, View, narrate};

pub const SEATS: usize = 2;
pub type Id = usize;
pub const LIFE: i32 = 20;
pub const HAND: usize = 7;

const MAX_DECK: usize = 250;
const MAX_LOG: usize = 20_000;
pub(crate) const MAX_OBJECTS: usize = 4_000;
pub(crate) const MAX_TEXT: usize = 2_000;
const MAX_NAME: usize = 80;
/// A card stem: every object holds its own copy.
const MAX_STEM: usize = 400;

/// Synthetic stems (added basics, ad hoc tokens) start with this, so they
/// can never be mistaken for a card file of the set.
pub const SYNTHETIC: char = '~';

/// Fields a newer version wrote that this one doesn't know, kept and
/// written back as they were, so sharing a game through an older build
/// doesn't strip them (as [`Card::extra`] does for card files).
pub type Extra = serde_json::Map<String, serde_json::Value>;
/// The most one game, player, entry, review or origin holds of
/// [`Extra`] fields, as compact JSON.
const MAX_EXTRA: usize = 4 * MAX_TEXT;
/// The longest key a library's deck goes by, its folders included.
const MAX_DECK_KEY: usize = crate::decks::MAX_STEM + 200;

pub(crate) fn extra_fits(extra: &Extra) -> bool {
    extra.is_empty() || serde_json::to_vec(extra).is_ok_and(|json| json.len() <= MAX_EXTRA)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Zone {
    Library,
    Hand,
    Battlefield,
    Graveyard,
    Exile,
    /// Shared by both seats. The last object is the top.
    Stack,
}

impl Zone {
    pub const ALL: [Zone; 6] =
        [Zone::Library, Zone::Hand, Zone::Battlefield, Zone::Graveyard, Zone::Exile, Zone::Stack];

    pub fn label(self) -> &'static str {
        match self {
            Self::Library => "library",
            Self::Hand => "hand",
            Self::Battlefield => "battlefield",
            Self::Graveyard => "graveyard",
            Self::Exile => "exile",
            Self::Stack => "stack",
        }
    }

    /// Face-up cards here are seen by both seats.
    pub fn public(self) -> bool {
        !matches!(self, Self::Library | Self::Hand)
    }
}

/// Every zone list ends with its top (newest) object.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    #[default]
    Top,
    Bottom,
}

/// A marker the players move as they like. Nothing follows from it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    #[default]
    Beginning,
    Main,
    Combat,
    Main2,
    End,
}

impl Phase {
    pub const ALL: [Phase; 5] = [Phase::Beginning, Phase::Main, Phase::Combat, Phase::Main2, Phase::End];

    pub fn label(self) -> &'static str {
        match self {
            Self::Beginning => "Beginning",
            Self::Main => "Main",
            Self::Combat => "Combat",
            Self::Main2 => "Second main",
            Self::End => "End",
        }
    }
}

fn one() -> usize {
    1
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn is_top(p: &Place) -> bool {
    *p == Place::Top
}

/// What a player does at the table. The seat acting is the [`Entry`]'s.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Action {
    /// Randomize your library. Nobody knows its order afterwards.
    Shuffle,
    /// From the top of your library into your hand.
    Draw {
        #[serde(default = "one")]
        count: usize,
    },
    /// Your hand into your library, shuffle, draw seven. Putting cards on
    /// the bottom afterwards is an ordinary move.
    Mulligan,
    /// In order, so the last one ends on top. A library, hand, graveyard
    /// or exile is always the owner's. `controller` matters only on the
    /// battlefield and the stack: left out, an object already there keeps
    /// its controller and anything else becomes yours. A token that leaves
    /// the battlefield for anywhere but the stack is gone.
    Move {
        ids: Vec<Id>,
        to: Zone,
        #[serde(default, skip_serializing_if = "is_top")]
        place: Place,
        #[serde(default, skip_serializing_if = "is_false")]
        face_down: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        controller: Option<usize>,
    },
    Tap {
        ids: Vec<Id>,
    },
    Untap {
        ids: Vec<Id>,
    },
    /// Every permanent you control.
    UntapAll,
    /// Turn an object face down or up, or to another of its sides.
    Face {
        id: Id,
        #[serde(default, skip_serializing_if = "is_false")]
        down: bool,
        #[serde(default)]
        side: usize,
    },
    /// Add `delta` counters of a kind (`+1/+1`, `loyalty`). Never below zero.
    Counter {
        id: Id,
        kind: String,
        delta: i32,
    },
    Life {
        seat: usize,
        delta: i32,
    },
    /// Poison, energy and the like.
    PlayerCounter {
        seat: usize,
        kind: String,
        delta: i32,
    },
    /// Onto your battlefield: copies of a frozen card (`stem`) or of a
    /// card made up here (`card`). Exactly one of the two.
    Token {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stem: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        card: Option<Box<Card>>,
        #[serde(default = "one")]
        count: usize,
    },
    /// An Aura or Equipment onto a permanent; `to` left out detaches it.
    Attach {
        id: Id,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<Id>,
    },
    /// A sticky note on an object: "+3/+3 until end of turn", "red". On
    /// a card in a hand or library only the seats that know the card
    /// read it; anywhere else, face down or not, everyone does.
    Note {
        id: Id,
        text: String,
    },
    /// Show objects to both seats.
    Reveal {
        ids: Vec<Id>,
    },
    /// Look at the top `count` cards of `seat`'s library. Only you see them.
    Look {
        seat: usize,
        count: usize,
    },
    /// A die or (two sides) a coin. See [`roll`].
    Roll {
        sides: u32,
    },
    Attack {
        ids: Vec<Id>,
    },
    Block {
        id: Id,
        attacker: Id,
    },
    Phase {
        phase: Phase,
    },
    /// "Your move": hand over to the other seat without ending the turn.
    Pass,
    /// End the turn. The other seat becomes the active player.
    Turn,
    Say {
        text: String,
    },
    /// Undo every action from log index `to` on. Chat and rulings stay.
    /// The undone entries stay in the log, marked dead. `to` is before
    /// this entry and never in [`Game::setup_len`]; a takeback can't be
    /// taken back.
    TakeBack {
        to: usize,
    },
    Concede,
    /// A coach's answer to the seat that asked. The other seat doesn't
    /// see it during the game. Changes nothing.
    Advice {
        text: String,
    },
    /// A judge's view of the action at log index `on`. Changes nothing.
    Ruling {
        on: usize,
        legal: bool,
        rule: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        fix: String,
        /// About a play the seat proposed but never made (a bot's batch
        /// the judge or a local check turned down; `on` is then the first
        /// entry of the batch it made instead). Describing that play may
        /// tell what the seat holds, so while the game is on only that
        /// seat reads it; the other seat and watchers read that it
        /// reconsidered.
        #[serde(default, skip_serializing_if = "is_false")]
        private: bool,
    },
}

impl Action {
    /// Talk about the game, not a move in it. A takeback leaves these alone.
    pub fn is_talk(&self) -> bool {
        matches!(self, Self::Say { .. } | Self::Advice { .. } | Self::Ruling { .. } | Self::TakeBack { .. })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub seat: usize,
    /// Who decided this: the person, a model, or the table itself (the
    /// opening shuffle and hands, local rules hints).
    pub source: Source,
    /// Milliseconds since the Unix epoch. Replays ignore it.
    pub at: i64,
    pub action: Action,
    /// A bot's explanation. The other seat doesn't see it during the game.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
    /// A bot's updated plan. The latest one is its current plan.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub strategy: String,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Entry {
    pub fn new(seat: usize, source: Source, action: Action, at: i64) -> Self {
        Self { seat, source, at, action, reason: String::new(), strategy: String::new(), extra: Extra::new() }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Control {
    #[default]
    Human,
    /// The model's label, as [`Source::Llm`].
    Llm(String),
    /// The scripted opponent that needs no provider.
    Local,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Player {
    pub name: String,
    pub control: Control,
    /// Card stems, one per physical card, in library order before the
    /// opening shuffle (the last on top). Objects take their IDs in seat
    /// order, each seat's shuffled from [`Game::seed`]: an ID tells
    /// nothing of a card's place here.
    pub deck: Vec<String>,
    /// What a bot should know about this deck before the first turn: the
    /// drafter's assessment and plan.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub brief: String,
    /// The saved deck this seat played, when it was one: for statistics.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_deck: Option<SavedDeck>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// A constructed deck file a seat played (`decks/<stem>.toml` where the
/// game is kept, `crate::play`), as it was called then. A record only:
/// [`Player::deck`] is what was played.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedDeck {
    pub stem: String,
    pub name: String,
}

/// A look back at a finished game: what decided it, and what it showed
/// about the cards.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Review {
    pub source: Source,
    pub at: i64,
    pub text: String,
    #[serde(flatten)]
    pub extra: Extra,
}

/// Where the decks came from, to link a game to its event.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Origin {
    pub draft: String,
    /// The draft seat behind each game seat.
    pub seats: [usize; SEATS],
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Game {
    pub id: String,
    /// Optional display name. Never part of the game's identity or action log.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_name: Option<String>,
    pub seed: u64,
    /// The seat that takes the first turn.
    pub first: usize,
    pub players: Vec<Player>,
    /// Stem to frozen card, for both decks and the tokens they may make.
    pub cards: BTreeMap<String, Card>,
    pub keywords: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
    /// The history commit of the set the game is kept in, when its cards
    /// are that set's (a limited game): they are drawn as of it
    /// ([`crate::frozen`]). Older games have none: drawn live.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// Files of that set followed live, as a deal's
    /// ([`crate::draft::Deal::live`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub live: Vec<String>,
    /// A constructed game's commit of each set its cards come from, by
    /// set code (the `CODE` of `~set/CODE/…` stems, [`crate::frozen::pin_constructed`]).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub set_commits: BTreeMap<String, String>,
    pub log: Vec<Entry>,
    /// Looks back at the game, with every hidden card. Show them through
    /// [`Game::visible_reviews`]: a concession taken back hides them again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reviews: Vec<Review>,
    /// The players stopped this game without a result. Not an entry: it
    /// changes nothing on the table, and the game replays as before. Only
    /// a game no standing concession ended may be closed; a closed game
    /// records nothing until it is reopened. Set and clear it with
    /// [`Game::close`] and [`Game::reopen`].
    #[serde(default, skip_serializing_if = "is_false")]
    pub closed: bool,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Game {
    /// Label for the table or a link to it. Unnamed games show their matchup.
    pub fn display_name(&self) -> String {
        self.custom_name.clone().unwrap_or_else(|| {
            self.players
                .iter()
                .map(|p| p.saved_deck.as_ref().map_or(p.name.as_str(), |d| d.name.as_str()))
                .collect::<Vec<_>>()
                .join(" vs ")
        })
    }

    /// A new table: both libraries shuffled and seven cards each.
    pub fn start(mut game: Game, at: i64) -> Result<Game> {
        ensure!(game.log.is_empty(), "This game has already started.");
        for seat in 0..SEATS {
            game.log.push(Entry::new(seat, Source::Local, Action::Shuffle, at));
        }
        for seat in 0..SEATS {
            let count = game.players.get(seat).map_or(0, |p| p.deck.len()).min(HAND);
            game.log.push(Entry::new(seat, Source::Local, Action::Draw { count }, at));
        }
        validate(&game)?;
        Ok(game)
    }

    /// The opening shuffles and hands. A takeback never reaches below this.
    pub fn setup_len(&self) -> usize {
        2 * SEATS
    }

    pub fn state(&self) -> Result<State> {
        State::replay(self)
    }

    /// Add one entry, or leave the log as it was.
    pub fn record(&mut self, entry: Entry) -> Result<State> {
        self.record_all(vec![entry])
    }

    /// Add a batch, or none of it. Not while the game is closed.
    pub fn record_all(&mut self, entries: Vec<Entry>) -> Result<State> {
        ensure!(!self.closed, "This game is closed: reopen it to play on.");
        let kept = self.log.len();
        ensure!(kept + entries.len() <= MAX_LOG, "This game's log is full.");
        self.log.extend(entries);
        // The same check as `validate`, so what is recorded can be loaded.
        let result = self.log[kept..].iter().try_for_each(entry).and_then(|()| state::Walk::all(self));
        if result.is_err() {
            self.log.truncate(kept);
        }
        result
    }

    /// Stop the game without a result ([`Game::closed`]). Not a game a
    /// standing concession ended, nor one already closed.
    pub fn close(&mut self) -> Result<()> {
        ensure!(!self.closed, "This game is already closed.");
        ensure!(self.state()?.loser.is_none(), "This game is over: a concession ended it.");
        self.closed = true;
        Ok(())
    }

    /// Play on with a closed game: it can then record, and take back,
    /// as before it was closed.
    pub fn reopen(&mut self) -> Result<()> {
        ensure!(self.closed, "This game isn't closed.");
        self.closed = false;
        Ok(())
    }

    pub fn act(&mut self, seat: usize, source: Source, action: Action, at: i64) -> Result<State> {
        self.record(Entry::new(seat, source, action, at))
    }

    /// The reviews anyone may read: all of them once a concession has
    /// ended the game, none while it goes on (they name both hands and
    /// the bots' plans, and a concession can be taken back). `state` is
    /// this game's table, as [`Game::state`] gives it. Show reviews only
    /// through this, to the seats and to watchers alike.
    pub fn visible_reviews(&self, state: &State) -> &[Review] {
        if state.loser.is_some() { &self.reviews } else { &[] }
    }

    /// A bot's current plan: its latest strategy note, else its brief.
    pub fn strategy(&self, seat: usize) -> &str {
        let live = live(&self.log);
        self.log
            .iter()
            .enumerate()
            .rev()
            .find(|(i, e)| live[*i] && e.seat == seat && !e.strategy.is_empty())
            .map(|(_, e)| e.strategy.as_str())
            .or_else(|| self.players.get(seat).map(|p| p.brief.as_str()))
            .unwrap_or_default()
    }

    /// The other seat.
    pub fn opponent(seat: usize) -> usize {
        (seat + 1) % SEATS
    }
}

fn entry(e: &Entry) -> Result<()> {
    ensure!(e.seat < SEATS, "No such seat.");
    if let Source::Llm(model) = &e.source {
        ensure!(!model.trim().is_empty(), "Missing game model.");
    }
    ensure!(e.reason.len() <= MAX_TEXT && e.strategy.len() <= MAX_TEXT, "That explanation is too long.");
    ensure!(extra_fits(&e.extra), "An entry holds too much this version doesn't know.");
    if let Action::Token { card: Some(card), .. } = &e.action {
        // Drawn like any other card, and kept by every table after it.
        ensure!(store::images_inside(card), "A token's image must be inside the set.");
        let size = serde_json::to_vec(card).map_or(usize::MAX, |json| json.len());
        ensure!(size <= 4 * MAX_TEXT, "That token's card is too long.");
    }
    Ok(())
}

/// Check a game from disk or another clone before showing it: sizes,
/// references, authors, and that the whole log replays.
pub fn validate(game: &Game) -> Result<()> {
    ensure!(game.players.len() == SEATS, "A game has two players.");
    ensure!(game.first < SEATS, "No such first player.");
    ensure!(game.cards.keys().all(|stem| (1..=MAX_STEM).contains(&stem.len())), "Invalid card stem.");
    if let Some(origin) = &game.origin {
        let seats = origin.seats.iter().all(|&seat| seat < crate::draft::SEATS);
        ensure!(seats && origin.draft.len() <= 96 && extra_fits(&origin.extra), "Invalid game origin.");
    }
    for p in &game.players {
        ensure!(!p.name.trim().is_empty() && p.name.len() <= MAX_NAME, "Invalid player name.");
        ensure!((1..=MAX_DECK).contains(&p.deck.len()), "A deck needs 1 to {MAX_DECK} cards.");
        ensure!(p.deck.iter().all(|stem| game.cards.contains_key(stem)), "A deck names a card this game lacks.");
        ensure!(p.brief.len() <= 4 * MAX_TEXT, "That deck brief is too long.");
        let saved = p.saved_deck.as_ref().is_none_or(|d| d.stem.len() <= MAX_DECK_KEY && d.name.len() <= MAX_TEXT);
        ensure!(saved, "Invalid saved deck.");
        ensure!(extra_fits(&p.extra), "A player holds too much this version doesn't know.");
        if let Control::Llm(model) = &p.control {
            ensure!(!model.trim().is_empty(), "Missing game model.");
        }
    }
    let review = |r: &Review| r.text.len() <= 8 * MAX_TEXT && extra_fits(&r.extra);
    ensure!(game.reviews.len() <= 100 && game.reviews.iter().all(review), "Invalid reviews.");
    ensure!(extra_fits(&game.extra), "This game holds too much this version doesn't know.");
    ensure!(game.log.len() <= MAX_LOG, "This game's log is too long.");
    game.log.iter().try_for_each(entry)?;
    // Every entry, taken back or not, against the table of its moment:
    // what was never possible can't have been recorded.
    let end = state::Walk::all(game)?;
    ensure!(!game.closed || end.loser.is_none(), "A game a concession ended can't be closed too.");
    Ok(())
}

#[cfg(test)]
mod tests;
