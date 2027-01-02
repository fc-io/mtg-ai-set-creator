//! A collection's cards as its Cards, Creature and Mana cost overviews
//! show them: its shared pool (`crate::shared_pool`, which its decks and
//! the agent read from too), its sets' looks, and its ordinary and AI
//! filtering, the same even when the Cards tab isn't open. The filtering,
//! off the UI thread, is [`super::collection_filter`]'s. A big pool shows
//! as it is first read, a part at a time ([`CollectionData::progress`]).

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use card::play::{Collection, Library, Pool, Sets};
use gpui_kit::*;

use super::collection_filter::{Filtering, Printings, Shown};
use crate::filters::FilterState;
use crate::shared_pool::{self, Looks, SharedPool};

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
    pub looks: Arc<Looks>,
    /// There are cards to show: the pool, or part of it while it is first
    /// read ([`Self::progress`]).
    pub loaded: bool,
    /// While the pool is first read: how many of its sets are, of how many.
    pub progress: Option<(usize, usize)>,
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
            looks: Arc::default(),
            loaded: false,
            progress: None,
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
    shared: Entity<SharedPool>,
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
    /// The shared pool's version last taken in.
    seen: Option<u64>,
    _shared: Subscription,
    _filters: Subscription,
}

impl CollectionCards {
    pub(crate) fn new(library: Library, folder: &str, filters: Entity<FilterState>, cx: &mut Context<Self>) -> Self {
        let shared = shared_pool::of(&library, folder, cx);
        let one_printing = one_printing(&library.collection_dir(folder));
        let mut cards = Self {
            data: Rc::new(CollectionData::new(&library, folder)),
            library,
            _filters: cx.observe(&filters, |this, _, cx| this.refilter(cx)),
            _shared: cx.observe(&shared, |this, _, cx| this.take_shared(cx)),
            shared,
            filters,
            shown: Shown::default(),
            unique: Shown::default(),
            untyped: None,
            total: 0,
            names: 0,
            one_printing,
            filtering: Filtering::default(),
            seen: None,
        };
        cards.take_shared(cx);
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

    /// The collection changed (its sets, its name) or is in `folder` now:
    /// its shared pool reads it again.
    pub(crate) fn collection_changed(&mut self, folder: &str, cx: &mut Context<Self>) {
        self.one_printing = one_printing(&self.library.collection_dir(folder));
        self.data = Rc::new(CollectionData::new(&self.library, folder));
        if self.shared.read(cx).folder() != folder {
            self.shared = shared_pool::of(&self.library, folder, cx);
            self._shared = cx.observe(&self.shared, |this, _, cx| this.take_shared(cx));
        }
        self.seen = None;
        self.shared.update(cx, |shared, cx| shared.collection_changed(cx));
        self.take_shared(cx);
        self.refilter(cx);
        // Its views follow it now (their tabs' paths), the same cards or not.
        cx.notify();
    }

    /// Takes in what the shared pool has now, when it is new: the pool, or
    /// part of it while it is first read.
    fn take_shared(&mut self, cx: &mut Context<Self>) {
        let shared = self.shared.read(cx);
        if shared.version() == 0 || self.seen == Some(shared.version()) {
            return;
        }
        self.seen = Some(shared.version());
        let complete = shared.loaded();
        let data = Rc::make_mut(&mut self.data);
        (data.pool, data.looks, data.sets) = (shared.pool().clone(), shared.looks().clone(), shared.sets().clone());
        (data.loaded, data.progress) = (true, shared.progress());
        if complete {
            let codes = data.collection.as_ref().map(|c| c.format.sets.as_slice()).unwrap_or_default();
            self.filters.update(cx, |state, cx| {
                state.collection_sources(codes, &data.sets, cx);
                state.validate(cx);
            });
        }
        self.refilter(cx);
    }

    /// It shows: its shared pool looks for changed cards while one of its
    /// views does.
    pub(crate) fn drawn(&mut self, cx: &mut Context<Self>) {
        self.shared.update(cx, |shared, cx| shared.drawn(cx));
    }
}
