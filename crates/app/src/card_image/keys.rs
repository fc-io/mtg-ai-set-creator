//! Each view's cache key ([`card_render::cache_key`]), worked out off the
//! UI thread. Making a key stamps the card's art files and its set's art
//! folder and template, so the UI thread only looks keys up: a view drawn
//! again with the same card, set and options uses its last key at once.
//! A key older than [`KEY_FRESH`], or from before the set's files changed
//! ([`super::files_changed`]), is asked for again in the background while
//! the view goes on showing its image, and the view is drawn again only if
//! the key came out another. A view whose card, set or options changed
//! shows what it showed until its new key comes, a frame or so later.
//!
//! Cards and sets a caller shares (an `Arc`, as the grids pass them) are
//! known again by their address, so a frame's lookups don't compare whole
//! cards and sets; those lent by reference are compared by value. The
//! keys asked for in a frame are made together, each set's files and
//! metadata looked at once for all its cards ([`card_render::KeyFiles`]).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use card::{Card, SetMeta};
use card_render::{KeyFiles, RenderOptions, SetKey};
use gpui_kit::*;

use super::CardImages;

/// How long a view's key is used without asking the files again: the
/// watcher's [`super::files_changed`] asks at once; this is in case it
/// can't (a set it doesn't watch, a share whose changes it isn't told of).
pub(super) const KEY_FRESH: Duration = Duration::from_millis(500);
/// Views whose keys are kept, the least recently drawn dropped first: a
/// screen of a big format's cards is a hundred or so, and a key kept is a
/// card scrolled back to that shows at once.
pub(super) const KEYS_KEPT: usize = 16_384;
/// Sets kept, the least recently drawn dropped first: every set of a big
/// format, as its overview shows cards of hundreds at once.
const SETS_KEPT: usize = 1024;

/// A card or set as a caller has it: shared, and known again by its
/// address, or lent, and compared by value. `&Arc<Card>` and `&Card` both
/// turn into one, so a view takes either.
pub enum Shared<'a, T> {
    Arc(&'a Arc<T>),
    Ref(&'a T),
}

impl<T> Clone for Shared<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Shared<'_, T> {}

impl<'a, T> Shared<'a, T> {
    pub fn get(self) -> &'a T {
        match self {
            Shared::Arc(arc) => arc,
            Shared::Ref(value) => value,
        }
    }

    fn addr(self) -> usize {
        self.get() as *const T as usize
    }

    /// The caller's `Arc`, or a copy of what it lent.
    pub(super) fn to_arc(self) -> Arc<T>
    where
        T: Clone,
    {
        match self {
            Shared::Arc(arc) => arc.clone(),
            Shared::Ref(value) => Arc::new(value.clone()),
        }
    }
}

macro_rules! shared_from {
    ($($t:ty),*) => {$(
        impl<'a> From<&'a $t> for Shared<'a, $t> {
            fn from(value: &'a $t) -> Self {
                Shared::Ref(value)
            }
        }

        impl<'a> From<&'a Arc<$t>> for Shared<'a, $t> {
            fn from(value: &'a Arc<$t>) -> Self {
                Shared::Arc(value)
            }
        }

        impl<'a> From<&'a std::borrow::Cow<'_, $t>> for Shared<'a, $t> {
            fn from(value: &'a std::borrow::Cow<'_, $t>) -> Self {
                Shared::Ref(value)
            }
        }
    )*};
}

shared_from!(Card, SetMeta);

/// A card a key was made from, to tell whether a view still draws it.
enum Known {
    /// A caller's `Arc`: while this is held, nothing else can be at its
    /// address, and what is there can't change (`Arc::get_mut` refuses
    /// while a `Weak` is out, `make_mut` moves the card), so the same
    /// address is the same card. The card itself isn't kept alive.
    Shared(Weak<Card>),
    /// A copy of a card lent by reference, compared by value.
    Lent(Arc<Card>),
}

impl Known {
    fn of(card: Shared<Card>, arc: &Arc<Card>) -> Known {
        match card {
            Shared::Arc(_) => Known::Shared(Arc::downgrade(arc)),
            Shared::Ref(_) => Known::Lent(arc.clone()),
        }
    }

    /// Whether `card` is this card: the same address, or an equal card
    /// (then known by the new `Arc` from now on).
    fn is(&mut self, card: Shared<Card>) -> bool {
        match self {
            Known::Shared(weak) => {
                if weak.as_ptr() as usize == card.addr() {
                    return true;
                }
                let equal = weak.upgrade().is_some_and(|known| *known == *card.get());
                if equal && let Shared::Arc(arc) = card {
                    *weak = Arc::downgrade(arc);
                }
                equal
            }
            Known::Lent(known) => Arc::as_ptr(known) as usize == card.addr() || **known == *card.get(),
        }
    }
}

