//! A pool's cards by key, kept a set at a time: each set's own map, shared
//! between a pool and the pools reloaded from it ([`super::Pool::reload`]).
//! Looked up and listed as one map ([`CardMap`]), in the same order.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::Piece;
use crate::{Card, CardMap};

/// A pool's cards: one [`Piece`] per set, in the order of their keys'
/// prefixes (`AB:` before `ABC:` before `B:`). Every key of a piece
/// starts with its prefix, and no prefix starts another (each ends at its
/// first `:`), so listing the pieces one after another lists every key in
/// order. A pool read from no files has one piece, with any keys.
#[derive(Clone, Default)]
pub struct PoolCards {
    pieces: Vec<Arc<Piece>>,
    len: usize,
}

impl PoolCards {
    pub(super) fn new(mut pieces: Vec<Arc<Piece>>) -> PoolCards {
        pieces.sort_by(|a, b| a.prefix.cmp(&b.prefix));
        let len = pieces.iter().map(|piece| piece.cards.len()).sum();
        PoolCards { pieces, len }
    }

    pub(super) fn pieces(&self) -> &[Arc<Piece>] {
        &self.pieces
    }

    /// The piece of the set with `code`.
    pub(super) fn piece(&self, code: &str) -> Option<&Piece> {
        self.pieces.iter().find(|piece| piece.code == code).map(|piece| &**piece)
    }

    /// The piece that would hold `key`.
    fn holder(&self, key: &str) -> Option<&Piece> {
        if let [only] = self.pieces.as_slice()
            && only.prefix.is_empty()
        {
            return Some(only);
        }
        let end = key.find(':')? + 1;
        let prefix = &key[..end];
        let at = self.pieces.binary_search_by(|piece| piece.prefix.as_str().cmp(prefix)).ok()?;
        Some(&self.pieces[at])
    }
}

impl CardMap for PoolCards {
    fn get(&self, key: &str) -> Option<&Card> {
        self.holder(key)?.cards.get(key)
    }

    fn iter(&self) -> Box<dyn Iterator<Item = (&String, &Card)> + '_> {
        Box::new(self.pieces.iter().flat_map(|piece| piece.cards.iter()))
    }

    fn len(&self) -> usize {
        self.len
    }

    fn values(&self) -> Box<dyn Iterator<Item = &Card> + '_> {
        Box::new(self.pieces.iter().flat_map(|piece| piece.cards.values()))
    }

    fn keys(&self) -> Box<dyn Iterator<Item = &String> + '_> {
        Box::new(self.pieces.iter().flat_map(|piece| piece.cards.keys()))
    }
}

/// `pool.cards.get(key)` and the rest, without importing [`CardMap`].
impl PoolCards {
    pub fn get(&self, key: &str) -> Option<&Card> {
        CardMap::get(self, key)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &Card)> {
        self.pieces.iter().flat_map(|piece| piece.cards.iter())
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    pub fn values(&self) -> impl Iterator<Item = &Card> {
        self.pieces.iter().flat_map(|piece| piece.cards.values())
    }

    pub fn keys(&self) -> impl Iterator<Item = &String> {
        self.pieces.iter().flat_map(|piece| piece.cards.keys())
    }
}

/// The same cards by the same keys, however they are kept.
impl PartialEq for PoolCards {
    fn eq(&self, other: &PoolCards) -> bool {
        let shared = self.pieces.len() == other.pieces.len()
            && self.pieces.iter().zip(&other.pieces).all(|(a, b)| Arc::ptr_eq(a, b));
        shared || (self.len == other.len && self.iter().eq(other.iter()))
    }
}

impl PartialEq<BTreeMap<String, Card>> for PoolCards {
    fn eq(&self, other: &BTreeMap<String, Card>) -> bool {
        self.len == other.len() && self.iter().eq(other.iter())
    }
}

impl std::fmt::Debug for PoolCards {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

impl<'a> IntoIterator for &'a PoolCards {
    type Item = (&'a String, &'a Card);
    type IntoIter = Box<dyn Iterator<Item = (&'a String, &'a Card)> + 'a>;

    fn into_iter(self) -> Self::IntoIter {
        Box::new(self.iter())
    }
}
