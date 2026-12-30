//! A local prompt index, not a second cache of decisions. One atomic file
//! per successful query and set lets independent windows record searches
//! without overwriting each other's lists. The set folder never stores it.
use super::{Matches, Source, Store, key};
use crate::agent::card_filter::reuse::canonical;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Recent {
    pub query: String,
    pub pinned: bool,
    /// A count is current only for a complete, unchanged selection of sets.
    pub count: Option<usize>,
}

#[derive(Serialize, Deserialize)]
struct Record {
    query: String,
    stamp: String,
    count: usize,
    used: u64,
}

fn directory(root: &Path, source: &Source) -> PathBuf {
    let folder = blake3::hash(source.root().as_os_str().as_encoded_bytes()).to_hex();
    // An editor can include tokens; a collection never does. Their results
    // can share card decisions without sharing an incorrect count.
    root.join("history").join(if source.code.is_some() { "play" } else { "editor" }).join(folder.as_str())
}

impl Store {
    pub(super) fn record(&self, found: &Matches) -> Result<()> {
        let Some(root) = &self.0 else { return Ok(()) };
        let used = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_micros() as u64;
        let name = format!("{}.json", key(&canonical(&found.query)));
        for part in &found.portions {
            let dir = directory(root, &part.source);
            let item = Record { query: found.query.clone(), stamp: part.stamp.clone(), count: part.hits.len(), used };
            std::fs::create_dir_all(&dir)?;
            card::project::atomic_write_bytes(&dir.join(&name), &serde_json::to_vec(&item)?)?;
        }
        Ok(())
    }

