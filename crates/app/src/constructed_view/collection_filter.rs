//! Filtering a collection's cards ([`CollectionCards`]) off the UI thread,
//! once per change. A pool that arrives is made into a
//! [`card::filter_index::FilterIndex`] (off the UI thread too, its search
//! text and type words worked out after it), then each change of the
//! filter, the search or the AI's result is a scan of the index; a notice
//! that changes none of them (More filters opened, the counts set) scans
//! nothing. A generation counter stops a scan that a newer change made
//! stale and keeps its result from showing. While the overview's search
//! box is typed in, the filter waits for a pause of [`TYPING`] between keys
//! (the first key after a pause filters at once), and a search typed on
//! scans only what the last one found. What shows is a [`Shown`], shared by
//! the views rather than copied.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use card::filter::CardFilter;
use card::filter_index::FilterIndex;
use card::play::Pool;
use gpui_kit::*;

use super::collection_cards::CollectionCards;
use crate::filters::cache::Matches;

/// How long the search box waits for the next key before it filters.
pub(crate) const TYPING: Duration = Duration::from_millis(120);

/// Some cards of a pool, in the overview's order (set by set as the format
/// lists them, each by collector number), by key: shared, not copied.
#[derive(Clone, Default)]
pub(crate) struct Shown {
    index: Option<Arc<FilterIndex>>,
    rows: Arc<[u32]>,
    /// By the index's row: its place in `rows`, `u32::MAX` for none.
    places: Arc<[u32]>,
}

impl Shown {
    pub(super) fn new(index: Arc<FilterIndex>, rows: Vec<u32>) -> Shown {
        let mut places = vec![u32::MAX; index.len()];
        for (place, &row) in rows.iter().enumerate() {
            places[row as usize] = place as u32;
        }
        Shown { index: Some(index), rows: rows.into(), places: places.into() }
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// The key of the card at `place` (`SWE:shock`).
    pub fn get(&self, place: usize) -> Option<&str> {
        let row = *self.rows.get(place)?;
        Some(self.index.as_ref()?.key(row))
    }

    /// [`Self::get`] of a place that is shown.
    pub fn key(&self, place: usize) -> &str {
        self.get(place).unwrap_or_default()
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> + '_ {
        (0..self.len()).map(|place| self.key(place))
    }

    /// Where the card `key` is, if it is shown.
    pub fn place(&self, key: &str) -> Option<usize> {
        let row = self.index.as_ref()?.row_of(key)?;
        let place = *self.places.get(row as usize)?;
        (place != u32::MAX).then_some(place as usize)
    }
}

/// The cards a filter lets through: every printing, and one per card.
#[derive(Clone, Default)]
pub(crate) struct Printings {
    pub all: Shown,
    pub unique: Shown,
}

/// What a scan was of: the filter with the search, the AI's result and
/// the index of the pool.
#[derive(Clone)]
struct Applied {
    filter: CardFilter,
    ai: Option<Arc<Matches>>,
    index: Arc<FilterIndex>,
}

impl Applied {
    /// The same AI result and pool: what one scan can narrow another's by.
    fn same_cards(&self, other: &Applied) -> bool {
        let ai = match (&self.ai, &other.ai) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            _ => false,
        };
        ai && Arc::ptr_eq(&self.index, &other.index)
    }

    fn same(&self, other: &Applied) -> bool {
        self.same_cards(other) && self.filter == other.filter
    }

    /// Only the search's text differs from `other`'s.
    fn typed_on(&self, other: &Applied) -> bool {
        let text_aside = |filter: &CardFilter| CardFilter { text: String::new(), ..filter.clone() };
        self.same_cards(other) && text_aside(&self.filter) == text_aside(&other.filter)
    }
}

/// A collection's filtering ([`CollectionCards`]).
#[derive(Default)]
pub(super) struct Filtering {
    index: Option<Arc<FilterIndex>>,
    /// The pool being made into an index, and the task making it.
    indexing: Option<(Arc<Pool>, Task<()>)>,
    /// What the last scan begun is of, and what the cards shown are of.
    started: Option<Applied>,
    showing: Option<Applied>,
    /// The AI's hits' paths, for the scans, and the result they are of.
    hits: Option<(Arc<Matches>, Arc<BTreeSet<PathBuf>>)>,
    scan: Option<Task<()>>,
    generation: Arc<AtomicU64>,
    /// The next change of the search is a key typed in the search box.
    typed: bool,
    /// When a key was last typed in it.
    typed_at: Option<Instant>,
    /// How many scans were begun.
    #[cfg(test)]
    scans: usize,
}

impl CollectionCards {
    /// How many scans were begun: one per change of what shows.
    #[cfg(test)]
    pub(crate) fn scans(&self) -> usize {
        self.filtering.scans
    }

    /// The next change of the search comes from a key typed in the
    /// overview's search box: [`TYPING`].
    pub(crate) fn typed(&mut self) {
        self.filtering.typed = true;
    }

