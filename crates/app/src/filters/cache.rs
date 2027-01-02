//! Older saved definitions are local to this installation. Results are per
//! (definition, set folder), never keyed by a set code alone. Nothing
//! lives in a shared set, a play collection, or a chat session.
use crate::agent::{
    AgentContext,
    card_filter::{self, Request, reuse::Query},
    linked,
    models::{Choice, Engine},
};
use anyhow::{Context as _, Result, ensure};
use card::{Card, card_ids::CardId};
use futures::channel::{mpsc, oneshot};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

mod history;
pub(crate) use history::{Recent, Status};
#[cfg(test)]
mod perf_tests;
mod portions;
mod reuse;
#[cfg(test)]
mod reuse_tests;
mod stamps;

const ASK_AT: usize = 5;

pub(crate) enum Event {
    /// A small search doesn't need a prompt, but it does need its originating
    /// view. Check after reading the cards, before starting an external CLI.
    Check(oneshot::Sender<bool>),
    Confirm {
        cards: usize,
        messages: usize,
        reply: oneshot::Sender<bool>,
    },
    Progress {
        completed: usize,
        total: usize,
    },
}

struct Progress {
    events: mpsc::UnboundedSender<Event>,
    total: usize,
    completed: std::sync::atomic::AtomicUsize,
}

#[derive(Debug)]
struct InactiveSearch;
impl std::fmt::Display for InactiveSearch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Search canceled.")
    }
}
impl std::error::Error for InactiveSearch {}

impl Progress {
    fn complete(&self) {
        let completed = self.completed.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        let _ = self.events.unbounded_send(Event::Progress { completed, total: self.total });
    }
}

/// No provider work may start before this gate. A dropped dialog, a
/// closed chat or a disappearing window is not permission.
async fn approved(cards: usize, events: &mpsc::UnboundedSender<Event>) -> Option<usize> {
    let total = cards.div_ceil(card_filter::BATCH_SIZE);
    if total >= ASK_AT {
        let (reply, allow) = oneshot::channel();
        events.unbounded_send(Event::Confirm { cards, messages: total, reply }).ok()?;
        if !allow.await.ok()? {
            return None;
        }
    }
    Some(total)
}

#[derive(Clone, Debug)]
pub(crate) struct Source {
    /// Resolved ([`Source::new`]); compare folders with [`Source::is`].
    root: PathBuf,
    pub code: Option<String>,
}

struct Input {
    stamp: String,
    legacy_stamp: Option<String>,
    rules: String,
    /// What of the set a card's answer depends on besides the card: its
    /// keywords, language and card types, not its name or code, so sets
    /// alike share answers ([`reuse::Shared`]).
    shared_rules: String,
    ids: Vec<CardId>,
    cards: Vec<Card>,
}

impl Source {
    /// The set in `root`, however that is spelled: through a link, or with
    /// Windows' short names (`RUNNER~1`).
    pub fn new(root: &Path, code: Option<String>) -> Self {
        Self { root: card::platform::canonical_or_same(root), code }
    }

