//! One pool of cards per collection of the Play library, shared by every
//! view of it in the app ([`of`]): its Cards overview and charts
//! (`constructed_view::CollectionCards`), its Decks tab, each of its open
//! decks and Import Deck… take their format's cards from here, and the
//! agent takes them as they are (`agent::play::pools`). A Legacy format's
//! ~100,000 printings take some 700 MB: read once, kept once.
//!
//! - **Shown as it comes.** The first read publishes the pool so far every
//!   [`EVERY`] (`Pool::reload_by_parts`), the sets in the format's order,
//!   with how many are read ([`SharedPool::progress`]). The views that
//!   draw cards show them as they come; the others wait for the whole
//!   pool ([`SharedPool::complete`]).
//! - **Read again a set at a time.** While a view of it shows
//!   ([`SharedPool::drawn`]), one poller looks every [`POLL`] for changed
//!   cards or sets, off the UI thread (`Pool::is_stale`). A set an import
//!   brings ([`Added`]), a change of the collection and the workspace's
//!   reads of the library ([`SharedPool::library_read`]) ask for a read
//!   too. A read reads only the sets that changed or came
//!   (`Pool::reload`); at most one runs, and one more follows when
//!   anything asked meanwhile.
//! - **A new pool, a new version.** Each pool it publishes is a new `Arc`
//!   ([`SharedPool::version`] counts them), sharing every set that didn't
//!   change with the one before; a read that found nothing new keeps the
//!   one it had. What a view makes of it (a deck's catalog, the
//!   overview's filter index) it makes again when the `Arc` changes, not
//!   at every notice.
//! - Letting go of an old pool costs the UI thread little: a big set's
//!   cards are freed on a thread of their own (`card::play::Pool`).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use card::SetMeta;
use card::play::{Collection, Library, Pool, Sets};
use gpui_kit::*;

use crate::magic_set::jobs::{Added, jobs};

#[cfg(test)]
mod tests;

/// How often the pool's poller looks for changed cards while a view of it
/// shows.
pub(crate) const POLL: Duration = Duration::from_secs(3);
/// How often a first read publishes what it has read so far.
pub(crate) const EVERY: Duration = Duration::from_millis(500);

/// Each set's folder and `set.toml`, by code: what its cards are drawn with.
pub(crate) type Looks = HashMap<String, (PathBuf, Arc<SetMeta>)>;

/// The shared pools, by library and collection folder: held by their
/// views, so one goes when the last view of it does.
#[derive(Default)]
struct Registry(HashMap<(PathBuf, String), WeakEntity<SharedPool>>);

impl Global for Registry {}

/// The shared pool of the collection in `folder` of `library`, for a view
/// that opens: the one the app has, which looks again for changed cards (as
/// a view read them when it opened), else a new one, which starts reading.
pub(crate) fn of(library: &Library, folder: &str, cx: &mut App) -> Entity<SharedPool> {
    of_every(library, folder, EVERY, cx)
}

/// [`of`], a first read publishing what it has every `every`.
pub(crate) fn of_every(library: &Library, folder: &str, every: Duration, cx: &mut App) -> Entity<SharedPool> {
    if let Some(pool) = existing(library, folder, cx) {
        pool.update(cx, |pool, cx| pool.refresh(cx));
        return pool;
    }
    let pool = cx.new(|cx| SharedPool::new(library.clone(), folder, every, cx));
    let registry = cx.default_global::<Registry>();
    registry.0.retain(|_, pool| pool.upgrade().is_some());
    registry.0.insert((library.root().to_path_buf(), folder.to_owned()), pool.downgrade());
    pool
}

/// The shared pool of the collection in `folder`, if the app has one.
pub(crate) fn existing(library: &Library, folder: &str, cx: &App) -> Option<Entity<SharedPool>> {
    let registry = cx.try_global::<Registry>()?;
    registry.0.get(&(library.root().to_path_buf(), folder.to_owned()))?.upgrade()
}

/// Every shared pool of `library`'s collections.
pub(crate) fn all(library: &Library, cx: &App) -> Vec<Entity<SharedPool>> {
    let Some(registry) = cx.try_global::<Registry>() else { return Vec::new() };
    let root = library.root();
    registry.0.iter().filter(|((of, _), _)| of == root).filter_map(|(_, pool)| pool.upgrade()).collect()
}

