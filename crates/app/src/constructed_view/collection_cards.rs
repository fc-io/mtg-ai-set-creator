//! One live card pool per open collection, shared by its Cards, Creature
//! and Mana cost overviews. Loading, source validation, and ordinary and
//! AI filtering are identical even when the Cards tab isn't open.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use card::filter::{CardFilter, Facts};
use card::play::{Collection, Library, Pool, Sets};
use gpui_kit::*;

use crate::filters::FilterState;
use crate::magic_set::jobs::{Added, jobs};

const POLL: Duration = Duration::from_secs(3);

/// The grid keeps a handle on the same snapshot as its visible keys.
#[derive(Clone)]
pub(super) struct CollectionData {
    pub folder: String,
    pub dir: PathBuf,
    pub collection: Option<Collection>,
    pub pool: Arc<Pool>,
    pub looks: Rc<HashMap<String, (PathBuf, card::SetMeta)>>,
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
    /// Deck keys, in format and collector-number order, never file paths.
    pub shown: Vec<String>,
    pub total: usize,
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
        let mut cards = Self {
            data: Rc::new(CollectionData::new(&library, folder)),
            library,
            _filters: cx.observe(&filters, |this, _, cx| this.refilter(cx)),
            filters,
            shown: Vec::new(),
            total: 0,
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

    pub(crate) fn collection_changed(&mut self, folder: &str, cx: &mut Context<Self>) {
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
            let looks: HashMap<String, (PathBuf, card::SetMeta)> = sets
                .roots_of(&codes)
                .into_iter()
                .map(|(code, root)| {
                    let meta = card::project::load_set(&root).unwrap_or_default();
                    (code, (root, meta))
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

    /// The Mana cost summary can omit types, but not set choices,
    /// search, token exclusion or any of the AI result keys.
    pub(crate) fn matching<'a>(
        &'a self,
        filter: &'a CardFilter,
        cx: &'a App,
    ) -> impl Iterator<Item = card::play::PoolCard<'a>> {
        let hits = self.filters.read(cx).ai.as_ref();
        self.data
            .pool
            .iter()
            .filter(move |card| !card.is_token() && filter.in_set(card.set))
            .filter(move |card| hits.is_none_or(|ai| ai.paths.contains_key(Path::new(card.key))))
            .filter(move |card| filter.matches(card.card, Facts::default()))
    }

    fn refilter(&mut self, cx: &mut Context<Self>) {
        let filter = self.filters.read(cx).with_search();
        let order = |code: &str| {
            self.data
                .collection
                .as_ref()
                .and_then(|f| f.format.sets.iter().position(|c| c == code))
                .unwrap_or(usize::MAX)
        };
        let mut shown: Vec<_> = self
            .matching(&filter, cx)
            .map(|card| (order(card.set), card::stats::collector_key(card.card), card.key.to_owned()))
            .collect();
        shown.sort();
        self.shown = shown.into_iter().map(|(_, _, key)| key).collect();
        self.total = self.data.pool.iter().filter(|card| !card.is_token()).count();
        if self.data.loaded {
            self.filters.update(cx, |filters, cx| filters.set_counts((self.shown.len(), self.total), cx));
        }
        cx.notify();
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
