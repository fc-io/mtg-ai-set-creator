//! Which card of a format's sets a deck list's line means ([`Catalog`]):
//! by its set's code and collector number when they fit its name, else by
//! name, in any case, without accents, in every language the card has. A
//! card with several faces goes by their names together (`Fire // Ice`,
//! `Fire/Ice`) or, when no card has it as its whole name, by either's. A
//! name no card has goes by its letters and digits alone, as in Cockatrice,
//! when one name has them: `And Or` is `And/Or`.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::Entry;
use crate::draft::deck::BASICS;
use crate::game::setup;
use crate::{CardMap, SetMeta, cockatrice, decks, lang};

/// The most close names offered for a card that isn't found.
const MAX_CLOSE: usize = 3;
/// The most cards of a list close names are looked for: a list of another
/// game's cards would compare each of its names with all of the format's.
pub(super) const MAX_LOOKED: usize = 100;

/// A name as it is compared: accents, case, spaces and kinds of quotes and
/// dashes set aside, and faces parted by one `/`.
pub fn normal(name: &str) -> String {
    let plain: String = name
        .chars()
        // An accent written as a character of its own (macOS file names).
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .map(|c| match c {
            '’' | '‘' | 'ʼ' | '`' | '´' => '\'',
            '“' | '”' | '„' => '"',
            '‐' | '‑' | '–' | '—' | '−' => '-',
            c => c,
        })
        .collect();
    let folded = crate::fold::fold(&plain).to_lowercase();
    let faces = folded.split('/').map(|face| face.split_whitespace().collect::<Vec<_>>().join(" "));
    faces.filter(|face| !face.is_empty()).collect::<Vec<_>>().join("/")
}

/// The letters and digits of a [`normal`] name, in any script.
fn letters(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).collect()
}

/// What a line's card was found to be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    /// One card, by key.
    Card(String),
    /// Several cards of that name, by key: the person chooses.
    Choose(Vec<String>),
    /// An ordinary basic land, by its place in WUBRG order.
    Basic(usize),
    /// None, with the keys of cards of close names, the closest first.
    Missing(Vec<String>),
}

/// The cards a deck list's lines are looked for among.
#[derive(Clone, Debug, Default)]
pub struct Catalog {
    /// Cards by whole name, and by the name of one of their faces.
    whole: HashMap<String, BTreeSet<String>>,
    faces: HashMap<String, BTreeSet<String>>,
    /// The whole names by their letters.
    letters: HashMap<String, BTreeSet<String>>,
    /// Cards by set code (the key's) and collector number.
    numbers: HashMap<(String, String), BTreeSet<String>>,
    /// The codes sets go by, in lower case: their own in `sets.toml`,
    /// `set.toml`, Cockatrice's and, for a Magic set, Scryfall's.
    codes: HashMap<String, BTreeSet<String>>,
    /// The basic lands' names, in every language the app knows.
    basics: HashMap<String, usize>,
}

fn code_of(key: &str) -> &str {
    decks::split_key(key).map_or("", |(code, _)| code)
}

fn number(text: &str) -> String {
    let text = text.trim().to_lowercase();
    let short = text.trim_start_matches('0');
    if short.starts_with(|c: char| c.is_ascii_digit()) { short.to_owned() } else { text }
}

impl Catalog {
    /// The catalog of `cards`, by key (a pool's, [`crate::play::Pool`]), `sets` being what
    /// their sets' files say, by code. Tokens aren't in it.
    pub fn new(cards: &dyn CardMap, sets: &BTreeMap<String, SetMeta>) -> Catalog {
        let mut out = Catalog::default();
        for (index, basic) in BASICS.iter().enumerate() {
            out.basics.insert(normal(basic), index);
            for (code, _) in lang::LANGUAGES {
                let word = lang::Locale::from_texts(code, None)
                    .ok()
                    .and_then(|locale| locale.dict.type_word(basic).map(normal));
                if let Some(word) = word {
                    out.basics.entry(word).or_insert(index);
                }
            }
        }
        for (code, meta) in sets {
            let known_as = crate::magic_set::known_as(meta).unwrap_or_default();
            for other in [code.clone(), meta.code.clone(), cockatrice::set_code(meta), known_as] {
                if !other.trim().is_empty() {
                    out.codes.entry(other.trim().to_lowercase()).or_default().insert(code.clone());
                }
            }
        }
        for (key, card) in cards {
            if setup::is_token(card) {
                continue;
            }
            let own = code_of(key).to_owned();
            out.codes.entry(own.to_lowercase()).or_default().insert(own.clone());
            if let Some(n) = card.collector_number.as_deref().filter(|n| !n.trim().is_empty()) {
                out.numbers.entry((own, number(n))).or_default().insert(key.clone());
            }
            let mut languages: BTreeSet<&str> = card.lang.keys().map(String::as_str).collect();
            languages.extend(card.faces.iter().flat_map(|face| face.lang.keys()).map(String::as_str));
            languages.insert(lang::ENGLISH);
            for language in languages {
                // A face without a name in that language keeps its English
                // one, as where the card is shown and exported.
                let langs = std::iter::once(&card.lang).chain(card.faces.iter().map(|face| &face.lang));
                let names: Vec<&str> = card
                    .face_names()
                    .into_iter()
                    .zip(langs)
                    .map(|(name, lang)| lang::translation(lang, language).and_then(|t| t.field("name")).unwrap_or(name))
                    .collect();
                let whole = normal(&names.join("/"));
                if !whole.is_empty() {
                    out.letters.entry(letters(&whole)).or_default().insert(whole.clone());
                    out.whole.entry(whole).or_default().insert(key.clone());
                }
                if names.len() > 1 {
                    for name in names.iter().map(|name| normal(name)).filter(|name| !name.is_empty()) {
                        out.faces.entry(name).or_default().insert(key.clone());
                    }
                }
            }
        }
        out
    }

