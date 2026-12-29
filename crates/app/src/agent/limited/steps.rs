//! What an answer does to your deck, step by step ([`DeckStep`]): the same
//! steps on your side of the event, to show what they come to, and on the
//! event itself when they are made. They name cards by their copy in your
//! pool, so there is no step that picks a card or touches another seat.

use anyhow::{Result, ensure};
use card::draft::deck;
use card::draft::layout::{Drawn, Slot, Sort};
use card::draft::{Draft, Id};
use serde::{Deserialize, Serialize};

use crate::agent::review::FieldChange;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum DeckStep {
    /// These copies and added basics go to the main deck, or the sideboard.
    Move { cards: Vec<Id>, basics: [usize; 5], main: bool },
    /// The main deck or the sideboard, sorted by color or else mana value.
    Sort { main: bool, color: bool },
    /// So many added basics there.
    Basics { main: bool, counts: [usize; 5] },
    /// Suggest Lands.
    Lands,
    /// This main deck: Suggest Deck's.
    Deck { main: Vec<Id>, basics: [usize; 5] },
}

impl DeckStep {
    /// Makes the step in `d`, whose deck area is drawn as `drawn` says.
    pub fn make(&self, d: &mut Draft, drawn: Option<Drawn>) -> Result<()> {
        match self {
            DeckStep::Move { cards, basics, main } => {
                let cards = cards.iter().map(|&id| (!main, Slot::Card(id), 0));
                let lands = basics.iter().enumerate().flat_map(|(i, n)| (0..*n).map(move |nth| (i, nth)));
                let lands = lands.map(|(i, nth)| (!main, Slot::Basic(i), nth));
                d.move_copies(&cards.chain(lands).collect::<Vec<_>>(), *main, None, drawn)?;
            }
            DeckStep::Sort { main, color } => d.sort_area(*main, if *color { Sort::Color } else { Sort::Cost }),
            DeckStep::Basics { main, counts } => {
                ensure!(counts.iter().all(|&n| n <= deck::MAX_BASICS), "That is too many basic lands.");
                d.adding(drawn, |d| match main {
                    true => d.working.basics = *counts,
                    false => d.working.side_basics = *counts,
                });
            }
            DeckStep::Lands => d.adding(drawn, |d| d.working.basics = deck::suggest(d, &d.working.main)),
            DeckStep::Deck { main, basics } => {
                let pool = d.pool(0);
                ensure!(main.iter().all(|id| pool.contains(id)), "That card isn't in your pool.");
                d.adding(drawn, |d| (d.working.main, d.working.basics) = (main.clone(), *basics));
            }
        }
        Ok(())
    }
}

/// An answer's changes to the deck of one event, made together.
#[derive(Clone, Debug, PartialEq)]
pub struct DeckEdit {
    /// The event's file: `<set>/drafts/<id>.json`.
    pub file: std::path::PathBuf,
    pub title: String,
    pub steps: Vec<DeckStep>,
    pub changes: Vec<FieldChange>,
}

/// What differs between your deck in `before` and in `after`, for the
/// answer's list of changes.
pub fn changes(before: &Draft, after: &Draft) -> Vec<FieldChange> {
    let line = |field: String, before: String, after: String| {
        (before != after).then_some(FieldChange { field, before: Some(before), after: Some(after) })
    };
    let count = |d: &Draft, main: bool| {
        let cards = if main { d.working.main.len() } else { super::sideboard(d).len() };
        crate::ui::count(cards + d.working.basics_in(main).iter().sum::<usize>(), "card", "cards")
    };
    let title = |main: bool| if main { card::decks::Part::Main.title() } else { card::decks::Part::Sideboard.title() };
    let mut out: Vec<FieldChange> = Vec::new();
    for main in [true, false] {
        out.extend(line(title(main).to_owned(), count(before, main), count(after, main)));
    }
    for (to_main, from, to) in [(true, "sideboard", "main deck"), (false, "main deck", "sideboard")] {
        let moved: Vec<Id> = before
            .pool(0)
            .into_iter()
            .filter(|id| after.working.main.contains(id) == to_main && before.working.main.contains(id) != to_main)
            .collect();
        for (id, n) in super::counted(before, &moved) {
            // Its front face: a line has little room.
            let name = before.deal.card(id).name.clone();
            let name = if n > 1 { format!("{n} {name}") } else { name };
            out.extend(line(name, from.into(), to.into()));
        }
    }
    for main in [true, false] {
        let (was, is) = (before.working.basics_in(main), after.working.basics_in(main));
        for (ix, name) in deck::BASICS.iter().enumerate() {
            let place = if main { "Added" } else { "Sideboard's added" };
            out.extend(line(format!("{place} {name}"), was[ix].to_string(), is[ix].to_string()));
        }
    }
    for main in [true, false] {
        let sort = |d: &Draft| super::sorted(d.layout.area(main).sort).to_owned();
        out.extend(line(format!("{} cards", title(main)), sort(before), sort(after)));
    }
    out
}
