//! Saved definitions are global to this installation. Results are per
//! (definition, set folder), never keyed by a set code alone. Nothing
//! lives in a shared set, a play collection, or a chat session.
use crate::agent::{
    AgentContext,
    card_filter::{Request, classify},
    linked,
    models::Choice,
};
use anyhow::{Context as _, Result, ensure};
use card::{Card, card_ids::CardId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub(crate) struct Source {
    pub root: PathBuf,
    pub code: Option<String>,
}

struct Input {
    stamp: String,
    ids: Vec<CardId>,
    cards: Vec<Card>,
}

impl Source {
    fn read(&self) -> Result<Input> {
        let mut set = linked::load_set(&self.root)?;
        let mut ids = card::card_ids::ids(&self.root);
        ids.sort_by(|a, b| a.rel.cmp(&b.rel));
        let mut hash = blake3::Hasher::new();
        hash.update(&serde_json::to_vec(&set)?);
        hash.update(&serde_json::to_vec(&set.keywords)?);
        // Keep the search aware of keyword meaning even when reminder text is hidden for space.
        for keyword in &mut set.keywords {
            keyword.auto_reminder = true;
        }
        let mut cards = Vec::new();
        for id in &ids {
            // Refuse an incomplete snapshot rather than caching a missing card as a nonmatch.
            let text = linked::read(&id.path)
                .with_context(|| format!("Can't check {}. Check the file and linked-folder permissions.", id.rel))?;
            hash.update(&serde_json::to_vec(&(&id.rel, &text))?);
            let mut card = set.parse_card(&text).with_context(|| format!("Can't read {}.", id.rel))?;
            card.auto_reminder = Some(true);
            let shown = card::lang::shown::with_shown_rules(&card, &set);
            let card = card::keywords::with_reminders(&shown, &set.keywords);
            cards.push(card.into_owned());
        }
        Ok(Input { stamp: hash.finalize().to_hex().to_string(), ids, cards })
    }
}

#[derive(Serialize, Deserialize)]
struct Stored {
    stamp: String,
    decisions: Vec<Option<String>>,
}

#[derive(Clone, Debug)]
pub(crate) struct Hit {
    pub name: String,
    pub why: String,
    pub creature: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct Portion {
    pub source: Source,
    stamp: String,
    pub hits: BTreeMap<PathBuf, Hit>,
}

#[derive(Clone, Debug)]
pub(crate) struct Matches {
    pub query: String,
    pub portions: Vec<Portion>,
    pub stale: Vec<String>,
    pub paths: HashMap<PathBuf, Hit>,
}

impl Matches {
    pub fn compatible(&self) -> bool {
        self.stale.is_empty() && !self.paths.is_empty() && self.paths.values().all(|h| h.creature)
    }

    pub fn invalid(&self) -> Vec<PathBuf> {
        self.portions
            .iter()
            .filter(|part| !part.source.read().is_ok_and(|data| data.stamp == part.stamp))
            .map(|part| part.source.root.clone())
            .collect()
    }

    pub fn invalidate(&mut self, roots: &[PathBuf]) {
        self.portions.retain(|part| {
            if !roots.contains(&part.source.root) {
                return true;
            }
            self.stale.push(part.source.code.clone().unwrap_or_else(|| "Set".into()));
            for key in part.hits.keys() {
                self.paths.remove(key);
            }
            false
        });
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Store(pub Option<PathBuf>);

fn key(text: &str) -> String {
    blake3::hash(text.as_bytes()).to_hex().to_string()
}

impl Store {
    pub fn local() -> Self {
        Self(crate::recent::file().and_then(|path| Some(path.parent()?.join("card-filters"))))
    }

    pub fn saved(&self) -> Vec<String> {
        let Some(dir) = &self.0 else { return Vec::new() };
        let mut saved = Vec::new();
        for file in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if file.path().extension().is_some_and(|ext| ext == "filter")
                && let Ok(q) = std::fs::read_to_string(file.path())
                && !q.is_empty()
                && q.len() <= 1024
                && file.path() == dir.join(format!("{}.filter", key(&q)))
            {
                saved.push(q);
            }
        }
        saved.sort();
        saved
    }

    pub fn save(&self, query: &str, keep: bool) -> Result<()> {
        let dir = self.0.as_ref().context("No local filter folder is available.")?;
        std::fs::create_dir_all(dir)?;
        let path = dir.join(format!("{}.filter", key(query)));
        if keep {
            card::project::atomic_write(&path, query)?;
        } else if path.exists() {
            std::fs::remove_file(path)?;
        }
        Ok(())
    }

    fn path(&self, source: &Source, query: &str, offline: bool) -> Option<PathBuf> {
        let root = card::platform::canonical_or_same(&source.root);
        let folder = blake3::hash(root.as_os_str().as_encoded_bytes()).to_hex();
        let definition = key(&format!("v1:{offline}:{query}"));
        Some(self.0.as_ref()?.join("results").join(definition).join(format!("{folder}.json")))
    }

    async fn part(&self, source: Source, request: &Request, choice: &Choice) -> Result<(Portion, bool)> {
        let data = source.read()?;
        let (base, filters) = crate::agent::card_filter::refinements(&request.query);
        let path = self.path(&source, base, choice.engine == crate::agent::models::Engine::Stub);
        let cached = path
            .as_ref()
            .filter(|_| !request.refresh)
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|bytes| serde_json::from_slice::<Stored>(&bytes).ok())
            .filter(|s| s.stamp == data.stamp && s.decisions.len() == data.cards.len());
        let reused = cached.is_some();
        let stored = match cached {
            Some(stored) => stored,
            None => {
                let decisions = classify(choice, base, &data.cards).await?;
                let stored = Stored { stamp: data.stamp.clone(), decisions };
                ensure!(source.read()?.stamp == data.stamp, "The set changed during the search. Run the filter again.");
                if let Some(path) = path {
                    std::fs::create_dir_all(path.parent().unwrap())?;
                    card::project::atomic_write_bytes(&path, &serde_json::to_vec(&stored)?)?;
                }
                stored
            }
        };
        let mut hits = BTreeMap::new();
        for ((id, card), why) in data.ids.into_iter().zip(data.cards).zip(stored.decisions) {
            let Some(why) = why else { continue };
            if !filters.iter().all(|f| f.matches(&card, card::filter::Facts::default())) {
                continue;
            }
            let path = match &source.code {
                Some(_) if card::game::setup::is_token(&card) => continue,
                Some(code) => PathBuf::from(format!("{code}:{}", id.id)),
                None => id.path,
            };
            let creature = card::stats::is_creature(&card);
            hits.insert(path, Hit { name: card.name, why, creature });
        }
        Ok((Portion { source, stamp: data.stamp, hits }, reused))
    }

    pub async fn search(&self, context: &AgentContext, request: Request, choice: &Choice) -> Result<(Matches, String)> {
        ensure!(
            request.query.len() <= 1024 && !request.query.contains(['\n', '\r']),
            "Use a one-line filter of up to 1,024 bytes."
        );
        let sources = match &context.play {
            Some(play) => {
                let collection = play
                    .collection
                    .as_deref()
                    .and_then(|folder| play.collection_in(folder))
                    .context("Open a deck or collection to choose which sets to search.")?;
                let codes = &collection.format.sets;
                let roots = play.sets.roots_of(codes);
                ensure!(roots.len() == codes.len(), "Some sets are unavailable. Relink them before searching.");
                roots.into_iter().map(|(code, root)| Source { root, code: Some(code) }).collect()
            }
            None => vec![Source { root: context.root.clone(), code: None }],
        };
        ensure!(!sources.is_empty(), "No sets to search.");
        let mut portions = Vec::new();
        let mut reused = 0;
        for source in sources {
            let (part, cached) = self.part(source, &request, choice).await?;
            reused += usize::from(cached);
            portions.push(part);
        }
        let paths = portions.iter().flat_map(|part| part.hits.clone()).collect();
        let found = Matches { query: request.query, portions, paths, stale: vec![] };
        ensure!(found.invalid().is_empty(), "The cards changed during the search. Run the filter again.");
        let mut report = format!("{} · {} matches before other filters.", found.query, found.paths.len());
        if reused == 1 && found.portions.len() == 1 {
            report.push_str(" Used the cached result.");
        } else if reused > 0 {
            report.push_str(&format!(" Reused {reused} of {} sets.", found.portions.len()));
        }
        if matches!(found.query.as_str(), "burn" | "burn spells") {
            report.push_str(
                " Instants or sorceries that can deal direct damage to an opponent, including Adventure spells.",
            );
        }
        report.push_str(" Open Filters for match details or to save this filter.");
        Ok((found, report))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::{models::Engine, play::PlayContext};
    use card::play::{Candidate, Library};
    use std::fs;

    #[test]
    fn saved_filter_reuses_unchanged_sets_across_modes_and_restarts() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store(Some(dir.path().join("filters")));
        let library = Library::open(&dir.path().join("play")).unwrap();
        let sets = ["ONE", "TWO"].map(|code| {
            let path = dir.path().join(code);
            fs::create_dir_all(path.join("card")).unwrap();
            fs::write(path.join("set.toml"), format!("name='{code}'\ncode='{code}'")).unwrap();
            fs::write(path.join("card/twin.toml"), "name='Twin'\ntype_line='Creature — Elf'").unwrap();
            Candidate { name: code.into(), code: code.into(), path }
        });
        library.register(&sets).unwrap();
        library.new_collection(&["ONE".into(), "TWO".into()], Some("Both")).unwrap();
        let choice = Choice::new(Engine::Stub, "");
        let project = AgentContext { root: sets[0].path.clone(), ..Default::default() };
        let collection = AgentContext {
            play: Some(Box::new(PlayContext::of_library(&library, Some("Both")).unwrap())),
            ..Default::default()
        };
        let run = |context: &AgentContext, query: &str, refresh: bool| {
            let fresh = Store(store.0.clone());
            futures::executor::block_on(fresh.search(context, Request { query: query.into(), refresh }, &choice))
                .unwrap()
        };
        store.save("creatures", true).unwrap();
        assert_eq!(Store(store.0.clone()).saved(), ["creatures"]);
        assert_eq!(run(&project, "creatures", false).0.paths.len(), 1);
        let (mut both, report) = run(&collection, "creatures", false);
        assert!(report.contains("Reused 1 of 2"));
        assert!(both.compatible());
        let (refined, report) = run(&collection, "creatures; only red", false);
        assert!(report.contains("Reused 2 of 2"));
        assert!(refined.paths.is_empty());
        assert_eq!(both.paths.len(), 2);
        assert!(run(&collection, "creatures", false).1.contains("Reused 2 of 2"));
        assert!(!run(&collection, "burn spells", false).1.contains("Reused"));
        fs::write(sets[1].path.join("card/twin.toml"), "name='Twin'\ntype_line='Instant'").unwrap();
        let invalid = both.invalid();
        assert_eq!(invalid, [sets[1].path.clone()]);
        both.invalidate(&invalid);
        assert!(!both.compatible());
        assert_eq!(both.stale, ["TWO"]);
        assert_eq!(both.paths.len(), 1);
        let (both, report) = run(&collection, "creatures", false);
        assert!(report.contains("Reused 1 of 2"));
        assert_eq!(both.paths.len(), 1);
        assert!(both.paths.contains_key(std::path::Path::new("ONE:twin")));
        assert!(!run(&collection, "creatures", true).1.contains("Reused"));
        store.save("creatures", false).unwrap();
        assert!(store.saved().is_empty());
    }
}