/// The collection in `old` is in `new` now: its pool goes with it, as read.
pub(crate) fn moved(library: &Library, old: &str, new: &str, cx: &mut App) {
    let Some(pool) = existing(library, old, cx) else { return };
    let registry = cx.default_global::<Registry>();
    registry.0.remove(&(library.root().to_path_buf(), old.to_owned()));
    registry.0.insert((library.root().to_path_buf(), new.to_owned()), pool.downgrade());
    pool.update(cx, |pool, cx| {
        pool.folder = new.to_owned();
        pool.read_soon(cx);
    });
}

/// What a read of the pool found.
struct Read {
    pool: Arc<Pool>,
    sets: Sets,
    looks: Arc<Looks>,
    collection: Option<Collection>,
    /// The format's sets' folders as the library lists them, before the
    /// format's own choices ([`Sets::for_format`]).
    roots: Vec<(String, PathBuf)>,
}

/// What a first read has read so far: the pool, how many sets of how
/// many, and (with the first) the sets' looks.
type Part = (Arc<Pool>, (usize, usize), Option<Arc<Looks>>);

pub(crate) struct SharedPool {
    library: Library,
    folder: String,
    /// The collection as last read, none when it doesn't read.
    collection: Option<Collection>,
    /// The pool shown: part of it while first read ([`Self::progress`]).
    pool: Arc<Pool>,
    /// The sets it was read from, as its format has them.
    sets: Sets,
    looks: Arc<Looks>,
    roots: Vec<(String, PathBuf)>,
    /// It was read whole at least once.
    loaded: bool,
    progress: Option<(usize, usize)>,
    version: u64,
    reading: Option<Task<()>>,
    /// Something asked for a read while one ran: another after it.
    again: bool,
    /// A read was asked for soon ([`Self::read_soon`]).
    soon: bool,
    /// The format's sets' folders a library read found while a read ran:
    /// another read after it unless it found them so too; and so for the
    /// sets that came meanwhile, by code.
    roots_seen: Option<Vec<(String, PathBuf)>>,
    came: Vec<String>,
    polling: Option<Task<()>>,
    /// When a view of it last drew: it polls only while one shows.
    drawn: Option<Instant>,
    /// How often a first read publishes what it has.
    every: Duration,
    /// Tests only: how many reads it began, and how many pollers.
    #[cfg(test)]
    pub(crate) reads: usize,
    #[cfg(test)]
    pub(crate) pollers: usize,
    /// Tests only: each read begun, and the sets each one read.
    #[cfg(test)]
    pub(crate) log: Vec<String>,
    _added: Subscription,
}

impl SharedPool {
    fn new(library: Library, folder: &str, every: Duration, cx: &mut Context<Self>) -> Self {
        let downloads = jobs(cx);
        let added = cx.subscribe(&downloads, |this, _, added: &Added, cx| {
            let Some(collection) = &this.collection else { return };
            let format = &collection.format;
            let ours =
                |code: &&String| format.magic_set(code).is_some_and(|id| id.eq_ignore_ascii_case(&added.scryfall));
            let Some(code) = format.sets.iter().find(ours).cloned() else { return };
            match this.reading.is_some() && !added.update {
                // A read under way may have found it: another after it if not.
                true => this.came.push(code),
                // The workspace registers the folder on the same event.
                // Let it finish before taking the next library snapshot.
                false => this.read_soon(cx),
            }
        });
        let mut pool = Self {
            collection: library.collection(folder).ok(),
            library,
            folder: folder.to_owned(),
            pool: Arc::new(Pool::default()),
            sets: Sets::default(),
            looks: Arc::default(),
            roots: Vec::new(),
            loaded: false,
            progress: None,
            version: 0,
            reading: None,
            again: false,
            soon: false,
            roots_seen: None,
            came: Vec::new(),
            polling: None,
            drawn: None,
            every,
            #[cfg(test)]
            reads: 0,
            #[cfg(test)]
            pollers: 0,
            #[cfg(test)]
            log: Vec::new(),
            _added: added,
        };
        pool.read(cx);
        pool
    }

    /// The pool as it stands: part of it while first read.
    pub(crate) fn pool(&self) -> &Arc<Pool> {
        &self.pool
    }

    /// The whole pool, once read: what a view that checks decks takes.
    pub(crate) fn complete(&self) -> Option<&Arc<Pool>> {
        (self.loaded).then_some(&self.pool)
    }

    /// The sets it was read from, as its format has them.
    pub(crate) fn sets(&self) -> &Sets {
        &self.sets
    }

    pub(crate) fn looks(&self) -> &Arc<Looks> {
        &self.looks
    }

