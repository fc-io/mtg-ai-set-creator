//! Cards on the clipboard: copied in a deck or a collection's Cards
//! overview, they paste into another deck as they are, a card with only a
//! name and one whose set isn't here included; anywhere else, as a deck
//! list (`card::deck_list`). A deck list copied in another program pastes
//! into a deck too, its cards looked for in the collection's sets.
use super::*;
use anyhow::{bail, ensure};
use card::deck_list::{self, Catalog, Found, Pick, export};
use serde::{Deserialize, Serialize};

/// The most cards pasted from a deck list, which another program wrote.
const MOST: usize = 1000;

/// A copied card, one for each copy.
#[derive(Debug, Serialize, Deserialize)]
struct CopiedCard {
    part: Part,
    /// Its key; of an added basic, its name.
    card: String,
    basic: bool,
}

/// What the clipboard holds beside the text.
#[derive(Debug, Serialize, Deserialize)]
struct CopiedCards {
    deck_cards: Vec<CopiedCard>,
}

/// What a paste brings: the cards, one for each copy, and what to say.
#[derive(Debug, Default)]
pub(crate) struct Pasted {
    pub cards: Vec<(Part, Slot)>,
    pub notes: Vec<String>,
}

fn copied((part, slot): &(Part, Slot)) -> CopiedCard {
    let (card, basic) = match slot {
        Slot::Card(key) => (key.clone(), false),
        Slot::Basic(index) => (card::decks::basic_name(*index).to_owned(), true),
    };
    CopiedCard { part: *part, card, basic }
}

/// `cards` for the clipboard, their names from `pool` and their printings
/// from `sets`.
pub(crate) fn item(
    cards: &[(Part, Slot)],
    pool: &BTreeMap<String, card::Card>,
    sets: &BTreeMap<String, card::SetMeta>,
) -> ClipboardItem {
    let mut deck = DeckFile::default();
    for (part, slot) in cards {
        // A deck list has no place for the cards of interest.
        let part = if *part == Part::Interest { Part::Main } else { *part };
        deck.add_slot(part, slot, 1);
    }
    let mut text = export::to_text(&deck, pool, sets).text;
    if text.is_empty() {
        text = cards.iter().map(|card| format!("1 {}\n", copied(card).card)).collect();
    }
    let deck_cards = cards.iter().map(copied).collect();
    ClipboardItem::new_string_with_json_metadata(text, CopiedCards { deck_cards })
}

/// The cards `item` holds, a deck list's looked for in `catalog`; `lands` are
/// its basic lands that name no set.
pub(crate) fn read(item: Option<ClipboardItem>, catalog: &Catalog, lands: &[Slot; 5]) -> Result<Pasted> {
    let none = "There are no cards on the clipboard: copy some in a deck, or a deck list.";
    let item = item.context(none)?;
    let [ClipboardEntry::String(text)] = item.entries() else { bail!(none) };
    if let Some(CopiedCards { deck_cards }) = text.metadata_json::<CopiedCards>() {
        let slot = |card: &CopiedCard| match card.basic {
            true => (0..5).find(|&i| card::decks::basic_name(i) == card.card).map(Slot::Basic),
            false => Some(Slot::Card(card.card.clone())),
        };
        let cards = deck_cards.iter().filter_map(|card| Some((card.part, slot(card)?))).collect();
        return Ok(Pasted { cards, notes: Vec::new() });
    }
    // Something else of the app's: a deck copied in the sidebar.
    ensure!(text.metadata.is_none(), "That isn't cards: a deck copied in the sidebar is pasted there.");
    read_list(&text.text, catalog, lands)
}

/// The cards of a deck list written by another program.
fn read_list(text: &str, catalog: &Catalog, lands: &[Slot; 5]) -> Result<Pasted> {
    let none = "The text on the clipboard isn't a deck list.";
    let list = deck_list::parse(text).ok().context(none)?;
    let found: Vec<Found> = {
        let draft = deck_list::Draft::new(list.clone(), catalog, &Default::default());
        draft.rows.into_iter().map(|row| row.found).collect()
    };
    // Any words read as a card with only a name: a list has a count, or a
    // card that is known.
    let known = found.iter().any(|found| !matches!(found, Found::Missing(_)));
    let counted = text.lines().any(|line| line.trim_start().starts_with(|c: char| c.is_ascii_digit()));
    ensure!(known || counted || text.trim_start().starts_with('<'), none);
    let pick = |found: &Found| match found {
        Found::Card(key) => Pick::Card(key.clone()),
        Found::Basic(index) => Pick::Basic(*index),
        Found::Choose(keys) => keys.first().map_or(Pick::NameOnly, |key| Pick::Card(key.clone())),
        Found::Missing(_) => Pick::NameOnly,
    };
    let picks: Vec<Pick> = found.iter().map(pick).collect();
    let (mut deck, mut notes) = deck_list::build(&list, &picks);
    deck.presets_to(lands);
    let named = picks.iter().filter(|pick| **pick == Pick::NameOnly).count();
    if named > 0 {
        let cards = ui::count(named, "card isn't", "cards aren't");
        notes.push(format!("{cards} in the collection's sets: kept by name."));
    }
    let count: usize = Part::ALL.into_iter().map(|part| deck.part_count(part)).sum();
    ensure!(count <= MOST, "That deck list has {count} cards: at most {MOST} are pasted into a deck.");
    let mut cards = Vec::new();
    for part in Part::ALL {
        for line in deck.lines(part).0 {
            cards.extend(std::iter::repeat_n((part, Slot::Card(line.key())), line.count as usize));
        }
        for (index, n) in deck.basics_of(part).counts().into_iter().enumerate() {
            cards.extend(std::iter::repeat_n((part, Slot::Basic(index)), n as usize));
        }
    }
    Ok(Pasted { cards, notes })
}
