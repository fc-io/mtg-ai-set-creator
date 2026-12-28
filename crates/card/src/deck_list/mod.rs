//! Deck lists of other programs: read (Cockatrice's `.cod`, [`cod`]; pasted
//! or saved text, [`text`]), matched to the cards of a format's sets
//! ([`matching`]), made into a [`DeckFile`] ([`build`]), and written
//! ([`export`]). [`search`] finds a format's cards as a name is typed.
//!
//! What is read is untrusted: a file has a size limit, a list a limit of
//! lines and a line of copies, and what doesn't fit is said in
//! [`DeckList::problems`], never an error. Only something that is no deck
//! list at all is one.
//!
//! A card no set of the format has is kept as a card with only a name
//! ([`crate::decks::name_key`]). Documented in `docs/deck-format.md`.

use std::collections::HashMap;

use anyhow::{Result, bail, ensure};

use crate::decks::{self, DeckFile, MAX_COUNT, MAX_LINES, MAX_NAME, Part};

mod cod;
mod draft;
pub mod export;
pub mod matching;
mod pasted;
pub mod search;
mod text;

pub use draft::{Choices, Draft, Row, matches_now};
pub use export::Export;
pub use matching::{Catalog, Found};

/// The largest deck list read, in bytes.
pub const MAX_BYTES: usize = 1 << 20;
/// The longest notes a list gives a deck, in bytes.
const MAX_NOTES: usize = 20_000;

/// One line of a list as it was read: copies of a card, by name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Its line in the text, from 1; none in a `.cod`.
    pub line: Option<usize>,
    pub count: u32,
    pub name: String,
    pub part: Part,
    /// The code of the set its printing is from, as written.
    pub set: Option<String>,
    /// Its collector number there.
    pub number: Option<String>,
}

/// Something of the list that wasn't read as written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub line: Option<usize>,
    pub message: String,
}

/// A deck list as read, its cards not yet looked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeckList {
    pub name: String,
    pub notes: String,
    pub entries: Vec<Entry>,
    pub problems: Vec<Problem>,
}

impl DeckList {
    fn problem(&mut self, line: Option<usize>, message: impl Into<String>) {
        self.problems.push(Problem { line, message: message.into() });
    }

    /// Adds `entry` with `count` copies as written: too many are capped,
    /// none or no name left out, each said.
    fn push(&mut self, mut entry: Entry, count: u64) {
        entry.name = clean(&entry.name);
        if entry.name.is_empty() {
            return self.problem(entry.line, "A line without a card's name was left out.");
        }
        if count == 0 {
            return self.problem(entry.line, format!("{}: no copies, so it was left out.", entry.name));
        }
        if self.entries.iter().filter(|e| e.part == entry.part).count() >= MAX_LINES {
            let message = format!("Only the first {MAX_LINES} lines of the {} were read.", entry.part.title());
            if !self.problems.iter().any(|p| p.message == message) {
                self.problem(entry.line, message);
            }
            return;
        }
        if count > u64::from(MAX_COUNT) {
            self.problem(entry.line, format!("{}: {count} copies became {MAX_COUNT}, the most allowed.", entry.name));
        }
        entry.count = count.min(u64::from(MAX_COUNT)) as u32;
        self.entries.push(entry);
    }

    /// Copies of cards in a section.
    pub fn count(&self, part: Part) -> usize {
        self.entries.iter().filter(|e| e.part == part).map(|e| e.count as usize).sum()
    }
}

/// One line without control characters, spaces collapsed, no longer than
/// a name may be.
fn clean(name: &str) -> String {
    let plain: String = name.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let mut out = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    out.truncate(out.floor_char_boundary(MAX_NAME));
    out.truncate(out.trim_end().len());
    out
}

/// A deck list from a file's bytes: a `.cod` or text, by its content.
pub fn read(bytes: &[u8]) -> Result<DeckList> {
    ensure!(bytes.len() <= MAX_BYTES, "That file is too large for a deck list (over {} MB).", MAX_BYTES >> 20);
    let utf16 = |of: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes[2..].as_chunks::<2>().0.iter().map(|&pair| of(pair)).collect();
        String::from_utf16_lossy(&units)
    };
    let text = match bytes {
        [0xFF, 0xFE, ..] => utf16(u16::from_le_bytes),
        [0xFE, 0xFF, ..] => utf16(u16::from_be_bytes),
        // Text of an old Windows program: each byte the letter it is there.
        _ => match std::str::from_utf8(bytes) {
            Ok(text) => text.to_owned(),
            Err(_) => bytes.iter().map(|&b| char::from(b)).collect(),
        },
    };
    ensure!(!text.contains('\0'), "That file isn't a deck list.");
    parse(&text)
}

/// A deck list from text, a `.cod`'s XML or a list of cards.
pub fn parse(text: &str) -> Result<DeckList> {
    ensure!(text.len() <= 2 * MAX_BYTES, "That text is too long for a deck list.");
    let text = text.trim_start_matches('\u{feff}');
    let mut list = if text.trim_start().starts_with('<') { cod::parse(text)? } else { text::parse(text) };
    list.name = clean(&list.name);
    let notes = list.notes.replace("\r\n", "\n").replace('\r', "\n");
    let mut notes: String = notes.trim().chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect();
    if notes.len() > MAX_NOTES {
        notes.truncate(notes.floor_char_boundary(MAX_NOTES));
        list.problem(None, "The notes were too long: their end was left out.");
    }
    list.notes = notes;
    if list.entries.is_empty() {
        match list.problems.first() {
            Some(problem) => bail!("{}", problem.message),
            None => bail!("There are no cards in that deck list."),
        }
    }
    Ok(list)
}

/// What an entry becomes in the deck.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    /// A card of a set, by key (`SWE:shock`).
    Card(String),
    /// Added basic lands of one kind.
    Basic(usize),
    /// A card with only its name.
    NameOnly,
}

/// The deck `list` makes, `picks` being what each of its entries becomes
/// (an entry without one: a card with only its name); and what was left
/// out or capped. Lines of the same card in a section add up.
pub fn build(list: &DeckList, picks: &[Pick]) -> (DeckFile, Vec<String>) {
    let mut deck = DeckFile::named(if list.name.is_empty() { "Imported Deck" } else { &list.name });
    deck.notes = list.notes.clone();
    let mut problems = Vec::new();
    // A name written two ways is one card.
    let mut names: HashMap<String, String> = HashMap::new();
    for (ix, entry) in list.entries.iter().enumerate() {
        let (part, mut left) = (entry.part, entry.count);
        match picks.get(ix).unwrap_or(&Pick::NameOnly) {
            Pick::Basic(index) => {
                let mut counts = deck.basics_of(part).counts();
                let count = &mut counts[index % counts.len()];
                left = (*count + left).saturating_sub(MAX_COUNT);
                *count = (*count + entry.count).min(MAX_COUNT);
                deck.set_basics(part, decks::Basics::from_counts(counts));
            }
            pick => {
                let key = match pick {
                    Pick::Card(key) => key.clone(),
                    _ => {
                        let Some(key) = decks::name_key(&entry.name) else { continue };
                        names.entry(matching::normal(&entry.name)).or_insert(key).clone()
                    }
                };
                let sum = deck.count_of(part, &key) + left;
                left = sum.saturating_sub(MAX_COUNT);
                deck.set_count(part, &key, sum);
            }
        }
        if left > 0 {
            problems.push(format!("{}: only {MAX_COUNT} copies were kept in the {}.", entry.name, part.title()));
        }
    }
    (deck, problems)
}

#[cfg(test)]
mod cockatrice_tests;
#[cfg(test)]
mod tests;
