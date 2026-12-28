//! Finding a format's cards by the start of a name or a part of one, as it
//! is typed ([`Names`]): a deck's Quick add. By the English name and the one
//! in the set's language, whole or a face's, without case, accents and
//! signs. The five basic lands are always there. The best comes first: the
//! very name, then a name that starts so, a word of one that does, one with
//! it inside; and only when there is none of these, one with a typo or two.
//!
//! `4 shock` and `4x shock` ask for four; a card whose own name starts with
//! the number comes before that reading.
//!
//! The names are made ready once, off the main thread; a search then only
//! compares: some milliseconds for 30 000 cards, all of Magic's.
use std::collections::BTreeMap;

use super::matching::normal;
use crate::decks::{self, MAX_COUNT, Slot};
use crate::draft::deck::BASICS;
use crate::game::setup;
use crate::{Card, SetMeta, stats};

/// A name with a typo is at this rank and the typos.
const TYPO: u8 = 4;

/// The names of a format's cards, ready to be searched.
#[derive(Clone, Debug, Default)]
pub struct Names {
    /// By name, those of one name by set.
    cards: Vec<Named>,
}

#[derive(Clone, Debug)]
struct Named {
    slot: Slot,
    /// As it is shown.
    label: String,
    names: Vec<Name>,
}

#[derive(Clone, Debug)]
struct Name {
    text: String,
    letters: u64,
    /// The face it is, `0` for the whole card's.
    face: usize,
}

/// A card found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    pub slot: Slot,
    /// The face whose name was found, 0 the front.
    pub face: usize,
    /// How many were asked for.
    pub count: u32,
}

