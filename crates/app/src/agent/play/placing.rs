//! Cards put in columns and rows of a deck's section (`place_cards`,
//! `card::decks::DeckFile::place_cards`): what an answer's action asks,
//! what a request tells of the columns as they are, what the list of
//! changes says, and for the stub the everyday words ("lands on the second
//! row", "lägg Shock i kolumn 3").

use std::fmt::Write as _;

use anyhow::{Context as _, ensure};
use card::decks::{DeckFile, Part, Placed, Slot, basic_name, heading};
use card::play::{PlaceCards, Pool, slot_of};
use serde_json::{Value, json};

use super::desk::name_in;
use super::{OpenDeck, PlayContext};
use crate::agent::review::FieldChange;

/// One place an action asks for, its row and column from 0, its cards'
/// lines as given.
pub struct Asked {
    pub row: usize,
    pub column: Option<usize>,
    pub cards: Vec<String>,
}

/// The places of a `place_cards` action: its `places`, or its own `column`,
/// `row` and `cards`.
pub fn places_of(action: &Value) -> anyhow::Result<Vec<Asked>> {
    let number = |place: &Value, key: &str| -> anyhow::Result<Option<usize>> {
        let Some(value) = place.get(key).filter(|value| !value.is_null()) else { return Ok(None) };
        let read = value.as_u64().or_else(|| value.as_str()?.trim().parse().ok()).and_then(|n| usize::try_from(n).ok());
        let n = read.with_context(|| format!("the {key} {value} isn't a whole number"))?;
        ensure!(n > 0, "a {key} is counted from 1");
        Ok(Some(n - 1))
    };
    let place = |place: &Value| {
        let cards = super::desk::lines_of(place.get("cards").or_else(|| place.get("card")))?;
        ensure!(!cards.is_empty(), "no cards given for a place");
        let (row, column) = (number(place, "row")?, number(place, "column")?);
        ensure!(row.is_some() || column.is_some(), "no column or row given");
        Ok(Asked { row: row.unwrap_or(0), column, cards })
    };
    match action.get("places") {
        None | Some(Value::Null) => Ok(vec![place(action)?]),
        Some(Value::Array(places)) if !places.is_empty() => places.iter().map(place).collect(),
        Some(one @ Value::Object(_)) => Ok(vec![place(one)?]),
        Some(other) => anyhow::bail!("{other} isn't a list of places"),
    }
}

/// The places an answer filled in a section, as one step.
pub struct Section {
    pub part: Part,
    /// The deck before it.
    pub from: DeckFile,
    pub places: Vec<PlaceCards>,
    pub done: Vec<Placed>,
}

impl Section {
    /// Its lines in the list of changes: "Main Deck: column 3", "Shock, 2
    /// Night Owl"; the row where there are several.
    pub fn changes(&self, pool: &Pool) -> Vec<FieldChange> {
        let rows = self.done.iter().any(|placed| placed.row > 0);
        let moved = self.places.iter().zip(&self.done).filter(|(_, placed)| placed.moved);
        moved
            .map(|(place, placed)| {
                let row = if rows { format!("row {}, ", placed.row + 1) } else { String::new() };
                let card = |(card, count): &(String, Option<u32>)| {
                    let name = name_in(pool, &slot_of(card));
                    count.map_or(name.clone(), |count| format!("{count} {name}"))
                };
                FieldChange {
                    field: format!("{}: {row}column {}", self.part.title(), placed.column + 1),
                    before: None,
                    after: Some(place.cards.iter().map(card).collect::<Vec<_>>().join(", ")),
                }
            })
            .collect()
    }

    /// What to say when a row asked for is farther down than the next one.
    pub fn nearer(&self) -> Option<String> {
        let (place, placed) = self.places.iter().zip(&self.done).rfind(|(place, placed)| placed.row < place.row)?;
        let rows = crate::ui::count(placed.row, "row", "rows");
        let (title, row, now) = (self.part.title(), place.row + 1, placed.row + 1);
        Some(format!("The {title} had {rows}, so what was meant for row {row} is on row {now}."))
    }
}

