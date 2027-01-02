//! One file per (set folder, evaluator, base question). An absent key is
//! unchecked; `null` is a checked nonmatch. Never encode a locally excluded
//! card as a negative answer to the broader question.
//!
//! The AI's answers are also kept whatever set a card is of ([`Shared`]):
//! it is shown only the card ([`card_filter::input`]), so a card several
//! sets print (a Magic card's reprints) is asked about once, in any set
//! whose keywords, language and card types are the same.
use super::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Serialize, Deserialize)]
struct Stored {
    rules: String,
    decisions: HashMap<String, Option<String>>,
}

/// Keep original positions through the single approval and classification
/// queue, including when a batch straddles the boundary between two sets.
pub(super) struct Prepared {
    pub source: Source,
    pub data: Input,
    pub pending: Vec<usize>,
    pub reused: bool,
    selected: Vec<usize>,
    keys: Vec<String>,
    stored: Stored,
    write: Option<PathBuf>,
    /// The file of the AI's answers it shares with sets alike; none for a
    /// local or offline evaluator.
    shared: Option<PathBuf>,
    /// The cards still to ask about, whole, by their place; the set's other
    /// cards are dropped once it is prepared (a big format's sets aren't all
    /// held until the search ends).
    asked: HashMap<usize, Card>,
    /// Each card's name and whether it is a creature, for its hit.
    facts: Vec<(String, bool)>,
}

/// The AI's answers to a question, by what it was shown of each card, for
/// every set of the same keywords, language and card types: one file per
/// (evaluator, base question, those rules), read when a search first needs
/// it and written once after it.
#[derive(Default)]
pub(super) struct Shared {
    files: HashMap<PathBuf, (HashMap<String, Option<String>>, bool)>,
}

#[derive(Serialize, Deserialize)]
struct SharedFile {
    decisions: HashMap<String, Option<String>>,
}

impl Shared {
    fn of(&mut self, path: &Path) -> &mut (HashMap<String, Option<String>>, bool) {
        self.files.entry(path.to_path_buf()).or_insert_with(|| {
            let read = std::fs::read(path).ok().and_then(|bytes| serde_json::from_slice::<SharedFile>(&bytes).ok());
            (read.map(|file| file.decisions).unwrap_or_default(), false)
        })
    }

    /// Writes the files that got answers.
    pub(super) fn save(&self) -> Result<()> {
        for (path, (decisions, changed)) in &self.files {
            if *changed {
                let file = SharedFile { decisions: decisions.clone() };
                card::project::atomic_write_bytes(path, &serde_json::to_vec(&file)?)?;
            }
        }
        Ok(())
    }
}

impl Store {
    pub(super) fn prepare(
        &self,
        source: Source,
        request: &Request,
        choice: &Choice,
        query: &Query,
        shared: &mut Shared,
    ) -> Result<Prepared> {
        // Kept for Recent AI filters to tell this set is still as searched.
        let data = source.read_keeping(self.stamps().as_deref())?;
        let local = query.plan.local();
        let offline = !local && choice.engine == Engine::Stub;
        let version = if local { "local-v3" } else { "v3" };
        let path = self.path(&source, version, &query.base, offline);
        let shared_path = (!local && !offline).then(|| self.shared_path(version, &query.base, &data.shared_rules));
        let shared_path = shared_path.flatten();
        let rarity = card_filter::asks_rarity(&query.base);
        let mut keys = Vec::with_capacity(data.cards.len());
        for card in &data.cards {
            // File paths, order and design notes are not classifier inputs.
            // Local evaluators can use fields beyond those sent to AI.
            keys.push(if local || offline {
                blake3::hash(&serde_json::to_vec(card)?).to_hex().to_string()
            } else {
                // With its rarity only when the question is about rarity.
                key(&card_filter::input_with("", std::slice::from_ref(card), rarity))
            });
        }
        let cached = path.as_ref().and_then(|path| std::fs::read(path).ok());
        let mut stored = cached.as_deref().and_then(|b| serde_json::from_slice::<Stored>(b).ok());
        let migrate = cached.is_none() && !request.refresh;
        if migrate {
            stored = self.legacy(&source, &data, query, &request.query, offline, &keys);
        }
        let current = stored.filter(|s| s.rules == data.rules);
        let mut reused = current.is_some() && !request.refresh;
        let mut stored = current.unwrap_or_else(|| Stored { rules: data.rules.clone(), decisions: HashMap::new() });
        let mut selected = Vec::new();
        let mut pending = Vec::new();
        for (i, card) in data.cards.iter().enumerate() {
            if (source.code.is_some() && card::game::setup::is_token(card))
                || !query.accepts(card)
                || (!local && !query.plan.matches(card))
            {
                continue;
            }
            selected.push(i);
            if !request.refresh && stored.decisions.contains_key(&keys[i]) {
                continue;
            }
            reused = false;
            let why = if local {
                query.plan.matches(card).then(|| format!("Matches {}.", query.base).chars().take(180).collect())
            } else if offline {
                card_filter::offline(&query.base, card)?
            } else {
                // Asked about in another set of the same rules.
                let known = shared_path.as_ref().filter(|_| !request.refresh);
                match known.and_then(|path| shared.of(path).0.get(&keys[i])) {
                    Some(why) => why.clone(),
                    None => {
                        pending.push(i);
                        continue;
                    }
                }
            };
            stored.decisions.insert(keys[i].clone(), why);
        }
        let write = if reused && !migrate { None } else { path };
        let mut data = data;
        let facts = data.cards.iter().map(|card| (card.name.clone(), card::stats::is_creature(card))).collect();
        let mut cards: Vec<Option<Card>> = std::mem::take(&mut data.cards).into_iter().map(Some).collect();
        let asked = pending.iter().filter_map(|&i| Some((i, cards[i].take()?))).collect();
        Ok(Prepared { source, data, pending, reused, selected, keys, stored, write, shared: shared_path, asked, facts })
    }

