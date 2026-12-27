//! A deck list on its way into a deck: each line with what it was found to
//! be among the format's cards ([`Row`]), what the person chose, and what
//! still needs them. What the import's preview shows, without a window.

use std::collections::HashMap;

use super::matching::{MAX_LOOKED, normal};
use super::{Catalog, DeckList, Entry, Found, Pick, build};
use crate::decks::{DeckFile, Part};

/// A line of the list and what became of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub entry: Entry,
    pub found: Found,
    /// What it becomes in the deck; `None` while the person has to choose
    /// among several cards of its name.
    pub pick: Option<Pick>,
}

impl Row {
    /// Whether no card of the format has its name, and none was chosen: it
    /// becomes a card with only a name.
    pub fn is_missing(&self) -> bool {
        self.pick == Some(Pick::NameOnly)
    }
}

/// The choices made, by name: they stay while the list is typed on, and
/// count for every line of the name.
pub type Choices = HashMap<String, Pick>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Draft {
    pub list: DeckList,
    pub rows: Vec<Row>,
}

impl Draft {
    /// `list` looked up in `catalog`, with the choices that still fit.
    pub fn new(list: DeckList, catalog: &Catalog, choices: &Choices) -> Draft {
        let mut looked = 0;
        let row = |entry: &Entry| {
            let exact = catalog.exact(&entry.name, entry.set.as_deref(), entry.number.as_deref());
            let found = exact.unwrap_or_else(|| {
                looked += 1;
                if looked > MAX_LOOKED { Found::Missing(Vec::new()) } else { catalog.find(entry) }
            });
            let chosen = choices.get(&normal(&entry.name));
            let pick = match &found {
                Found::Card(key) => Some(Pick::Card(key.clone())),
                Found::Basic(index) => Some(Pick::Basic(*index)),
                Found::Choose(keys) => {
                    chosen.filter(|pick| matches!(pick, Pick::Card(key) if keys.contains(key))).cloned()
                }
                Found::Missing(close) => Some(match chosen {
                    Some(Pick::Card(key)) if close.contains(key) => Pick::Card(key.clone()),
                    _ => Pick::NameOnly,
                }),
            };
            Row { entry: entry.clone(), found, pick }
        };
        let rows = list.entries.iter().map(row).collect();
        Draft { list, rows }
    }

    /// The rows that need the person, each name once: those to choose for
    /// first, then those no set of the format has.
    pub fn attention(&self) -> Vec<&Row> {
        let mut names = std::collections::HashSet::new();
        let choose = self.rows.iter().filter(|row| matches!(row.found, Found::Choose(_)));
        let missing = self.rows.iter().filter(|row| matches!(row.found, Found::Missing(_)));
        choose.chain(missing).filter(|row| names.insert(normal(&row.entry.name))).collect()
    }

    /// The names still to choose a card for: the deck can't be made yet.
    pub fn unchosen(&self) -> Vec<&str> {
        self.attention().into_iter().filter(|row| row.pick.is_none()).map(|row| row.entry.name.as_str()).collect()
    }

    /// The names that become cards with only a name.
    pub fn missing(&self) -> Vec<&Row> {
        self.attention().into_iter().filter(|row| row.is_missing()).collect()
    }

    /// Copies of cards in a section.
    pub fn count(&self, part: Part) -> usize {
        self.list.count(part)
    }

    /// The deck it makes, and what was capped. A line still to choose for
    /// becomes a card with only a name.
    pub fn deck(&self) -> (DeckFile, Vec<String>) {
        let picks: Vec<Pick> = self.rows.iter().map(|row| row.pick.clone().unwrap_or(Pick::NameOnly)).collect();
        build(&self.list, &picks)
    }
}

/// The cards with only a name of `deck` that `catalog` has by now, for
/// "Match Now": each key with the card, the cards to choose among, or the
/// basic land. Never one that is only close.
pub fn matches_now(deck: &DeckFile, catalog: &Catalog) -> Vec<(String, Found)> {
    let found = |key: String| {
        let found = catalog.exact(crate::decks::name_of(&key)?, None, None)?;
        Some((key, found))
    };
    deck.name_only().into_iter().filter_map(found).collect()
}
