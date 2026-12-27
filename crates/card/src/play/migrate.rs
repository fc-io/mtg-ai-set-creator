//! The move from the one shared constructed pool to formats. Before
//! formats, the library had one pool (the sets marked `constructed = true`
//! in `sets.toml`) and every deck in `decks/<stem>.toml`. The move makes
//! a format of that pool's sets, named after them ([`super::auto_name`]),
//! moves each deck into its folder (`formats/<folder>/decks/<stem>.toml`)
//! and takes the `constructed` marks out of `sets.toml`: one commit of the
//! library's history, "Move the constructed decks into format …". Nothing
//! is deleted: every deck file is moved, whole.
//!
//! It runs when the library is opened ([`Library::open`]), and again after
//! a deck from before formats is restored from the archive. Run once more
//! it finds nothing to do. Decks without a pool (no set marked) go to the
//! first format that has every set they name, else a new format of those
//! sets.

use std::collections::BTreeMap;

use anyhow::{Context as _, Result};

use super::formats::{Format, deck_key, deck_rel, deck_stem_for};
use super::{Library, SETS_FILE};
use crate::decks as files;

/// What the move did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Migrated {
    /// The format the decks went to; none when there were neither decks
    /// nor a pool.
    pub format: Option<Format>,
    /// Each old deck's stem and its key now.
    pub keys: BTreeMap<String, String>,
    /// Whether `sets.toml` had `constructed` marks taken out.
    pub unmarked: bool,
}

const MARK: &str = "constructed";

impl Library {
    /// Moves the old decks and pool into a format ([`self`](super::migrate)).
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
            // A format of exactly the pool's sets already (a move cut
            // short); without a pool, the first that has every set the
            // decks name (a deck from before formats restored, or written
            // by an older app, joins the format the others went to).
            let (formats, _) = self.formats();
            let sorted = |codes: &[String]| {
                let mut codes = codes.to_vec();
                codes.sort();
                codes
            };
            let fits = |format: &&Format| match marked {
                true => sorted(&format.sets) == sorted(&codes),
                false => codes.iter().all(|code| format.sets.contains(code)),
            };
            let format = match formats.list.iter().find(fits) {
                Some(format) => format.clone(),
                None => self.add_format(&codes, None)?,
            };
            touched.push(Library::format_rel(&format.folder));
            let to_root = self.format_dir(&format.folder);
            crate::links::create_dir_all(&to_root.join(files::DIR))?;
            for stem in &stems {
                let free = !files::top_stems(&to_root).iter().any(|s| s.eq_ignore_ascii_case(stem));
                let new_stem = if free { stem.clone() } else { deck_stem_for(&to_root, "", stem, None) };
                let (from, to) = (files::path(&self.root, stem), files::path(&to_root, &new_stem));
                std::fs::rename(&from, &to)
                    .with_context(|| format!("Can't move {} into the format {}", deck_rel(stem), format.name))?;
                let key = deck_key(&format.folder, &new_stem);
                touched.extend([deck_rel(stem), deck_rel(&key)]);
                out.keys.insert(stem.clone(), key);
            }
            out.format = Some(format);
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
        let message = match &out.format {
            Some(format) if !stems.is_empty() => format!("Move the constructed decks into format {}", format.name),
            Some(format) => format!("Make format {} of the constructed pool", format.name),
            None => "Leave the constructed pool for formats".to_owned(),
        };
        // In the library's history, where the decks' versions are: a format
        // new to it gets its own from there, with them ([`super::carry`]).
        let new = out.format.as_ref().is_some_and(|format| !super::repos::has_own(&self.format_dir(&format.folder)));
        match new {
            true => {
                self.record_in_library(&message, &touched);
                self.separate_formats_or_say();
            }
            false => self.record(&message, &touched),
        }
        Ok(Some(out))
    }
}
