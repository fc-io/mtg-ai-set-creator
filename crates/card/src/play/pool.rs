//! The constructed pool: the cards of the sets enabled for constructed
//! ([`Sets::pool_sets`]), frozen as a game keeps them, by the key decks
//! name them with (`SWE:shock`). A set whose folder is missing adds
//! nothing. The deck builder lists [`Pool::iter`]; [`Pool::is_stale`]
//! tells it when to read the pool again.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::SystemTime;

use super::Sets;
use crate::game::setup;
use crate::{Card, decks, folders};

/// What a pool was read from: each set's code and folder, the newest
/// change in its card folder (a file added, removed, renamed or written)
/// and how many files it has. Taking one costs a walk of the card folders
/// and a `stat` per card file, no reads: cheap enough every few seconds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PoolStamp(Vec<(String, PathBuf, Option<SystemTime>, usize)>);

impl PoolStamp {
    pub fn of(sets: &Sets) -> PoolStamp {
        let one = |(code, root): (String, PathBuf)| {
            let dir = folders::cards_dir(&root);
            let files = folders::files_under(&dir);
            let modified = |path: &PathBuf| path.metadata().and_then(|meta| meta.modified()).ok();
            let newest = std::iter::once(folders::tree_stamp(&dir)).chain(files.iter().map(modified)).flatten().max();
            (code, root, newest, files.len())
        };
        PoolStamp(sets.pool_sets().into_iter().map(one).collect())
    }
}

/// One card of the pool, borrowed from it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PoolCard<'a> {
    /// What a deck line names: `SWE:shock` ([`decks::Line::key`]).
    pub key: &'a str,
    /// The library's code for its set.
    pub set: &'a str,
    /// Its id in its set ([`crate::card_ids`]).
    pub id: &'a str,
    pub card: &'a Card,
}

impl PoolCard<'_> {
    /// Tokens are in the pool for games to make, not for decks.
    pub fn is_token(&self) -> bool {
        setup::is_token(self.card)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pool {
    /// By key, as [`decks::check`] and [`decks::to_game_deck`] take them.
    pub cards: BTreeMap<String, Card>,
    stamp: PoolStamp,
}

impl Pool {
    /// The cards of `sets`' constructed sets, read now.
    pub fn load(sets: &Sets) -> Pool {
        // Taken first: a change while the cards are read shows as stale.
        let stamp = PoolStamp::of(sets);
        Pool { cards: decks::pool(None, &sets.pool_sets()), stamp }
    }

    /// Every card, by key (so by set code, then id); the UI filters and
    /// sorts.
    pub fn iter(&self) -> impl Iterator<Item = PoolCard<'_>> {
        self.cards.iter().filter_map(|(key, card)| {
            let (set, id) = key.split_once(':')?;
            Some(PoolCard { key, set, id, card })
        })
    }

    pub fn get(&self, key: &str) -> Option<&Card> {
        self.cards.get(key)
    }

    pub fn stamp(&self) -> &PoolStamp {
        &self.stamp
    }

    /// Whether the sets' cards (or which sets are in the pool) changed
    /// since this pool was read: time to [`Self::load`] again.
    pub fn is_stale(&self, sets: &Sets) -> bool {
        PoolStamp::of(sets) != self.stamp
    }

    /// The pool's tokens as a game's extra cards, under their game stems
    /// (`~set/SWE/goblin`, [`decks::stem_for`]).
    pub fn tokens(&self) -> BTreeMap<String, Card> {
        self.iter().filter(PoolCard::is_token).map(|card| (decks::stem_for(card.key), card.card.clone())).collect()
    }
}
