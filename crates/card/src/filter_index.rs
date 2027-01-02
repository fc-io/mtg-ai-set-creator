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
//! It is made a set at a time: each piece of the pool (a set's cards,
//! `crate::play::pool`) has its rows, search text and type words made once
//! ([`Part`]), and the index of a pool reloaded from another
//! ([`FilterIndex::renew`]) takes them over for every set the two share,
//! so a reload that read one set makes that set's rows alone.
//!
//! One printing per card ([`FilterIndex::one_per_name`]): of the printings
//! of a name the filter lets through, the one in the set listed first in
//! `preferred` ([`FilterIndex::new`]), the first of them by collector number.

use std::collections::HashMap;
use std::hash::{Hash as _, Hasher as _};
use std::sync::{Arc, OnceLock};

use crate::filter::{CardFilter, Facts, Matcher, Prepared, SearchText, TypeWords};
use crate::play::{Piece, Pool, PoolCard};

/// How many rows a scan goes through between asking whether to stop.
const STEP: usize = 4096;

pub struct FilterIndex {
    pool: Arc<Pool>,
    /// A part per piece of the pool, in its order, and where each one's
    /// rows start: a row numbers the pool's cards in [`Pool::iter`]'s order.
    parts: Vec<Arc<Part>>,
    starts: Vec<u32>,
    /// By row: its key, its set in `sets` and its name's number
    /// (`u32::MAX` for a token), the same for every printing of it.
    keys: Vec<Arc<str>>,
    set_of: Vec<u32>,
    name_of: Vec<u32>,
    /// The rows of the cards that aren't tokens, in the overview's order.
    order: Vec<u32>,
    /// The sets' codes, and each one's place in the preferred ones, lower
    /// first.
    sets: Vec<String>,
    ranks: Vec<u32>,
    /// How many names the cards that aren't tokens have.
    names: usize,
    /// How many parts were made for it rather than taken over.
    made: usize,
    /// Once a search needed them.
    texts: OnceLock<Texts>,
    /// By row, once a type filter needed them.
    types: OnceLock<Vec<TypeWords>>,
}

/// One piece's rows, made once and taken over by the index of every pool
/// that has the piece.
struct Part {
    piece: Arc<Piece>,
    keys: Vec<Arc<str>>,
    by_key: HashMap<Arc<str>, u32>,
    /// By row: its set in `sets`, its name in `names` (`u32::MAX` for a
    /// token), what the filter asks of it.
    set: Vec<u32>,
    sets: Vec<String>,
    name: Vec<u32>,
    names: Vec<Box<str>>,
    token: Vec<bool>,
    prepared: Vec<Prepared>,
    /// Its rows that aren't tokens by set, then collector number and key:
    /// each set's in the overview's order.
    sorted: Vec<u32>,
    texts: OnceLock<PartTexts>,
    types: OnceLock<Vec<TypeWords>>,
}

/// A piece's cards, as [`Pool::iter`] lists them.
fn cards_of(piece: &Piece) -> impl Iterator<Item = PoolCard<'_>> {
    piece.cards.iter().filter_map(|(key, card)| {
        let (set, id) = crate::decks::split_key(key)?;
        Some(PoolCard { key, set, id, card })
    })
}

impl Drop for Part {
    /// A big set's rows are freed off the thread that lets go of them.
    fn drop(&mut self) {
        let rows = (
            std::mem::take(&mut self.keys),
            std::mem::take(&mut self.by_key),
            std::mem::take(&mut self.prepared),
            std::mem::take(&mut self.names),
            self.texts.take(),
            self.types.take(),
        );
        crate::play::free_away(rows.0.len(), rows);
    }
}

