//! Cockatrice's deck files (`.cod`): XML with the deck's name, its comments
//! and a `<zone>` for the main deck and the sideboard, each card a
//! `<card number="4" name="Shock" setShortName="SWE" collectorNumber="12"/>`.
//! What this doesn't know is passed over. A document with a DTD, which is
//! where XML's entities (a file's contents, a billion laughs) come from,
//! doesn't read.
//!
//! Read element by element with a pull parser, never recursively: a file
//! of elements in elements can't run out of stack.

use anyhow::{Result, bail, ensure};
use quick_xml::escape::{resolve_xml_entity, unescape};
use quick_xml::events::{BytesStart, Event};

use super::{DeckList, Entry};
use crate::decks::Part;

/// The value of an element's attribute; `None` without one, or a blank one.
fn attribute(tag: &BytesStart, name: &str) -> Option<String> {
    let found = tag.attributes().flatten().find(|attribute| attribute.key.local_name().as_ref() == name.as_bytes())?;
    let raw = std::str::from_utf8(&found.value).ok()?;
    let value = unescape(raw).map_or_else(|_| raw.to_owned(), |value| value.into_owned());
    Some(value.trim().to_owned()).filter(|value| !value.is_empty())
}

/// What of the deck the reader is in.
#[derive(Clone, Copy, PartialEq)]
enum Within {
    Name,
    Notes,
    /// A zone's cards; `None` for a zone that is passed over.
    Zone(Option<Part>),
    Other,
}

/// Begins the deck's element `tag`, one of the deck's own.
fn begin(list: &mut DeckList, tag: &BytesStart) -> Within {
    match tag.local_name().as_ref() {
        b"deckname" => Within::Name,
        b"comments" => Within::Notes,
        b"zone" => {
            let name = attribute(tag, "name").unwrap_or_default();
            Within::Zone(match name.to_ascii_lowercase().as_str() {
                "main" => Some(Part::Main),
                "side" => Some(Part::Sideboard),
                // The tokens it makes: a game makes its own.
                "tokens" => None,
                _ => {
                    list.problem(None, format!("The cards in the zone \"{}\" were left out.", super::clean(&name)));
                    None
                }
            })
        }
        _ => Within::Other,
    }
}

/// Adds a `<card>` of the section `part`.
fn card(list: &mut DeckList, tag: &BytesStart, part: Part) {
    let count = attribute(tag, "number").map_or(1, |n| {
        let digits = n.bytes().all(|b| b.is_ascii_digit());
        n.parse::<u64>().unwrap_or(if digits { u64::MAX } else { 0 })
    });
    let entry = Entry {
        line: None,
        count: 0,
        name: attribute(tag, "name").unwrap_or_default(),
        part,
        set: attribute(tag, "setShortName"),
        number: attribute(tag, "collectorNumber"),
    };
    list.push(entry, count);
}

pub(super) fn parse(xml: &str) -> Result<DeckList> {
    let mut reader = quick_xml::Reader::from_str(xml.trim_start());
    let mut list = DeckList::default();
    // How many elements the reader is inside of, and the deck's own one.
    let (mut depth, mut within, mut seen) = (0usize, Within::Other, false);
    loop {
        let event = match reader.read_event() {
            Ok(event) => event,
            Err(err) => bail!("That Cockatrice deck doesn't read: {err}."),
        };
        let mut add = |text: &str| match within {
            Within::Name => list.name.push_str(text),
            Within::Notes => list.notes.push_str(text),
            _ => {}
        };
        match event {
            Event::Start(ref tag) | Event::Empty(ref tag) => {
                match depth {
                    0 => {
                        let deck = !seen && tag.local_name().as_ref() == b"cockatrice_deck";
                        ensure!(deck, "That XML file isn't a Cockatrice deck.");
                        seen = true;
                    }
                    1 => within = begin(&mut list, tag),
                    // Cards may be in groups of their own within the zone.
                    _ => {
                        if let Within::Zone(Some(part)) = within
                            && tag.local_name().as_ref() == b"card"
                        {
                            card(&mut list, tag, part);
                        }
                    }
                }
                if matches!(event, Event::Start(_)) {
                    depth += 1;
                } else if depth == 1 {
                    within = Within::Other;
                }
            }
            Event::End(_) => {
                depth = depth.saturating_sub(1);
                if depth <= 1 {
                    within = Within::Other;
                }
            }
            Event::Text(text) => add(&text.decode()?),
            Event::CData(text) => add(&text.decode()?),
            Event::GeneralRef(name) => match name.resolve_char_ref() {
                Ok(Some(c)) => add(c.encode_utf8(&mut [0; 4])),
                // An entity only a DTD could give is left out.
                Ok(None) => add(resolve_xml_entity(&name.decode()?).unwrap_or_default()),
                Err(_) => {}
            },
            Event::DocType(_) => bail!("That Cockatrice deck doesn't read: it has a DTD, which a deck never does."),
            Event::Eof => break,
            Event::Decl(_) | Event::PI(_) | Event::Comment(_) => {}
        }
    }
    ensure!(seen, "That XML file isn't a Cockatrice deck.");
    ensure!(depth == 0, "That Cockatrice deck doesn't read: its end is missing.");
    Ok(list)
}