/// What a view's key is made from: the card, the set (its id in
/// [`Sets`], which names its folder too) and the options.
struct Inputs {
    card: Known,
    set: u64,
    opts: RenderOptions,
}

impl Inputs {
    fn is(&mut self, card: Shared<Card>, set: u64, opts: &RenderOptions) -> bool {
        self.set == set && self.opts == *opts && self.card.is(card)
    }
}

/// A view's last key and what it was made from.
pub(super) struct KeyMemo {
    inputs: Inputs,
    /// [`super::State::files_epoch`] and the time when it was asked for.
    epoch: u64,
    at: Instant,
    pub(super) key: blake3::Hash,
    /// When the view was last drawn.
    pub(super) drawn: Instant,
    used: u64,
}

/// A key being made for a view.
struct Pending {
    inputs: Inputs,
    generation: u64,
    /// The views to draw again if it's new.
    views: Vec<EntityId>,
}

/// A key to make, as sent off the UI thread.
struct Ask {
    slot: SharedString,
    generation: u64,
    card: Arc<Card>,
    set: u64,
    opts: RenderOptions,
    epoch: u64,
    at: Instant,
}

/// The views' keys, the keys being made, and the sets drawn.
#[derive(Default)]
pub(super) struct Keys {
    pub(super) memos: HashMap<SharedString, KeyMemo>,
    pending: HashMap<SharedString, Pending>,
    asks: Vec<Ask>,
    /// Whether a task is making keys ([`make_keys`]).
    making: bool,
    pub(super) sets: Sets,
    generation: u64,
    tick: u64,
    /// How many keys were made, for the measurements.
    pub(super) made: u64,
}

/// A set drawn: its folder, its metadata and its part of a key.
struct SetEntry {
    root: PathBuf,
    set: Arc<SetMeta>,
    key: Option<SetKey>,
    used: u64,
}

/// The sets drawn lately, each with an id that names it with its folder.
#[derive(Default)]
pub(super) struct Sets {
    entries: HashMap<u64, SetEntry>,
    /// The ids by the address of the set each holds (held, so no other set
    /// can be there).
    by_addr: HashMap<usize, Vec<u64>>,
    by_root: HashMap<PathBuf, Vec<u64>>,
    next: u64,
    tick: u64,
}

impl Sets {
    /// The id of `set` at `root`: found by its address, else by value
    /// among the sets of that folder (and known by this `Arc` from now
    /// on), else a new one.
    pub(super) fn id(&mut self, set: Shared<SetMeta>, root: &Path) -> u64 {
        self.tick += 1;
        let tick = self.tick;
        if let Some(ids) = self.by_addr.get(&set.addr()) {
            for id in ids {
                let entry = self.entries.get_mut(id).expect("indexed");
                if entry.root == root {
                    entry.used = tick;
                    return *id;
                }
            }
        }
        let found =
            self.by_root.get(root).and_then(|ids| ids.iter().copied().find(|id| *self.entries[id].set == *set.get()));
        if let Some(id) = found {
            if let Shared::Arc(arc) = set {
                let old = std::mem::replace(&mut self.entries.get_mut(&id).expect("indexed").set, arc.clone());
                self.unindex_addr(Arc::as_ptr(&old) as usize, id);
                self.by_addr.entry(set.addr()).or_default().push(id);
            }
            self.entries.get_mut(&id).expect("indexed").used = tick;
            return id;
        }
        self.next += 1;
        let id = self.next;
        let arc = set.to_arc();
        self.by_addr.entry(Arc::as_ptr(&arc) as usize).or_default().push(id);
        self.by_root.entry(root.to_path_buf()).or_default().push(id);
        self.entries.insert(id, SetEntry { root: root.to_path_buf(), set: arc, key: None, used: tick });
        if self.entries.len() > SETS_KEPT {
            let oldest = self.entries.iter().min_by_key(|(_, entry)| entry.used).map(|(id, _)| *id).expect("not empty");
            self.remove(oldest);
        }
        id
    }

    /// The set and folder of `id`.
    pub(super) fn get(&self, id: u64) -> Option<(Arc<SetMeta>, PathBuf)> {
        self.entries.get(&id).map(|entry| (entry.set.clone(), entry.root.clone()))
    }

    fn remove(&mut self, id: u64) {
        let Some(entry) = self.entries.remove(&id) else { return };
        self.unindex_addr(Arc::as_ptr(&entry.set) as usize, id);
        if let Some(ids) = self.by_root.get_mut(&entry.root) {
            ids.retain(|other| *other != id);
            if ids.is_empty() {
                self.by_root.remove(&entry.root);
            }
        }
    }

