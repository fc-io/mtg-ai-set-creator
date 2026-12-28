//! How a card is written in a list of text so that Cockatrice, which such a
//! list is pasted into, reads it as that card.
//!
//! Cockatrice (3.0.2, and its master of December 2026) takes some of a
//! pasted name for something else: what is in `[ ]` or `{ }`, in `( )` at
//! the start or around digits, a `(CODE) 12`, and any `/` or `|`, which
//! part two faces. Then it looks for a card of the name; without one, for
//! a card with the same letters a to z and digits, whatever is between
//! them ([`letters`]). So a name it would misread is written without those
//! signs ([`written`]): `And/Or` as `And Or`, which it finds by its
//! letters, as [`super::matching`] does. `cockatrice_tests.rs` holds this
//! against a reader that follows Cockatrice's rules.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use regex::Regex;

/// `name` as a list has it: itself, on one line, unless Cockatrice or our
/// own reader would take a part of it for something else.
pub(super) fn written(name: &str) -> String {
    // At the start, around digits or nothing, before a number, a mark of
    // Cockatrice's, and a last word in capitals (our own reader's code).
    static BRACKETS: LazyLock<Regex> = LazyLock::new(|| {
        let pattern = r"^\(|\([0-9]*\)|\([^()]*\)\s*[0-9]|\([^()]*\)\s+\w+-[0-9]|\(Transform\)|\s\([A-Z0-9_-]+\)$";
        Regex::new(pattern).expect("a pattern")
    });
    let name = one_line(name);
    let brackets = BRACKETS.is_match(&name);
    let foil = ["*f*", "*e*"].iter().any(|mark| name.to_lowercase().ends_with(mark));
    let plain = |text: &str| -> String {
        let sign = |c: char| match c {
            '[' | ']' | '{' | '}' | '|' | '/' => true,
            '(' | ')' => brackets,
            '*' => foil,
            _ => false,
        };
        text.chars().map(|c| if sign(c) { ' ' } else { c }).collect()
    };
    // The first `//` parts two faces, which Cockatrice reads as such.
    let out = match name.split_once("//") {
        Some((first, second)) => format!("{}//{}", plain(first), plain(second)),
        None => plain(&name),
    };
    let out = one_line(&out);
    // Nothing but signs: no better without them.
    if out.is_empty() { name } else { out }
}

fn one_line(name: &str) -> String {
    let plain: String = name.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether Cockatrice reads a collector number as it is: digits, and signs
/// after them. Of `12a` and `12/280` it reads 12 and `12/`, which are other
/// cards' numbers or none's.
pub(super) fn reads_number(number: &str) -> bool {
    let signs = number.trim_start_matches(|c: char| c.is_ascii_digit());
    signs.len() < number.len() && !signs.contains(|c: char| c.is_ascii_alphanumeric() || c == '_' || c.is_whitespace())
}

/// The letters a to z and digits of `name`, of the first of its faces: what
/// Cockatrice compares of a name no card has. It has no plain letter for
/// `ø` and its like, which are left out.
fn letters(name: &str) -> String {
    let first = name.split("//").next().unwrap_or_default().to_lowercase();
    let known: String = first.chars().filter(|c| !"øđłßþðœħŧŋı".contains(*c)).collect();
    crate::fold::fold(&known).to_lowercase().chars().filter(char::is_ascii_alphanumeric).collect()
}

/// The names of Cockatrice's cards, as far as they are known here: those
/// that exporting the deck's sets writes.
#[derive(Default)]
pub(super) struct Names {
    names: BTreeSet<String>,
    by_letters: BTreeMap<String, BTreeSet<String>>,
}

impl Names {
    pub(super) fn new(names: impl Iterator<Item = String>) -> Names {
        let mut out = Names::default();
        for name in names {
            out.by_letters.entry(letters(&name)).or_default().insert(name.clone());
            out.names.insert(name);
        }
        out
    }

    /// Whether Cockatrice finds the card `name` when a list has it as
    /// `text`: by its name, or as the only one of its letters.
    pub(super) fn finds(&self, name: &str, text: &str) -> bool {
        let read = text.replace('’', "'").replace('Æ', "Ae").replace('æ', "ae");
        let faces: Vec<&str> = read.split("//").map(str::trim).collect();
        let read = faces.join(" // ");
        if read == name {
            return true;
        }
        let letters = letters(name);
        let others = self.by_letters.get(&letters).is_some_and(|names| names.iter().any(|other| other != name));
        !letters.is_empty() && !others && !self.names.contains(&read)
    }
}