impl Part {
    fn new(piece: Arc<Piece>) -> Part {
        let (mut sets, mut names) = (Vec::new(), Vec::new());
        let (mut set_at, mut name_at) = (HashMap::<&str, u32>::new(), HashMap::<&str, u32>::new());
        let (mut keys, mut set, mut name, mut token, mut prepared, mut sorted) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for (row, card) in cards_of(&piece).enumerate() {
            let at = *set_at.entry(card.set).or_insert_with(|| {
                sets.push(card.set.to_owned());
                sets.len() as u32 - 1
            });
            let is_token = card.is_token();
            let named = match is_token {
                true => u32::MAX,
                false => *name_at.entry(card.card.name.as_str()).or_insert_with(|| {
                    names.push(card.card.name.as_str().into());
                    names.len() as u32 - 1
                }),
            };
            if !is_token {
                sorted.push((card.set, crate::stats::collector_key(card.card), card.key, row as u32));
            }
            keys.push(Arc::<str>::from(card.key));
            set.push(at);
            name.push(named);
            token.push(is_token);
            prepared.push(Prepared::of(card.card));
        }
        sorted.sort();
        let sorted = sorted.into_iter().map(|(.., row)| row).collect();
        let by_key = keys.iter().enumerate().map(|(row, key)| (key.clone(), row as u32)).collect();
        let (texts, types) = (OnceLock::new(), OnceLock::new());
        Part { piece, keys, by_key, set, sets, name, names, token, prepared, sorted, texts, types }
    }

    fn len(&self) -> usize {
        self.keys.len()
    }

    fn types(&self) -> &[TypeWords] {
        self.types.get_or_init(|| {
            let words = |(card, token): (PoolCard<'_>, &bool)| match token {
                true => TypeWords::default(),
                false => TypeWords::of(card.card),
            };
            cards_of(&self.piece).zip(&self.token).map(words).collect()
        })
    }
}

/// The search's texts, each once however many printings read the same.
struct Texts {
    /// By row: its text in `unique`.
    of_row: Vec<u32>,
    unique: Vec<Arc<SearchText>>,
}

/// A part's search texts, each once: by row, its text in `unique`
/// (`u32::MAX` for a token); and each text with the hash of the card text
/// it was made of, which tells it in other parts.
struct PartTexts {
    of_row: Vec<u32>,
    unique: Vec<(u128, Arc<SearchText>)>,
}

/// A card's text ([`SearchText::joined`]) as a number, long enough that no
/// two texts of a pool have the same.
fn text_hash(text: &str) -> u128 {
    let half = |seed: u64| {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        seed.hash(&mut hasher);
        text.hash(&mut hasher);
        hasher.finish()
    };
    (u128::from(half(1)) << 64) | u128::from(half(2))
}

impl PartTexts {
    /// `part`'s texts, taking each one another part has from `shared`, and
    /// leaving there those it makes.
    fn new(part: &Part, shared: &mut HashMap<u128, Arc<SearchText>>) -> PartTexts {
        let mut own: HashMap<u128, u32> = HashMap::new();
        let mut unique = Vec::new();
        let of_row = cards_of(&part.piece)
            .zip(&part.token)
            .map(|(card, token)| {
                if *token {
                    return u32::MAX;
                }
                // By the text as the cards read it: a reprint's is neither
                // lowercased nor kept again.
                let joined = SearchText::joined(card.card);
                let hash = text_hash(&joined);
                *own.entry(hash).or_insert_with(|| {
                    let text = shared.entry(hash).or_insert_with(|| Arc::new(SearchText::of_text(&joined)));
                    unique.push((hash, text.clone()));
                    unique.len() as u32 - 1
                })
            })
            .collect();
        PartTexts { of_row, unique }
    }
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

impl FilterIndex {
    /// `pool`'s cards, listed set by set in `listed`'s order (a set it
    /// doesn't name after them), each set's by collector number; a name's
    /// printing of choice in the first set of `preferred` that has one.
    pub fn new(pool: Arc<Pool>, listed: &[String], preferred: &[String]) -> FilterIndex {
        FilterIndex::renew(None, pool, listed, preferred)
    }

