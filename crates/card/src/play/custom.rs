//! Explicit migration from a managed set to an independent local copy.
//! Preview only; Create writes new files, never changing an existing deck.
use super::Library;
use crate::{
    decks::{DeckFile, Part, Slot},
    magic_set::{
        self,
        managed::{self, rules::Stamp},
    },
    project,
};
use anyhow::{Context as _, Result, ensure};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub struct Plan {
    path: PathBuf,
    id: String,
    code: String,
    source: String,
    name: String,
    others: BTreeSet<String>,
    decks: Vec<(String, DeckFile)>,
    changed: BTreeSet<String>,
    missing: BTreeSet<String>,
    skipped: usize,
}

impl Plan {
    pub fn read(library: &Library, root: &Path) -> Result<Self> {
        let meta = project::load_set(root)?;
        let id = managed::copy_id(&meta).context("Not an editable Magic copy")?.to_owned();
        let source = meta
            .extra
            .get(managed::COPY)
            .and_then(|v| v.get("set"))
            .and_then(|v| v.as_str())
            .context("This copy has no source set")?
            .to_owned();
        let sets = library.sets().0;
        let root = crate::platform::canonical_or_same(root);
        let code = sets.list().iter().find(|s| s.path == root).map(|s| s.code.clone()).unwrap_or(meta.code);
        ensure!(sets.get(&code).is_none_or(|s| s.path == root), "This copy needs a free set code.");
        let mut plan = Plan {
            path: root,
            id,
            code,
            source,
            name: meta.name,
            others: BTreeSet::new(),
            decks: Vec::new(),
            changed: BTreeSet::new(),
            missing: BTreeSet::new(),
            skipped: 0,
        };
        let copies = crate::game::setup::set(&plan.path);
        let mut original = BTreeMap::new();
        for known in sets.list() {
            if let Ok(set) = project::load_set(&known.path)
                && magic_set::scryfall_code(&set) == Some(&plan.source)
            {
                original.insert(known.code.clone(), known.path.clone());
            }
        }
        let mut before = BTreeMap::new();
        for root in original.values() {
            if let Some(record) = managed::rules::Receipt::load(root) {
                before.extend(record.cards);
            }
        }
        for (collection, key) in library.all_deck_keys() {
            let Ok(mut deck) = library.deck(&key) else { continue };
            let mut replace = BTreeMap::new();
            let mut other = BTreeSet::new();
            let mut missing = false;
            for line in Part::ALL.into_iter().flat_map(|p| deck.lines(p).0) {
                let Some(code) = line.set.as_deref() else { continue };
                let matches =
                    collection.format.magic_set(code).map_or_else(|| original.contains_key(code), |s| s == plan.source);
                if !matches {
                    other.insert(code.to_owned());
                    continue;
                }
                let Some(card) = copies.get(&line.card) else {
                    plan.missing.insert(line.key());
                    missing = true;
                    continue;
                };
                if before.get(&line.card).is_none_or(|old| old.rules != Stamp::of(card).rules) {
                    plan.changed.insert(card.name.clone());
                }
                replace.insert(line.key(), format!("{}:{}", plan.code, line.card));
            }
            if missing {
                plan.skipped += 1;
                continue;
            }
            if replace.is_empty() {
                continue;
            }
            for (from, to) in replace {
                deck.link_name(&from, &Slot::Card(to));
            }
            plan.others.extend(other);
            plan.decks.push((key, deck));
        }
        Ok(plan)
    }

    pub fn has_decks(&self) -> bool {
        !self.decks.is_empty()
    }

    pub fn summary(&self) -> String {
        let list = |keys: Vec<String>| if keys.is_empty() { "None".to_owned() } else { keys.join(", ") };
        let decks = list(self.decks.iter().take(10).map(|(key, _)| key.clone()).collect());
        let changed = list(self.changed.iter().take(10).cloned().collect());
        let missing = list(self.missing.iter().take(10).cloned().collect());
        format!(
            "{} → {} · {} (custom)\n\nDecks available ({}): {decks}\nChanged or unverified cards: {changed}\nMissing cards: {missing} · Decks skipped: {}\n\nOnly new deck copies will use this set. Originals stay unchanged.",
            self.source.to_uppercase(),
            self.code,
            self.name,
            self.decks.len(),
            self.skipped
        )
    }

    pub fn create(self, library: &Library, copy: bool) -> Result<String> {
        let set = project::load_set(&self.path)?;
        ensure!(managed::copy_id(&set) == Some(&self.id), "The copy changed; review again.");
        let code = library.know_set(&self.path, &set.name, &self.code)?;
        ensure!(code == self.code, "The code was taken. Review the new code first.");
        let mut codes = vec![code];
        if copy {
            codes.extend(self.others);
        }
        let new = library.new_collection(&codes, Some(&format!("{} (custom)", self.name)))?;
        if copy {
            for (key, deck) in self.decks {
                let name =
                    if deck.name.trim().is_empty() { key.rsplit('/').next().unwrap_or(&key) } else { &deck.name };
                library.new_deck_from(&new.folder, name, &deck).with_context(|| {
                    format!("{} was created but couldn't copy {key}. Originals are unchanged.", new.name)
                })?;
            }
        }
        Ok(new.name)
    }
}