/// Whether `spot`, of a line in the list of changes, is a place as
/// [`Section::changes`] says it: "column 3", "row 2, column 1".
pub fn is_spot(spot: &str) -> bool {
    let column = match spot.strip_prefix("row ").and_then(|rest| rest.split_once(", ")) {
        Some((row, column)) if row.parse::<usize>().is_ok() => column,
        _ => spot,
    };
    column.strip_prefix("column ").is_some_and(|n| n.parse::<usize>().is_ok())
}

/// Which cards each column of the open deck's sections has, for a request:
/// the sections with cards that have columns. A card whose copies lie apart
/// has how many there are in each.
pub fn facts(open: &OpenDeck, pool: &Pool) -> String {
    let deck = &open.deck;
    let mut out = String::new();
    for part in Part::ALL {
        let rows = deck.rows_shown(part, open.across(part), &pool.cards);
        for (r, row) in rows.iter().enumerate().filter(|(_, row)| !row.is_empty()) {
            if out.is_empty() {
                out.push_str("## Its columns, for place_cards\n");
            }
            let columns = row.iter().enumerate().map(|(c, column)| {
                let head = column.first().and_then(|slot| heading(deck.layout.area(part).sort, slot, &pool.cards));
                let head = head.map(|head| format!(" ({head})")).unwrap_or_default();
                let cards = column.chunk_by(|a, b| a == b).map(|pile| {
                    let name = match &pile[0] {
                        Slot::Card(key) => key.as_str(),
                        Slot::Basic(index) => basic_name(*index),
                    };
                    let all = rows.iter().flatten().flatten().filter(|slot| **slot == pile[0]).count();
                    if pile.len() == all { name.to_owned() } else { format!("{} {name}", pile.len()) }
                });
                let cards: Vec<String> = cards.collect();
                format!("{}{head}: {}", c + 1, if cards.is_empty() { "empty".into() } else { cards.join(", ") })
            });
            let _ = writeln!(out, "{}, row {}: {}", part.title(), r + 1, columns.collect::<Vec<_>>().join("; "));
        }
    }
    out
}

/// A number or an ordinal: "3", "3rd", "third", "tredje", "3:e", from 0.
pub(super) fn number(word: &str) -> Option<usize> {
    let words = [
        ["first", "första"],
        ["second", "andra"],
        ["third", "tredje"],
        ["fourth", "fjärde"],
        ["fifth", "femte"],
        ["sixth", "sjätte"],
        ["seventh", "sjunde"],
        ["eighth", "åttonde"],
        ["ninth", "nionde"],
        ["tenth", "tionde"],
    ];
    let digits = [":e", ":a", "st", "nd", "rd", "th"].iter().find_map(|end| word.strip_suffix(end)).unwrap_or(word);
    let digits = digits.parse::<usize>().ok().and_then(|n| n.checked_sub(1));
    digits.or_else(|| words.iter().position(|both| both.contains(&word)))
}

/// Where words say to put cards.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Spot {
    row: Option<usize>,
    column: Option<usize>,
    side: Option<Side>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Side {
    Left,
    Middle,
    Right,
}

/// The place `words` begin with ("in the third column", "på rad 2", "to the
/// left"), and how many of them say it.
fn spot(words: &[String]) -> Option<(Spot, usize)> {
    let small = ["in", "into", "on", "to", "at", "the", "i", "på", "till", "den", "of", "av"];
    let from = words.iter().position(|word| !small.contains(&word.as_str()))?;
    let is = |at: usize, all: &[&str]| words.get(at).is_some_and(|word| all.contains(&word.as_str()));
    let (column, row) = (["column", "kolumn", "kolumnen"], ["row", "rad", "raden"]);
    let side = match words[from].as_str() {
        "left" | "vänster" => Some(Side::Left),
        "middle" | "center" | "mitten" => Some(Side::Middle),
        "right" | "höger" => Some(Side::Right),
        _ => None,
    };
    if side.is_some() {
        return Some((Spot { side, ..Spot::default() }, from + 1));
    }
    // "column 3" or "third column".
    let (n, what) = match number(&words[from]) {
        Some(n) => (n, from + 1),
        None => (number(words.get(from + 1)?)?, from),
    };
    match () {
        _ if is(what, &column) => Some((Spot { column: Some(n), ..Spot::default() }, from + 2)),
        _ if is(what, &row) => Some((Spot { row: Some(n), ..Spot::default() }, from + 2)),
        _ => None,
    }
}

