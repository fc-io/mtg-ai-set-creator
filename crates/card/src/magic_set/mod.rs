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

use crate::SetMeta;

pub mod cover;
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
/// written = 2
/// ```
pub const MARK: &str = "scryfall";

/// Why a set with the mark isn't uploaded.
pub const NOT_SHAREABLE: &str = "This set has real Magic cards from Scryfall, which can't be republished, so it can't \
                                 be shared on GitHub. Others can add the same set from Scryfall in their own app.";

/// The code at Scryfall of a set from there, by its `set.toml`.
pub fn scryfall_code(set: &SetMeta) -> Option<&str> {
    set.extra.get(MARK)?.get("set")?.as_str()
}

/// In the mark: how many printings Scryfall had of the set when its cards
/// were fetched. More by now, and the set can be updated.
const PRINTINGS: &str = "printings";

/// In the mark: how the cards were written, by this version's number.
const WRITTEN: &str = "written";
/// 2: ability words in italics.
const VERSION: i64 = 2;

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

/// `set.toml`'s `text` with `printings` as the number fetched.
pub fn with_printings(text: &str, printings: usize) -> anyhow::Result<String> {
    let mut doc: toml_edit::DocumentMut = text.parse()?;
    doc[MARK][PRINTINGS] = toml_edit::value(printings as i64);
    doc[MARK][WRITTEN] = toml_edit::value(VERSION);
    Ok(doc.to_string())
}

/// Whether the set in `root` is from Scryfall. A `set.toml` that doesn't
/// read counts by its text: a slip in it doesn't make the set shareable.
pub fn is_real(root: &Path) -> bool {
    // Never a pipe, which would wait for ever.
    let Ok(text) = crate::platform::read_text(&root.join(crate::project::SET_FILE)) else { return false };
    match toml::from_str::<toml::Table>(&text) {
        Ok(table) => table.contains_key(MARK),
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
