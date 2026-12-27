//! The move from the one shared constructed pool to collections. Before
//! collections, the library had one pool (the sets marked `constructed = true`
//! in `sets.toml`) and every deck in `decks/<stem>.toml`. The move makes
//! a collection of that pool's sets, named after them ([`super::auto_name`]),
//! moves each deck into its folder (`collections/<folder>/decks/<stem>.toml`)
//! and takes the `constructed` marks out of `sets.toml`: one commit of the
//! library's history, "Move the constructed decks into collection …". Nothing
//! is deleted: every deck file is moved, whole.
//!
//! It runs when the library is opened ([`Library::open`]), and again after
//! a deck from before collections is restored from the archive. Run once more
//! it finds nothing to do. Decks without a pool (no set marked) go to the
//! first collection that has every set they name, else a new collection of those
//! sets.

use std::collections::BTreeMap;

use anyhow::{Context as _, Result};

use super::collections::{Collection, deck_key, deck_rel, deck_stem_for};
use super::{Library, SETS_FILE};
use crate::decks as files;

/// What the move did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Migrated {
    /// The collection the decks went to; none when there were neither decks
    /// nor a pool.
    pub collection: Option<Collection>,
    /// Each old deck's stem and its key now.
    pub keys: BTreeMap<String, String>,
    /// Whether `sets.toml` had `constructed` marks taken out.
    pub unmarked: bool,
}

const MARK: &str = "constructed";

impl Library {
    /// Moves the old decks and pool into a collection ([`self`](super::migrate)).
    /// `None` when there was nothing to move.
    pub fn migrate_constructed(&self) -> Result<Option<Migrated>> {
        let (mut sets, _) = self.sets();
        let pool: Vec<String> = sets
            .list()
            .iter()
            .filter(|set| set.extra.get(MARK).and_then(toml::Value::as_bool) == Some(true))
            .map(|set| set.code.clone())
            .collect();
        let marked = sets.list().iter().any(|set| set.extra.contains_key(MARK));
        // Those had no folders.
        let stems = files::top_stems(&self.root);
        if stems.is_empty() && !marked {
            return Ok(None);
        }
        let mut codes = pool;
        if codes.is_empty() {
            // No pool: the sets the decks name, in sets.toml's order.
            let named: Vec<String> = stems
                .iter()
                .filter_map(|stem| self.deck(stem).ok())
                .flat_map(|deck| super::decks::codes_of(&deck))
                .collect();
            codes = sets.list().iter().map(|set| set.code.clone()).filter(|code| named.contains(code)).collect();
        }
        let mut touched = Vec::new();
        let mut out = Migrated::default();
        if !stems.is_empty() || !codes.is_empty() {
            // A collection of exactly the pool's sets already (a move cut
            // short); without a pool, the first that has every set the
            // decks name (a deck from before collections restored, or written
            // by an older app, joins the collection the others went to).
            let (collections, _) = self.collections();
            let sorted = |codes: &[String]| {
                let mut codes = codes.to_vec();
                codes.sort();
                codes
            };
            let fits = |collection: &&Collection| match marked {
                true => sorted(&collection.format.sets) == sorted(&codes),
                false => codes.iter().all(|code| collection.format.sets.contains(code)),
            };
            let collection = match collections.list.iter().find(fits) {
                Some(collection) => collection.clone(),
                None => self.add_collection(&codes, None)?,
            };
            touched.extend(Library::own_rels(&collection.folder));
            let to_root = self.collection_dir(&collection.folder);
            crate::links::create_dir_all(&to_root.join(files::DIR))?;
            for stem in &stems {
                let free = !files::top_stems(&to_root).iter().any(|s| s.eq_ignore_ascii_case(stem));
                let new_stem = if free { stem.clone() } else { deck_stem_for(&to_root, "", stem, None) };
                let (from, to) = (files::path(&self.root, stem), files::path(&to_root, &new_stem));
                std::fs::rename(&from, &to).with_context(|| {
                    format!("Can't move {} into the collection {}", deck_rel(stem), collection.name)
                })?;
                let key = deck_key(&collection.folder, &new_stem);
                touched.extend([deck_rel(stem), deck_rel(&key)]);
                out.keys.insert(stem.clone(), key);
            }
            out.collection = Some(collection);
        }
        if marked {
            for set in sets.list_mut() {
                set.extra.remove(MARK);
            }
            self.save_sets(&sets)?;
            touched.push(SETS_FILE.to_owned());
            out.unmarked = true;
        }
        // Left empty: nothing in it now.
        std::fs::remove_dir(self.root.join(files::DIR)).ok();
        let message = match &out.collection {
            Some(collection) if !stems.is_empty() => {
                format!("Move the constructed decks into collection {}", collection.name)
            }
            Some(collection) => format!("Make collection {} of the constructed pool", collection.name),
            None => "Leave the constructed pool for collections".to_owned(),
        };
        // In the library's history, where the decks' versions are: a collection
        // new to it gets its own from there, with them ([`super::carry`]).
        let new = out
            .collection
            .as_ref()
            .is_some_and(|collection| !super::repos::has_own(&self.collection_dir(&collection.folder)));
        match new {
            true => {
                self.record_in_library(&message, &touched);
                self.separate_collections_or_say();
            }
            false => self.record(&message, &touched),
        }
        Ok(Some(out))
    }
}
