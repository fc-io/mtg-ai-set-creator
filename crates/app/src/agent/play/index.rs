//! The open format's cards as a request gives them, made once per pool and
//! format ([`of`]): a card once however many of the format's sets print it
//! (its printings' keys kept, the first the one the list names), its line
//! for the card list ready, and what the ranking reads of it taken
//! ([`Facts`]). The card list's forms are made only when they
//! could fit in a request ([`CardIndex::forms`]); a format too big for any
//! of them (Legacy, Vintage) gets a summary that points at the lookup tools.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::{Arc, OnceLock};

use card::Card;
use card::play::Pool;
use card::stats::ColorGroup;

use super::pools::PerPool;
use crate::agent::relevance::{Corpus, Facts};

/// A card's rules text is cut to this many characters in the card list, as
/// in a set's.
pub(super) const RULES_CHARS: usize = 160;

/// One card of the format, however many sets print it.
#[derive(Clone, Debug)]
pub struct Entry {
    /// Its printings, by key, in the pool's order (by set, then id).
    pub keys: Vec<String>,
    /// Name, cost, type, stats and rules text (cut) of every face
    /// ([`super::describe`]).
    line: String,
    /// Its printings' rarities, each once.
    rarity: String,
    /// Its color group's place and name, and its rarity's place, for the
    /// list grouped.
    group: (usize, &'static str, usize, String),
    /// "Name {cost}", for the list grouped.
    short: String,
}

impl Entry {
    /// The key the list names it by.
    pub fn key(&self) -> &str {
        &self.keys[0]
    }