    pub(crate) fn folder(&self) -> &str {
        &self.folder
    }

    /// It was read whole at least once.
    pub(crate) fn loaded(&self) -> bool {
        self.loaded
    }

    /// While first read: how many of the format's sets were read, of how
    /// many.
    pub(crate) fn progress(&self) -> Option<(usize, usize)> {
        self.progress
    }

    /// A read runs, or is about to: what it reads is newer than the pool.
    pub(crate) fn busy(&self) -> bool {
        self.reading.is_some() || self.soon
    }

    /// Looks again for changed cards, soon, unless a read is under way: a
    /// view that reads its cards again (a deck builder's) asks for it. It
    /// is told when the read is done, as after every read.
    pub(crate) fn refresh(&mut self, cx: &mut Context<Self>) {
        if !self.busy() {
            self.read_soon(cx);
        }
    }

    /// How many pools it published: a new one each time its cards changed.
    pub(crate) fn version(&self) -> u64 {
        self.version
    }

    /// A view of it drew: it looks for changed cards while one shows.
    pub(crate) fn drawn(&mut self, cx: &mut Context<Self>) {
        self.drawn = Some(cx.background_executor().now());
        if self.polling.is_some() {
            return;
        }
        #[cfg(test)]
        {
            self.pollers += 1;
        }
        self.polling = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL).await;
                let Ok(check) = this.update(cx, |this, cx| {
                    let now = cx.background_executor().now();
                    let showing = this.drawn.is_some_and(|drawn| now.saturating_duration_since(drawn) < POLL * 2);
                    (showing && this.loaded && this.reading.is_none())
                        .then(|| (this.pool.clone(), this.library.clone(), this.folder.clone()))
                }) else {
                    break;
                };
                let Some((pool, library, folder)) = check else { continue };
                let stale = cx.background_spawn(async move { stale(&pool, &library, &folder) }).await;
                if stale {
                    this.update(cx, |this, cx| this.read(cx)).ok();
                }
            }
        }));
    }

    /// The collection may have changed (its sets, its name): read again.
    pub(crate) fn collection_changed(&mut self, cx: &mut Context<Self>) {
        self.read_soon(cx);
    }

    /// The workspace read the library, which lists `sets`: a read if the
    /// format's sets are in other folders now, or came or went; when a read
    /// runs, after it unless it found them so.
    pub(crate) fn library_read(&mut self, sets: &Sets, cx: &mut Context<Self>) {
        let codes = self.collection.as_ref().map(|c| c.format.sets.as_slice()).unwrap_or_default();
        let roots = sets.roots_of(codes);
        if self.soon {
            return;
        }
        if self.reading.is_some() {
            self.roots_seen = Some(roots);
        } else if roots != self.roots {
            self.read_soon(cx);
        }
    }

    /// [`Self::read`] once what asks for it now is done: those who ask in
    /// the same turn (the collection's views told of a change one by one,
    /// the workspace registering a set that came) get one read.
    pub(crate) fn read_soon(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.soon, true) {
            return;
        }
        let pool = cx.weak_entity();
        cx.defer(move |cx| {
            pool.update(cx, |pool, cx| {
                pool.soon = false;
                pool.read(cx);
            })
            .ok();
        });
    }

    /// Reads the pool again, off the UI thread: only the sets that changed
    /// or came; the first time, a part at a time. One read at a time, and
    /// one more after it when asked meanwhile.
    pub(crate) fn read(&mut self, cx: &mut Context<Self>) {
        if self.reading.is_some() {
            self.again = true;
            return;
        }
        self.again = false;
        #[cfg(test)]
        {
            self.reads += 1;
            self.log.push("begin".into());
        }
        let (library, folder, base) = (self.library.clone(), self.folder.clone(), self.pool.clone());
        let (by_parts, every, had) = (!self.loaded, self.every, self.looks.clone());
        let (send, mut parts) = futures::channel::mpsc::unbounded::<Part>();
        let work = cx.background_spawn(async move {
            let collection = library.collection(&folder).ok();
            let format = collection.as_ref().map(|collection| collection.format.clone());
            let codes = format.as_ref().map(|format| format.sets.clone()).unwrap_or_default();
            let listed = library.sets().0;
            let roots = listed.roots_of(&codes);
            let sets = listed.for_format(format.as_ref());
            let looks = looks_of(&sets, &codes, &had);
            let pool = match by_parts {
                true => {
                    let mut looks = Some(looks.clone());
                    let mut partly = |pool: Pool, read| {
                        send.unbounded_send((Arc::new(pool), read, looks.take())).ok();
                    };
                    base.reload_by_parts(&sets, &codes, every, &mut partly)
                }
                false => base.reload(&sets, &codes),
            };
            drop(send);
            Read { pool: Arc::new(pool), sets, looks, collection, roots }
        });
        self.reading = Some(cx.spawn(async move |this, cx| {
            use futures::StreamExt as _;
            while let Some(mut part) = parts.next().await {
                // The newest of those waiting, with the looks of the first.
                while let Ok(newer) = parts.try_recv() {
                    let looks = part.2.take();
                    part = newer;
                    part.2 = part.2.take().or(looks);
                }
                this.update(cx, |this, cx| this.take_part(part, cx)).ok();
            }
            let read = work.await;
            this.update(cx, |this, cx| this.take_read(read, cx)).ok();
        }));
    }

    /// Tests only: shows `pool` as a first read's part, `read` of its sets.
    #[cfg(test)]
    pub(crate) fn show_part(&mut self, pool: Arc<Pool>, read: (usize, usize), cx: &mut Context<Self>) {
        self.loaded = false;
        self.take_part((pool, read, None), cx);
    }

    /// Tests only: shows `pool` as a first read's whole pool.
    #[cfg(test)]
    pub(crate) fn show_whole(&mut self, pool: Arc<Pool>, cx: &mut Context<Self>) {
        (self.pool, self.loaded, self.progress) = (pool, true, None);
        self.version += 1;
        cx.notify();
    }

    fn take_part(&mut self, (pool, read, looks): Part, cx: &mut Context<Self>) {
        if let Some(looks) = looks {
            self.looks = looks;
        }
        self.pool = pool;
        self.progress = Some(read);
        self.version += 1;
        cx.notify();
    }

    fn take_read(&mut self, read: Read, cx: &mut Context<Self>) {
        self.reading = None;
        let Read { pool, sets, looks, collection, roots } = read;
        #[cfg(test)]
        self.log.push(format!("read {}", pool.read_since(&self.pool).join(" ")));
        let same = self.loaded && pool.same_as(&self.pool) && pool.codes() == self.pool.codes();
        if self.roots_seen.take().is_some_and(|seen| seen != roots) {
            self.again = true;
        }
        for code in std::mem::take(&mut self.came) {
            self.again |= !roots.iter().any(|(has, _)| *has == code);
        }
        (self.sets, self.roots, self.collection) = (sets, roots, collection);
        if !same {
            (self.pool, self.looks) = (pool, looks);
            self.version += 1;
        }
        (self.loaded, self.progress) = (true, None);
        crate::agent::play::pools::offer(&self.pool);
        if self.again {
            self.read(cx);
        }
        // Told even when nothing changed: a view waiting for the read
        // ([`Self::busy`]) takes the pool now.
        cx.notify();
    }
}