    /// Run off the UI thread. Check each participating set at most once,
    /// even for a long history, and never invoke an agent to build the menu.
    pub(crate) fn history(&self, sources: &[Source]) -> Vec<Recent> {
        let Some(root) = &self.0 else { return Vec::new() };
        let mut prompts = BTreeMap::<String, (u64, String, bool)>::new();
        let mut totals = HashMap::<String, (usize, usize)>::new();
        let pins = self.saved();
        for query in &pins {
            prompts.insert(canonical(query), (0, query.clone(), true));
        }
        for source in sources {
            let dir = directory(root, source);
            let Ok(entries) = std::fs::read_dir(&dir) else { continue };
            let stamp = std::cell::OnceCell::new();
            for entry in entries.flatten() {
                let file = entry.path();
                if file.extension().is_none_or(|ext| ext != "json") || !entry.file_type().is_ok_and(|t| t.is_file()) {
                    continue;
                }
                let Some(item) =
                    std::fs::read(&file).ok().and_then(|bytes| serde_json::from_slice::<Record>(&bytes).ok())
                else {
                    continue;
                };
                if item.query.trim().is_empty() || item.query.len() > 1024 || item.query.contains(['\n', '\r']) {
                    continue;
                }
                let identity = canonical(&item.query);
                if file != dir.join(format!("{}.json", key(&identity))) {
                    continue;
                }
                let (last, label, pinned) = prompts.entry(identity.clone()).or_default();
                if !*pinned && (*last < item.used || label.is_empty()) {
                    *label = item.query;
                }
                *last = (*last).max(item.used);
                let current = stamp.get_or_init(|| source.read().ok().map(|data| (data.stamp, data.cards.len())));
                if current.as_ref().is_some_and(|(stamp, n)| *stamp == item.stamp && item.count <= *n) {
                    let (sets, count) = totals.entry(identity).or_default();
                    *sets += 1;
                    *count += item.count;
                }
            }
        }
        let mut rows = prompts
            .into_iter()
            .map(|(identity, (used, query, pinned))| {
                let count = totals.get(&identity).and_then(|&(sets, count)| (sets == sources.len()).then_some(count));
                (used, Recent { query, pinned, count })
            })
            .collect::<Vec<_>>();
        rows.sort_by_key(|(used, row)| (std::cmp::Reverse(row.pinned), std::cmp::Reverse(*used)));
        rows.into_iter().map(|(_, row)| row).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::{
        AgentContext,
        card_filter::Request,
        models::{Choice, Engine},
    };
    use futures::{channel::mpsc, executor::block_on};
    use std::fs;

    fn fixture(path: &Path) -> AgentContext {
        fs::create_dir_all(path.join("card")).unwrap();
        fs::write(path.join("set.toml"), "name='Test'\ncode='TST'").unwrap();
        fs::write(path.join("card/a.toml"), "name='Scout'\ntype_line='Creature — Elf'").unwrap();
        AgentContext { root: path.to_path_buf(), ..Default::default() }
    }

    fn run(store: &Store, context: &AgentContext, text: &str) -> Matches {
        let choice = Choice::new(Engine::Stub, "");
        block_on(store.search(context, Request::parse(text, None).unwrap(), &choice, mpsc::unbounded().0))
            .unwrap()
            .unwrap()
            .0
    }

    #[test]
    fn history_replays_after_restart_and_pins_do_not_mix_sets_with_the_same_code() {
        let dir = tempfile::tempdir().unwrap();
        let a = fixture(&dir.path().join("A"));
        let b = fixture(&dir.path().join("B"));
        let store = || Store(Some(dir.path().join("filters")));
        let src = Source::new(&a.root, None);
        let history = || store().history(std::slice::from_ref(&src));
        let other = || store().history(&[Source::new(&b.root, None)]);
        let initial = run(&store(), &a, "Show all creatures");
        assert_eq!(history(), [Recent { query: "creatures".into(), count: Some(1), pinned: false }]);
        assert!(other().is_empty());
        store().save("creatures", true).unwrap();
        run(&store(), &a, "/filter burn spells");
        let pins = history();
        assert_eq!(pins.len(), 2);
        assert!(pins[0].pinned && pins[0].query == "creatures");
        assert_eq!(pins[1].count, Some(0));
        assert_eq!(other(), [Recent { query: "creatures".into(), count: None, pinned: true }]);
        let picked = run(&store(), &a, "/recent-filter creatures");
        assert!(picked.replace);
        assert_eq!(picked.paths.values().next().unwrap().why, initial.paths.values().next().unwrap().why);
        store().save("creatures", false).unwrap();
        assert!(other().is_empty());
        assert_eq!(history().len(), 2);
        assert!(!history()[0].pinned);
        fs::write(a.root.join("card/a.toml"), "name='Scout'\ntype_line='Instant'").unwrap();
        assert!(history().iter().all(|row| row.count.is_none()));
        run(&store(), &a, "/recent-filter creatures");
        assert_eq!(history()[0].count, Some(0));
        assert_eq!(history()[1].count, None);
        assert!(!a.root.join("history").exists());
    }

    #[test]
    fn a_collection_needs_a_current_result_for_each_member() {
        let dir = tempfile::tempdir().unwrap();
        let a = fixture(&dir.path().join("A"));
        let b = fixture(&dir.path().join("B"));
        let store = Store(Some(dir.path().join("filters")));
        let sources = [Source::new(&a.root, Some("ONE".into())), Source::new(&b.root, Some("TWO".into()))];
        let mut results = run(&store, &a, "Show all creatures");
        results.portions[0].source = sources[0].clone();
        store.record(&results).unwrap();
        assert_eq!(store.history(&sources)[0].count, None);
        let mut second = run(&store, &b, "Show all creatures");
        second.portions[0].source = sources[1].clone();
        results.portions.extend(second.portions);
        store.record(&results).unwrap();
        assert_eq!(store.history(&sources)[0].count, Some(2));
        fs::remove_file(b.root.join("card/a.toml")).unwrap();
        assert_eq!(store.history(&sources)[0].count, None);
        assert_eq!(store.history(&sources[..1])[0].count, Some(1));
    }

    #[test]
    fn failed_and_canceled_searches_stay_out_of_history() {
        let dir = tempfile::tempdir().unwrap();
        let a = fixture(&dir.path().join("A"));
        let store = Store(Some(dir.path().join("filters")));
        let request = || Request::parse("/filter works well with discard", None).unwrap();
        let stub = Choice::new(Engine::Stub, "");
        assert!(block_on(store.search(&a, request(), &stub, mpsc::unbounded().0)).is_err());
        // A dropped approval channel fails closed before dispatch, even below the warning threshold.
        let offline = Choice::new(Engine::Codex, "");
        assert!(block_on(store.search(&a, request(), &offline, mpsc::unbounded().0)).unwrap().is_none());
        assert!(store.history(&[Source::new(&a.root, None)]).is_empty());
        assert!(Request::parse("/recent-filter foo\nand change the set", None).is_none());
    }
    #[test]
    fn equivalent_wording_preserves_the_pin_and_a_narrower_query_is_separate() {
        let dir = tempfile::tempdir().unwrap();
        let a = fixture(&dir.path().join("A"));
        let store = Store(Some(dir.path().join("filters")));
        let sources = [Source::new(&a.root, None)];
        run(&store, &a, "Show all burn spells");
        store.save("burn spells", true).unwrap();
        run(&store, &a, "/filter ALL  Burn  Spells?");
        run(&store, &a, "Show all red burn spells");
        let rows = store.history(&sources);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0], Recent { query: "burn spells".into(), count: Some(0), pinned: true });
        assert_eq!(rows[1].query, "red burn spells");
        store.save("ALL Burn Spells", false).unwrap();
        assert!(store.saved().is_empty());
    }
}