    /// The cards called `name`: by their whole name, else by a face's.
    fn named(&self, name: &str) -> Vec<&String> {
        let cards = self.whole.get(name).or_else(|| self.faces.get(name));
        cards.into_iter().flatten().collect()
    }

    /// `name`, or the one name here with its letters when it is no card's.
    fn known(&self, name: String) -> String {
        if self.whole.contains_key(&name) || self.faces.contains_key(&name) || self.basics.contains_key(&name) {
            return name;
        }
        let same = Some(letters(&name)).filter(|letters| !letters.is_empty());
        match same.and_then(|letters| self.letters.get(&letters)) {
            Some(names) if names.len() == 1 => names.iter().next().cloned().unwrap_or(name),
            _ => name,
        }
    }

    /// What `entry` means here.
    pub fn find(&self, entry: &Entry) -> Found {
        self.look_up(&entry.name, entry.set.as_deref(), entry.number.as_deref())
    }

    /// What the card called `name` is here, printed in the set `set` as
    /// `number` when they are known.
    pub fn look_up(&self, name: &str, set: Option<&str>, collector: Option<&str>) -> Found {
        let found = self.exact(name, set, collector);
        found.unwrap_or_else(|| Found::Missing(self.close(&normal(name))))
    }

    /// [`Self::look_up`] without close names: `None` for a card that isn't
    /// here.
    pub(super) fn exact(&self, name: &str, set: Option<&str>, collector: Option<&str>) -> Option<Found> {
        let name = self.known(normal(name));
        let codes = set.and_then(|set| self.codes.get(&set.trim().to_lowercase()));
        let codes: Vec<&String> = codes.into_iter().flatten().collect();
        let of_name = |key: &String| {
            [&self.whole, &self.faces].iter().any(|names| names.get(&name).is_some_and(|keys| keys.contains(key)))
        };
        if let Some(collector) = collector {
            let at = codes.iter().filter_map(|code| self.numbers.get(&((*code).clone(), number(collector))));
            if let Some(key) = at.flatten().find(|key| of_name(key)) {
                return Some(Found::Card(key.clone()));
            }
        }
        let named = self.named(&name);
        let one_or_more = |keys: Vec<&String>| match keys[..] {
            [key] => Found::Card(key.clone()),
            _ => Found::Choose(keys.into_iter().cloned().collect()),
        };
        // A face's name is enough when the set is given.
        let every = [&self.whole, &self.faces].into_iter().filter_map(|names| names.get(&name));
        let in_set = every
            .map(|keys| keys.iter().filter(|key| codes.iter().any(|code| *code == code_of(key))).collect::<Vec<_>>())
            .find(|keys| !keys.is_empty());
        if let Some(keys) = in_set {
            return Some(one_or_more(keys));
        }
        if let Some(&index) = self.basics.get(&name) {
            return Some(Found::Basic(index));
        }
        (!named.is_empty()).then(|| one_or_more(named))
    }

    /// The cards whose names are a few letters from `name`, the closest
    /// first.
    fn close(&self, name: &str) -> Vec<String> {
        let letters: Vec<char> = name.chars().collect();
        let most = (letters.len() / 4).min(3);
        if most == 0 {
            return Vec::new();
        }
        let mut near: Vec<(usize, &String, &BTreeSet<String>)> = self
            .whole
            .iter()
            .chain(&self.faces)
            .filter_map(|(other, keys)| Some((distance(&letters, other, most)?, other, keys)))
            .collect();
        near.sort();
        let mut out: Vec<String> = Vec::new();
        for key in near.into_iter().flat_map(|(.., keys)| keys) {
            if out.len() < MAX_CLOSE && !out.contains(key) {
                out.push(key.clone());
            }
        }
        out
    }
}

/// How many letters to add, take out, change or swap with the next to make
/// `a` of `b`, if at most `most`.
fn distance(a: &[char], b: &str, most: usize) -> Option<usize> {
    let b: Vec<char> = b.chars().collect();
    if a.len().abs_diff(b.len()) > most {
        return None;
    }
    // The rows of the last two letters of `a`, and this one's.
    let (mut before, mut last) = (vec![0; b.len() + 1], (0..=b.len()).collect::<Vec<usize>>());
    for i in 1..=a.len() {
        let mut row = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            let change = last[j - 1] + usize::from(a[i - 1] != b[j - 1]);
            row[j] = change.min(last[j] + 1).min(row[j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                row[j] = row[j].min(before[j - 2] + 1);
            }
        }
        if row.iter().chain(&last).min().is_some_and(|&least| least > most) {
            return None;
        }
        before = std::mem::replace(&mut last, row);
    }
    last.last().copied().filter(|&n| n <= most)
}
