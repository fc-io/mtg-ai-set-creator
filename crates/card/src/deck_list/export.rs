//! A deck as other programs read it: a list of cards as text ([`to_text`])
//! and Cockatrice's `.cod` ([`to_cod`]). Cards go by the names and set
//! codes the set's own export to Cockatrice writes ([`crate::cockatrice`]),
//! so the deck finds them in that database.
//!
//! Neither has a place for the cards of interest, nor for a card whose file
//! is gone: they are left out, and [`Export::left_out`] says so.

use std::collections::BTreeMap;

use super::pasted::{self, Names};
use crate::cockatrice::{self, escape};
use crate::cockatrice_ids::{self, SetIds};
use crate::decks::{self, DeckFile, Part, basic_name};
use crate::{Card, SetMeta, magic_set};

/// What was written, and what wasn't.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Export {
    pub text: String,
    pub left_out: Vec<String>,
    /// The names of cards Cockatrice may not find, or take for another's,
    /// when the text is pasted into it. Always none of a `.cod`, whose
    /// names it takes as they are.
    pub may_miss: Vec<String>,
    /// The IDs a `.cod` names printings of one's own sets by, under those
    /// sets' codes in the deck: Cockatrice knows them once the sets were
    /// exported to it ([`cockatrice_ids::exported`]).
    pub uuids: BTreeMap<String, Vec<String>>,
}

/// A card as it is written: copies, a name and its printing.
struct Row {
    count: u32,
    name: String,
    /// The deck's key of the card, of a set.
    key: String,
    /// Its set's code for Cockatrice, and its collector number.
    printing: Option<(String, Option<String>)>,
}

/// The code of `set` for Cockatrice: a real Magic set's is Scryfall's, as in
/// Cockatrice's own database, also when the set is called something else here
/// (`ICE2`, beside a set of one's own that is `ICE`).
fn code_for(set: &SetMeta) -> String {
    magic_set::known_as(set).unwrap_or_else(|| cockatrice::set_code(set))
}

/// The rows of the main deck and the sideboard; what they leave out.
fn rows(
    deck: &DeckFile,
    cards: &BTreeMap<String, Card>,
    sets: &BTreeMap<String, SetMeta>,
) -> ([Vec<Row>; 2], Vec<String>) {
    let mut left_out = Vec::new();
    let parts = [Part::Main, Part::Sideboard].map(|part| {
        let mut rows = Vec::new();
        let (lines, problems) = deck.lines(part);
        left_out.extend(problems);
        for line in lines {
            let key = line.key();
            if let Some(name) = decks::name_of(&key) {
                rows.push(Row { count: line.count, name: name.to_owned(), key, printing: None });
                continue;
            }
            let Some(card) = cards.get(&key) else {
                left_out.push(format!("{} {key}: the card isn't in the sets on this computer.", line.count));
                continue;
            };
            let meta = line.set.as_ref().and_then(|code| sets.get(code));
            let name = match meta {
                Some(meta) => cockatrice::exported_name(card, meta),
                None => card.full_name(),
            };
            let number = card.collector_number.as_deref().map(str::trim).filter(|n| !n.is_empty());
            let printing = meta.map(|meta| (code_for(meta), number.map(str::to_owned)));
            rows.push(Row { count: line.count, name, key, printing });
        }
        for (index, count) in deck.basics_of(part).counts().into_iter().enumerate() {
            if count > 0 {
                rows.push(Row { count, name: basic_name(index).to_owned(), key: String::new(), printing: None });
            }
        }
        rows
    });
    let interest = deck.part_count(Part::Interest);
    if interest > 0 {
        left_out.push(format!("The {interest} cards of interest: only the main deck and sideboard are exported."));
    }
    (parts, left_out)
}

