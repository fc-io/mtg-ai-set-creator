//! Real Magic sets, their cards and art from Scryfall
//! (<https://scryfall.com>): what its answers hold ([`scryfall`]), how a
//! card of it becomes one of a set's files ([`mapped`]), and the mark such
//! a set has in its `set.toml` ([`MARK`]), by which it is never uploaded
//! ([`check_shareable`]).
//!
//! The cards are Wizards of the Coast's. Scryfall gives their data and
//! images to people's own tools, and asks that it isn't republished; and
//! that who shows a card's art names its artist and copyright. So each
//! card has its `artist`, the set its `copyright` line, and a set with the
//! mark can't be shared on GitHub: whoever wants it adds it from Scryfall
//! too. No network here: the app downloads (`crates/app/src/magic_set/`).

use std::path::Path;

use anyhow::ensure;

use crate::{Card, SetMeta};

pub mod bulk;
pub mod cover;
pub mod managed;
mod map;
pub mod scryfall;

pub use map::{Art, Mapped, mapped};

/// `set.toml`'s table for a set from Scryfall: `[scryfall]`, with the
/// set's code there.
///
/// ```toml
/// [scryfall]
/// set = "dsk"
/// printings = 417
/// written = 3
/// released = "2024-09-27"
/// ```
pub const MARK: &str = "scryfall";

/// A card's field for its Scryfall ID.
pub const ID: &str = "scryfall_id";

/// Why a set with the mark isn't uploaded.
pub const NOT_SHAREABLE: &str = "This set has real Magic cards from Scryfall, which can't be republished, so it can't \
                                 be shared on GitHub. Others can add the same set from Scryfall in their own app.";

/// The code at Scryfall of a set from there, by its `set.toml`.
pub fn scryfall_code(set: &SetMeta) -> Option<&str> {
    set.extra.get(MARK)?.get("set")?.as_str()
}

/// The set code by which other programs know the cards of a set from
/// Scryfall, whatever it is called here.
pub fn known_as(set: &SetMeta) -> Option<String> {
    scryfall_code(set).map(str::to_ascii_uppercase).filter(|code| code.bytes().all(|b| b.is_ascii_alphanumeric()))
}

/// Whether `id` is written as Scryfall's IDs are: a UUID.
pub fn is_id(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(ix, b)| match ix {
            8 | 13 | 18 | 23 => b == b'-',
            _ => matches!(b, b'0'..=b'9' | b'a'..=b'f'),
        })
}

/// A card file's `text` with the Scryfall IDs of `new`, the same card as it
/// is mapped now, where it has none; the rest as it was.
pub fn with_ids(text: &str, new: &Card) -> anyhow::Result<String> {
    let mut doc: toml_edit::DocumentMut = text.parse()?;
    let mut changed = false;
    if let Some(id) = new.scryfall_id.as_deref().filter(|_| !doc.contains_key(ID)) {
        doc.insert(ID, toml_edit::value(id));
        changed = true;
    }
    let faces = doc.get_mut("faces").and_then(|faces| faces.as_array_of_tables_mut());
    for face in faces.into_iter().flat_map(|faces| faces.iter_mut()) {
        let name = face.get("name").and_then(|name| name.as_str()).unwrap_or_default().to_owned();
        let of = new.faces.iter().find(|of| of.name == name);
        if let Some(id) = of.and_then(|of| of.scryfall_id.as_deref()).filter(|_| !face.contains_key(ID)) {
            face.insert(ID, toml_edit::value(id));
            changed = true;
        }
    }
    Ok(if changed { doc.to_string() } else { text.to_owned() })
}

/// A card file's `text` without Scryfall IDs: a copy is no longer that
/// printing. As it was when it has none, or doesn't read.
pub fn without_ids(text: &str) -> String {
    let Ok(mut doc) = text.parse::<toml_edit::DocumentMut>() else { return text.to_owned() };
    let mut changed = doc.remove(ID).is_some();
    changed |= doc.remove("scryfall_oracle_id").is_some();
    if let Some(faces) = doc.get_mut("faces").and_then(|faces| faces.as_array_of_tables_mut()) {
        for face in faces.iter_mut() {
            changed |= face.remove(ID).is_some();
        }
    }
    if changed { doc.to_string() } else { text.to_owned() }
}

/// In the mark: how many printings Scryfall had of the set when its cards
/// were fetched. More by now, and the set can be updated.
const PRINTINGS: &str = "printings";

