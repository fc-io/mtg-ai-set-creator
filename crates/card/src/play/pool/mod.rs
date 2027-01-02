//! A pool of cards: the cards of some of the sets Play Mode knows (a
//! collection's, [`super::Format::sets`]; or those a game's decks name),
//! frozen as a game keeps them, by the key decks name them with
//! (`SWE:shock`). A set whose folder is missing adds nothing. A collection's
//! card overview and its decks' previews list [`Pool::iter`];
//! [`Pool::is_stale`] tells them when to read the pool again, and
//! [`Pool::reload`] reads again only the sets that changed.
//!
//! A pool is kept a set at a time ([`PoolCards`]): each set's cards, where
//! they came from ([`super::compatibility`]) and what they were read from
//! ([`stamp`]), shared between a pool and the pools reloaded from it. The
//! sets are read several at a time, each card file once ([`read`]); a big
//! pool can be shown as it comes ([`Pool::reload_by_parts`]). A big set's
//! cards are let go of on a thread of their own ([`away`]), so dropping a
//! pool costs its holder little whatever thread it is on.
//!
//! A pool's card has its English text and its translation into its set's
//! language (`set.toml`'s `language`, what the set's cards are drawn in)
//! when it has one; the other languages' translations stay in the files.
//! So a search of the pool, a deck list's names and the agent find a card
//! by its English name or its name in its set's language. A set's
//! language changed is a change to its `set.toml`, read again with it.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::Sets;
use super::compatibility::Source;
use crate::game::setup;
use crate::{Card, CardMap as _, decks};

/// How many sets [`Pool::reload_by_parts`] reads at a time.
const PART: usize = 16;

mod away;
mod cards;
mod read;
mod stamp;

#[cfg(test)]
pub(crate) use away::AWAY;
pub(crate) use away::free as free_away;
pub use cards::PoolCards;
pub(crate) use read::each;
#[cfg(test)]
pub(crate) use read::{CARD_READS, READ_LATE};
#[cfg(test)]
pub(crate) use stamp::CONTENT_READS;

/// One set of a pool: its cards by key, where they came from and what
/// they were read from.
#[derive(Debug)]
pub(crate) struct Piece {
    pub(crate) code: String,
    pub(crate) root: PathBuf,
    /// What every key here starts with, `SWE:`; empty for the one piece of
    /// a pool read from no files ([`Pool::of`]), which has any keys.
    pub(crate) prefix: String,
    pub(crate) cards: BTreeMap<String, Card>,
    pub(crate) source: Option<Source>,
    pub(crate) stamp: stamp::SetStamp,
}

impl Drop for Piece {
    fn drop(&mut self) {
        away::free(self.cards.len(), std::mem::take(&mut self.cards));
    }
}

impl PartialEq for Piece {
    fn eq(&self, other: &Piece) -> bool {
        (&self.code, &self.root, &self.prefix, &self.cards, &self.source, &self.stamp)
            == (&other.code, &other.root, &other.prefix, &other.cards, &other.source, &other.stamp)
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
    /// By key, as [`decks::check`] and [`decks::to_game_deck`] take them
    /// ([`crate::CardMap`]).
    pub cards: PoolCards,
    /// The codes of the sets it was read from, as asked.
    codes: Vec<String>,
    /// No stamp was taken ([`Pool::load_unstamped`], [`Pool::of`]):
    /// nothing to tell a change by, so always stale.
    untaken: bool,
}

impl Pool {
    /// The cards of the sets with `codes` ([`Sets::roots_of`]), read now.
    pub fn load(sets: &Sets, codes: &[String]) -> Pool {
        Pool::read(sets, codes, true, &[])
    }

    /// [`Self::load`] without a stamp, for a caller that reads the pool
    /// once and never asks [`Self::is_stale`] (the constructed game view's
    /// saved decks, on the UI thread): each card file read once, no `stat`
    /// of each or hash for a stamp. Such a pool can't tell whether its
    /// cards changed, so it is always stale: asked, it says to read it
    /// again.
    pub fn load_unstamped(sets: &Sets, codes: &[String]) -> Pool {
        Pool::read(sets, codes, false, &[])
    }

