//! The format's cards a request reads, read once and kept while their
//! files are as they were ([`current`]): a message, its repair round, a big
//! job's rounds, the check of what an answer wrote and the lookup tools'
//! calls all take the same [`Pool`], and one a view of the workspace has
//! read already (the open deck's, the collection's card overview) is taken
//! as it is. Whether a pool is still as read is its stamp's
//! ([`Pool::is_stale`]: a walk of the card folders and a `stat` a file, no
//! reads once the stamp has settled), so a card changed on disk is read
//! again with the next request.
//!
//! Also what is made of a pool once for every request on it, by the pool
//! ([`PerPool`]): the card list and its ranking ([`super::index`]), the names
//! an answer may call its cards ([`super::desk`]).

use std::sync::{Arc, LazyLock, Mutex, Weak};

use card::play::{Pool, Sets};

/// How many pools are kept: the last one read or taken. Any other stays
/// only while a view (or a request) holds it, so the agent never keeps a
/// format's cards in memory that nothing shows.
const KEPT: usize = 1;

static POOLS: LazyLock<Mutex<Vec<Arc<Pool>>>> = LazyLock::new(Default::default);

/// Held while a pool is read, so a second request for it (the tool server's
/// first call while it reads ahead) waits for that read instead of reading
/// the same files again.
static READING: Mutex<()> = Mutex::new(());

#[cfg(test)]
thread_local! {
    /// Tests only: how many pools this thread read ([`current`]).
    pub static READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The cards of the sets `codes` of `sets` as their files have them now:
/// `offered` (a view's pool, with the sets it was read from) when it has
/// them all and is still as read, else a pool read before that is, else
/// read now. Reads files: never on the UI thread.
pub fn current(sets: &Sets, codes: &[String], offered: Option<(Arc<Pool>, Sets)>) -> Arc<Pool> {
    let has = |pool: &Pool| codes.iter().all(|code| pool.codes().contains(code));
    // From the same folders: a view reads a shared format's sets as it
    // calls them ([`Sets::for_format`]), as the caller does.
    if let Some((pool, from)) = offered
        && has(&pool)
        && from.roots_of(codes) == sets.roots_of(codes)
        && !pool.is_stale(&from)
    {
        keep(&pool);
        return pool;
    }
    let fresh = || {
        let kept: Vec<Arc<Pool>> = POOLS.lock().map(|pools| pools.clone()).unwrap_or_default();
        kept.into_iter().find(|pool| has(pool) && !pool.is_stale(sets))
    };
    if let Some(pool) = fresh() {
        keep(&pool);
        return pool;
    }
    let _reading = READING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    // Read meanwhile.
    if let Some(pool) = fresh() {
        keep(&pool);
        return pool;
    }
    #[cfg(test)]
    READS.with(|reads| reads.set(reads.get() + 1));
    let pool = Arc::new(Pool::load(sets, codes));
    keep(&pool);
    pool
}

/// Keeps `pool` first, and no more than [`KEPT`].
fn keep(pool: &Arc<Pool>) {
    let Ok(mut pools) = POOLS.lock() else { return };
    pools.retain(|other| !Arc::ptr_eq(other, pool));
    pools.insert(0, pool.clone());
    pools.truncate(KEPT);
}

/// What is made of a pool (and `K`, what else it depends on) once, kept
/// while the pool is and for the last few pools: `get` makes it for one it
/// hasn't seen.
pub struct PerPool<K, T> {
    made: Mutex<Vec<Made<K, T>>>,
}

/// What was made of a pool, and of what else.
type Made<K, T> = (Weak<Pool>, K, Arc<T>);

impl<K: PartialEq, T> PerPool<K, T> {
    pub const fn new() -> Self {
        Self { made: Mutex::new(Vec::new()) }
    }

    pub fn get(&self, pool: &Arc<Pool>, key: K, make: impl FnOnce() -> T) -> Arc<T> {
        let same =
            |(made, own, _): &(Weak<Pool>, K, Arc<T>)| std::ptr::eq(made.as_ptr(), Arc::as_ptr(pool)) && *own == key;
        if let Ok(mut made) = self.made.lock() {
            made.retain(|(pool, ..)| pool.strong_count() > 0);
            if let Some((.., value)) = made.iter().find(|entry| same(entry)) {
                return value.clone();
            }
        }
        let value = Arc::new(make());
        if let Ok(mut made) = self.made.lock() {
            made.insert(0, (Arc::downgrade(pool), key, value.clone()));
            made.truncate(KEPT + 1);
        }
        value
    }
}
