//! A table is a frozen deal plus a log. Copy IDs index the deal's copies;
//! seats, rounds and picks are zero-based. Seat zero is always the human.
use crate::Card;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const SEATS: usize = 8;
pub type Id = usize;

const ROUNDS: usize = 3;
const SEALED_PACKS: usize = 6;
const MAX_PACK_SIZE: usize = 100;
const ARENA_STEPS: usize = 45;
const ARENA_CHOICES: usize = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Format {
    #[default]
    Booster,
    Sealed,
    Arena,
}

impl Format {
    pub fn label(self) -> &'static str {
        match self {
            Self::Booster => "Booster",
            Self::Sealed => "Sealed",
            Self::Arena => "Arena",
        }
    }

    fn packs_per_seat(self) -> usize {
        match self {
            Self::Booster => ROUNDS,
            Self::Sealed => SEALED_PACKS,
            Self::Arena => ARENA_STEPS,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Deal {
    pub name: String,
    pub seed: u64,
    #[serde(default)]
    pub format: Format,
    /// Arena's sampling source and number of eligible stems with matching revisions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arena_filter: Option<ranking::Filter>,
    #[serde(default)]
    pub arena_ranked: usize,
    /// Old Arena logs froze the offers but not the evidence behind them.
    /// Never backfill that evidence from newer drafts on resume or replay.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arena_sampling: Option<supply::ArenaSampling>,
    pub runs: BTreeMap<String, String>,
    /// Set-relative card stem to frozen card.
    pub cards: BTreeMap<String, Card>,
    /// The set's own basic lands of the kinds none was dealt of, by stem as
    /// `cards`: what an added basic is ([`Self::basic`]). Nothing for a deal
    /// from before them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub basics: BTreeMap<String, Card>,
    /// Old deals discarded every translation. Distinguish those from a
    /// new deal of cards that had no translation when drafted.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub translations_frozen: bool,
    /// Card stem for every dealt copy, including unchosen Arena alternatives.
    pub copies: Vec<String>,
    /// Round (Arena: step) first, then seat. Each copy belongs to one pack.
    pub packs: Vec<Vec<Id>>,
    pub leftovers: usize,
    pub keywords: BTreeMap<String, String>,
    /// The set's history commit the deal was dealt from: its cards are
    /// drawn as of it ([`crate::frozen`]). Older deals, and a set whose
    /// history couldn't record one, have none: drawn from the live set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// Files the cards are drawn from that changed when the deal was
    /// pinned but another app had the set open, so they weren't recorded
    /// in `commit`: followed live ([`crate::frozen::Pin::live`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub live: Vec<String>,
    /// Fields a newer version wrote that this one doesn't know, written
    /// back as they were ([`crate::game::Extra`]).
    #[serde(flatten)]
    pub extra: crate::game::Extra,
}

impl Deal {
    pub fn card(&self, id: Id) -> &Card {
        &self.cards[&self.copies[id]]
    }
    pub fn size(&self) -> usize {
        self.packs.first().map_or(0, Vec::len)
    }
    /// The seats dealt: a Booster draft deals all eight (the bots you pass
    /// packs to); a Sealed or Arena event deals only yours, as there are no
    /// opponents while you build. Events from before that dealt eight seats
    /// for those too, and still read as dealt.
    pub fn seats(&self) -> usize {
        match self.format {
            Format::Sealed | Format::Arena if self.packs.len() == self.format.packs_per_seat() => 1,
            _ => SEATS,
        }
    }
    /// This deal with only your seat's packs (or offers), for a new event
    /// with the same cards: a Sealed or Arena event dealt for eight seats
    /// before those were solo replays as solo. A deal that is already solo,
    /// and a Booster draft, stay as they are.
    pub fn only_your_seat(&self) -> Deal {
        let seats = self.seats();
        if self.format == Format::Booster || seats == 1 {
            return self.clone();
        }
        let mut deal = Deal { copies: Vec::new(), packs: Vec::new(), ..self.clone() };
        for pack in self.packs.iter().step_by(seats) {
            let start = deal.copies.len();
            deal.copies.extend(pack.iter().map(|&id| self.copies[id].clone()));
            deal.packs.push((start..deal.copies.len()).collect());
        }
        deal
    }
    pub fn picks_per_seat(&self) -> usize {
        match self.format {
            Format::Booster => ROUNDS * self.size(),
            Format::Sealed => 0,
            Format::Arena => ARENA_STEPS,
        }
    }
    /// Each seat's picks that offer one card, which a bot takes without
    /// asking: the last card of each booster pack. An Arena offer always
    /// holds three cards, and Sealed has no picks.
    pub fn forced_picks_per_seat(&self) -> usize {
        match self.format {
            Format::Booster if self.size() > 0 => ROUNDS,
            _ => 0,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Source {
    #[default]
    Human,
    Llm(String),
    Local,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pick {
    pub seat: usize,
    pub round: usize,
    pub number: usize,
    pub pack: usize,
    pub offered: Vec<Id>,
    pub chosen: Id,
    pub source: Source,
    pub reason: String,
    pub strategy: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Build {
    pub seat: usize,
    pub source: Source,
    pub main: Vec<Id>,
    /// Additional ordinary basics in WUBRG order. Sideboard = pool minus main.
    pub basics: [usize; 5],
    /// Ordinary basics added to the sideboard: kept there, never dealt
    /// into a game. Not written when there are none, as in every build
    /// from before a sideboard could hold them.
    #[serde(default, skip_serializing_if = "no_basics")]
    pub side_basics: [usize; 5],
    pub assessment: String,
    pub strategy_review: String,
}

fn no_basics(basics: &[usize; 5]) -> bool {
    *basics == [0; 5]
}

impl Build {
    /// The basics added to the main deck, or to the sideboard.
    pub fn basics_in(&self, main: bool) -> [usize; 5] {
        if main { self.basics } else { self.side_basics }
    }

    /// `delta` more (or fewer) added basics of kind `index`, from none to
    /// [`deck::MAX_BASICS`].
    pub fn add_basics(&mut self, main: bool, index: usize, delta: i32) {
        let basics = if main { &mut self.basics } else { &mut self.side_basics };
        basics[index] = basics[index].saturating_add_signed(delta as isize).min(deck::MAX_BASICS);
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Draft {
    pub id: String,
    pub deal: Deal,
    pub picks: Vec<Pick>,
    pub builds: Vec<Build>,
    pub working: Build,
    /// The LLM bots' model as people read it ("Codex · gpt-6.3-astra"),
    /// in every pick's and build's [`Source::Llm`]; "Local" for local bots.
    pub model: String,
    /// The model chosen at setup, as the app's agent names it
    /// (`codex:gpt-6.3-astra`): the bots ask it until the draft ends,
    /// whatever the default is meanwhile. Older drafts have none: they
    /// resume while the default model still has the label `model`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_key: Option<String>,
    /// The thinking level (reasoning effort, "high") picked at setup for
    /// the LLM bots; none: the agent's usual effort, as before there was a
    /// choice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// The speed picked at setup ("fast", "ultrafast"); none: Standard,
    /// with no speed flag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<String>,
    pub local: bool,
    pub revealed: bool,
    pub watched: Vec<Id>,
    pub guide: Vec<String>,
    pub excluded: bool,
    /// Closed before it was finished: no bot work, no Same packs,
    /// no decks for games, nothing counted, until it is reopened. A
    /// finished draft (all picked, your build saved) is never closed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
    /// Where the deck builder draws each card ([`layout`]). Older files
    /// have none, and older versions of the app ignore it.
    #[serde(default, skip_serializing_if = "Layout::is_empty", deserialize_with = "layout::lenient")]
    pub layout: Layout,
    /// Fields a newer version wrote that this one doesn't know, written
    /// back as they were ([`crate::game::Extra`]).
    #[serde(flatten)]
    pub extra: crate::game::Extra,
}

impl Draft {
    pub fn pool(&self, seat: usize) -> Vec<Id> {
        let seats = self.seats();
        if seat >= seats {
            return Vec::new();
        }
        if self.deal.format == Format::Sealed {
            return self.deal.packs.iter().skip(seat).step_by(seats).flatten().copied().collect();
        }
        self.picks.iter().filter(|p| p.seat == seat).map(|p| p.chosen).collect()
    }
    pub fn complete(&self) -> bool {
        !self.deal.copies.is_empty()
            && match self.deal.format {
                Format::Booster => self.picks.len() == self.deal.copies.len(),
                Format::Sealed => self.picks.is_empty() && self.deal.packs.len() == self.seats() * SEALED_PACKS,
                Format::Arena => self.picks.len() == self.seats() * ARENA_STEPS,
            }
    }
    /// The seats dealt ([`Deal::seats`]): 1 for a Sealed or Arena event
    /// without opponents.
    pub fn seats(&self) -> usize {
        self.deal.seats()
    }
    /// Whether there are bots at the table: a Booster draft, or a Sealed
    /// or Arena event dealt for eight seats before those were solo.
    pub fn has_opponents(&self) -> bool {
        self.seats() > 1
    }
    pub fn latest(&self, seat: usize) -> Option<&Build> {
        self.builds.iter().rev().find(|b| b.seat == seat)
    }
    /// Not finished: picks left, or your build not saved yet. Only these
    /// can be closed.
    pub fn unfinished(&self) -> bool {
        !self.complete() || self.latest(0).is_none()
    }
    pub fn strategy(&self, seat: usize) -> &str {
        self.picks.iter().rev().find(|p| p.seat == seat).map_or("", |p| &p.strategy)
    }
}

mod table;
pub use table::{Turn, validate};
pub mod batch;
pub mod deck;
pub mod insights;
pub mod layout;
pub use layout::Layout;
pub mod ranking;
mod seen;
mod signature;
pub mod store;
pub mod supply;
pub mod why;
