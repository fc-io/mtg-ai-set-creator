//! Cards flagged for later review: a card's top-level `flag` field, the
//! note of what to look at (`flag = "Too strong at 3 mana?"`), or
//! `flag = true` without one ([`Card::flag`], `docs/card-format.md`).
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

    /// The flag's note; `None` when the card isn't flagged or the flag has
    /// no note.
    pub fn flag_note(&self) -> Option<&str> {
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

/// The card file `text` flagged with `note` (blank: `flag = true`), the
/// flag's line changed in place when it has one, else added after the
/// top-level fields.
pub fn set_text(text: &str, note: &str) -> anyhow::Result<String> {
    let mut doc: DocumentMut = text.parse()?;
    let note = note.trim();
    let value: toml_edit::Value = if note.is_empty() { true.into() } else { note.into() };
    crate::face_edit::set_value(doc.as_table_mut(), FIELD, value);
    let text = doc.to_string();
    Card::from_toml(&text)?;
    Ok(text)
}

/// The card file `text` without its flag (as it was when it had none).
pub fn clear_text(text: &str) -> anyhow::Result<String> {
    let mut doc: DocumentMut = text.parse()?;
    doc.as_table_mut().remove(FIELD);
    Ok(doc.to_string())
}

/// Flags the card file at `path` with `note` (blank for none).
pub fn set(path: &Path, note: &str) -> anyhow::Result<()> {
    let text = std::fs::read_to_string(path)?;
    write_if_changed(path, &text, set_text(&text, note)?)
}

/// Clears the flag of the card file at `path`.
pub fn clear(path: &Path) -> anyhow::Result<()> {
    let text = std::fs::read_to_string(path)?;
    write_if_changed(path, &text, clear_text(&text)?)
}

/// Flags the card file at `path` (without a note) if it isn't flagged,
/// else clears its flag; whether it is flagged now.
pub fn toggle(path: &Path) -> anyhow::Result<bool> {
    let text = std::fs::read_to_string(path)?;
    let flagged = Card::from_toml(&text)?.is_flagged();
    let new = if flagged { clear_text(&text)? } else { set_text(&text, "")? };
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
    fn reads_notes_and_bare_flags() {
        assert_eq!(Card::from_toml("name = \"A\"\nflag = \"Too strong?\"").unwrap().flag_note(), Some("Too strong?"));
        let bare = Card::from_toml("name = \"A\"\nflag = true").unwrap();
        assert!(bare.is_flagged());
        assert_eq!(bare.flag_note(), None);
        assert!(!Card::from_toml("name = \"A\"\nflag = false").unwrap().is_flagged());
        assert!(!Card::from_toml("name = \"A\"").unwrap().is_flagged());
        // Written back as read, and kept out of `extra`.
        assert!(bare.extra.is_empty());
        assert!(bare.to_toml().contains("flag = true"));
        let noted = Card { flag: Some("Check the cost".into()), ..Card::named("A") };
        assert_eq!(Card::from_toml(&noted.to_toml()).unwrap(), noted);
    }

    #[test]
    fn flag_round_trip_keeps_formatting_and_comments() {
        let flagged = set_text(CARD, "  Too strong at 3 mana?  ").unwrap();
        assert_eq!(
            flagged,
            "# Keep this comment\nname = \"Sky Kite\" # the name\nmana_cost = \"{U}\"\nflag = \"Too strong at 3 mana?\"\n\n[[faces]]\nname = \"Kite Back\"\n"
        );
        let card = Card::from_toml(&flagged).unwrap();
        assert_eq!(card.flag_note(), Some("Too strong at 3 mana?"));
        assert!(card.faces[0].extra.get(FIELD).is_none(), "the card's flag, not a face's");
        // A new note changes the line in place; no note is `true`.
        let renoted = set_text(&flagged, "").unwrap();
        assert!(renoted.contains("mana_cost = \"{U}\"\nflag = true\n\n[[faces]]"), "{renoted}");
        assert_eq!(clear_text(&renoted).unwrap(), CARD);
        assert_eq!(clear_text(CARD).unwrap(), CARD);
    }

    #[test]
    fn toggles_a_file_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sky_kite.toml");
        std::fs::write(&path, CARD).unwrap();
        assert!(toggle(&path).unwrap());
        assert!(std::fs::read_to_string(&path).unwrap().contains("flag = true"));
        set(&path, "Rename?").unwrap();
        assert_eq!(Card::from_toml(&std::fs::read_to_string(&path).unwrap()).unwrap().flag_note(), Some("Rename?"));
        assert!(!toggle(&path).unwrap());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), CARD);
        clear(&path).unwrap();
        assert!(set_text("name = ", "x").is_err());
    }
}