    fn unindex_addr(&mut self, addr: usize, id: u64) {
        if let Some(ids) = self.by_addr.get_mut(&addr) {
            ids.retain(|other| *other != id);
            if ids.is_empty() {
                self.by_addr.remove(&addr);
            }
        }
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }
}

impl Keys {
    /// The key `slot` shows `card` of the set `set` with: its last one if
    /// it was made from the same, asked for again off the UI thread when
    /// it's old (or the files changed since, `epoch`); `None` while a new
    /// one is made (then `view` is drawn again when it comes).
    pub(super) fn key_for(
        &mut self,
        slot: &SharedString,
        card: Shared<Card>,
        set: u64,
        opts: &RenderOptions,
        epoch: u64,
        view: Option<EntityId>,
    ) -> Option<blake3::Hash> {
        let now = Instant::now();
        self.tick += 1;
        let tick = self.tick;
        if let Some(memo) = self.memos.get_mut(slot) {
            memo.used = tick;
            memo.drawn = now;
            if memo.inputs.is(card, set, opts) {
                let key = memo.key;
                let fresh = memo.epoch == epoch && now - memo.at < KEY_FRESH;
                if !fresh && !self.pending.contains_key(slot) {
                    let (arc, known) = match &memo.inputs.card {
                        Known::Lent(arc) => (arc.clone(), Known::Lent(arc.clone())),
                        Known::Shared(_) => {
                            let arc = card.to_arc();
                            (arc.clone(), Known::of(card, &arc))
                        }
                    };
                    self.ask(slot, arc, known, set, opts, epoch, view);
                }
                return Some(key);
            }
        }
        // Already asked for: drawn again when it comes.
        if let Some(pending) = self.pending.get_mut(slot)
            && pending.inputs.is(card, set, opts)
        {
            if let Some(view) = view
                && !pending.views.contains(&view)
            {
                pending.views.push(view);
            }
            return None;
        }
        let arc = card.to_arc();
        let known = Known::of(card, &arc);
        self.ask(slot, arc, known, set, opts, epoch, view);
        None
    }

    #[allow(clippy::too_many_arguments)] // The ask's parts, as key_for has them.
    fn ask(
        &mut self,
        slot: &SharedString,
        card: Arc<Card>,
        known: Known,
        set: u64,
        opts: &RenderOptions,
        epoch: u64,
        view: Option<EntityId>,
    ) {
        self.generation += 1;
        let generation = self.generation;
        let inputs = Inputs { card: known, set, opts: opts.clone() };
        self.pending.insert(slot.clone(), Pending { inputs, generation, views: view.into_iter().collect() });
        let at = Instant::now();
        self.asks.push(Ask { slot: slot.clone(), generation, card, set, opts: opts.clone(), epoch, at });
    }

    /// Whether keys were asked for and no task is making them yet; if so,
    /// the caller starts one ([`make_keys`]).
    pub(super) fn start_making(&mut self) -> bool {
        let start = !self.asks.is_empty() && !self.making;
        self.making |= start;
        start
    }

    /// The keys asked for, grouped by set, with what making them needs.
    fn take_asks(&mut self) -> Vec<SetAsks> {
        let mut by_set: HashMap<u64, SetAsks> = HashMap::new();
        for ask in self.asks.drain(..) {
            let group = match by_set.entry(ask.set) {
                std::collections::hash_map::Entry::Occupied(group) => group.into_mut(),
                std::collections::hash_map::Entry::Vacant(vacant) => {
                    let Some(entry) = self.sets.entries.get(&ask.set) else {
                        // The set was dropped meanwhile: asked again when drawn.
                        self.pending.remove(&ask.slot);
                        continue;
                    };
                    vacant.insert(SetAsks {
                        set: ask.set,
                        meta: entry.set.clone(),
                        root: entry.root.clone(),
                        key: entry.key,
                        asks: Vec::new(),
                    })
                }
            };
            group.asks.push(ask);
        }
        by_set.into_values().collect()
    }

