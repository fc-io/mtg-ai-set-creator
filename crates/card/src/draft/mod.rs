//! A table is a frozen deal plus a log. Copy IDs index the deal's copies;
//! seats, rounds and picks are zero-based. Seat zero is always the human.
use crate::Card;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const SEATS: usize = 8;
pub type Id = usize;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Deal {
    pub name: String,
    pub seed: u64,
    pub runs: BTreeMap<String, String>,
    /// Set-relative card stem to frozen card.
    pub cards: BTreeMap<String, Card>,
    /// Old deals discarded every translation. Distinguish those from a
    /// new deal of cards that had no translation when drafted.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub translations_frozen: bool,
    /// Card stem for every physical copy.
    pub copies: Vec<String>,
    /// Round-major, then seat. Each physical copy belongs to exactly one pack.
    pub packs: Vec<Vec<Id>>,
    pub leftovers: usize,
    pub keywords: BTreeMap<String, String>,
}

impl Deal {
    pub fn card(&self, id: Id) -> &Card {
        &self.cards[&self.copies[id]]
    }
    pub fn size(&self) -> usize {
        self.packs.first().map_or(0, Vec::len)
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
    pub assessment: String,
    pub strategy_review: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Draft {
    pub id: String,
    pub deal: Deal,
    pub picks: Vec<Pick>,
    pub builds: Vec<Build>,
    pub working: Build,
    pub model: String,
    pub local: bool,
    pub revealed: bool,
    pub watched: Vec<Id>,
    pub guide: Vec<String>,
    pub excluded: bool,
}

impl Draft {
    pub fn pool(&self, seat: usize) -> Vec<Id> {
        self.picks.iter().filter(|p| p.seat == seat).map(|p| p.chosen).collect()
    }
    pub fn complete(&self) -> bool {
        !self.deal.copies.is_empty() && self.picks.len() == self.deal.copies.len()
    }
    pub fn latest(&self, seat: usize) -> Option<&Build> {
        self.builds.iter().rev().find(|b| b.seat == seat)
    }
    pub fn strategy(&self, seat: usize) -> &str {
        self.picks.iter().rev().find(|p| p.seat == seat).map_or("", |p| &p.strategy)
    }
}

mod table;
pub use table::{Turn, validate};
pub mod deck;
pub mod ranking;
pub mod store;
pub mod supply;
