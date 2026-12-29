//! The set's cards as the set page, Cards and Issues show them: every card
//! file that parses, with its lints, in collector-number order, the set
//! against its goals ([`Report`]), and the set-wide lints (art names
//! sharing a key, images matching no card). One per open set, kept by the
//! workspace, which passes on the watcher's paths
//! ([`SetCards::files_changed`]); only the card files named are read and
//! linted again, off the UI thread. A card file that stops parsing keeps
//! its last card and lints, marked out of date
//! ([`SetCards::lint_freshness`]) until it parses again.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use card::design::Report;
use card::filter::Facts;
use card::lang::terms::shared;
use card::lint::{self, Lint, Severity};
use card::stats::{self, SetStats};
use card::{Card, project as files};
use gpui_kit::*;

use crate::project::Project;

/// A card as the set's views keep it: parsed, with its lints.
pub struct Cached {
    /// Shared, so a view can hold it while it draws without copying it.
    pub card: Arc<Card>,
    pub lints: Vec<Lint>,
    /// No real art yet (`card::art_missing::needs_art`).
    pub needs_art: bool,
    /// What its rules text is, by the set's keywords (`card::rules_text`).
    pub rules: card::rules_text::RulesKind,
    term_sources: Vec<(PathBuf, bool)>,
}

impl Cached {
    pub fn facts(&self) -> Facts {
        Facts {
            worst: self.lints.first().map(|lint| lint.severity),
            warnings: self.lints.iter().any(|lint| lint.severity == Severity::Warn),
            needs_art: self.needs_art,
            rules: Some(self.rules),
        }
    }
}

/// A lint with what it's on: a card file (its name), or an image matching
/// no card (its path in the set).
#[derive(Clone, Debug)]
pub struct Issue {
    pub path: PathBuf,
    pub name: String,
    pub lint: Lint,
}

/// What to read again.
enum Load {
    All,
    Files(Vec<PathBuf>),
}

/// A card file as a load found it.
enum Read {
    Card(Cached),
    /// There, but its TOML doesn't parse.
    Unparsed,
    Gone,
}

pub struct SetCards {
    project: Entity<Project>,
    /// Every card file that parses, by path.
    cards: HashMap<PathBuf, Cached>,
    /// `cards`' paths in collector-number order.
    order: Vec<PathBuf>,
    /// The set against its targets, kept in step with `cards`.
    report: Report,
    stats: SetStats,
    /// Every lint, the cards' and the set-wide ones, worst first.
    issues: Vec<Issue>,
    /// `issues` by severity (errors, warnings, suggestions), and how many
    /// cards are flagged: worked out with them, read by every view.
    counts: [usize; 3],
    flagged_count: usize,
    /// Whether the first read has come in.
    loaded: bool,
    /// Load generations: the latest whole-set read, and the latest read of
    /// each file, so a slow, older read never overwrites a newer one.
    generation: u64,
    all_generation: u64,
    file_generation: HashMap<PathBuf, u64>,
    /// Loads started and not yet taken in.
    pending: usize,
    /// When a load was last taken in (Unix seconds).
    checked_at: Option<i64>,
    /// Card files whose TOML doesn't parse: their cards and lints, if
    /// shown, are those of their last text that did.
    unparsed: HashSet<PathBuf>,
    /// The set's keywords the cards were last linted with.
    keywords: Vec<card::keywords::Keyword>,
    locale: card::lang::Locale,
    checked_locale: Option<Arc<card::lang::Locale>>,
    sources: Vec<shared::Source>,
    ignored: HashSet<(PathBuf, String)>,
    /// The set's own checks (`checks.toml`) they were last linted with.
    checks: card::checks::Checks,
    reminder_lints: card::lint::reminders::Policy,
    /// Each card's review thread by its file ([`card::reviews::index`]).
    threads: HashMap<PathBuf, Vec<card::reviews::Comment>>,
    _threads_task: Option<Task<()>>,
    /// Redraws the views now and then, so "checked 2 min ago" moves on.
    _tick: Task<()>,
    _subscription: Subscription,
}

