//! Cards flagged for later review: a card's top-level `flag = true`
//! ([`Card::flag`], `docs/card-format.md`). What to look at is the first
//! comment of the card's review thread ([`crate::reviews`]); the note older
//! versions wrote in the field (`flag = "Too strong at 3 mana?"`) still
//! reads as a flag, and [`crate::flag_notes`] moves it into the thread.
//! Setting or clearing a flag changes only that line of the file
//! (`toml_edit` keeps the rest as written). [`set`], [`clear`] and
//! [`toggle`] work on a card file on disk, for any view with a card's path
//! in hand; the app's tabs edit their text with [`set_text`] and
//! [`clear_text`] instead, so an open tab's edits aren't lost.

use std::path::Path;

use serde::{Deserialize, Deserializer, Serializer};
use toml_edit::DocumentMut;

use crate::Card;

/// The field's name.
pub const FIELD: &str = "flag";

impl Card {
    pub fn is_flagged(&self) -> bool {
        self.flag.is_some()
    }

    /// The note an older version wrote in the flag (`flag = "note"`), not
    /// yet moved into the review thread ([`crate::flag_notes`]); `None`
    /// for `flag = true` or no flag.
    pub fn legacy_flag_note(&self) -> Option<&str> {
        self.flag.as_deref().map(str::trim).filter(|note| !note.is_empty())
    }
}

/// `flag = "note"` as the note, `flag = true` as `""`, `flag = false` as
/// no flag.
pub(crate) fn de<'de, D: Deserializer<'de>>(de: D) -> Result<Option<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Value {
        Note(String),
        On(bool),
    }
    Ok(match Value::deserialize(de)? {
        Value::Note(note) => Some(note),
        Value::On(true) => Some(String::new()),
        Value::On(false) => None,
    })
}

/// A flag without a note is written `flag = true`.
pub(crate) fn ser<S: Serializer>(flag: &Option<String>, ser: S) -> Result<S::Ok, S::Error> {
    match flag.as_deref().map(str::trim) {
        Some("") => ser.serialize_bool(true),
        Some(note) => ser.serialize_str(note),
        None => ser.serialize_none(),
    }
}

/// The card file `text` flagged (`flag = true`), the flag's line changed
/// in place when it has one (an older version's note), else added after
/// the top-level fields.
pub fn set_text(text: &str) -> anyhow::Result<String> {
    let text = flag_text(text)?;
    Card::from_toml(&text)?;
    Ok(text)
}

/// [`set_text`] of any TOML file with a flag: a deck's too
/// ([`crate::play::Library::flag_deck`]).
pub(crate) fn flag_text(text: &str) -> anyhow::Result<String> {
    let mut doc: DocumentMut = text.parse()?;
    crate::face_edit::set_value(doc.as_table_mut(), FIELD, true);
    Ok(doc.to_string())
}

/// The card (or deck) file `text` without its flag (as it was when it had none).
pub fn clear_text(text: &str) -> anyhow::Result<String> {
    let mut doc: DocumentMut = text.parse()?;
    doc.as_table_mut().remove(FIELD);
    Ok(doc.to_string())
}

/// Flags the card file at `path`.
pub fn set(path: &Path) -> anyhow::Result<()> {
    let text = std::fs::read_to_string(path)?;
    write_if_changed(path, &text, set_text(&text)?)
}

/// Clears the flag of the card file at `path`.
pub fn clear(path: &Path) -> anyhow::Result<()> {
    let text = std::fs::read_to_string(path)?;
    write_if_changed(path, &text, clear_text(&text)?)
}

/// Flags the card file at `path` if it isn't flagged,
/// else clears its flag; whether it is flagged now.
pub fn toggle(path: &Path) -> anyhow::Result<bool> {
    let text = std::fs::read_to_string(path)?;
    let flagged = Card::from_toml(&text)?.is_flagged();
    let new = if flagged { clear_text(&text)? } else { set_text(&text)? };
    write_if_changed(path, &text, new)?;
    Ok(!flagged)
}

fn write_if_changed(path: &Path, old: &str, new: String) -> anyhow::Result<()> {
    if new != old {
        crate::project::atomic_write(path, &new)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CARD: &str =
        "# Keep this comment\nname = \"Sky Kite\" # the name\nmana_cost = \"{U}\"\n\n[[faces]]\nname = \"Kite Back\"\n";

    #[test]
    fn reads_flags_and_older_notes() {
        let old = Card::from_toml("name = \"A\"\nflag = \"Too strong?\"").unwrap();
        assert!(old.is_flagged());
        assert_eq!(old.legacy_flag_note(), Some("Too strong?"));
        let bare = Card::from_toml("name = \"A\"\nflag = true").unwrap();
        assert!(bare.is_flagged());
        assert_eq!(bare.legacy_flag_note(), None);
        assert!(!Card::from_toml("name = \"A\"\nflag = false").unwrap().is_flagged());
        assert!(!Card::from_toml("name = \"A\"").unwrap().is_flagged());
        // Written back as read, and kept out of `extra`.
        assert!(bare.extra.is_empty());
        assert!(bare.to_toml().contains("flag = true"));
        assert_eq!(Card::from_toml(&old.to_toml()).unwrap(), old);
    }

    #[test]
    fn flag_round_trip_keeps_formatting_and_comments() {
        let flagged = set_text(CARD).unwrap();
        assert_eq!(
            flagged,
            "# Keep this comment\nname = \"Sky Kite\" # the name\nmana_cost = \"{U}\"\nflag = true\n\n[[faces]]\nname = \"Kite Back\"\n"
        );
        let card = Card::from_toml(&flagged).unwrap();
        assert!(card.is_flagged());
        assert!(card.faces[0].extra.get(FIELD).is_none(), "the card's flag, not a face's");
        // An older note's line becomes `true` in place.
        let old = flagged.replace("flag = true", "flag = \"Too strong?\"");
        assert_eq!(set_text(&old).unwrap(), flagged);
        assert_eq!(clear_text(&flagged).unwrap(), CARD);
        assert_eq!(clear_text(CARD).unwrap(), CARD);
    }

    #[test]
    fn toggles_a_file_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sky_kite.toml");
        std::fs::write(&path, CARD).unwrap();
        assert!(toggle(&path).unwrap());
        assert!(std::fs::read_to_string(&path).unwrap().contains("flag = true"));
        set(&path).unwrap();
        assert!(!toggle(&path).unwrap());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), CARD);
        clear(&path).unwrap();
        assert!(set_text("name = ").is_err());
    }
}