/// The deck as text both Cockatrice and importers of Arena's lists read: a
/// Deck and a Sideboard heading, and lines like `4 Shock (SWE) 12`. A name
/// Cockatrice would misread is written without the signs it stumbles on
/// ([`pasted`]), and a printing it would take for another is left out.
pub fn to_text(deck: &DeckFile, cards: &BTreeMap<String, Card>, sets: &BTreeMap<String, SetMeta>) -> Export {
    let ([main, side], left_out) = rows(deck, cards, sets);
    let of_set = |key: &str| decks::split_key(key).and_then(|(code, _)| sets.get(code));
    let exported = cards.iter().filter_map(|(key, card)| Some(cockatrice::exported_names(card, of_set(key)?)));
    let names = Names::new(exported.flatten());
    let (mut text, mut may_miss) = (String::new(), Vec::new());
    for (heading, rows) in [("Deck", main), ("Sideboard", side)] {
        if rows.is_empty() {
            continue;
        }
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(heading);
        text.push('\n');
        for Row { count, name, printing, .. } in rows {
            // One of Magic's own written `Fire/Ice` is found as it is.
            let magics = printing.is_none() && !name.contains(['[', '{', '|']) && name.matches('/').count() == 1;
            let shown = if magics { name.clone() } else { pasted::written(&name) };
            if !magics && !names.finds(&name, &shown) && !may_miss.contains(&name) {
                may_miss.push(name);
            }
            text.push_str(&format!("{count} {shown}"));
            if let Some((code, Some(number))) = printing
                && code.len() >= 3
                && pasted::reads_number(&number)
            {
                text.push_str(&format!(" ({code}) {number}"));
            }
            text.push('\n');
        }
    }
    Export { text, left_out, may_miss, uuids: BTreeMap::new() }
}

/// `text` as XML holds it: escaped, without the characters XML can't have.
fn xml(text: &str) -> String {
    let allowed = |c: &char| matches!(c, '\t' | '\n') || (*c >= ' ' && !matches!(c, '\u{fffe}' | '\u{ffff}'));
    escape(&text.chars().filter(allowed).collect::<String>())
}

/// The deck as a Cockatrice deck file (`.cod`), its cards' printings by the
/// IDs of `ids`, by the sets' codes in the deck: the same as their sets'
/// exports have. A real Magic set's go by Scryfall's ([`cockatrice_ids`]).
pub fn to_cod(
    deck: &DeckFile,
    cards: &BTreeMap<String, Card>,
    sets: &BTreeMap<String, SetMeta>,
    ids: &BTreeMap<String, SetIds>,
) -> Export {
    let (parts, left_out) = rows(deck, cards, sets);
    let mut uuids = BTreeMap::<String, Vec<String>>::new();
    // The front's, whose name a double-faced card goes by.
    let mut uuid_of = |key: &str| {
        let (code, id) = decks::split_key(key)?;
        let set = sets.get(code)?;
        if cockatrice_ids::is_real(set) {
            return cockatrice_ids::scryfall(set, cards.get(key)?, 0);
        }
        let uuid = ids.get(code)?.card(id, 0);
        uuids.entry(code.to_owned()).or_default().push(uuid.clone());
        Some(uuid)
    };
    let mut text = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<cockatrice_deck version=\"1\">\n");
    text.push_str(&format!("    <deckname>{}</deckname>\n", xml(deck.name.trim())));
    text.push_str(&format!("    <comments>{}</comments>\n", xml(deck.notes.trim())));
    for (zone, rows) in ["main", "side"].into_iter().zip(parts) {
        if rows.is_empty() {
            continue;
        }
        text.push_str(&format!("    <zone name=\"{zone}\">\n"));
        for Row { count, name, key, printing } in rows {
            text.push_str(&format!("        <card number=\"{count}\" name=\"{}\"", xml(&name)));
            if let Some((code, number)) = printing {
                text.push_str(&format!(" setShortName=\"{}\"", xml(&code)));
                if let Some(number) = number {
                    text.push_str(&format!(" collectorNumber=\"{}\"", xml(&number)));
                }
                if let Some(uuid) = uuid_of(&key) {
                    text.push_str(&format!(" uuid=\"{uuid}\""));
                }
            }
            text.push_str("/>\n");
        }
        text.push_str("    </zone>\n");
    }
    text.push_str("</cockatrice_deck>\n");
    Export { text, left_out, may_miss: Vec::new(), uuids }
}
