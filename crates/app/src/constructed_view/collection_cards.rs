//! One live card pool per open collection, shared by its Cards, Creature
//! and Mana cost overviews. Loading, source validation, and ordinary and
//! AI filtering are identical even when the Cards tab isn't open. The
//! filtering, off the UI thread, is [`super::collection_filter`]'s.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use card::play::{Collection, Library, Pool, Sets};
use gpui_kit::*;

use super::collection_filter::{Filtering, Printings, Shown};
use crate::filters::FilterState;
use crate::magic_set::jobs::{Added, jobs};

const POLL: Duration = Duration::from_secs(3);

/// Whether the collection in `dir` shows one printing per card: as last
/// chosen, else yes.
fn one_printing(dir: &Path) -> bool {
    crate::workspace::load_one_printing(dir).unwrap_or(true)
}

/// The grid keeps a handle on the same snapshot as its visible keys.
#[derive(Clone)]
pub(super) struct CollectionData {
    pub folder: String,
    pub dir: PathBuf,
    pub collection: Option<Collection>,
    pub pool: Arc<Pool>,
    /// Each set's folder and `set.toml`, shared with the card images.
    pub looks: Rc<HashMap<String, (PathBuf, Arc<card::SetMeta>)>>,
    pub loaded: bool,
    pub sets: Sets,
}

impl CollectionData {
    fn new(library: &Library, folder: &str) -> Self {
        Self {
            folder: folder.to_owned(),
            dir: library.collection_dir(folder),
            collection: library.collection(folder).ok(),
            pool: Arc::new(Pool::default()),
            sets: library.sets().0,
            looks: Rc::default(),
            loaded: false,
        }
    }

    pub fn name(&self) -> String {
        self.collection.as_ref().map_or_else(|| self.folder.clone(), |collection| collection.name.clone())
    }

    pub fn card_file(&self, key: &str) -> Option<PathBuf> {
        let (code, id) = key.split_once(':')?;
        card::card_ids::card_path(&self.sets.get(code)?.path, id)
    }
}

pub(crate) struct CollectionCards {
    library: Library,
    pub(super) data: Rc<CollectionData>,
    pub filters: Entity<FilterState>,
    /// Every printing the filter lets through, in format and
    /// collector-number order (deck keys, never file paths), and one per
    /// card of them.
    pub(super) shown: Shown,
    pub(super) unique: Shown,
    /// With a card type chosen, what the filter lets through whatever
    /// their type: the Mana cost overview's type summary is out of them.
    pub(super) untyped: Option<Printings>,
    /// How many cards the pool has, tokens left out, and how many names.
    pub total: usize,
    pub(super) names: usize,
    /// The Cards overview shows one printing per card (kept in the
    /// collection's `.mtg/session.toml`; on until turned off).
    one_printing: bool,
    pub(super) filtering: Filtering,
    loading: Option<Task<()>>,
    reload_pending: bool,
    _added: Subscription,
    polling: Option<Task<()>>,
    drawn: Option<std::time::Instant>,
    _filters: Subscription,
}

impl CollectionCards {
    pub(crate) fn new(library: Library, folder: &str, filters: Entity<FilterState>, cx: &mut Context<Self>) -> Self {
        let downloads = jobs(cx);
        let added = cx.subscribe(&downloads, |this, _, added: &Added, cx| {
            let Some(collection) = &this.data.collection else { return };
            let format = &collection.format;
            if format
                .sets
                .iter()
                .any(|code| format.magic_set(code).is_some_and(|id| id.eq_ignore_ascii_case(&added.scryfall)))
            {
                // The workspace registers the folder on the same event.
                // Let it finish before taking the next library snapshot.
                let cards = cx.weak_entity();
                cx.defer(move |cx| {
                    cards
                        .update(cx, |this, cx| {
                            if this.loading.is_some() {
                                this.reload_pending = true;
                            } else {
                                this.load(cx);
                            }
                        })
                        .ok();
                });
            }
        });
        let one_printing = one_printing(&library.collection_dir(folder));
        let mut cards = Self {
            data: Rc::new(CollectionData::new(&library, folder)),
            library,
            _filters: cx.observe(&filters, |this, _, cx| this.refilter(cx)),
            filters,
            shown: Shown::default(),
            unique: Shown::default(),
            untyped: None,
            total: 0,
            names: 0,
            one_printing,
            filtering: Filtering::default(),
            loading: None,
            reload_pending: false,
            _added: added,
            polling: None,
            drawn: None,
        };
        cards.load(cx);
        cards
    }

    pub(crate) fn name(&self) -> String {
        self.data.name()
    }
    pub(crate) fn dir(&self) -> &Path {
        &self.data.dir
    }
    pub(crate) fn pool(&self) -> &Pool {
        &self.data.pool
    }
    /// The pool once read, with the sets it was read from: what the agent's
    /// request takes while it is as read (`agent::play::pools`).
    pub(crate) fn read_pool(&self) -> Option<(Arc<Pool>, Sets)> {
        self.data.loaded.then(|| (self.data.pool.clone(), self.data.sets.clone()))
    }
    pub(crate) fn loaded(&self) -> bool {
        self.data.loaded
    }
    pub(crate) fn card_file(&self, key: &str) -> Option<PathBuf> {
        self.data.card_file(key)
    }