    /// Its line in the card list: `SWE:shock | Shock {R} · Instant · … | common`,
    /// and the other sets that print it.
    fn list_line(&self) -> String {
        let mut out = format!("{} | {} | {}", self.key(), self.line, self.rarity);
        if self.keys.len() > 1 {
            let codes: Vec<&str> = self.keys[1..].iter().filter_map(|key| key.split(':').next()).collect();
            let _ = write!(out, " | also {}", codes.join(", "));
        }
        out
    }
}

/// The format's cards, a card once ([`Entry`]), with the ranking's facts
/// of each ([`Corpus`], in the same order) and the card list's forms.
pub struct CardIndex {
    pub entries: Vec<Entry>,
    /// The ranking's facts of each entry.
    pub corpus: Corpus,
    /// How many printings the entries have.
    pub printings: usize,
    /// How many printings each set has, by code.
    by_set: BTreeMap<String, usize>,
    /// How many cards each color group has, in [`ColorGroup::ALL`]'s order.
    by_color: Vec<usize>,
    /// How many cards each card type has, as [`KINDS`] are.
    by_kind: Vec<usize>,
    /// The forms' sizes in characters, at most: the whole list, grouped,
    /// names only.
    sizes: [usize; 3],
    forms: [OnceLock<String>; 3],
}

/// The card types the summary counts.
const KINDS: [&str; 8] =
    ["creature", "instant", "sorcery", "enchantment", "artifact", "planeswalker", "land", "battle"];

static MADE: PerPool<Option<Vec<String>>, CardIndex> = PerPool::new();

#[cfg(test)]
thread_local! {
    /// Tests only: how many indexes this thread made ([`of`]).
    pub static BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The index of `pool`'s cards a deck of the format of the sets `format`
/// (none: any set) may hold: no tokens, none of another set. Made once for
/// the pool and the format, then kept with the pool ([`PerPool`]).
pub fn of(pool: &Arc<Pool>, format: Option<&[String]>) -> Arc<CardIndex> {
    let format = format.map(|sets| {
        let mut sets = sets.to_vec();
        sets.sort();
        sets.dedup();
        sets
    });
    MADE.get(pool, format.clone(), || CardIndex::new(pool, format.as_deref()))
}

impl CardIndex {
    fn new(pool: &Pool, format: Option<&[String]>) -> CardIndex {
        #[cfg(test)]
        BUILDS.with(|builds| builds.set(builds.get() + 1));
        let allowed: Option<HashSet<&str>> = format.map(|sets| sets.iter().map(String::as_str).collect());
        let mut entries: Vec<Entry> = Vec::new();
        let mut facts: Vec<Facts> = Vec::new();
        // By what the card is, whole: reprints are the same card.
        let mut seen: HashMap<String, usize> = HashMap::new();
        let mut by_set: BTreeMap<String, usize> = BTreeMap::new();
        let mut printings = 0;
        for card in pool.iter() {
            if card.is_token() || allowed.as_ref().is_some_and(|allowed| !allowed.contains(card.set)) {
                continue;
            }
            printings += 1;
            *by_set.entry(card.set.to_owned()).or_default() += 1;
            let whole = super::describe(card.card, usize::MAX);
            let rarity = card.card.rarity.clone().unwrap_or_default();
            if let Some(&at) = seen.get(&whole) {
                let entry: &mut Entry = &mut entries[at];
                entry.keys.push(card.key.to_owned());
                if !rarity.is_empty() && !entry.rarity.split(", ").any(|own| own == rarity) {
                    entry.rarity = if entry.rarity.is_empty() { rarity } else { format!("{}, {rarity}", entry.rarity) };
                }
                continue;
            }
            seen.insert(whole, entries.len());
            facts.push(Facts::of(card.card, &[card.key], None, &[]));
            entries.push(entry_of(card.key, card.card, rarity));
        }
        let mut by_color = vec![0; ColorGroup::ALL.len()];
        let mut by_kind = vec![0; KINDS.len()];
        for (entry, facts) in entries.iter().zip(&facts) {
            by_color[entry.group.0] += 1;
            for (at, kind) in KINDS.iter().enumerate() {
                by_kind[at] += usize::from(facts.has_kind(kind));
            }
        }
        let mut index = CardIndex {
            entries,
            corpus: Corpus::of(facts),
            printings,
            by_set,
            by_color,
            by_kind,
            sizes: [0; 3],
            forms: Default::default(),
        };
        index.sizes = index.measure();
        index
    }

    /// How many cards, a reprint once.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The forms' sizes, at most (a group's line counted generously).
    fn measure(&self) -> [usize; 3] {
        let chars = |text: &str| text.chars().count();
        let groups = self.groups().len();
        let whole: usize = self.entries.iter().map(|entry| chars(&entry.list_line()) + 1).sum();
        let grouped: usize = self.entries.iter().map(|entry| chars(entry.key()) + chars(&entry.short) + 3).sum();
        let names: usize = self.entries.iter().map(|entry| chars(entry.key()) + 2).sum();
        let head = 300;
        [head + whole, head + grouped + groups * 40, head + names + groups * 40]
    }

    /// The entries by color group and rarity, in the list's order.
    fn groups(&self) -> BTreeMap<(usize, usize, &'static str, &str), Vec<&Entry>> {
        let mut groups: BTreeMap<(usize, usize, &'static str, &str), Vec<&Entry>> = BTreeMap::new();
        for entry in &self.entries {
            let (place, color, rank, rarity) = &entry.group;
            groups.entry((*place, *rank, color, rarity.as_str())).or_default().push(entry);
        }
        groups
    }

    /// The card list's forms that could fit in `budget` characters, biggest
    /// first, and last always the summary (which says `tools` are there to
    /// look cards up, or that they aren't).
    pub fn forms(&self, budget: usize, tools: bool) -> Vec<String> {
        let mut out: Vec<String> = (0..3)
            .filter(|&form| self.sizes[form] <= budget)
            .map(|form| self.forms[form].get_or_init(|| self.form(form)).clone())
            .collect();
        out.push(self.summary(tools));
        out
    }

    fn form(&self, form: usize) -> String {
        let n = self.len();
        let printings = match (self.printings > n, form) {
            (false, _) => String::new(),
            (true, 0) => format!(
                " ({} printings: a card several sets print is one line, the other sets at its end)",
                self.printings
            ),
            (true, _) => format!(" ({} printings, a card once)", self.printings),
        };
        if form == 0 {
            let mut out = format!(
                "\n# The format's cards ({n}){printings}: card | name, cost, type, stats and rules text (cut) | rarity\n"
            );
            for entry in &self.entries {
                let _ = writeln!(out, "{}", entry.list_line());
            }
            return out;
        }
        let mut out =
            String::from("\n(What the list calls a card's file is the card as the actions name it: SWE:shock.)\n");
        let _ = match form {
            1 => writeln!(
                out,
                "# Cards ({n}){printings}, too many for a line each: grouped by color and rarity, each as file, name \
                 and cost (ask about a card by name for its text)"
            ),
            _ => writeln!(
                out,
                "# Cards ({n}){printings}, too many to list each: their file names (without .toml) by color and rarity \
                 (ask about a card by name for its text)"
            ),
        };
        for ((_, _, color, rarity), entries) in self.groups() {
            let items: Vec<String> = match form {
                1 => entries.iter().map(|entry| format!("{} {}", entry.key(), entry.short)).collect(),
                _ => entries.iter().map(|entry| entry.key().to_owned()).collect(),
            };
            let _ = writeln!(
                out,
                "{color} {rarity} ({}): {}",
                entries.len(),
                items.join(if form == 1 { "; " } else { ", " })
            );
        }
        out
    }

    /// What the format has, counted, for a format too big to list: by
    /// color, card type and set; and where to look its cards up.
    fn summary(&self, tools: bool) -> String {
        let mut out = format!(
            "\n# The format's cards: {} cards ({} printings) in {} sets, too many to list here\n",
            self.len(),
            self.printings,
            self.by_set.len()
        );
        out.push_str(match tools {
            true => {
                "Look them up with search_cards (by name, rules text, type, color, rarity, mana value or set; \
                     without filters it lists every card, a page at a time) and read_card.\n"
            }
            false => "Name a card by its name and the app finds it; the cards this request is most about are below.\n",
        });
        let counts = |names: &mut dyn Iterator<Item = (&str, usize)>| {
            names.filter(|(_, n)| *n > 0).map(|(name, n)| format!("{n} {name}")).collect::<Vec<_>>().join(", ")
        };
        let colors = ColorGroup::ALL.iter().map(|group| group.label()).zip(self.by_color.iter().copied());
        let _ = writeln!(out, "By color: {}", counts(&mut colors.into_iter()));
        let _ = writeln!(out, "By card type: {}", counts(&mut KINDS.into_iter().zip(self.by_kind.iter().copied())));
        let sets = self.by_set.iter().map(|(code, n)| (code.as_str(), *n));
        let _ = writeln!(out, "Printings by set: {}", counts(&mut sets.into_iter()));
        out
    }
}

/// A card's entry, first seen as `key`.
fn entry_of(key: &str, card: &Card, rarity: String) -> Entry {
    let group = ColorGroup::of(card);
    let place = ColorGroup::ALL.iter().position(|of| *of == group).unwrap_or_default();
    let lower = if rarity.is_empty() { "no rarity".to_owned() } else { rarity.to_lowercase() };
    let rank = ["common", "uncommon", "rare", "mythic"].iter().position(|r| *r == lower).unwrap_or(4);
    let cost = card.mana_cost.as_deref().map(|cost| format!(" {cost}")).unwrap_or_default();
    Entry {
        keys: vec![key.to_owned()],
        line: super::describe(card, RULES_CHARS),
        rarity,
        group: (place, group.label(), rank, lower),
        short: format!("{}{cost}", card.full_name()),
    }
}
