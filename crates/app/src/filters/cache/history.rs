//! A local prompt index, not a second cache of decisions. One atomic file
//! per successful query and set lets independent windows record searches
//! without overwriting each other's lists. The set folder never stores it.
use super::{Matches, Source, Store, key};
use crate::agent::card_filter::reuse::canonical;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Recent {
    pub query: String,
    pub status: Status,
}

/// Even an empty result is current. Never present an incomplete count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Status {
    Ready(usize),
    Changed,
    Unchecked,
    Unavailable,
}

#[derive(Default)]
struct Summary {
    query: String,
    used: u64,
    checked: usize,
    count: usize,
    changed: bool,
    unavailable: bool,
}

#[derive(Serialize, Deserialize)]
struct Record {
    query: String,
    stamp: String,
    count: usize,
    used: u64,
}

/// When a query was last used, whichever sets it searched.
#[derive(Serialize, Deserialize)]
struct Used {
    query: String,
    used: u64,
}

/// [`Used`]'s file of the query whose file name is `name`.
fn used_file(root: &Path, name: &str) -> PathBuf {
    root.join("history").join("used").join(name)
}

fn directory(root: &Path, source: &Source) -> PathBuf {
    let folder = blake3::hash(source.root().as_os_str().as_encoded_bytes()).to_hex();
    // An editor can include tokens; a collection never does. Their results
    // can share card decisions without sharing an incorrect count.
    root.join("history").join(if source.code.is_some() { "play" } else { "editor" }).join(folder.as_str())
}

impl Store {
    /// Look up this exact saved entry without loading the whole dropdown.
    /// Match the set, editor/collection scope, full predicate, stamp and
    /// count, including a complete search that found zero cards.
    pub(super) fn current_record(&self, part: &super::Portion, query: &str) -> bool {
        let Some(root) = &self.0 else { return false };
        let identity = canonical(query);
        let file = directory(root, &part.source).join(format!("{}.json", key(&identity)));
        std::fs::read(file).ok().and_then(|b| serde_json::from_slice::<Record>(&b).ok()).is_some_and(|item| {
            canonical(&item.query) == identity && part.stamp == item.stamp && item.count == part.hits.len()
        })
    }

    /// Records a search: each set's entry when what it says of the set
    /// changed (a Legacy format's 400 files aren't written again for a search
    /// repeated), and when the query was last used, in a file of its own.
    pub(super) fn record(&self, found: &Matches) -> Result<()> {
        let Some(root) = &self.0 else { return Ok(()) };
        let used = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_micros() as u64;
        let name = format!("{}.json", key(&canonical(&found.query)));
        for part in &found.portions {
            let dir = directory(root, &part.source);
            let file = dir.join(&name);
            let known = std::fs::read(&file).ok().and_then(|bytes| serde_json::from_slice::<Record>(&bytes).ok());
            let same =
                |item: &Record| item.query == found.query && item.stamp == part.stamp && item.count == part.hits.len();
            if known.as_ref().is_some_and(same) {
                continue;
            }
            let item = Record { query: found.query.clone(), stamp: part.stamp.clone(), count: part.hits.len(), used };
            std::fs::create_dir_all(&dir)?;
            card::project::atomic_write_bytes(&file, &serde_json::to_vec(&item)?)?;
        }
        let item = Used { query: found.query.clone(), used };
        let file = used_file(root, &name);
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        card::project::atomic_write_bytes(&file, &serde_json::to_vec(&item)?)?;
        Ok(())
    }

