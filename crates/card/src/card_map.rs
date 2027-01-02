//! Cards by the keys decks name them with (`SWE:shock`, a set's own
//! `shock`, a name's `"Lightning Bolt"`, [`crate::decks::Line::key`]): a
//! pool's, kept a set at a time ([`crate::play::PoolCards`]), or any map of
//! them. What the deck builder, the deck checks and the exports look cards
//! up in.

use std::collections::BTreeMap;

use crate::Card;

/// Cards by key, in key order.
pub trait CardMap: Sync {
    /// The card with `key`.
    fn get(&self, key: &str) -> Option<&Card>;

    /// Every card with its key, in key order.
    fn iter(&self) -> Box<dyn Iterator<Item = (&String, &Card)> + '_>;

    /// How many cards there are.
    fn len(&self) -> usize;

    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn contains_key(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    /// Every key, in order.
    fn keys(&self) -> Box<dyn Iterator<Item = &String> + '_> {
        Box::new(self.iter().map(|(key, _)| key))
    }

    /// Every card, in key order.
    fn values(&self) -> Box<dyn Iterator<Item = &Card> + '_> {
        Box::new(self.iter().map(|(_, card)| card))
    }

    /// The cards as one map of their own (a copy of each).
    fn to_map(&self) -> BTreeMap<String, Card> {
        self.iter().map(|(key, card)| (key.clone(), card.clone())).collect()
    }
}

impl<'a> IntoIterator for &'a dyn CardMap {
    type Item = (&'a String, &'a Card);
    type IntoIter = Box<dyn Iterator<Item = (&'a String, &'a Card)> + 'a>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl CardMap for BTreeMap<String, Card> {
    fn get(&self, key: &str) -> Option<&Card> {
        BTreeMap::get(self, key)
    }

    fn iter(&self) -> Box<dyn Iterator<Item = (&String, &Card)> + '_> {
        Box::new(BTreeMap::iter(self))
    }

    fn len(&self) -> usize {
        BTreeMap::len(self)
    }

    fn keys(&self) -> Box<dyn Iterator<Item = &String> + '_> {
        Box::new(BTreeMap::keys(self))
    }

    fn values(&self) -> Box<dyn Iterator<Item = &Card> + '_> {
        Box::new(BTreeMap::values(self))
    }

    fn to_map(&self) -> BTreeMap<String, Card> {
        self.clone()
    }
}