/// Whether `card` is one of what `word` calls: "creatures", "länder".
fn is_kind(card: &card::Card, word: &str) -> Option<bool> {
    let types = card.type_line.as_deref().unwrap_or_default().to_lowercase();
    let has = |kind: &str| types.contains(kind);
    let land = card::stats::is_land(card);
    Some(match word {
        "land" | "lands" | "länder" | "länderna" | "landen" => land,
        "creature" | "creatures" | "varelse" | "varelser" | "varelserna" => has("creature") && !land,
        "spell" | "spells" | "trollformler" | "trollformlerna" | "besvärjelser" | "besvärjelserna" => {
            !land && !has("creature")
        }
        "instant" | "instants" => has("instant"),
        "sorcery" | "sorceries" => has("sorcery"),
        "artifact" | "artifacts" | "artefakter" | "artefakterna" => has("artifact"),
        "enchantment" | "enchantments" | "förtrollningar" | "förtrollningarna" => has("enchantment"),
        "planeswalker" | "planeswalkers" => has("planeswalker"),
        _ => return None,
    })
}

/// The lines for the cards of `part` that `what` names: a kind of card, or
/// a card by its name, one or many; whether the deck has them.
fn named(play: &PlayContext, deck: &DeckFile, part: Part, what: &str) -> (Vec<String>, bool) {
    let mut words = what
        .split_whitespace()
        .skip_while(|word| ["the", "all", "alla", "my", "mina", "of", "every"].contains(&word.to_lowercase().as_str()));
    let rest = words.by_ref().collect::<Vec<_>>().join(" ");
    let (count, name) = match rest.split_once(' ') {
        Some((n, name)) if n.trim_end_matches('x').parse::<u32>().is_ok() => (n.trim_end_matches('x'), name),
        _ => ("all", rest.as_str()),
    };
    let name = name.trim_start_matches("the ");
    let lower = name.to_lowercase();
    let lines = deck.lines(part).0;
    let basics = deck.basics_of(part).counts();
    let basics = (0..5).filter(|&at| basics[at] > 0).map(basic_name);
    let empty = card::Card::default();
    if count == "all" && is_kind(&empty, &lower).is_some() {
        let own = lines.iter().map(|line| line.key());
        let own = own.filter(|key| play.pool.get(key).is_some_and(|card| is_kind(card, &lower) == Some(true)));
        let mut all: Vec<String> = own.map(|key| format!("all {key}")).collect();
        if lower.starts_with("land") || lower.starts_with("länd") {
            all.extend(basics.map(|name| format!("all {name}")));
        }
        return (all, true);
    }
    let fold = |text: &str| card::fold::fold(text).to_lowercase();
    let (one, many) = (fold(name), fold(name.strip_suffix('s').unwrap_or(name)));
    let is = |own: &str| [&one, &many].contains(&&fold(own));
    let key = lines.iter().map(|line| line.key()).find(|key| {
        let of_pool = play
            .pool
            .get(key)
            .is_some_and(|card| is(&card.full_name()) || card.face_cards().iter().any(|face| is(&face.name)));
        of_pool || is(key) || card::decks::name_of(key).is_some_and(is)
    });
    match key.or_else(|| basics.map(str::to_owned).find(|own| is(own))) {
        Some(key) => (vec![format!("{count} {key}")], true),
        None => (vec![format!("{count} {name}")], false),
    }
}