    /// [`Self::new`], taking over from `before` what was made of each set
    /// `pool` shares with its pool (the same piece, not read again):
    /// the index of a pool reloaded from `before`'s.
    pub fn renew(
        before: Option<&FilterIndex>,
        pool: Arc<Pool>,
        listed: &[String],
        preferred: &[String],
    ) -> FilterIndex {
        let had: HashMap<usize, &Arc<Part>> = before
            .iter()
            .flat_map(|before| &before.parts)
            .map(|part| (Arc::as_ptr(&part.piece) as usize, part))
            .collect();
        let pieces = pool.cards.pieces();
        let parts = crate::play::pool_each(pieces, |piece| match had.get(&(Arc::as_ptr(piece) as usize)) {
            Some(part) => (Arc::clone(part), false),
            None => (Arc::new(Part::new(piece.clone())), true),
        });
        let made = parts.iter().filter(|(_, made)| *made).count();
        let parts: Vec<Arc<Part>> = parts.into_iter().map(|(part, _)| part).collect();
        let places = |codes: &[String]| -> HashMap<String, usize> {
            codes.iter().enumerate().rev().map(|(ix, code)| (code.clone(), ix)).collect()
        };
        let (listed, preferred) = (places(listed), places(preferred));
        let mut sets: Vec<String> = Vec::new();
        let mut set_at: HashMap<&str, u32> = HashMap::new();
        let mut name_at: HashMap<&str, u32> = HashMap::new();
        let mut starts = Vec::with_capacity(parts.len());
        let len: usize = parts.iter().map(|part| part.len()).sum();
        let (mut keys, mut set_of, mut name_of) =
            (Vec::with_capacity(len), Vec::with_capacity(len), Vec::with_capacity(len));
        for part in &parts {
            starts.push(keys.len() as u32);
            let own_sets: Vec<u32> = (part.sets.iter())
                .map(|code| {
                    *set_at.entry(code.as_str()).or_insert_with(|| {
                        sets.push(code.clone());
                        sets.len() as u32 - 1
                    })
                })
                .collect();
            let mut own_names = Vec::with_capacity(part.names.len());
            for name in &part.names {
                let next = name_at.len() as u32;
                own_names.push(*name_at.entry(name).or_insert(next));
            }
            keys.extend(part.keys.iter().cloned());
            set_of.extend(part.set.iter().map(|&set| own_sets[set as usize]));
            name_of.extend(part.name.iter().map(|&name| own_names.get(name as usize).copied().unwrap_or(u32::MAX)));
        }
        let ranks =
            sets.iter().map(|code| preferred.get(code).copied().unwrap_or(usize::MAX).min(u32::MAX as usize) as u32);
        let ranks = ranks.collect();
        let order = overview_order(&parts, &starts, &set_of, &sets, &listed);
        let names = name_at.len();
        FilterIndex {
            pool,
            parts,
            starts,
            keys,
            set_of,
            name_of,
            order,
            sets,
            ranks,
            names,
            made,
            texts: OnceLock::new(),
            types: OnceLock::new(),
        }
    }

    /// The pool it was made from.
    pub fn pool(&self) -> &Arc<Pool> {
        &self.pool
    }

    /// How many of its sets' rows were made for it, not taken over from
    /// the index it was renewed from ([`Self::renew`]).
    pub fn made_sets(&self) -> usize {
        self.made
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
        &self.keys[row as usize]
    }

    /// The row of the card `key`.
    pub fn row_of(&self, key: &str) -> Option<u32> {
        let at = match self.parts.as_slice() {
            [_] => 0,
            parts => {
                let prefix = &key[..key.find(':')? + 1];
                parts.binary_search_by(|part| part.piece.prefix.as_str().cmp(prefix)).ok()?
            }
        };
        Some(self.starts[at] + *self.parts.get(at)?.by_key.get(key)?)
    }

    /// How many rows there are, tokens too: what a row numbers.
    pub fn len(&self) -> usize {
        self.keys.len()
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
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
        let shared = texts.unique.iter().map(|text| text.size()).sum();
        let total = texts.of_row.iter().map(|&text| texts.unique[text as usize].size()).sum();
        (shared, total)
    }

    fn texts(&self) -> &Texts {
        self.texts.get_or_init(|| {
            // Those made already first, for the new ones to share.
            let mut shared: HashMap<u128, Arc<SearchText>> = HashMap::new();
            for texts in self.parts.iter().filter_map(|part| part.texts.get()) {
                shared.extend(texts.unique.iter().map(|(hash, text)| (*hash, text.clone())));
            }
            let mut unique = vec![Arc::new(SearchText::default())];
            let mut at: HashMap<u128, u32> = HashMap::new();
            let mut of_row = Vec::with_capacity(self.len());
            for part in &self.parts {
                let texts = part.texts.get_or_init(|| PartTexts::new(part, &mut shared));
                let places: Vec<u32> = (texts.unique.iter())
                    .map(|(hash, text)| {
                        *at.entry(*hash).or_insert_with(|| {
                            unique.push(text.clone());
                            unique.len() as u32 - 1
                        })
                    })
                    .collect();
                of_row.extend(texts.of_row.iter().map(|&text| places.get(text as usize).copied().unwrap_or(0)));
            }
            Texts { of_row, unique }
        })
    }