    /// What the overviews show: every printing the filter lets through, or
    /// one per card of them (`card::filter_index`).
    pub(crate) fn overview_shown(&self) -> &Shown {
        if self.one_printing { &self.unique } else { &self.shown }
    }

    /// What the Cards overview's count says: cards shown of how many, and,
    /// with one printing per card, printings shown of how many.
    pub(crate) fn overview_counts(&self) -> crate::filter_bar::Count {
        let printings = self.one_printing.then_some((self.shown.len(), self.total));
        crate::filter_bar::Count { shown: self.overview_shown().len(), total: self.overview_total(), printings }
    }

    /// [`Self::overview_shown`] of the cards the filter would let through
    /// with its card type left out (`CardFilter::untyped`); none while no
    /// type is chosen.
    pub(crate) fn overview_untyped(&self) -> Option<&Shown> {
        let untyped = self.untyped.as_ref()?;
        Some(if self.one_printing { &untyped.unique } else { &untyped.all })
    }

    /// How many cards there are of those [`Self::overview_shown`] picks
    /// from: names, with one printing per card, else printings.
    pub(crate) fn overview_total(&self) -> usize {
        if self.one_printing { self.names } else { self.total }
    }

    pub(crate) fn one_printing(&self) -> bool {
        self.one_printing
    }

    /// Shows one printing per card, or every printing, and keeps it.
    pub(crate) fn set_one_printing(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.one_printing != on {
            self.one_printing = on;
            crate::workspace::save_one_printing(&self.data.dir, on);
            self.tell_counts(cx);
            cx.notify();
        }
    }

    /// Tells the filter how many cards the Cards overview shows, of how
    /// many, for the Filters tab and the overviews' notes. Its notice
    /// filters nothing again (`refilter`).
    pub(super) fn tell_counts(&mut self, cx: &mut Context<Self>) {
        let counts = (self.overview_shown().len(), self.overview_total());
        self.filters.update(cx, |filters, cx| filters.set_counts(counts, cx));
    }

    pub(crate) fn collection_changed(&mut self, folder: &str, cx: &mut Context<Self>) {
        self.one_printing = one_printing(&self.library.collection_dir(folder));
        self.data = Rc::new(CollectionData::new(&self.library, folder));
        self.load(cx);
        self.refilter(cx);
    }

    /// Reads the format's cards, off the main thread.
    fn load(&mut self, cx: &mut Context<Self>) {
        self.reload_pending = false;
        let library = self.library.clone();
        let format = self.data.collection.as_ref().map(|collection| collection.format.clone());
        let codes = self.data.collection.as_ref().map(|collection| collection.format.sets.clone()).unwrap_or_default();
        let task = cx.background_spawn(async move {
            let sets = library.sets().0.for_format(format.as_ref());
            let pool = Pool::load(&sets, &codes);
            let looks: HashMap<String, (PathBuf, Arc<card::SetMeta>)> = sets
                .roots_of(&codes)
                .into_iter()
                .map(|(code, root)| {
                    let meta = card::project::load_set(&root).unwrap_or_default();
                    (code, (root, Arc::new(meta)))
                })
                .collect();
            (pool, looks, sets)
        });
        self.loading = Some(cx.spawn(async move |this, cx| {
            let (pool, looks, sets) = task.await;
            this.update(cx, |this, cx| {
                let data = Rc::make_mut(&mut this.data);
                data.pool = Arc::new(pool);
                data.looks = Rc::new(looks);
                data.sets = sets;
                data.loaded = true;
                let codes = data.collection.as_ref().map(|c| c.format.sets.as_slice()).unwrap_or_default();
                this.filters.update(cx, |state, cx| {
                    state.collection_sources(codes, &data.sets, cx);
                    state.validate(cx);
                });
                this.loading = None;
                this.refilter(cx);
                // Publish this batch before starting another. A stream of
                // arrivals must not keep cancelling the only visible load.
                if this.reload_pending {
                    this.load(cx);
                }
            })
            .ok();
        }));
    }

    /// Looks for changed cards while it shows.
    pub(crate) fn drawn(&mut self, cx: &mut Context<Self>) {
        self.drawn = Some(cx.background_executor().now());
        if self.polling.is_some() {
            return;
        }
        self.polling = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL).await;
                let Ok(check) = this.update(cx, |this, cx| {
                    let now = cx.background_executor().now();
                    let showing = this.drawn.is_some_and(|drawn| now.saturating_duration_since(drawn) < POLL * 2);
                    (showing && this.data.loaded && this.loading.is_none()).then(|| {
                        (
                            this.data.pool.clone(),
                            this.library.clone(),
                            this.data.collection.as_ref().map(|c| c.format.clone()),
                        )
                    })
                }) else {
                    break;
                };
                let Some((pool, library, format)) = check else { continue };
                let snapshot = pool.clone();
                let stale = cx
                    .background_spawn(async move { pool.is_stale(&library.sets().0.for_format(format.as_ref())) })
                    .await;
                if stale {
                    this.update(cx, |this, cx| {
                        if this.loading.is_none() && Arc::ptr_eq(&this.data.pool, &snapshot) {
                            this.load(cx);
                        }
                    })
                    .ok();
                }
            }
        }));
    }
}
