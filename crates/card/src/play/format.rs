//! A deck collection's format: which cards its decks may use, by the sets
//! they come from, optionally with a dated [preset](super::official)
//! for card legality and set updates. Several collections may have the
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

const HEADER: &str =
    "# The format of the decks beside this file: the codes of the sets their cards\n# may come from.\n";

/// The sets the decks of a collection may use.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Format {
    /// The codes of its sets ([`super::Sets`]), in the order picked.
    #[serde(default)]
    pub sets: Vec<String>,
    /// Omitted for a collection of hand-picked sets with no official card rules.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub official: Option<super::official::Applied>,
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
    /// The Play library's limit. Vintage alone needs more than 100 sets.
    pub const MAX_SETS: usize = super::sets::MAX_SETS;

    /// A format of the sets with `codes`.
    pub fn of(codes: &[String]) -> Format {
        Format { sets: unique(codes), ..Format::default() }
    }

    /// Whether a card key (`SWE:shock`) is of one of its sets.
    pub fn allows(&self, key: &str) -> bool {
        files::split_key(key).is_some_and(|(code, _)| self.sets.iter().any(|set| set == code))
    }

    /// [`Self::allows`] for many keys: its sets looked up in a hash set,
    /// not one by one (a format may have 500).
    pub fn allowed(&self) -> Allowed<'_> {
        Allowed(self.sets.iter().map(String::as_str).collect())
    }

    /// A `format.toml`'s text read. Never fails: one that doesn't read has
    /// no sets, with why.
    pub fn parse(text: &str) -> Format {
        match toml::from_str::<Format>(text) {
            Ok(mut format) => {
                format.sets = unique(&format.sets);
                format.sets.retain(|code| super::sets::is_code(code));
                format.sets.truncate(Self::MAX_SETS);
                format
            }
            Err(err) => Format { error: Some(format!("{FORMAT_FILE} doesn't read: {err}")), ..Format::default() },
        }
    }

    pub fn to_toml(&self) -> String {
        format!("{HEADER}\n{}", toml::to_string_pretty(self).unwrap_or_default())
    }
}

/// A format's sets, to ask of many cards whether it allows them
/// ([`Format::allowed`]).
#[derive(Clone, Debug)]
pub struct Allowed<'a>(std::collections::HashSet<&'a str>);

impl Allowed<'_> {
    /// Whether a card key (`SWE:shock`) is of one of the sets.
    pub fn allows(&self, key: &str) -> bool {
        files::split_key(key).is_some_and(|(code, _)| self.0.contains(code))
    }

    /// Whether a set code is one of them.
    pub fn has(&self, code: &str) -> bool {
        self.0.contains(code)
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

/// A legality lint: outside the format, banned or over the restricted limit.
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
    let mut out = format.preset().map(|rules| rules.check(deck, &names)).unwrap_or_default();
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

/// A set of a format as the card filter offers it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SetChoice {
    /// The library's code for it.
    pub code: String,
    pub name: String,
}

impl SetChoice {
    /// "DMU Dominaria United".
    pub fn label(&self) -> String {
        format!("{} {}", self.code, self.name).trim_end().to_owned()
    }
}

impl Format {
    /// Its sets that are on this computer, for the card filter to offer: the
    /// person's own first, as the format lists them, then Magic's, the newest
    /// first. Reads each set's `set.toml`.
    pub fn set_choices(&self, sets: &super::Sets) -> Vec<SetChoice> {
        let mut choices = Vec::new();
        for code in &self.sets {
            let Some(set) = sets.get(code).filter(|set| !set.is_missing()) else { continue };
            let released = crate::magic_set::released(&crate::project::load_set(&set.path).unwrap_or_default());
            choices.push((released, SetChoice { code: code.clone(), name: set.name.trim().to_owned() }));
        }
        // Stable: own sets, and sets of the same day, stay as listed.
        choices.sort_by(|(a, _), (b, _)| a.is_some().cmp(&b.is_some()).then_with(|| b.cmp(a)));
        choices.into_iter().map(|(_, choice)| choice).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::Format;
    use crate::play::{Candidate, Library};

    #[test]
    fn the_filter_offers_own_sets_first_then_magics_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        let magic = |day: &str| format!("[scryfall]\nset = 'x'\nreleased = '{day}'\n");
        let sets = [
            ("ICE", "Ice Age", magic("1995-06-03")),
            ("SWE", "Swedish Folk Tales", String::new()),
            ("DSK", "Duskmourn", magic("2024-09-27")),
            // From an earlier version: only a year is known.
            ("DMU", "Dominaria United", "copyright = '© 2022 Wizards'\n[scryfall]\nset = 'dmu'\n".to_owned()),
            ("NOR", "Nordic", String::new()),
            ("GON", "Gone", magic("2025-01-01")),
        ];
        let candidates = sets.map(|(code, name, more)| {
            let path = dir.path().join(name);
            std::fs::create_dir_all(&path).unwrap();
            std::fs::write(path.join("set.toml"), format!("name = '{name}'\ncode = '{code}'\n{more}")).unwrap();
            Candidate { path, name: name.into(), code: code.into() }
        });
        let library = Library::open(&dir.path().join("play")).unwrap();
        library.register(&candidates).unwrap();
        std::fs::remove_dir_all(dir.path().join("Gone")).unwrap();
        let format = Format::of(&["ICE", "SWE", "GON", "DMU", "DSK", "NOR", "ZZZ"].map(String::from));
        let labels: Vec<String> = format.set_choices(&library.sets().0).iter().map(|set| set.label()).collect();
        assert_eq!(
            labels,
            ["SWE Swedish Folk Tales", "NOR Nordic", "DSK Duskmourn", "DMU Dominaria United", "ICE Ice Age"],
            "none that isn't here"
        );
    }
}
