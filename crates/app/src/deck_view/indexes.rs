//! What the deck builder makes of its pool: the cards by name (Match Now,
//! a pasted list), the names Quick add finds and the basic lands. A
//! collection's open decks share one pool (`crate::shared_pool`), so these
//! are made once per pool and format, for all of them, and kept while a
//! view holds that pool ([`of`]). Made off the UI thread.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};

use card::deck_list::{Catalog, search::Names};
use card::decks::BasicLands;
use card::play::Pool;

use super::Look;

/// What is made of a pool for its decks.
pub(crate) struct Indexes {
    pub catalog: Arc<Catalog>,
    pub names: Arc<Names>,
    pub basics: Arc<BasicLands>,
}

/// How many are kept of pools no view holds any more: none, past the few
/// just let go of.
const KEPT: usize = 4;

/// Each pool's, with its format's sets: by the pool's sets as read, so a
/// deck's own pool of the same sets (its collection's and the other sets
/// it names) finds what another deck's made.
#[allow(clippy::type_complexity)]
static MADE: Mutex<Vec<(Weak<Pool>, Option<Vec<String>>, Arc<Indexes>)>> = Mutex::new(Vec::new());

#[cfg(test)]
thread_local! {
    /// Tests only: how many times they were made on this thread.
    pub(crate) static MAKES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// What is made of `pool` (its sets drawn with `looks`) for decks of the
/// format of `format`: made now, or found made. Reads no files; never on
/// the UI thread.
pub(crate) fn of(pool: &Arc<Pool>, looks: &HashMap<String, Look>, format: Option<&[String]>) -> Arc<Indexes> {
    // Held while made: a second deck of the same pool waits for these.
    let Ok(mut made) = MADE.lock() else { return Arc::new(make(pool, looks, format)) };
    made.retain(|(of, ..)| of.strong_count() > 0);
    let same = |of: &Weak<Pool>| of.upgrade().is_some_and(|of| of.same_as(pool) && of.codes() == pool.codes());
    if let Some((.., indexes)) = made.iter().find(|(of, sets, _)| sets.as_deref() == format && same(of)) {
        return indexes.clone();
    }
    let indexes = Arc::new(make(pool, looks, format));
    made.insert(0, (Arc::downgrade(pool), format.map(<[String]>::to_vec), indexes.clone()));
    made.truncate(KEPT);
    indexes
}

fn make(pool: &Pool, looks: &HashMap<String, Look>, format: Option<&[String]>) -> Indexes {
    #[cfg(test)]
    MAKES.with(|makes| makes.set(makes.get() + 1));
    let metas = looks.iter().map(|(code, look)| (code.clone(), look.meta.clone())).collect();
    Indexes {
        catalog: Arc::new(Catalog::new(&pool.cards, &metas)),
        names: Arc::new(Names::new(&pool.cards, &metas, format)),
        basics: Arc::new(BasicLands::new(&pool.cards, &metas, format.unwrap_or_default())),
    }
}