    /// Whether `folder`, however it is spelled, is this set's.
    pub fn is(&self, folder: &Path) -> bool {
        self.root == folder || self.root == card::platform::canonical_or_same(folder)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn read(&self) -> Result<Input> {
        self.snapshot(true)
    }

    /// [`Input::stamp`] of the set as its files are now: each card file read
    /// and hashed as [`Self::read`] does, none parsed; for telling whether a
    /// snapshot is still current.
    fn stamp(&self) -> Result<String> {
        Ok(self.snapshot(false)?.stamp)
    }

    /// The set's cards as a search reads them, with their stamps; the cards
    /// parsed only when `parse`.
    fn snapshot(&self, parse: bool) -> Result<Input> {
        #[cfg(test)]
        SNAPSHOTS.with(|reads| reads.set(reads.get() + 1));
        let Heading { mut set, ids, mut hash, extra, rules } = self.heading()?;
        let mut shared = blake3::Hasher::new();
        shared.update(&serde_json::to_vec(&set.keywords)?).update(&extra);
        let shared_rules = shared.finalize().to_hex().to_string();
        // Keep the search aware of keyword meaning even when reminder text is hidden for space.
        for keyword in &mut set.keywords {
            keyword.auto_reminder = true;
        }
        let mut cards = Vec::new();
        // Whether a card may be read, a folder at a time ([`linked::read`]'s
        // check, which looks each file's way up again).
        let mut takes = card::links::Takes::default();
        for id in &ids {
            let is_link = id.path.symlink_metadata().is_ok_and(|meta| meta.file_type().is_symlink());
            let text = takes.may_take(&id.path, is_link).then(|| card::platform::read_text(&id.path).ok()).flatten();
            // Refuse an incomplete snapshot rather than caching a missing card as a nonmatch.
            let text =
                text.with_context(|| format!("Can't check {}. Check the file and linked-folder permissions.", id.rel))?;
            hash.update(&serde_json::to_vec(&(&id.rel, &text))?);
            if !parse {
                continue;
            }
            let mut card = set.parse_card(&text).with_context(|| format!("Can't read {}.", id.rel))?;
            card.auto_reminder = Some(true);
            let shown = card::lang::shown::with_shown_rules(&card, &set);
            let card = card::keywords::with_reminders(&shown, &set.keywords);
            cards.push(card.into_owned());
        }
        // Older files could not detect dictionary or custom type edits.
        let legacy_stamp = (set.locale.is_english() && set.card_types == Default::default())
            .then(|| hash.finalize().to_hex().to_string());
        let stamp = hash.update(&extra).finalize().to_hex().to_string();
        Ok(Input { stamp, legacy_stamp, rules, shared_rules, ids, cards })
    }

    /// What a snapshot starts with, none of the cards read: the set, its
    /// card files in order, the hash of the set so far and its rules.
    fn heading(&self) -> Result<Heading> {
        let set = linked::load_set(&self.root)?;
        let mut ids = card::card_ids::ids(&self.root);
        ids.sort_by(|a, b| a.rel.cmp(&b.rel));
        let mut hash = blake3::Hasher::new();
        hash.update(&serde_json::to_vec(&set)?);
        hash.update(&serde_json::to_vec(&set.keywords)?);
        // Neither the merged dictionary nor custom card types serialize with the set.
        let extra = serde_json::to_vec(&(&set.locale.fingerprint, set.card_types.source()))?;
        let rules = hash.clone().update(&extra).finalize().to_hex().to_string();
        Ok(Heading { set, ids, hash, extra, rules })
    }
}

/// [`Source::heading`].
struct Heading {
    set: card::SetMeta,
    ids: Vec<CardId>,
    hash: blake3::Hasher,
    extra: Vec<u8>,
    rules: String,
}

#[cfg(test)]
thread_local! {
    /// Tests only: how many times this thread read a set's card files.
    static SNAPSHOTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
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
    pub replace: bool,
    pub query: String,
    pub portions: Vec<Portion>,
    pub stale: Vec<String>,
    /// Keep the same stable path order as the per-set hits across replays.
    pub paths: BTreeMap<PathBuf, Hit>,
}

impl Matches {
    pub fn compatible(&self) -> bool {
        self.stale.is_empty() && !self.paths.is_empty() && self.paths.values().all(|h| h.creature)
    }

    pub fn invalid(&self) -> Vec<PathBuf> {
        self.portions
            .iter()
            .filter(|part| !part.source.current(None).is_ok_and(|(stamp, _)| stamp == part.stamp))
            .map(|part| part.source.root.clone())
            .collect()
    }

