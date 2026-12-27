//! A deck collection's format: which cards its decks may use, by the sets
//! they come from. There are no built-in formats and no rotation: it is the
//! combination of sets the person picks. Several collections may have the
//! same one. It is a file of its own in the collection's folder, beside
//! `collection.toml` ([`super::collections`]):
//!
//! ```toml
//! # collections/Nordic/format.toml
//! sets = ["SWE", "NOR"]
//! ```
//!
//! and, once shared, what its sets are called ([`super::share`]). Reading
//! never fails hard: one that doesn't read has no sets, with why
//! ([`Format::error`]), and is never written over until its sets are
//! changed; fields this version doesn't know are kept.
//!
//! Before deck collections the folder was called the format, and its name
//! was in this file ([`Format::old_name`], [`super::layout`]).

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::Collection;
use crate::decks::{self as files, DeckFile, Part};

/// A collection's format, in its folder.
pub const FORMAT_FILE: &str = "format.toml";
const MAX_SETS: usize = 100;

const HEADER: &str =
    "# The format of the decks beside this file: the codes of the sets their cards\n# may come from.\n";

/// The sets the decks of a collection may use.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Format {
    /// The codes of its sets ([`super::Sets`]), in the order picked.
    #[serde(default)]
    pub sets: Vec<String>,
    /// The collection's name, where it was before `collection.toml`: read
    /// from there only while that isn't made, never written.
    #[serde(default, rename = "name", skip_serializing)]
    pub old_name: Option<String>,
    /// Why its `format.toml` doesn't read; it then has no sets.
    #[serde(skip)]
    pub error: Option<String>,
    /// The sets here a shared one is known to mean ([`super::share`]):
    /// their folders by code.
    #[serde(skip)]
    pub known: BTreeMap<String, PathBuf>,
    /// Fields this version doesn't know are kept as they were.
    #[serde(flatten)]
    pub extra: BTreeMap<String, toml::Value>,
}

impl Format {
    /// A format of the sets with `codes`.
    pub fn of(codes: &[String]) -> Format {
        Format { sets: unique(codes), ..Format::default() }
    }

    /// Whether a card key (`SWE:shock`) is of one of its sets.
    pub fn allows(&self, key: &str) -> bool {
        files::split_key(key).is_some_and(|(code, _)| self.sets.iter().any(|set| set == code))
    }

    /// A `format.toml`'s text read. Never fails: one that doesn't read has
    /// no sets, with why.
    pub fn parse(text: &str) -> Format {
        match toml::from_str::<Format>(text) {
            Ok(mut format) => {
                format.sets = unique(&format.sets);
                format.sets.retain(|code| super::sets::is_code(code));
                format.sets.truncate(MAX_SETS);
                format
            }
            Err(err) => Format { error: Some(format!("{FORMAT_FILE} doesn't read: {err}")), ..Format::default() },
        }
    }

    pub fn to_toml(&self) -> String {
        format!("{HEADER}\n{}", toml::to_string_pretty(self).unwrap_or_default())
    }
}

/// Codes once each, in their order.
pub(super) fn unique(codes: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for code in codes {
        if !out.contains(code) {
            out.push(code.clone());
        }
    }
    out
}

/// A legality lint: a card a deck holds that isn't of its format's sets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Illegal {
    pub part: Part,
    /// The card's key, `DAN:shock`.
    pub key: String,
    pub message: String,
}

/// The cards of `deck` (in every section) that the sets of `collection`'s
/// format don't have: a card of another set, or a line without a set code.
/// `names` gives a card's name by key, where known.
pub fn legality(deck: &DeckFile, collection: &Collection, names: impl Fn(&str) -> Option<String>) -> Vec<Illegal> {
    let format = &collection.format;
    let mut out = Vec::new();
    for part in Part::ALL {
        for line in deck.lines(part).0 {
            let key = line.key();
            // One with only a name is hinted at as that ([`files::HintKind`]).
            if format.allows(&key) || files::name_of(&key).is_some() {
                continue;
            }
            let card = names(&key).map_or_else(|| key.clone(), |name| format!("{name} ({key})"));
            let why = match &line.set {
                Some(code) => format!("{code} isn't one of its format's sets ({})", format.sets.join(", ")),
                None => "the line names no set".to_owned(),
            };
            let message = format!("{card} in {} isn't legal in {}: {why}.", part.title(), collection.name);
            out.push(Illegal { part, key, message });
        }
    }
    out
}