    /// Takes in keys made: each view's new key, unless another was asked
    /// for meanwhile. Returns the views whose key is new.
    fn take_made(&mut self, made: Vec<MadeKeys>) -> Vec<EntityId> {
        let mut redraw = Vec::new();
        for set in made {
            if let Some(entry) = self.sets.entries.get_mut(&set.set) {
                entry.key = Some(set.key);
            }
            for (ask, key) in set.keys {
                self.made += 1;
                let Some(pending) = self.pending.remove(&ask.slot) else { continue };
                if pending.generation != ask.generation {
                    self.pending.insert(ask.slot, pending);
                    continue;
                }
                self.tick += 1;
                let old = self.memos.get(&ask.slot).map(|memo| (memo.key, memo.drawn));
                if old.is_none_or(|(old, _)| old != key) {
                    redraw.extend(pending.views.iter().copied());
                }
                let drawn = old.map_or(ask.at, |(_, drawn)| drawn);
                let memo =
                    KeyMemo { inputs: pending.inputs, epoch: ask.epoch, at: ask.at, key, drawn, used: self.tick };
                self.memos.insert(ask.slot, memo);
            }
        }
        if self.memos.len() > KEYS_KEPT {
            self.evict();
        }
        redraw.sort();
        redraw.dedup();
        redraw
    }

    /// Drops the least recently drawn eighth of the keys.
    fn evict(&mut self) {
        let mut used: Vec<u64> = self.memos.values().map(|memo| memo.used).collect();
        let cut = used.len() / 8;
        let (_, nth, _) = used.select_nth_unstable(cut);
        let below = *nth;
        self.memos.retain(|_, memo| memo.used > below);
    }

    /// Forgets the keys of lent cards not drawn for `kept` (each holds a
    /// copy of its card) and of shared cards no one holds any more.
    pub(super) fn sweep(&mut self, now: Instant, kept: Duration) {
        self.memos.retain(|_, memo| match &memo.inputs.card {
            Known::Shared(weak) => weak.strong_count() > 0,
            Known::Lent(_) => now - memo.drawn < kept,
        });
    }

    /// Makes `slot`'s key and its last draw `by` older.
    #[cfg(test)]
    pub(super) fn age(&mut self, slot: &SharedString, by: Duration) {
        if let Some(memo) = self.memos.get_mut(slot) {
            memo.at -= by;
            memo.drawn -= by;
        }
    }

    /// Makes every key asked for now, on this thread: what the tests and
    /// the measurements do in place of [`make_keys`]. Returns the views to
    /// draw again.
    /// Tests only: how many keys views asked for.
    #[cfg(test)]
    pub(super) fn asked(&self) -> u64 {
        self.generation
    }

    #[cfg(test)]
    pub(super) fn make_now(&mut self) -> Vec<EntityId> {
        let asks = self.take_asks();
        let made = asks.into_iter().map(make).collect();
        self.making = false;
        self.take_made(made)
    }
}

/// The keys asked for of one set.
struct SetAsks {
    set: u64,
    meta: Arc<SetMeta>,
    root: PathBuf,
    key: Option<SetKey>,
    asks: Vec<Ask>,
}

/// The keys made for one set's asks.
struct MadeKeys {
    set: u64,
    key: SetKey,
    keys: Vec<(Ask, blake3::Hash)>,
}

/// Makes the keys of one set's asks, its files and metadata looked at once.
fn make(set: SetAsks) -> MadeKeys {
    let key = set.key.unwrap_or_else(|| card_render::set_key(&set.meta));
    let mut files = KeyFiles::new(&set.root);
    let keys = set
        .asks
        .into_iter()
        .map(|ask| {
            let made = card_render::cache_key_with(&ask.card, &set.meta, key, &mut files, &ask.opts);
            (ask, made)
        })
        .collect();
    MadeKeys { set: set.set, key, keys }
}

/// Makes the keys asked for, off the UI thread, until none are left; each
/// view whose key is new is drawn again.
pub(super) fn make_keys(cx: &App) {
    cx.spawn(async move |cx| {
        loop {
            let asks = cx.update(|cx| {
                let images = cx.try_global::<CardImages>()?;
                let mut state = images.0.borrow_mut();
                let asks = state.keys.take_asks();
                if asks.is_empty() {
                    state.keys.making = false;
                    return None;
                }
                Some(asks)
            });
            let Some(asks) = asks else { return };
            let made: Vec<MadeKeys> = cx.background_spawn(async move { asks.into_iter().map(make).collect() }).await;
            cx.update(|cx| {
                let views = match cx.try_global::<CardImages>() {
                    Some(images) => images.0.borrow_mut().keys.take_made(made),
                    None => Vec::new(),
                };
                super::redraw(cx, views);
            });
        }
    })
    .detach();
}

/// The key of `card` as a view of it asks for it, made off the UI thread:
/// for a [`super::prefetch`], which has no view to remember it by.
pub(super) async fn key_of(
    cx: &mut AsyncApp,
    card: Arc<Card>,
    set: Arc<SetMeta>,
    root: PathBuf,
    opts: RenderOptions,
) -> blake3::Hash {
    cx.background_spawn(async move { card_render::cache_key(&card, &set, &root, &opts) }).await
}