    /// Run off the UI thread. Check each participating set at most once,
    /// even for a long history, and never invoke an agent to build the menu.
    pub(crate) fn history(&self, sources: &[Source]) -> Vec<Recent> {
        let Some(root) = &self.0 else { return Vec::new() };
        let mut prompts = BTreeMap::<String, Summary>::new();
        for query in self.legacy_queries() {
            let identity = canonical(&query);
            prompts.entry(identity).or_default().query = query;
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
                let summary = prompts.entry(identity).or_default();
                if summary.used < item.used || summary.query.is_empty() {
                    summary.query = item.query;
                    summary.used = item.used;
                }
                // Its card files read only when they changed since the last check.
                match stamp.get_or_init(|| source.current(self.stamps().as_deref()).ok()) {
                    Some((stamp, n)) if *stamp == item.stamp && item.count <= *n => {
                        summary.checked += 1;
                        summary.count += item.count;
                    }
                    Some(_) => summary.changed = true,
                    None => summary.unavailable = true,
                }
            }
        }
        // Used since its sets' entries were written.
        for (identity, summary) in &mut prompts {
            let file = used_file(root, &format!("{}.json", key(identity)));
            let used = std::fs::read(file).ok().and_then(|bytes| serde_json::from_slice::<Used>(&bytes).ok());
            if let Some(used) = used.filter(|used| used.used > summary.used && canonical(&used.query) == *identity) {
                summary.used = used.used;
                summary.query = used.query;
            }
        }
        let mut rows: Vec<_> = prompts.into_values().collect();
        rows.sort_by_key(|row| std::cmp::Reverse(row.used));
        rows.into_iter()
            .map(|row| {
                let status = if row.unavailable {
                    Status::Unavailable
                } else if row.changed {
                    Status::Changed
                } else if row.checked == sources.len() && row.checked > 0 {
                    Status::Ready(row.count)
                } else {
                    Status::Unchecked
                };
                Recent { query: row.query, status }
            })
            .collect()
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
    fn history_replays_after_restart_and_legacy_queries_do_not_mix_sets_with_the_same_code() {
        let dir = tempfile::tempdir().unwrap();
        let a = fixture(&dir.path().join("A"));
        let b = fixture(&dir.path().join("B"));
        let store = || Store(Some(dir.path().join("filters")));
        let src = Source::new(&a.root, None);
        let history = || store().history(std::slice::from_ref(&src));
        let other = || store().history(&[Source::new(&b.root, None)]);
        let initial = run(&store(), &a, "Show all creatures");
        assert_eq!(history(), [Recent { query: "creatures".into(), status: Status::Ready(1) }]);
        assert!(other().is_empty());
        let legacy = dir.path().join("filters").join(format!("{}.filter", key("creatures")));
        fs::write(&legacy, "creatures").unwrap();
        run(&store(), &a, "/filter burn spells");
        let rows = history();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0], Recent { query: "burn spells".into(), status: Status::Ready(0) });
        assert_eq!(rows[1].query, "creatures");
        assert_eq!(other(), [Recent { query: "creatures".into(), status: Status::Unchecked }]);
        let picked = run(&store(), &a, "/recent-filter creatures");
        assert!(picked.replace);
        assert_eq!(picked.paths.values().next().unwrap().why, initial.paths.values().next().unwrap().why);
        assert_eq!(fs::read_to_string(&legacy).unwrap(), "creatures");
        fs::remove_file(legacy).unwrap();
        assert!(other().is_empty());
        assert_eq!(history().len(), 2);
        assert_eq!(history()[0].query, "creatures");
        fs::write(a.root.join("card/a.toml"), "name='Scout'\ntype_line='Instant'").unwrap();
        assert!(history().iter().all(|row| row.status == Status::Changed));
        run(&store(), &a, "/recent-filter creatures");
        assert_eq!(history()[0].status, Status::Ready(0));
        assert_eq!(history()[1].status, Status::Changed);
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
        assert_eq!(store.history(&sources)[0].status, Status::Unchecked);
        let mut second = run(&store, &b, "Show all creatures");
        second.portions[0].source = sources[1].clone();
        results.portions.extend(second.portions);
        store.record(&results).unwrap();
        assert_eq!(store.history(&sources)[0].status, Status::Ready(2));
        fs::remove_file(b.root.join("card/a.toml")).unwrap();
        assert_eq!(store.history(&sources)[0].status, Status::Changed);
        assert_eq!(store.history(&sources[..1])[0].status, Status::Ready(1));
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
    fn equivalent_legacy_queries_merge_without_reordering_recent_searches() {
        let dir = tempfile::tempdir().unwrap();
        let a = fixture(&dir.path().join("A"));
        let store = Store(Some(dir.path().join("filters")));
        let sources = [Source::new(&a.root, None)];
        run(&store, &a, "Show all burn spells");
        let legacy = dir.path().join("filters").join(format!("{}.filter", key("burn spells")));
        fs::write(&legacy, "burn spells").unwrap();
        run(&store, &a, "/filter ALL  Burn  Spells?");
        run(&store, &a, "Show all red burn spells");
        let rows = store.history(&sources);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].query, "red burn spells");
        assert_eq!(canonical(&rows[1].query), "burn spells");
        assert_eq!(rows[1].status, Status::Ready(0));
        assert_eq!(fs::read_to_string(legacy).unwrap(), "burn spells");
        fs::write(a.root.join("set.toml"), "not valid toml [").unwrap();
        assert!(store.history(&sources).iter().all(|row| row.status == Status::Unavailable));
    }
}