    pub fn invalidate(&mut self, roots: &[PathBuf]) {
        self.portions.retain(|part| {
            if !roots.iter().any(|root| part.source.is(root)) {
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

    /// Keep old .filter files readable as ordinary history entries.
    fn legacy_queries(&self) -> Vec<String> {
        let Some(dir) = &self.0 else { return Vec::new() };
        let mut saved = Vec::new();
        for file in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if file.path().extension().is_some_and(|ext| ext == "filter")
                && let Ok(q) = std::fs::read_to_string(file.path())
                && !q.trim().is_empty()
                && !q.contains(['\n', '\r'])
                && q.len() <= 1024
                && file.path() == dir.join(format!("{}.filter", key(&q)))
            {
                saved.push(q);
            }
        }
        saved.sort();
        saved
    }

    /// The folder of the sets' kept stamps ([`Source::current`]).
    fn stamps(&self) -> Option<PathBuf> {
        Some(self.0.as_ref()?.join("stamps"))
    }

    fn path(&self, source: &Source, version: &str, query: &str, offline: bool) -> Option<PathBuf> {
        let folder = blake3::hash(source.root.as_os_str().as_encoded_bytes()).to_hex();
        let definition = key(&format!("{version}:{offline}:{query}"));
        Some(self.0.as_ref()?.join("results").join(definition).join(format!("{folder}.json")))
    }

    fn sources(context: &AgentContext) -> Result<Vec<Source>> {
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
                roots.into_iter().map(|(code, root)| Source::new(&root, Some(code))).collect()
            }
            None => vec![Source::new(&context.root, None)],
        };
        ensure!(!sources.is_empty(), "No sets to search.");
        Ok(sources)
    }

    /// A history pick, never an instruction to classify cards. Check the
    /// *full* saved query as well as the per-card decisions for its base.
    /// A fresh broader search alone does not make a refinement a saved one.
    pub(crate) fn replay(
        &self,
        context: &AgentContext,
        request: &Request,
        choice: &Choice,
    ) -> Option<(Matches, String)> {
        if request.refresh || !request.replace {
            return None;
        }
        let query = Query::parse(&request.query);
        let mut shared = reuse::Shared::default();
        let search = portions::Search::of(request, &query, choice);
        let mut portions = Vec::new();
        for source in Self::sources(context).ok()? {
            if let Some(portion) = portions::cached(self, &source, &search) {
                if !self.current_record(&portion, &request.query) {
                    return None;
                }
                portions.push(portion);
                continue;
            }
            let part = self.prepare(source, request, choice, &query, &mut shared).ok()?;
            if !part.reused || !part.pending.is_empty() {
                return None;
            }
            let portion = part.finish().ok()?;
            if !self.current_record(&portion, &request.query) {
                return None;
            }
            portions.push(portion);
        }
        // Recheck the snapshots together, just as a completed search does.
        let kept = self.stamps();
        if portions.iter().any(|p| !p.source.current(kept.as_deref()).is_ok_and(|(stamp, _)| stamp == p.stamp)) {
            return None;
        }
        Some(self.report(request.clone(), portions.len(), portions))
    }

    pub async fn search(
        &self,
        context: &AgentContext,
        request: Request,
        choice: &Choice,
        events: mpsc::UnboundedSender<Event>,
    ) -> Result<Option<(Matches, String)>> {
        let result = self
            .search_with(context, request, choice, events, async |query, cards, progress| {
                // Larger searches already checked the view when it approved them.
                if progress.total < ASK_AT {
                    let (reply, current) = oneshot::channel();
                    if progress.events.unbounded_send(Event::Check(reply)).is_err() {
                        return Err(InactiveSearch.into());
                    }
                    // A sender can outlive its listener. Fail closed if nobody
                    // handles the check; never hold up the foreground thread.
                    let timeout = crate::art::batch::sleep(std::time::Duration::from_secs(3));
                    if !matches!(
                        futures::future::select(current, timeout).await,
                        futures::future::Either::Left((Ok(true), _))
                    ) {
                        return Err(InactiveSearch.into());
                    }
                }
                card_filter::classify(choice, query, cards, || progress.complete()).await
            })
            .await;
        match result {
            Err(e) if e.is::<InactiveSearch>() => Ok(None),
            other => other,
        }
    }

    async fn search_with(
        &self,
        context: &AgentContext,
        request: Request,
        choice: &Choice,
        events: mpsc::UnboundedSender<Event>,
        classify: impl AsyncFnOnce(&str, &[&Card], Progress) -> Result<Vec<Option<String>>>,
    ) -> Result<Option<(Matches, String)>> {
        ensure!(
            request.query.len() <= 1024 && !request.query.contains(['\n', '\r']),
            "Use a one-line filter of up to 1,024 bytes."
        );
        let sources = Self::sources(context)?;
        let query = Query::parse(&request.query);
        let mut shared = reuse::Shared::default();
        // An unchanged set's part of the same search, as it was: no card read.
        let search = portions::Search::of(&request, &query, choice);
        let cached: Vec<Option<Portion>> =
            sources.iter().map(|source| portions::cached(self, source, &search)).collect();
        let mut parts = (sources.into_iter().zip(&cached))
            .filter(|(_, cached)| cached.is_none())
            .map(|(source, _)| self.prepare(source, &request, choice, &query, &mut shared))
            .collect::<Result<Vec<_>>>()?;
        // A card several sets print (or one set twice) is asked about once:
        // the same input, the same answer ([`reuse::Prepared::keys`]).
        let mut asked: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
        let mut cards: Vec<&Card> = Vec::new();
        let mut which: Vec<Vec<usize>> = Vec::with_capacity(parts.len());
        for part in &parts {
            let own = part.pending.iter().map(|&i| {
                *asked.entry(part.key(i)).or_insert_with(|| {
                    cards.push(part.card(i));
                    cards.len() - 1
                })
            });
            which.push(own.collect());
        }
        let Some(total) = approved(cards.len(), &events).await else { return Ok(None) };
        if total > 0 {
            if events.unbounded_send(Event::Progress { completed: 0, total }).is_err() {
                return Ok(None);
            }
            let progress = Progress { events: events.clone(), total, completed: Default::default() };
            let answers = classify(&query.base, &cards, progress).await?;
            ensure!(answers.len() == cards.len(), "Incomplete card search.");
            for (part, which) in parts.iter_mut().zip(which) {
                part.complete(&mut which.into_iter().map(|at| answers[at].clone()));
            }
            // Validate every snapshot before writing any result or changing
            // the view: the files may have changed while the AI answered.
            // (Nothing asked, the snapshots are the ones just read.)
            for part in &parts {
                ensure!(
                    part.source.stamp()? == part.data.stamp,
                    "The cards changed during the search. Run the filter again."
                );
            }
        }
        if total > 0 && events.is_closed() {
            return Ok(None);
        }
        for part in &parts {
            part.share(&mut shared);
        }
        if let Err(error) = shared.save() {
            eprintln!("mtg-ai-set-creator: the card filter's shared answers: {error:#}");
        }
        let reused = parts.iter().filter(|p| p.reused).count() + cached.iter().flatten().count();
        let mut prepared = parts.into_iter().map(reuse::Prepared::finish).collect::<Result<Vec<_>>>()?.into_iter();
        let portions: Vec<Portion> = cached
            .into_iter()
            .map(|cached| cached.or_else(|| prepared.next()))
            .collect::<Option<_>>()
            .context("Incomplete card search.")?;
        portions::keep(self, &search, &portions);
        Ok(Some(self.report(request, reused, portions)))
    }

    fn report(&self, request: Request, reused: usize, portions: Vec<Portion>) -> (Matches, String) {
        let paths = portions.iter().flat_map(|part| part.hits.clone()).collect();
        let found = Matches { replace: request.replace, query: request.query, portions, paths, stale: vec![] };
        let mut report = format!(
            "{} · {} before other filters.",
            found.query,
            crate::ui::count(found.paths.len(), "match", "matches")
        );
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
        report.push_str(" Open Filters for match details.");
        if let Err(error) = self.record(&found) {
            report.push_str(&format!(" Couldn’t save filter history: {error}"));
        }
        (found, report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::play::PlayContext;
    use card::play::{Candidate, Library};
    use std::fs;

    #[test]
    fn five_messages_need_permission_and_closing_the_prompt_declines() {
        use futures::{StreamExt, executor::block_on};
        block_on(async {
            let (send, mut recv) = mpsc::unbounded();
            assert_eq!(approved(0, &send).await, Some(0));
            assert_eq!(approved(128, &send).await, Some(4));
            for choice in [Some(true), Some(false), None] {
                let prompt = async {
                    let Some(Event::Confirm { cards, messages, reply }) = recv.next().await else { panic!() };
                    assert_eq!((cards, messages), (129, 5));
                    if let Some(ok) = choice {
                        reply.send(ok).unwrap();
                    }
                };
                let (granted, _) = futures::join!(approved(129, &send), prompt);
                assert_eq!(granted, choice.filter(|yes| *yes).map(|_| 5));
            }
            drop(recv);
            assert_eq!(approved(508, &send).await, None);
        });
    }

    #[test]
    fn exact_search_does_not_send_and_decline_does_not_cache_candidates() {
        use futures::{StreamExt, executor::block_on};
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("card")).unwrap();
        fs::write(root.join("set.toml"), "name='Test'\ncode='TST'").unwrap();
        for i in 0..160 {
            let mana = if i < 129 { "{G}" } else { "{U}" };
            let text = if i == 0 { "Hexproof" } else { "Target creature gains hexproof." };
            fs::write(
                root.join(format!("card/c{i}.toml")),
                format!("name='Watcher {i}'\ntype_line='Creature — Elf'\nmana_cost='{mana}'\nrules_text='{text}'"),
            )
            .unwrap();
        }
        let context = AgentContext { root: root.into(), ..Default::default() };
        let choice = Choice::new(Engine::Codex, "");
        let store = Store(Some(root.join("filters")));
        let request = |q: &str| Request::parse(q, None).unwrap();
        block_on(async {
            let (send, mut recv) = mpsc::unbounded();
            let (local, _) = store
                .search(&context, request("show me all green cards with hexproof"), &choice, send.clone())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(local.paths.len(), 1);
            let semantic = request("show me green cards that synergize with sacrificing creatures");
            let path = store.path(&Source::new(root, None), "v1", &semantic.query, false).unwrap();
            let decline = async {
                let Some(Event::Confirm { cards, messages, reply }) = recv.next().await else { panic!() };
                assert_eq!((cards, messages), (129, 5));
                reply.send(false).unwrap();
            };
            let (result, _) = futures::join!(store.search(&context, semantic, &choice, send), decline);
            assert!(result.unwrap().is_none());
            assert!(!path.exists());
            assert!(recv.next().await.is_none());
        });
    }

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
            futures::executor::block_on(fresh.search(
                context,
                Request { query: query.into(), refresh, replace: false },
                &choice,
                mpsc::unbounded().0,
            ))
            .unwrap()
            .unwrap()
        };
        let dir = store.0.as_ref().unwrap();
        fs::create_dir_all(dir).unwrap();
        let legacy = dir.join(format!("{}.filter", key("creatures")));
        fs::write(&legacy, "creatures").unwrap();
        assert_eq!(Store(store.0.clone()).legacy_queries(), ["creatures"]);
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
        assert_eq!(invalid, [card::platform::canonical(&sets[1].path).unwrap()]);
        both.invalidate(&invalid);
        assert!(!both.compatible());
        assert_eq!(both.stale, ["TWO"]);
        assert_eq!(both.paths.len(), 1);
        let (both, report) = run(&collection, "creatures", false);
        assert!(report.contains("Reused 1 of 2"));
        assert_eq!(both.paths.len(), 1);
        assert!(both.paths.contains_key(std::path::Path::new("ONE:twin")));
        assert!(!run(&collection, "creatures", true).1.contains("Reused"));
        assert_eq!(fs::read_to_string(&legacy).unwrap(), "creatures");
        fs::remove_file(legacy).unwrap();
        assert!(store.legacy_queries().is_empty());
    }

