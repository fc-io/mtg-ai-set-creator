//! A pool's cards made ready to filter many times, for a collection's Cards
//! overview (`constructed_view` in the app): made once per pool, off the
//! UI thread, a row per card holding what [`CardFilter`] asks of it
//! ([`Prepared`]), listed in the overview's order (set by set as the format
//! lists its sets, each in collector-number order), so a new filter is a
//! scan with no sort and no allocation per card. The search's text
//! ([`SearchText`]) is worked out the first time a search needs it
//! ([`FilterIndex::warm`] does it ahead), shared by the printings whose text
//! is the same. A search typed on scans only what the last one found
//! ([`CardFilter::narrows`]).
//!
//! One printing per card ([`FilterIndex::one_per_name`]): of the printings
//! of a name the filter lets through, the one in the set listed first in
//! `preferred` ([`FilterIndex::new`]), the first of them by collector number.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use crate::filter::{CardFilter, Facts, Matcher, Prepared, SearchText, TypeWords};
use crate::play::Pool;

/// How many rows a scan goes through between asking whether to stop.
const STEP: usize = 4096;

pub struct FilterIndex {
    pool: Arc<Pool>,
    /// A row per card of the pool, in [`Pool::iter`]'s order.
    rows: Vec<Row>,
    /// The rows of the cards that aren't tokens, in the overview's order.
    order: Vec<u32>,
    by_key: HashMap<Arc<str>, u32>,
    /// The sets' codes, by a row's `set`.
    sets: Vec<String>,
    /// How many names the cards that aren't tokens have.
    names: usize,
    /// Once a search needed them.
    texts: OnceLock<Texts>,
    /// By row, once a type filter needed them.
    types: OnceLock<Vec<TypeWords>>,
}

/// The search's texts, each once however many printings read the same.
struct Texts {
    /// By row: its text in `unique`.
    of_row: Vec<u32>,
    unique: Vec<SearchText>,
}

/// What a scan found of each text so far: not looked at, found or not.
struct Memo(Vec<u8>);

impl Memo {
    fn new(texts: &Texts) -> Memo {
        Memo(vec![0; texts.unique.len()])
    }

    /// Whether `matcher`'s words are in row `row`'s text, each text
    /// looked in once.
    fn passes(&mut self, texts: &Texts, matcher: &Matcher<'_>, row: usize) -> bool {
        let text = texts.of_row[row] as usize;
        if self.0[text] == 0 {
            self.0[text] = if matcher.text_passes(&texts.unique[text]) { 1 } else { 2 };
        }
        self.0[text] == 1
    }
}

struct Row {
    key: Arc<str>,
    set: u32,
    /// Tokens are in the pool for games to make, not for decks.
    token: bool,
    prepared: Prepared,
    /// Its name's number, the same for every printing of it.
    name: u32,
    /// Its set's place in the preferred ones, lower first.
    rank: u32,
}

impl FilterIndex {
    /// `pool`'s cards, listed set by set in `listed`'s order (a set it
    /// doesn't name after them), each set's by collector number; a name's
    /// printing of choice in the first set of `preferred` that has one.
    pub fn new(pool: Arc<Pool>, listed: &[String], preferred: &[String]) -> FilterIndex {
        let places = |codes: &[String]| -> HashMap<String, usize> {
            codes.iter().enumerate().rev().map(|(ix, code)| (code.clone(), ix)).collect()
        };
        let (listed, preferred) = (places(listed), places(preferred));
        let mut sets: Vec<String> = Vec::new();
        let mut set_of: HashMap<&str, u32> = HashMap::new();
        let mut names: HashMap<&str, u32> = HashMap::new();
        let mut rows = Vec::new();
        let mut sorted = Vec::new();
        for (ix, card) in pool.iter().enumerate() {
            let set = *set_of.entry(card.set).or_insert_with(|| {
                sets.push(card.set.to_owned());
                sets.len() as u32 - 1
            });
            let token = card.is_token();
            let count = names.len() as u32;
            let name = if token { u32::MAX } else { *names.entry(card.card.name.as_str()).or_insert(count) };
            let rank = preferred.get(card.set).copied().unwrap_or(usize::MAX).min(u32::MAX as usize) as u32;
            if !token {
                let place = listed.get(card.set).copied().unwrap_or(usize::MAX);
                sorted.push((place, crate::stats::collector_key(card.card), card.key, ix as u32));
            }
            let prepared = Prepared::of(card.card);
            rows.push(Row { key: card.key.into(), set, token, prepared, name, rank });
        }
        sorted.sort();
        let order = sorted.into_iter().map(|(.., row)| row).collect();
        let names = names.len();
        let by_key = rows.iter().enumerate().map(|(ix, row)| (row.key.clone(), ix as u32)).collect();
        FilterIndex { pool, rows, order, by_key, sets, names, texts: OnceLock::new(), types: OnceLock::new() }
    }

    /// The pool it was made from.
    pub fn pool(&self) -> &Arc<Pool> {
        &self.pool
    }

    /// How many cards it lists: the pool's, tokens left out.
    pub fn total(&self) -> usize {
        self.order.len()
    }

    /// How many names those cards have.
    pub fn names(&self) -> usize {
        self.names
    }