    /// `cards`, by key, as a pool that was read from no files (an example's,
    /// a test's): always stale.
    pub fn of(cards: BTreeMap<String, Card>) -> Pool {
        let piece = Piece {
            code: String::new(),
            root: PathBuf::new(),
            prefix: String::new(),
            cards,
            source: None,
            stamp: stamp::SetStamp::Untaken,
        };
        Pool { cards: PoolCards::new(vec![Arc::new(piece)]), codes: Vec::new(), untaken: true }
    }

    /// The pool of the sets with `codes` now, as [`Self::load`] reads it,
    /// sharing with this one each set that is as it was: only a set that
    /// changed since ([`Self::is_stale`]) or is new to the pool is read;
    /// one no longer asked for, or gone, is left out. From a pool without a
    /// stamp, all of them are read.
    pub fn reload(&self, sets: &Sets, codes: &[String]) -> Pool {
        let kept: &[Arc<Piece>] = if self.untaken { &[] } else { self.cards.pieces() };
        Pool::read(sets, codes, true, kept)
    }

    fn read(sets: &Sets, codes: &[String], stamped: bool, kept: &[Arc<Piece>]) -> Pool {
        let pieces = read::sets(&sets.roots_of(codes), stamped, kept);
        Pool { cards: PoolCards::new(pieces), codes: codes.to_vec(), untaken: !stamped }
    }

    /// [`Self::reload`] a few sets at a time, for a view that shows a big
    /// pool as it comes (a first read, from [`Pool::default`]): the sets are
    /// read in `codes`' order, [`PART`] at a time, and after a part, once
    /// `every` has passed since the start or the last call, `partly` is
    /// given the pool so far: the sets kept and those read, a set still to
    /// be read again as it was, each with its stamp; and how many of the
    /// sets to read were read, of how many. Never the whole pool, which it
    /// returns.
    pub fn reload_by_parts(
        &self,
        sets: &Sets,
        codes: &[String],
        every: Duration,
        partly: &mut dyn FnMut(Pool, (usize, usize)),
    ) -> Pool {
        let kept: &[Arc<Piece>] = if self.untaken { &[] } else { self.cards.pieces() };
        let mut roots = sets.roots_of(codes);
        roots.sort_by_key(|(code, _)| codes.iter().position(|asked| asked == code));
        let mut last = Instant::now();
        let mut publish = |pieces: Vec<Arc<Piece>>, read: (usize, usize)| {
            if last.elapsed() < every {
                return;
            }
            last = Instant::now();
            let has = |code: &String| pieces.iter().any(|piece| piece.code == *code);
            let codes = codes.iter().filter(|code| has(code)).cloned().collect();
            partly(Pool { cards: PoolCards::new(pieces), codes, untaken: false }, read);
        };
        let pieces = read::sets_by_parts(&roots, true, kept, PART, &mut publish);
        Pool { cards: PoolCards::new(pieces), codes: codes.to_vec(), untaken: false }
    }

    /// This pool with the sets of `other` it hasn't, sharing the cards of
    /// both: a collection's pool with the other sets a deck names. It is
    /// stale when either is.
    pub fn with(&self, other: &Pool) -> Pool {
        let untaken = self.untaken || other.untaken;
        let mut codes = self.codes.clone();
        codes.extend(other.codes.iter().filter(|code| !self.codes.contains(code)).cloned());
        let mine = self.cards.pieces();
        // A pool read from no files has any keys in its one piece.
        if mine.iter().chain(other.cards.pieces()).any(|piece| piece.prefix.is_empty()) {
            let mut cards = other.cards.to_map();
            cards.extend(self.cards.to_map());
            return Pool { codes, untaken: true, ..Pool::of(cards) };
        }
        let mut pieces = mine.to_vec();
        pieces.extend(other.cards.pieces().iter().filter(|piece| !mine.iter().any(|m| m.code == piece.code)).cloned());
        Pool { cards: PoolCards::new(pieces), codes, untaken }
    }