/// In the mark: how the cards were written, by this version's number.
const WRITTEN: &str = "written";
/// 2: ability words in italics. 3: with their Scryfall IDs.
const VERSION: i64 = 3;

/// In the mark: the day the set came out, where Scryfall says.
const RELEASED: &str = "released";

/// When a set from Scryfall came out, to sort by: "2024-09-27", or only the
/// year ("2024", from its copyright line) for one an earlier version
/// downloaded. `None` for any other set.
pub fn released(set: &SetMeta) -> Option<String> {
    let mark = set.extra.get(MARK)?;
    if let Some(day) = mark.get(RELEASED).and_then(|day| day.as_str()) {
        return Some(day.to_owned());
    }
    let mut numbers = set.copyright.split(|c: char| !c.is_ascii_digit());
    Some(numbers.find(|number| number.len() == 4).unwrap_or_default().to_owned())
}

/// How many printings Scryfall had of the set last time.
pub fn printings_then(set: &SetMeta) -> Option<usize> {
    usize::try_from(set.extra.get(MARK)?.get(PRINTINGS)?.as_integer()?).ok()
}

/// Whether Update Set has something for a set of which Scryfall has
/// `printings` now: more of them, or texts an earlier version wrote less
/// like the cards.
pub fn can_update(set: &SetMeta, printings: usize) -> bool {
    let written = set.extra.get(MARK).and_then(|mark| mark.get(WRITTEN)?.as_integer()).unwrap_or(1);
    scryfall_code(set).is_some() && (written < VERSION || printings_then(set).is_none_or(|then| printings > then))
}

/// `set.toml`'s `text` with `info`'s number of printings as the one fetched,
/// and the day it came out.
pub fn with_fetched(text: &str, info: &scryfall::SetInfo) -> anyhow::Result<String> {
    let mut doc: toml_edit::DocumentMut = text.parse()?;
    doc[MARK][PRINTINGS] = toml_edit::value(info.card_count as i64);
    doc[MARK][WRITTEN] = toml_edit::value(VERSION);
    if !info.released_at.is_empty() {
        doc[MARK][RELEASED] = toml_edit::value(info.released_at.as_str());
    }
    Ok(doc.to_string())
}

/// Whether the set in `root` is from Scryfall. A `set.toml` that doesn't
/// read counts by its text: a slip in it doesn't make the set shareable.
pub fn is_real(root: &Path) -> bool {
    if managed::registered(root) {
        return true;
    }
    // Never a pipe, which would wait for ever.
    let Ok(text) = crate::platform::read_text(&root.join(crate::project::SET_FILE)) else { return false };
    match toml::from_str::<toml::Table>(&text) {
        Ok(table) => table.contains_key(MARK) || table.contains_key(managed::COPY),
        Err(_) => text.lines().any(|line| line.trim_start().starts_with("[scryfall")),
    }
}

/// An error for a set that may not be uploaded: the one check of every way
/// a set goes to GitHub (sharing, publishing, syncing, Force Sync).
pub fn check_shareable(root: &Path) -> anyhow::Result<()> {
    ensure!(!is_real(root), NOT_SHAREABLE);
    Ok(())
}

/// The `set.toml` of a set from Scryfall, called by `code` here.
pub fn set_meta(info: &scryfall::SetInfo, code: &str) -> SetMeta {
    let year = info.released_at.get(..4).filter(|year| year.bytes().all(|b| b.is_ascii_digit()));
    let mut mark = toml::Table::from_iter([("set".to_owned(), toml::Value::String(info.code.clone()))]);
    mark.insert(PRINTINGS.to_owned(), toml::Value::Integer(info.card_count as i64));
    mark.insert(WRITTEN.to_owned(), toml::Value::Integer(VERSION));
    if !info.released_at.is_empty() {
        mark.insert(RELEASED.to_owned(), toml::Value::String(info.released_at.clone()));
    }
    SetMeta {
        name: info.name.clone(),
        code: code.to_owned(),
        description: format!("{}, with its cards and art from Scryfall.", info.name),
        copyright: match year {
            Some(year) => format!("™ & © {year} Wizards of the Coast"),
            None => "™ & © Wizards of the Coast".to_owned(),
        },
        extra: [(MARK.to_owned(), toml::Value::Table(mark))].into_iter().collect(),
        ..SetMeta::default()
    }
}

#[cfg(test)]
mod tests;