/// A name's words of letters and digits, one space between, no accents, in
/// lower case: `Urza's Saga` is `urzas saga`. One of only signs as it is.
fn plain(name: &str) -> String {
    let normal = normal(name);
    let mut out = String::with_capacity(normal.len());
    for c in normal.chars().filter(|&c| c != '\'') {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    if out.is_empty() { normal } else { out }
}

/// Which letters a text has, a bit for each: those of other scripts share
/// some.
fn letters(text: &str) -> u64 {
    text.chars().filter(|c| *c != ' ').fold(0, |set, c| {
        let bit = match c {
            'a'..='z' => c as u32 - 'a' as u32,
            '0'..='9' => 26 + c as u32 - '0' as u32,
            c => 36 + c as u32 % 28,
        };
        set | 1 << bit
    })
}

/// `4 shock`, `4x shock`: the count, and the rest.
fn counted(text: &str) -> Option<(u32, &str)> {
    let text = text.trim_start();
    let digits = text.find(|c: char| !c.is_ascii_digit())?;
    let count = text[..digits].parse().ok().filter(|count| (1..=MAX_COUNT).contains(count))?;
    let rest = &text[digits..];
    let rest = rest.strip_prefix(['x', 'X', '×']).unwrap_or(rest);
    let name = rest.trim();
    (rest.starts_with(char::is_whitespace) && !name.is_empty()).then_some((count, name))
}

/// Where the words of a name start.
fn words(text: &str) -> impl Iterator<Item = usize> {
    std::iter::once(0).chain(text.match_indices(' ').map(|(at, _)| at + 1))
}

impl Name {
    fn new(name: &str, face: usize) -> Name {
        let text = plain(name);
        Name { letters: letters(&text), text, face }
    }

    /// How well it fits `query`, less being better.
    fn rank(&self, query: &str, letters: u64) -> Option<u8> {
        if letters & !self.letters != 0 {
            return None;
        }
        let at = self.text.find(query)?;
        if at == 0 {
            return Some(if self.text.len() == query.len() { 0 } else { 1 });
        }
        Some(if words(&self.text).skip(1).any(|at| self.text[at..].starts_with(query)) { 2 } else { 3 })
    }

    /// The typos in `query`, if some word and what follows starts with it
    /// but for at most `most`.
    fn typos(&self, query: &[char], letters: u64, most: usize) -> Option<usize> {
        // Each letter it doesn't have is a typo.
        if (letters & !self.letters).count_ones() as usize > most {
            return None;
        }
        words(&self.text).filter_map(|at| distance(query, &self.text[at..], most)).min()
    }
}

/// The longest text looked for with typos.
const LONGEST: usize = 40;

/// How many letters to add, take out, change or swap with the next to make
/// `query` some start of `text`, if at most `most` (1 or 2). It is asked for
/// every word of every card: only the places at most `most` letters apart
/// are looked at, and nothing is allocated.
fn distance(query: &[char], text: &str, most: usize) -> Option<usize> {
    // A row holds the places from `i - most` to `i + most` of the text.
    const ROW: usize = 5;
    let (wide, far) = (2 * most + 1, most as u8 + 1);
    let mut own = ['\0'; LONGEST + 2];
    let mut len = 0;
    for (to, c) in own.iter_mut().zip(text.chars()).take(query.len() + most) {
        *to = c;
        len += 1;
    }
    let (mut before, mut last) = ([far; ROW], [far; ROW]);
    for (at, n) in last.iter_mut().enumerate().take(wide).skip(most) {
        *n = if at - most <= len { (at - most) as u8 } else { far };
    }
    for (i, &c) in (1..).zip(query) {
        let mut row = [far; ROW];
        for at in 0..wide {
            // The place in the text, 0 before its first letter.
            let Some(j) = (i + at).checked_sub(most).filter(|&j| j <= len) else { continue };
            let mut least = far;
            if at + 1 < wide {
                least = least.min(last[at + 1] + 1);
            }
            if at > 0 {
                least = least.min(row[at - 1] + 1);
            }
            if j > 0 {
                least = least.min(last[at] + u8::from(c != own[j - 1]));
            }
            if i > 1 && j > 1 && c == own[j - 2] && query[i - 2] == own[j - 1] {
                least = least.min(before[at] + 1);
            }
            row[at] = least;
        }
        // No way back from here, nor by a swap over it.
        if row.iter().chain(&last).all(|&n| n >= far) {
            return None;
        }
        before = std::mem::replace(&mut last, row);
    }
    last.into_iter().min().filter(|&n| n < far).map(usize::from)
}

impl Names {
    /// The names of those of `cards` in the sets with the codes `sets`
    /// (`None`: in any), and of the basic lands. `metas` are the sets'
    /// settings, by code. A set's own ordinary basic land is the basic.
    pub fn new(cards: &BTreeMap<String, Card>, metas: &BTreeMap<String, SetMeta>, sets: Option<&[String]>) -> Names {
        let mut basics: Vec<Named> = (0..BASICS.len())
            .map(|i| {
                let label = decks::basic_name(i).to_owned();
                Named { slot: Slot::Basic(i), names: vec![Name::new(&label, 0)], label }
            })
            .collect();
        let mut out = Names::default();
        for (key, card) in cards {
            let Some((code, _)) = decks::split_key(key) else { continue };
            if setup::is_token(card) || sets.is_some_and(|sets| !sets.iter().any(|set| set == code)) {
                continue;
            }
            let locale = metas.get(code).map(|meta| &meta.locale);
            let label = locale.map_or_else(|| card.full_name(), |locale| locale.full_name(card));
            let mut names = vec![Name::new(&label, 0), Name::new(&card.full_name(), 0)];
            if !card.faces.is_empty() {
                let english = card.face_names().into_iter().map(str::to_owned).collect();
                for faces in [label.split(" // ").map(str::to_owned).collect::<Vec<_>>(), english] {
                    names.extend(faces.iter().enumerate().map(|(face, name)| Name::new(name, face)));
                }
            }
            let mut seen = Vec::new();
            names.retain(|name| {
                let new = !name.text.is_empty() && !seen.contains(&name.text);
                seen.push(name.text.clone());
                new
            });
            match BASICS.iter().position(|basic| *basic == card.name).filter(|_| stats::is_basic_land(card)) {
                Some(basic) => {
                    let known = &mut basics[basic].names;
                    names.retain(|name| !known.iter().any(|known| known.text == name.text));
                    known.extend(names);
                }
                None => out.cards.push(Named { slot: Slot::Card(key.clone()), label, names }),
            }
        }
        out.cards.extend(basics);
        // Those of one name stay by key, so by set.
        out.cards.sort_by_cached_key(|card| plain(&card.label));
        out
    }

    /// The cards `text` may mean, the best first; none for no text.
    pub fn search(&self, text: &str) -> Vec<Match> {
        let whole = plain(text);
        if whole.is_empty() {
            return Vec::new();
        }
        let mut found = self.ranked(&whole);
        let counted = counted(text).map(|(count, name)| (count, plain(name)));
        let mut out = Vec::new();
        if let Some((count, name)) = &counted {
            // A name that starts with the number, before so many of others.
            let own = found.partition_point(|&(rank, ..)| rank <= 1);
            let rest = found.split_off(own);
            self.add(&mut out, &found, 1);
            self.add(&mut out, &self.ranked(name), *count);
            found = rest;
        }
        self.add(&mut out, &found, 1);
        if out.is_empty() {
            let (count, name) = counted.unwrap_or((1, whole));
            self.add(&mut out, &self.misspelled(&name), count);
        }
        out
    }

    /// Adds the cards `found` that aren't in `out`.
    fn add(&self, out: &mut Vec<Match>, found: &[(u8, usize, usize)], count: u32) {
        let before = out.len();
        for &(_, ix, face) in found {
            let slot = &self.cards[ix].slot;
            if !out[..before].iter().any(|there| there.slot == *slot) {
                out.push(Match { slot: slot.clone(), face, count });
            }
        }
    }

    /// The best of each card's names by `rank`: it, the card and the face.
    fn best(&self, rank: impl Fn(&Name) -> Option<u8>) -> Vec<(u8, usize, usize)> {
        let cards = self.cards.iter().enumerate();
        let mut found: Vec<_> = cards
            .filter_map(|(ix, card)| {
                let ranks = card.names.iter().filter_map(|name| Some((rank(name)?, ix, name.face)));
                ranks.min_by_key(|found| found.0)
            })
            .collect();
        found.sort_unstable();
        found
    }

    fn ranked(&self, query: &str) -> Vec<(u8, usize, usize)> {
        let letters = letters(query);
        self.best(|name| name.rank(query, letters))
    }

    fn misspelled(&self, query: &str) -> Vec<(u8, usize, usize)> {
        let chars: Vec<char> = query.chars().collect();
        let most = match chars.len() {
            0..4 => return Vec::new(),
            4..8 => 1,
            8..=LONGEST => 2,
            _ => return Vec::new(),
        };
        let letters = letters(query);
        self.best(|name| name.typos(&chars, letters, most).map(|typos| TYPO + typos as u8))
    }
}

#[cfg(test)]
#[path = "search_tests.rs"]
mod tests;