    /// A set reached through a link is the same set, as one spelled with
    /// Windows' short names (`RUNNER~1`) is.
    #[cfg(unix)]
    #[test]
    fn a_set_spelled_two_ways_shares_its_result_and_is_invalidated() {
        let dir = tempfile::tempdir().unwrap();
        let real = card::platform::canonical(dir.path()).unwrap().join("ONE");
        fs::create_dir_all(real.join("card")).unwrap();
        fs::write(real.join("set.toml"), "name='One'\ncode='ONE'").unwrap();
        fs::write(real.join("card/elf.toml"), "name='Elf'\ntype_line='Creature — Elf'").unwrap();
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let store = Store(Some(dir.path().join("filters")));
        let choice = Choice::new(Engine::Stub, "");
        let run = |root: &Path| {
            let context = AgentContext { root: root.to_path_buf(), ..Default::default() };
            let request = Request { query: "creatures".into(), refresh: false, replace: false };
            futures::executor::block_on(store.search(&context, request, &choice, mpsc::unbounded().0)).unwrap().unwrap()
        };
        assert!(!run(&link).1.contains("cached"));
        let (found, report) = run(&real);
        assert!(report.contains("Used the cached result"));
        let (mut linked, report) = run(&link);
        assert!(report.contains("Used the cached result"));
        // The hits are named as the editor names its cards.
        assert!(linked.paths.contains_key(&real.join("card/elf.toml")));
        assert_eq!(linked.paths.len(), found.paths.len());
        assert!(linked.portions[0].source.is(&link) && linked.portions[0].source.is(&real));
        assert!(!linked.portions[0].source.is(dir.path()));
        linked.invalidate(std::slice::from_ref(&link));
        assert!(linked.portions.is_empty() && linked.paths.is_empty());
    }
}