    fn types(&self) -> &[TypeWords] {
        self.types.get_or_init(|| self.parts.iter().flat_map(|part| part.types().iter().copied()).collect())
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
        let mut passes = vec![false; self.len()];
        // In the pool's order, beside the cards: the rules text, for one,
        // is judged by the card.
        for (part, &start) in self.parts.iter().zip(&self.starts) {
            for (own, card) in cards_of(&part.piece).enumerate() {
                let ix = start as usize + own;
                if ix.is_multiple_of(STEP) && stop() {
                    return None;
                }
                if part.token[own] || !chosen[self.set_of[ix] as usize] || !keep(&self.keys[ix]) {
                    continue;
                }
                // The text first, each once: a search is what changes most.
                if let (Some(texts), Some(memo)) = (texts, memo.as_mut())
                    && !memo.passes(texts, &matcher, ix)
                {
                    continue;
                }
                let types = types.map(|types| types[ix]);
                passes[ix] = matcher.matches_prepared(card.card, &part.prepared[own], None, types, Facts::default());
            }
        }
        Some(self.order.iter().copied().filter(|&row| passes[row as usize]).collect())
    }

    /// Of `rows` (in the overview's order), each name's printing of choice
    /// among them, in the same order.
    pub fn one_per_name(&self, rows: &[u32]) -> Vec<u32> {
        let rank = |row: u32| self.ranks[self.set_of[row as usize] as usize];
        let mut best = vec![u32::MAX; self.names];
        for &row in rows {
            let name = self.name_of[row as usize] as usize;
            if name >= best.len() {
                continue;
            }
            if best[name] == u32::MAX || rank(row) < rank(best[name]) {
                best[name] = row;
            }
        }
        rows.iter().copied().filter(|&row| best.get(self.name_of[row as usize] as usize) == Some(&row)).collect()
    }
}

/// The rows of the cards that aren't tokens in the overview's order: set
/// by set as `listed` places them (by code, lowest first), each by
/// collector number and key; those of the sets it doesn't place after
/// them, all by collector number and key.
fn overview_order(
    parts: &[Arc<Part>],
    starts: &[u32],
    set_of: &[u32],
    sets: &[String],
    listed: &HashMap<String, usize>,
) -> Vec<u32> {
    // Each part's rows of one set, in order, one after another.
    let mut runs: Vec<(usize, &[u32], u32)> = Vec::new();
    for (part, &start) in parts.iter().zip(starts) {
        for run in part.sorted.chunk_by(|a, b| part.set[*a as usize] == part.set[*b as usize]) {
            let code = &sets[set_of[(start + run[0]) as usize] as usize];
            runs.push((listed.get(code).copied().unwrap_or(usize::MAX), run, start));
        }
    }
    runs.sort_by_key(|(place, ..)| *place);
    let mut order: Vec<u32> = Vec::with_capacity(runs.iter().map(|(_, run, _)| run.len()).sum());
    let unlisted = runs.iter().position(|(place, ..)| *place == usize::MAX).unwrap_or(runs.len());
    for (_, run, start) in &runs[..unlisted] {
        order.extend(run.iter().map(|row| start + row));
    }
    if unlisted < runs.len() {
        let rows: std::collections::HashSet<u32> =
            runs[unlisted..].iter().flat_map(|(_, run, start)| run.iter().map(move |row| start + row)).collect();
        let mut sorted = Vec::with_capacity(rows.len());
        for (part, &start) in parts.iter().zip(starts) {
            for (own, card) in cards_of(&part.piece).enumerate() {
                let row = start + own as u32;
                if rows.contains(&row) {
                    sorted.push((crate::stats::collector_key(card.card), card.key, row));
                }
            }
        }
        sorted.sort();
        order.extend(sorted.into_iter().map(|(.., row)| row));
    }
    order
}

#[cfg(test)]
#[path = "filter_index_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "filter_index_renew_tests.rs"]
mod renew_tests;