    /// The codes of its sets that `before` hasn't as they were read for it:
    /// those read since (a reload's changed and new sets).
    pub fn read_since(&self, before: &Pool) -> Vec<String> {
        let had = |piece: &Arc<Piece>| before.cards.pieces().iter().any(|old| Arc::ptr_eq(old, piece));
        self.cards.pieces().iter().filter(|piece| !had(piece)).map(|piece| piece.code.clone()).collect()
    }

    /// Whether `other` is this pool's sets as read, the same pieces: what
    /// was made of one holds for the other.
    pub fn same_as(&self, other: &Pool) -> bool {
        let (a, b) = (self.cards.pieces(), other.cards.pieces());
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| Arc::ptr_eq(a, b))
    }

    /// The codes of the sets it was read from.
    pub fn codes(&self) -> &[String] {
        &self.codes
    }

    /// How many sets it has cards of, as read (a set whose folder is there).
    pub fn set_count(&self) -> usize {
        self.cards.pieces().iter().filter(|piece| !piece.prefix.is_empty()).count()
    }

    /// Every card, by key (so by set code, then id); the UI filters and
    /// sorts.
    pub fn iter(&self) -> impl Iterator<Item = PoolCard<'_>> {
        self.cards.iter().filter_map(|(key, card)| {
            let (set, id) = decks::split_key(key)?;
            Some(PoolCard { key, set, id, card })
        })
    }

    pub fn get(&self, key: &str) -> Option<&Card> {
        self.cards.get(key)
    }

    /// Whether the sets' cards (or which of them are there) changed
    /// since this pool was read: time to [`Self::reload`]. Always, for a
    /// pool read without a stamp ([`Self::load_unstamped`]). Each set is
    /// checked by its own stamp, several at a time.
    pub fn is_stale(&self, sets: &Sets) -> bool {
        if self.untaken {
            return true;
        }
        let roots = sets.roots_of(&self.codes);
        let pieces = self.cards.pieces();
        if roots.len() != pieces.len()
            || roots.iter().zip(pieces).any(|((code, root), piece)| *code != piece.code || *root != piece.root)
        {
            return true;
        }
        stamp::any_stale(pieces)
    }

    /// The sets it was read from that changed since, by code
    /// ([`Self::is_stale`] per set); a set new to the pool or gone from it
    /// isn't one.
    pub fn stale_sets(&self, sets: &Sets) -> Vec<String> {
        if self.untaken {
            return self.codes.clone();
        }
        let roots = sets.roots_of(&self.codes);
        let pieces: Vec<Arc<Piece>> = self
            .cards
            .pieces()
            .iter()
            .filter(|piece| roots.iter().any(|(code, root)| *code == piece.code && *root == piece.root))
            .cloned()
            .collect();
        let stale = stamp::each_stale(&pieces);
        pieces.iter().zip(stale).filter(|(_, stale)| *stale).map(|(piece, _)| piece.code.clone()).collect()
    }

    /// The pool's tokens as a game's extra cards, under their game stems
    /// (`~set/SWE/goblin`, [`decks::stem_for`]).
    pub fn tokens(&self) -> BTreeMap<String, Card> {
        self.iter().filter(PoolCard::is_token).map(|card| (decks::stem_for(card.key), card.card.clone())).collect()
    }

    /// Where the set with `code` came from, as read with its cards.
    pub(super) fn source(&self, code: &str) -> Option<&Source> {
        self.cards.piece(code)?.source.as_ref()
    }

    /// Whether any of its sets came from Scryfall or is a copy of one.
    pub(super) fn has_sources(&self) -> bool {
        self.cards.pieces().iter().any(|piece| piece.source.is_some())
    }
}