/// For the stub: a message that says where cards of the open deck go, as
/// the action a model would give.
pub fn request(play: &PlayContext, message: &str) -> Option<Value> {
    let deck = &play.open.as_ref()?.deck;
    let message = message.trim_end_matches(['.', '?', '!', ' ']);
    let lower = message.to_lowercase();
    let part = match () {
        _ if ["sideboard", "sidbräda"].iter().any(|word| lower.contains(word)) => Part::Sideboard,
        _ if ["of interest", "intresse"].iter().any(|word| lower.contains(word)) => Part::Interest,
        _ => Part::Main,
    };
    let polite = ["please", "can", "could", "you", "kan", "du", "snälla", "and", "och"];
    let verbs = ["put", "place", "move", "lägg", "sätt", "ställ", "placera", "flytta", "have", "ha"];
    let mut asked = false;
    let mut out: Vec<(Vec<String>, Spot)> = Vec::new();
    // "Shock, Owl in column 3, lands on row 2": cards until a place.
    let words: Vec<&str> = message.split_whitespace().collect();
    let bare = |word: &str| word.trim_end_matches(',').to_lowercase();
    let mut what: Vec<&str> = Vec::new();
    let mut at = 0;
    while at < words.len() {
        let after: Vec<String> = words[at..].iter().map(|word| bare(word)).collect();
        // Within what is said of one place: no farther than its comma.
        let end = words[at..].iter().position(|word| word.ends_with(',')).map_or(after.len(), |end| end + 1);
        if !what.is_empty()
            && let Some((mut found, used)) = spot(&after[..end])
        {
            at += used;
            // "column 2 on row 2", "row 2, column 1".
            let more: Vec<String> = words[at..].iter().map(|word| bare(word)).collect();
            if let Some((next, used)) = spot(&more).filter(|(next, _)| next.side.is_none() && found.side.is_none())
                && (next.row.is_some() && found.row.is_none() || next.column.is_some() && found.column.is_none())
            {
                found.row = found.row.or(next.row);
                found.column = found.column.or(next.column);
                at += used;
            }
            let said = what.join(" ").replace(" and ", ", ").replace(" och ", ", ");
            let mut lines = Vec::new();
            for card in said.split(',').map(str::trim).filter(|card| !card.is_empty()) {
                let (found, there) = named(play, deck, part, card);
                // Not a card of the deck: only when told to put it somewhere.
                if !there && !asked {
                    return None;
                }
                lines.extend(found);
            }
            out.push((lines, found));
            what.clear();
            continue;
        }
        let word = bare(words[at]);
        match word.as_str() {
            word if what.is_empty() && verbs.contains(&word) => asked = true,
            word if what.is_empty() && polite.contains(&word) => {}
            _ => what.push(words[at]),
        }
        at += 1;
    }
    // What is left may only say which section.
    let section = ["in", "of", "the", "main", "deck", "sideboard", "i", "av", "leken", "sidbrädan", "huvudleken"];
    if out.is_empty() || !what.iter().all(|word| section.contains(&bare(word).as_str())) {
        return None;
    }
    let sides = out.iter().filter(|(_, spot)| spot.side.is_some()).count();
    let across = play.open.as_ref().and_then(|open| open.across(part));
    let first = deck.rows_shown(part, across, &play.pool.cards).first().map_or(0, Vec::len);
    let places = out.into_iter().filter(|(cards, _)| !cards.is_empty()).map(|(cards, spot)| {
        let column = match spot.side {
            None => spot.column,
            Some(Side::Left) => Some(0),
            Some(Side::Middle) => Some(1),
            // Beside the others named, else after all there is.
            Some(Side::Right) if sides > 1 => Some(sides - 1),
            Some(Side::Right) => Some(first),
        };
        json!({"row": spot.row.map(|row| row + 1), "column": column.map(|column| column + 1), "cards": cards})
    });
    let places: Vec<Value> = places.collect();
    let section = match part {
        Part::Main => "main",
        Part::Sideboard => "sideboard",
        Part::Interest => "interest",
    };
    (!places.is_empty()).then(|| json!({"type": "place_cards", "section": section, "places": places}))
}

#[cfg(test)]
#[path = "placing_tests.rs"]
mod tests;