    /// The card `row`'s key (`SWE:shock`).
    pub fn key(&self, row: u32) -> &str {
        &self.rows[row as usize].key
    }

    /// The row of the card `key`.
    pub fn row_of(&self, key: &str) -> Option<u32> {
        self.by_key.get(key).copied()
    }

    /// How many rows there are, tokens too: what a row numbers.
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Works out the search's text and the type words now, so the first
    /// search needn't wait for them, nor a type filter do without.
    pub fn warm(&self) {
        self.texts();
        self.types();
    }

    /// The bytes of search text it holds, and how many it would without
    /// sharing them between printings.
    pub fn text_bytes(&self) -> (usize, usize) {
        let texts = self.texts();
        let shared = texts.unique.iter().map(SearchText::size).sum();
        let total = texts.of_row.iter().map(|&text| texts.unique[text as usize].size()).sum();
        (shared, total)
    }

    fn texts(&self) -> &Texts {
        self.texts.get_or_init(|| {
            // By the text as the cards read it: a reprint's is neither
            // lowercased nor kept again.
            let mut seen: HashMap<String, u32> = HashMap::new();
            let mut unique = vec![SearchText::default()];
            let of_row = self
                .pool
                .iter()
                .zip(&self.rows)
                .map(|(card, row)| {
                    if row.token {
                        return 0;
                    }
                    let joined = SearchText::joined(card.card);
                    if let Some(&text) = seen.get(&joined) {
                        return text;
                    }
                    unique.push(SearchText::of_text(&joined));
                    let text = unique.len() as u32 - 1;
                    seen.insert(joined, text);
                    text
                })
                .collect();
            Texts { of_row, unique }
        })
    }

    fn types(&self) -> &[TypeWords] {
        self.types.get_or_init(|| {
            let words = |(card, row): (crate::play::PoolCard<'_>, &Row)| match row.token {
                true => TypeWords::default(),
                false => TypeWords::of(card.card),
            };
            self.pool.iter().zip(&self.rows).map(words).collect()
        })
    }

    /// The rows of the cards `filter` lets through (the sets chosen too), in
    /// the overview's order, of those `keep` keeps by key (an AI search's).
    /// `before` is a filter with the same `keep` and the rows it let
    /// through: when `filter` narrows it, only those are looked at.
    /// `None` when `stop` said to.
    pub fn filter(
        &self,
        filter: &CardFilter,
        keep: &dyn Fn(&str) -> bool,
        before: Option<(&CardFilter, &[u32])>,
        stop: &dyn Fn() -> bool,
    ) -> Option<Vec<u32>> {
        let matcher = filter.matcher();
        if let Some((_, rows)) = before.filter(|(before, _)| filter.narrows(before)) {
            let texts = self.texts();
            let mut memo = Memo::new(texts);
            let mut shown = Vec::with_capacity(rows.len());
            for chunk in rows.chunks(STEP) {
                if stop() {
                    return None;
                }
                shown.extend(chunk.iter().copied().filter(|&row| memo.passes(texts, &matcher, row as usize)));
            }
            return Some(shown);
        }
        if filter.is_empty() {
            return Some(self.order.iter().copied().filter(|&row| keep(self.key(row))).collect());
        }
        let chosen: Vec<bool> = self.sets.iter().map(|code| filter.in_set(code)).collect();
        let texts = matcher.has_words().then(|| self.texts());
        let mut memo = texts.map(Memo::new);
        // Until they are worked out (`warm`), a card type is judged by
        // the card, as exactly and more slowly.
        let types = matcher.has_types().then(|| self.types.get().map(Vec::as_slice)).flatten();
        let mut passes = vec![false; self.rows.len()];
        // In the pool's order, beside the cards: the rules text, for one,
        // is judged by the card.
        for (ix, (card, row)) in self.pool.iter().zip(&self.rows).enumerate() {
            if ix % STEP == 0 && stop() {
                return None;
            }
            if row.token || !chosen[row.set as usize] || !keep(&row.key) {
                continue;
            }
            // The text first, each once: a search is what changes most.
            if let (Some(texts), Some(memo)) = (texts, memo.as_mut())
                && !memo.passes(texts, &matcher, ix)
            {
                continue;
            }
            let types = types.map(|types| types[ix]);
            passes[ix] = matcher.matches_prepared(card.card, &row.prepared, None, types, Facts::default());
        }
        Some(self.order.iter().copied().filter(|&row| passes[row as usize]).collect())
    }

    /// Of `rows` (in the overview's order), each name's printing of choice
    /// among them, in the same order.
    pub fn one_per_name(&self, rows: &[u32]) -> Vec<u32> {
        let mut best = vec![u32::MAX; self.names];
        for &row in rows {
            let Row { name, rank, .. } = self.rows[row as usize];
            let name = name as usize;
            if name >= best.len() {
                continue;
            }
            if best[name] == u32::MAX || rank < self.rows[best[name] as usize].rank {
                best[name] = row;
            }
        }
        rows.iter().copied().filter(|&row| best.get(self.rows[row as usize].name as usize) == Some(&row)).collect()
    }
}

#[cfg(test)]
#[path = "filter_index_tests.rs"]
mod tests;
