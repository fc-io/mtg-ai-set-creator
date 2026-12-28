//! A permanent ID for each card in Cockatrice: the `uuid` of its printing
//! in the set's export ([`crate::cockatrice`]) and in a deck's `.cod`
//! ([`crate::deck_list::export`]). Cockatrice makes one card of all cards of
//! a name, whatever their sets, and picks among its printings by that ID.
//!
//! Nothing is written for it: it is made of what a card already keeps.
//!
//! - **The set** is known by the first commit of its history
//!   ([`History::first_commit`]). Sharing a set on GitHub moves its history
//!   along, so everyone who has the set has that commit; Duplicate Set
//!   starts a new history ([`crate::duplicate`]), so the copy's IDs are its
//!   own. A set without a history has no IDs.
//! - **The card** is known by its id ([`crate::card_ids`]), its file's name,
//!   as decks know it: that stays when its name, number, text, art or folder
//!   changes. Renaming the *file* makes it another card, as it does for a
//!   deck.
//! - **The side** of a double-faced card, which Cockatrice has as a card of
//!   its own, by its place.

use std::path::Path;

use crate::cockatrice::{EXPORT_DIR, set_code};
use crate::history::History;
use crate::{SetMeta, magic_set};

/// Never change this, nor how [`SetIds::card`] uses it: every ID would.
const CONTEXT: &str = "mtg-ai-set-creator 2026-12-28 cockatrice printing";

/// The IDs of one set's cards.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetIds(String);

impl SetIds {
    /// Those of the set at `root`; `None` without a history to know it by.
    pub fn of(root: &Path) -> Option<SetIds> {
        let first = History::open_existing(root).ok()?.first_commit().ok()??;
        Some(SetIds::from_first_commit(&first))
    }

    pub(crate) fn from_first_commit(id: &str) -> SetIds {
        SetIds(id.to_owned())
    }

    /// The ID of the side `face` (0 the front, or the whole card) of the
    /// card `id` ([`crate::card_ids`]), as a UUID of version 8, the one for
    /// IDs made in a way of one's own.
    pub fn card(&self, id: &str, face: usize) -> String {
        let hash = blake3::derive_key(CONTEXT, format!("{}\0{id}\0{face}", self.0).as_bytes());
        let mut bytes: [u8; 16] = std::array::from_fn(|ix| hash[ix]);
        bytes[6] = bytes[6] & 0x0f | 0x80;
        bytes[8] = bytes[8] & 0x3f | 0x80;
        let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        [&hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..]].join("-")
    }
}

/// Whether a deck's `.cod` names the printings of `set` by ID. Not those of
/// a real Magic set: Cockatrice has the cards itself, by Scryfall's IDs,
/// which our files don't keep. An ID it doesn't know would only make it pass
/// over the printing the person prefers.
pub(crate) fn in_decks(set: &SetMeta) -> bool {
    !set.extra.contains_key(magic_set::MARK)
}

/// Whether the export in the folder of the set at `root` has all of
/// `uuids`: one made before cards had IDs, or before a card was, doesn't.
pub fn exported<'a>(root: &Path, set: &SetMeta, mut uuids: impl Iterator<Item = &'a String>) -> bool {
    let file = root.join(EXPORT_DIR).join(format!("{}.xml", set_code(set)));
    let xml = crate::platform::read_text(&file).unwrap_or_default();
    uuids.all(|uuid| xml.contains(uuid.as_str()))
}

#[cfg(test)]
#[path = "cockatrice_ids_tests.rs"]
mod tests;