impl SetCards {
    pub fn new(project: Entity<Project>, cx: &mut Context<Self>) -> Self {
        // `set.toml` or `goals.toml` changed: the goals may have; new
        // keywords lint every card again.
        let subscription = cx.observe(&project, |this: &mut Self, project, cx| {
            let set = &project.read(cx).set;
            if set.keywords != this.keywords
                || set.checks != this.checks
                || set.locale != this.locale
                || set.reminder_lints != this.reminder_lints
            {
                this.locale = set.locale.clone();
                this.keywords = set.keywords.clone();
                this.checks = set.checks.clone();
                this.reminder_lints = set.reminder_lints.clone();
                this.load(Load::All, cx);
            }
            this.rebuild(cx)
        });
        let report = Report::of(&project.read(cx).set, std::iter::empty());
        let keywords = project.read(cx).set.keywords.clone();
        let checks = project.read(cx).set.checks.clone();
        let reminder_lints = project.read(cx).set.reminder_lints.clone();
        let locale = project.read(cx).set.locale.clone();
        let mut this = Self {
            project,
            cards: HashMap::new(),
            order: Vec::new(),
            report,
            stats: SetStats::default(),
            issues: Vec::new(),
            counts: [0; 3],
            flagged_count: 0,
            loaded: false,
            generation: 0,
            all_generation: 0,
            file_generation: HashMap::new(),
            pending: 0,
            checked_at: None,
            unparsed: HashSet::new(),
            keywords,
            locale,
            checked_locale: None,
            sources: Vec::new(),
            ignored: HashSet::new(),
            checks,
            reminder_lints,
            threads: HashMap::new(),
            _threads_task: None,
            _tick: cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(std::time::Duration::from_secs(30)).await;
                    if this.update(cx, |_, cx| cx.notify()).is_err() {
                        break;
                    }
                }
            }),
            _subscription: subscription,
        };
        this.load(Load::All, cx);
        this.reload_threads(cx);
        this
    }

    /// Reads every card's review thread again, in the background.
    pub fn reload_threads(&mut self, cx: &mut Context<Self>) {
        let root = self.project.read(cx).root.clone();
        let task = cx.background_spawn(async move { card::reviews::index(&root) });
        self._threads_task = Some(cx.spawn(async move |this, cx| {
            let threads = task.await;
            this.update(cx, |this, cx| {
                if threads != this.threads {
                    this.threads = threads;
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    /// The review thread of the card at `path`, oldest first.
    pub fn thread(&self, path: &Path) -> &[card::reviews::Comment] {
        self.threads.get(path).map(Vec::as_slice).unwrap_or_default()
    }

    /// The set's cards that parse, in collector-number order, read now.
    pub fn read_cards(root: &Path) -> Vec<(PathBuf, Card)> {
        let set = files::load_set(root).unwrap_or_default();
        let mut cards: Vec<(PathBuf, Card)> = files::card_files(root)
            .into_iter()
            .filter_map(|path| {
                let text = card::platform::read_text(&path).ok()?;
                Some((path, set.parse_card(&text).ok()?))
            })
            .collect();
        cards.sort_by_cached_key(|(_, card)| stats::collector_key(card));
        cards
    }

    pub fn project(&self) -> &Entity<Project> {
        &self.project
    }

    pub fn loaded(&self) -> bool {
        self.loaded
    }

    pub fn report(&self) -> &Report {
        &self.report
    }

    pub fn stats(&self) -> &SetStats {
        &self.stats
    }

    /// How many cards there are.
    pub fn len(&self) -> usize {
        self.order.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }

    pub fn get(&self, path: &Path) -> Option<&Cached> {
        self.cards.get(path)
    }

    /// The cards in collector-number order, with their lints.
    pub fn in_order(&self) -> impl Iterator<Item = (&PathBuf, &Cached)> {
        self.order.iter().filter_map(|path| Some((path, self.cards.get(path)?)))
    }

    /// The name the app lists the card named `english` by (the first in
    /// collector-number order; [`crate::card_names`]): for lists that have
    /// only its English name. `english` when no card has it.
    pub fn listed_name(&self, english: &str, cx: &App) -> String {
        let names = crate::card_names::locale(&self.project.read(cx).set);
        match self.in_order().find(|(_, cached)| cached.card.name == english) {
            Some((_, cached)) => names.name(&cached.card).to_string(),
            None => english.to_string(),
        }
    }

    /// Every lint, worst first, in collector-number order within a severity.
    pub fn issues(&self) -> &[Issue] {
        &self.issues
    }

    /// How many errors, warnings and suggestions there are.
    pub fn counts(&self) -> [usize; 3] {
        self.counts
    }

    pub fn ignore_term(&mut self, path: PathBuf, message: String, cx: &mut Context<Self>) {
        self.ignored.insert((path, message));
        self.rebuild(cx);
    }

    pub fn ignored_terms(&self) -> usize {
        self.ignored.len()
    }

    pub fn checked_locale<'a>(&'a self, current: &'a card::lang::Locale) -> &'a card::lang::Locale {
        self.checked_locale
            .as_deref()
            .filter(|last| last.code == current.code && last.fingerprint == current.fingerprint)
            .unwrap_or(current)
    }

    pub fn restore_terms(&mut self, cx: &mut Context<Self>) {
        self.ignored.clear();
        self.rebuild(cx);
    }

    /// The flagged cards in collector-number order.
    pub fn flagged(&self) -> impl Iterator<Item = (&PathBuf, &Cached)> {
        self.in_order().filter(|(_, cached)| cached.card.is_flagged())
    }

    pub fn flagged_count(&self) -> usize {
        self.flagged_count
    }

    /// Takes in a burst of changed paths: card files are read again; a
    /// change to the card folder itself or the project folder (a folder moved,
    /// deleted or renamed), or to the art, reads the whole set again.
    pub fn files_changed(&mut self, paths: &HashSet<PathBuf>, cx: &mut Context<Self>) {
        let root = self.project.read(cx).root.clone();
        let cards_dir = card::folders::cards_dir(&root);
        let art_dir = card::folders::art_dir(&root);
        let mut changed = Vec::new();
        for path in paths {
            // Art matches cards by name: an image added, renamed or removed
            // can change any card's art lints.
            if path.starts_with(&art_dir) && (card::art_versions::is_image(path) || path.extension().is_none()) {
                self.load(Load::All, cx);
                return;
            }
            if files::is_card_file(path) {
                changed.push(path.clone());
            } else if path.starts_with(root.join(card::card_types::DIR))
                || path.starts_with(root.join(card::lang::LOCALES_DIR))
                || path.starts_with(card::folders::keywords_dir(&root))
                || *path == root
                || cards_dir.starts_with(path)
                || (path.starts_with(&cards_dir) && path.extension().is_none())
            {
                self.load(Load::All, cx);
                return;
            }
        }
        if !changed.is_empty() {
            self.load(Load::Files(changed), cx);
        }
    }

    /// Reads and lints `load`'s files in the background, then takes them in.
    fn load(&mut self, load: Load, cx: &mut Context<Self>) {
        self.generation += 1;
        self.pending += 1;
        let generation = self.generation;
        let root = self.project.read(cx).root.clone();
        let all = matches!(load, Load::All);
        match &load {
            Load::All => self.all_generation = generation,
            Load::Files(paths) => {
                for path in paths {
                    self.file_generation.insert(path.clone(), generation);
                }
            }
        }
        let last = self.checked_locale.clone();
        let task = cx.background_spawn(async move {
            let paths = match load {
                Load::All => files::card_files(&root),
                Load::Files(paths) => paths,
            };
            // The art folder (and the set's keywords) read once for all of them.
            let art = card::art_match::ArtFolders::new(&root);
            let mut set = card::project::load_set(&root).unwrap_or_default();
            set.locale = card::lang::terms::history::for_issues(&root, &set.locale, last.as_deref());
            let sources = shared::sources(&root, &set.locale);
            let read = paths
                .into_iter()
                .map(|path| {
                    let read = match card::platform::read_text(&path).map(|text| set.parse_card(&text)) {
                        Err(_) => Read::Gone,
                        Ok(Err(_)) => Read::Unparsed,
                        Ok(Ok(card)) => {
                            let mut lints = lint::lint_for_set(&card, &set);
                            lints.extend(lint::art::card_art_lints_in(&art, &card));
                            lints.sort_by_key(|lint| lint.severity);
                            let needs_art = card::art_missing::needs_art_in(&art, &card);
                            let rules = card::rules_text::kind_of(&card, &set.keywords);
                            let term_sources = shared::affected(&card, &set, &sources);
                            Read::Card(Cached { lints, card: Arc::new(card), needs_art, rules, term_sources })
                        }
                    };
                    (path, read)
                })
                .collect::<Vec<_>>();
            (read, sources, set.locale)
        });
        cx.spawn(async move |this, cx| {
            let (read, sources, locale) = task.await;
            this.update(cx, |this, cx| {
                if all && generation == this.all_generation {
                    this.sources = sources;
                    this.checked_locale = Some(Arc::new(locale));
                }
                this.take_in(all, generation, read, cx)
            })
            .ok();
        })
        .detach();
    }

    fn take_in(&mut self, all: bool, generation: u64, read: Vec<(PathBuf, Read)>, cx: &mut Context<Self>) {
        self.pending = self.pending.saturating_sub(1);
        self.checked_at = Some(card::archive::now());
        let newer = |this: &Self, path: &PathBuf| this.file_generation.get(path).is_some_and(|&g| g > generation);
        if all {
            if generation != self.all_generation {
                cx.notify();
                return;
            }
            let mut cards = HashMap::new();
            let mut unparsed: HashSet<PathBuf> = self.unparsed.iter().filter(|p| newer(self, p)).cloned().collect();
            for (path, read) in read {
                if newer(self, &path) {
                    continue;
                }
                match read {
                    Read::Card(cached) => drop(cards.insert(path, cached)),
                    // Its last card stays, out of date.
                    Read::Unparsed => {
                        if let Some(cached) = self.cards.remove(&path) {
                            cards.insert(path.clone(), cached);
                        }
                        unparsed.insert(path);
                    }
                    Read::Gone => {}
                }
            }
            self.unparsed = unparsed;
            // Files read since this load started keep their newer state.
            let kept: Vec<PathBuf> = self.cards.keys().filter(|p| newer(self, p)).cloned().collect();
            for path in kept {
                if let Some(cached) = self.cards.remove(&path) {
                    cards.insert(path, cached);
                }
            }
            self.cards = cards;
            self.loaded = true;
        } else {
            for (path, read) in read {
                if self.file_generation.get(&path) != Some(&generation) || self.all_generation > generation {
                    continue;
                }
                match read {
                    Read::Card(cached) => {
                        self.unparsed.remove(&path);
                        self.cards.insert(path, cached);
                    }
                    Read::Unparsed => drop(self.unparsed.insert(path)),
                    Read::Gone => {
                        self.unparsed.remove(&path);
                        self.cards.remove(&path);
                    }
                }
            }
        }
        self.rebuild(cx);
    }

    /// Sorts the cards and works out the numbers and set-wide lints again;
    /// cheap next to reading and linting each card.
    fn rebuild(&mut self, cx: &mut Context<Self>) {
        let mut order: Vec<PathBuf> = self.cards.keys().cloned().collect();
        order.sort_by_cached_key(|path| stats::collector_key(&self.cards[path].card));
        self.order = order;
        let cards = self.order.iter().map(|path| &*self.cards[path].card);
        self.report = Report::of(&self.project.read(cx).set, cards.clone());
        self.stats = SetStats::of(cards);
        let root = self.project.read(cx).root.clone();
        let checks_file = self.checks.file_lint();
        self.issues = issues_of(&root, self.in_order().collect(), checks_file, &self.sources, &self.locale);
        if !self.ignored.is_empty() {
            self.issues.retain(|issue| !self.ignored.contains(&(issue.path.clone(), issue.lint.message.clone())));
        }
        self.counts = [0; 3];
        for issue in &self.issues {
            self.counts[severity_index(issue.lint.severity)] += 1;
        }
        self.flagged_count = self.cards.values().filter(|cached| cached.card.is_flagged()).count();
        cx.notify();
    }

    /// Whether the lints are the set's as it is now: checking while a read
    /// is on its way, out of date while a card file doesn't parse.
    pub fn lint_freshness(&self) -> crate::lint_freshness::Freshness {
        let mut names: Vec<String> = self
            .unparsed
            .iter()
            .map(|path| match self.cards.get(path) {
                Some(cached) => cached.card.name.clone(),
                None => path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default(),
            })
            .collect();
        names.sort();
        crate::lint_freshness::Freshness::of_set(self.pending > 0, &names, self.checked_at)
    }
}

/// A severity's place in [`SetCards::counts`].
fn severity_index(severity: Severity) -> usize {
    match severity {
        Severity::Error => 0,
        Severity::Warn => 1,
        Severity::Info => 2,
    }
}

/// Every lint of `cards` (in collector-number order), the set-wide art
/// lints and the one about a `checks.toml` that is wrong
/// (`checks_file`), worst first.
fn issues_of(
    root: &Path,
    cards: Vec<(&PathBuf, &Cached)>,
    checks_file: Option<Lint>,
    sources: &[shared::Source],
    locale: &card::lang::Locale,
) -> Vec<Issue> {
    let plain: Vec<&Card> = cards.iter().map(|(_, cached)| &*cached.card).collect();
    let shared = lint::art::shared_key_lints(&plain);
    let unmatched = lint::art::unmatched_art_lints(root, &plain);
    let issue =
        |path: &PathBuf, name: &str, lint: &Lint| Issue { path: path.clone(), name: name.into(), lint: lint.clone() };
    let mut all: Vec<Issue> = cards
        .iter()
        .flat_map(|(path, cached)| cached.lints.iter().map(|lint| issue(path, &cached.card.name, lint)))
        .chain(
            cards
                .iter()
                .zip(&shared)
                .filter_map(|((path, cached), lint)| Some(issue(path, &cached.card.name, lint.as_ref()?))),
        )
        .chain(unmatched.into_iter().map(|(image, lint)| Issue { path: root.join(&image), name: image, lint }))
        .chain(checks_file.map(|lint| Issue {
            path: root.join(card::checks::CHECKS_FILE),
            name: card::checks::CHECKS_FILE.into(),
            lint,
        }))
        .collect();
    for source in sources {
        let names = cards
            .iter()
            .filter(|(_, cached)| source.affects(&cached.term_sources))
            .map(|(_, cached)| locale.full_name(&cached.card))
            .collect::<Vec<_>>();
        all.push(Issue {
            path: source.path.clone(),
            name: format!("{} · Keyword", source.name),
            lint: source.described(&names),
        });
    }
    all.sort_by_key(|issue| issue.lint.severity);
    all
}