/// Whether the pool of the collection in `folder` is no longer as its
/// files are: its sets changed, or their cards. Reads files.
fn stale(pool: &Pool, library: &Library, folder: &str) -> bool {
    let collection = library.collection(folder).ok();
    let format = collection.as_ref().map(|collection| &collection.format);
    let codes = format.map(|format| format.sets.as_slice()).unwrap_or_default();
    codes != pool.codes() || pool.is_stale(&library.sets().0.for_format(format))
}

/// The folder and `set.toml` of each set of `codes` in `sets`: those of
/// `had` that are as they were, the same `Arc`s (the card images know a set
/// by its `Arc`, so a set read again as it was keeps its cards' images), and
/// `had` itself when every one is.
pub(crate) fn looks_of(sets: &Sets, codes: &[String], had: &Arc<Looks>) -> Arc<Looks> {
    let roots = sets.roots_of(codes).into_iter();
    let looks: Looks = roots
        .map(|(code, root)| {
            let meta = card::project::load_set(&root).unwrap_or_default();
            let kept = had.get(&code).filter(|(at, old)| *at == root && **old == meta);
            let look = kept.cloned().unwrap_or_else(|| (root, Arc::new(meta)));
            (code, look)
        })
        .collect();
    let same = |(code, (_, meta)): (&String, &(PathBuf, Arc<SetMeta>))| {
        had.get(code).is_some_and(|(_, old)| Arc::ptr_eq(old, meta))
    };
    match looks.len() == had.len() && looks.iter().all(same) {
        true => had.clone(),
        false => Arc::new(looks),
    }
}