    /// The file of the AI's answers to `query` shared by the sets of the
    /// same `rules` ([`Shared`]).
    fn shared_path(&self, version: &str, query: &str, rules: &str) -> Option<PathBuf> {
        let definition = key(&format!("{version}:false:{query}"));
        Some(self.0.as_ref()?.join("results").join(definition).join(format!("cards-{rules}.json")))
    }

    /// Older snapshots indexed answers by position. Import only with an
    /// exact snapshot and question, and only for cards actually evaluated.
    fn legacy(
        &self,
        source: &Source,
        data: &Input,
        query: &Query,
        text: &str,
        offline: bool,
        keys: &[String],
    ) -> Option<Stored> {
        #[derive(Deserialize)]
        struct Legacy {
            stamp: String,
            decisions: Vec<Option<String>>,
        }
        let stamp = data.legacy_stamp.as_ref()?;
        let version = if query.plan.local() { "local-v2" } else { "v1" };
        let (base, filters) = card_filter::refinements(text);
        let mut paths = vec![(version, query.base.as_str())];
        if base != query.base && card_filter::reuse::canonical(base) == query.base {
            paths.push((version, base));
        }
        if !offline && !query.plan.local() {
            paths.push(("play-v2", &query.base));
            if base == query.base && !filters.is_empty() {
                paths.extend([("play-v2", text), ("subset-v2", text)]);
            }
        }
        for (version, q) in paths {
            let path = self.path(source, version, q, offline)?;
            let Ok(bytes) = std::fs::read(path) else { continue };
            let Ok(old) = serde_json::from_slice::<Legacy>(&bytes) else { continue };
            if *stamp != old.stamp || old.decisions.len() != keys.len() {
                continue;
            }
            let mut decisions = HashMap::new();
            for ((card, k), row) in data.cards.iter().zip(keys).zip(old.decisions) {
                if (version == "play-v2" && card::game::setup::is_token(card))
                    || (q == text && !filters.iter().all(|f| f.matches(card, Default::default())))
                    || (!query.plan.local() && !query.plan.matches(card))
                {
                    continue;
                }
                decisions.insert(k.clone(), row);
            }
            return Some(Stored { rules: data.rules.clone(), decisions });
        }
        None
    }
}

impl Prepared {
    /// What card `i` is to the evaluator: cards of the same key get the
    /// same answer.
    pub(super) fn key(&self, i: usize) -> &str {
        &self.keys[i]
    }

    /// Card `i`, one still to ask about ([`Self::pending`]).
    pub(super) fn card(&self, i: usize) -> &Card {
        &self.asked[&i]
    }

    /// Gives its cards' answers to the sets alike ([`Shared`]).
    pub(super) fn share(&self, shared: &mut Shared) {
        let Some(path) = &self.shared else { return };
        let (decisions, changed) = shared.of(path);
        for &i in &self.selected {
            let Some(why) = self.stored.decisions.get(&self.keys[i]) else { continue };
            if decisions.get(&self.keys[i]) != Some(why) {
                decisions.insert(self.keys[i].clone(), why.clone());
                *changed = true;
            }
        }
    }

    pub(super) fn complete(&mut self, answers: &mut impl Iterator<Item = Option<String>>) {
        for (&i, answer) in self.pending.iter().zip(answers) {
            self.stored.decisions.insert(self.keys[i].clone(), answer);
        }
    }

    pub(super) fn finish(self) -> Result<Portion> {
        let Self { source, data, keys, selected, mut stored, write, facts, .. } = self;
        let mut hits = BTreeMap::new();
        for i in selected {
            let Some(why) = stored.decisions.get(&keys[i]).context("Incomplete card search.")? else { continue };
            let id = &data.ids[i];
            let (name, creature) = &facts[i];
            let path = match &source.code {
                Some(code) => PathBuf::from(format!("{code}:{}", id.id)),
                None => id.path.clone(),
            };
            hits.insert(path, Hit { name: name.clone(), why: why.clone(), creature: *creature });
        }
        if let Some(path) = write {
            let current: HashSet<_> = keys.into_iter().collect();
            stored.decisions.retain(|k, _| current.contains(k));
            card::project::atomic_write_bytes(&path, &serde_json::to_vec(&stored)?)?;
        }
        Ok(Portion { source, stamp: data.stamp, hits })
    }
}