    /// Filters the cards again, off the UI thread, when the filter, the
    /// search, the AI's result or the pool changed; shows them when done.
    pub(super) fn refilter(&mut self, cx: &mut Context<Self>) {
        let typed = std::mem::take(&mut self.filtering.typed);
        if !self.data.loaded {
            // A collection changed or renamed shows nothing until its cards
            // are read, and its views follow it now (their tabs' paths).
            let generation = self.filtering.generation.clone();
            // A scan under way stops.
            generation.fetch_add(1, Ordering::SeqCst);
            #[cfg(test)]
            let scans = self.filtering.scans;
            self.filtering = Filtering {
                generation,
                #[cfg(test)]
                scans,
                ..Filtering::default()
            };
            (self.shown, self.unique, self.untyped, self.total, self.names) = Default::default();
            cx.notify();
            return;
        }
        let pool = self.data.pool.clone();
        let Some(index) = self.filtering.index.clone().filter(|index| Arc::ptr_eq(index.pool(), &pool)) else {
            return self.index_pool(pool, cx);
        };
        let state = self.filters.read(cx);
        let want = Applied { filter: state.with_search(), ai: state.ai.clone(), index };
        let started = self.filtering.started.as_ref();
        if started.is_some_and(|started| started.same(&want)) {
            return;
        }
        let typing = typed && started.is_some_and(|started| want.typed_on(started));
        let now = cx.background_executor().now();
        let wait = typing && self.filtering.typed_at.is_some_and(|at| now.saturating_duration_since(at) < TYPING);
        if typing {
            self.filtering.typed_at = Some(now);
        }
        let hits = want.ai.clone().map(|ai| self.hits_of(ai));
        let before = self.filtering.showing.as_ref().filter(|showing| showing.same_cards(&want));
        let before = before.map(|showing| (showing.filter.clone(), self.shown.rows.clone()));
        self.filtering.started = Some(want.clone());
        #[cfg(test)]
        {
            self.filtering.scans += 1;
        }
        let generation = self.filtering.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let current = self.filtering.generation.clone();
        self.filtering.scan = Some(cx.spawn(async move |this, cx| {
            if wait {
                cx.background_executor().timer(TYPING).await;
            }
            let scan = want.clone();
            let found = cx.background_spawn(async move {
                let stop = || current.load(Ordering::SeqCst) != generation;
                let keep = |key: &str| hits.as_ref().is_none_or(|hits| hits.contains(Path::new(key)));
                let before = before.as_ref().map(|(filter, rows)| (filter, &rows[..]));
                let rows = scan.index.filter(&scan.filter, &keep, before, &stop)?;
                let both = |rows: Vec<u32>| {
                    let unique = scan.index.one_per_name(&rows);
                    Printings {
                        all: Shown::new(scan.index.clone(), rows),
                        unique: Shown::new(scan.index.clone(), unique),
                    }
                };
                // What the Mana cost overview's type summary is out of.
                let untyped = match scan.filter.types.is_empty() {
                    true => None,
                    false => Some(both(scan.index.filter(&scan.filter.untyped(), &keep, None, &stop)?)),
                };
                Some((both(rows), untyped))
            });
            let Some((shown, untyped)) = found.await else { return };
            this.update(cx, |this, cx| {
                if this.filtering.generation.load(Ordering::SeqCst) == generation {
                    this.show(want, shown, untyped, cx);
                }
            })
            .ok();
        }));
    }

    fn show(&mut self, applied: Applied, shown: Printings, untyped: Option<Printings>, cx: &mut Context<Self>) {
        self.total = applied.index.total();
        self.names = applied.index.names();
        self.shown = shown.all;
        self.unique = shown.unique;
        self.untyped = untyped;
        self.filtering.showing = Some(applied);
        if self.data.loaded {
            self.tell_counts(cx);
        }
        cx.notify();
    }

    /// Makes `pool` into an index off the UI thread, then filters it.
    fn index_pool(&mut self, pool: Arc<Pool>, cx: &mut Context<Self>) {
        if self.filtering.indexing.as_ref().is_some_and(|(indexing, _)| Arc::ptr_eq(indexing, &pool)) {
            return;
        }
        let listed = self.data.collection.as_ref().map(|c| c.format.sets.clone()).unwrap_or_default();
        let preferred = self.preferred_sets();
        // What it shares with the pool before (the sets not read again) is
        // taken over, not made again.
        let before = self.filtering.index.clone();
        let made = cx.background_spawn({
            let pool = pool.clone();
            async move { Arc::new(FilterIndex::renew(before.as_deref(), pool, &listed, &preferred)) }
        });
        let task = cx.spawn(async move |this, cx| {
            let index = made.await;
            this.update(cx, |this, cx| {
                this.filtering.indexing = None;
                this.filtering.index = Some(index.clone());
                // For the first search and type filter, while nobody waits.
                cx.background_spawn(async move { index.warm() }).detach();
                this.refilter(cx);
            })
            .ok();
        });
        self.filtering.indexing = Some((pool, task));
    }

    /// The format's sets, the one whose printing shows first when one
    /// printing per card does: as the Set filter lists them
    /// (`Format::set_choices`), a person's own first, as the format lists
    /// them, then Magic's, the newest first.
    fn preferred_sets(&self) -> Vec<String> {
        let codes = self.data.collection.as_ref().map(|c| c.format.sets.clone()).unwrap_or_default();
        let released = |code: &String| self.data.looks.get(code).and_then(|(_, meta)| card::magic_set::released(meta));
        let mut sets: Vec<(Option<String>, String)> = codes.into_iter().map(|code| (released(&code), code)).collect();
        sets.sort_by(|(a, _), (b, _)| a.is_some().cmp(&b.is_some()).then_with(|| b.cmp(a)));
        sets.into_iter().map(|(_, code)| code).collect()
    }

    /// `ai`'s paths, the same set for every scan of the same result.
    fn hits_of(&mut self, ai: Arc<Matches>) -> Arc<BTreeSet<PathBuf>> {
        if let Some((of, hits)) = &self.filtering.hits
            && Arc::ptr_eq(of, &ai)
        {
            return hits.clone();
        }
        let hits: Arc<BTreeSet<PathBuf>> = Arc::new(ai.paths.keys().cloned().collect());
        self.filtering.hits = Some((ai, hits.clone()));
        hits
    }
}
