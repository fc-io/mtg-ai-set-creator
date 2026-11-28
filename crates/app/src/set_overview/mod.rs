//! The set overview tab: the set's name, its numbers against its goals
//! ([`header`]; Edit Goals opens the Goals page, [`goals_page`]), the
//! colour × rarity skeleton, the
//! common curves, the archetypes, the set's keywords ([`keywords`]) and
//! every lint ([`panels`]), and every
//! card as a small preview in collector-number order, badged with its
//! lints. Clicking a card opens its tab; right-clicking it shows its menu
//! ([`card_menu`]). The shared card filter and the search box
//! ([`crate::filters`]), and the filter row above the grid
//! ([`filter_row`]), narrow the cards; the numbers always
//! count the whole set. The grid draws only the rows in view ([`grid`]),
//! so large sets stay quick.
//!
//! The cards are cached, each with its lints: the workspace passes on the
//! watcher's paths ([`SetOverview::files_changed`]) and only the card files
//! named are read and linted again, off the UI thread. A card file that
//! stops parsing keeps its last card and lints, marked out of date in the
//! lint list until it parses again ([`SetOverview::lint_freshness`]).

mod card_menu;
mod filter_row;
mod flags;
mod flow;
mod goals;
mod goals_page;
mod grid;
mod header;
mod keywords;
mod panels;
mod progress;

pub use card_menu::CardAction;
pub use progress::ProgressAction;

use crate::zoom::pt;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use card::design::Report;
use card::filter::{CardFilter, Facts};
use card::lint::{self, Lint};
use card::stats::{self, SetStats};
use card::{Card, project as files};

use crate::filters::FilterState;
use gpui_kit::*;

use crate::project::Project;
use crate::theme;

/// How wide each card is drawn in the grid.
const CARD_WIDTH: Pixels = px(176.);
/// The overview's tab path: no file, a name of its own beside `set.toml`.
const TAB_FILE: &str = ".set-overview";

pub enum OverviewEvent {
    /// Open this card's tab.
    Open(PathBuf),
    /// Open `set.toml` in the TOML editor.
    EditSet,
    /// Ask the agent for cards for the biggest skeleton gaps.
    FillGaps,
    /// Generate art for every card without any (after a confirmation).
    MissingArt,
    /// Change the set's goals in `set.toml`; the goals as they are now.
    Goals(card::targets_edit::GoalEdit, Box<card::targets::Resolved>),
    /// Stop, retry or look at a running action ([`progress`]).
    Progress(ProgressAction),
    /// Show only the flagged cards (the card filter's Flagged), or every
    /// card again ([`flags`]).
    ShowFlagged(bool),
    /// Ask the agent to review every flagged card.
    ReviewFlagged,
    /// A card's right-click menu ([`card_menu`]).
    Card(CardAction, PathBuf),
    /// Set keyword `.0` of `set.toml`'s `[[keywords]]` (past the end: add
    /// it; `None`: delete it), from the Keywords panel ([`keywords`]).
    Keyword(usize, Option<Box<card::keywords::Keyword>>),
}

/// A card as the overview keeps it: parsed, with its lints.
pub(super) struct Cached {
    pub card: Card,
    pub lints: Vec<Lint>,
    /// No real art yet (`card::art_missing::needs_art`).
    pub needs_art: bool,
}

impl Cached {
    fn facts(&self) -> Facts {
        Facts {
            worst: self.lints.first().map(|lint| lint.severity),
            warnings: self.lints.iter().any(|lint| lint.severity == lint::Severity::Warn),
            needs_art: self.needs_art,
        }
    }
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

pub struct SetOverview {
    project: Entity<Project>,
    /// The shared card filter, which the filter row changes ([`filter_row`]).
    filters: Entity<FilterState>,
    /// The workspace, whose running actions the heading shows ([`progress`]).
    workspace: WeakEntity<crate::workspace::Workspace>,
    /// The card type the skeleton shows; none for all
    /// (`card::type_skeleton`), kept in `session.toml`.
    pub(super) skeleton_type: Option<card::stats::CardType>,
    path: PathBuf,
    /// Every card file that parses, by path.
    cards: HashMap<PathBuf, Cached>,
    /// `cards`' paths in collector-number order.
    order: Vec<PathBuf>,
    /// The set against its targets, kept in step with `cards`.
    report: Report,
    stats: SetStats,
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
    /// Redraws now and then, so "checked 2 min ago" moves on.
    _tick: Task<()>,
    /// Show every lint in the lint list, not only the first few.
    pub(super) all_lints: bool,
    /// The shared card filter and search as last applied.
    applied: CardFilter,
    /// The Goals page is showing instead of the overview.
    goals_open: bool,
    goal_inputs: goals_page::GoalInputs,
    /// The keyword being edited in the Keywords panel.
    keyword_editor: Option<keywords::KeywordEditor>,
    /// The set's keywords the cards were last linted with.
    keywords: Vec<card::keywords::Keyword>,
    /// The paths the filter lets through, in collector-number order.
    pub(super) shown: Vec<PathBuf>,
    /// The scrolling list: the header and panels, then rows of cards.
    list: ListState,
    /// Cards per row, from the list's width.
    columns: usize,
    /// A card's width in the grid: less than [`CARD_WIDTH`] when one
    /// doesn't fit across the list.
    card_width: Pixels,
    /// The pane's width in points at 100% (the width over the zoom), which
    /// the panels flow across ([`flow`]).
    pub(super) pane_width: f32,
    /// The list's width as last drawn, none before the first draw; the
    /// list's items can't ask it while it draws them.
    list_width: Pixels,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<OverviewEvent> for SetOverview {}

impl SetOverview {
    pub fn new(
        project: Entity<Project>,
        filters: Entity<FilterState>,
        workspace: &Entity<crate::workspace::Workspace>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let root = project.read(cx).root.clone();
        let path = root.join(TAB_FILE);
        let applied = filters.read(cx).with_search();
        let subscriptions = vec![
            // A running action moved on.
            cx.observe(workspace, |_, _, cx| cx.notify()),
            // `set.toml` changed: the targets may have; new keywords lint
            // every card again.
            cx.observe(&project, |this: &mut Self, project, cx| {
                let keywords = project.read(cx).set.keywords.clone();
                if keywords != this.keywords {
                    this.keywords = keywords;
                    this.load(Load::All, cx);
                }
                this.rebuild(cx)
            }),
            // A changed filter shows its cards.
            cx.observe(&filters, |this: &mut Self, filters, cx| {
                let filter = filters.read(cx).with_search();
                if filter != this.applied {
                    this.applied = filter;
                    this.apply_filter(true, cx);
                }
            }),
        ];
        let report = Report::of(&project.read(cx).set, std::iter::empty());
        let keywords = project.read(cx).set.keywords.clone();
        let skeleton_type = crate::workspace::load_skeleton_type(&root);
        let mut overview = Self {
            project,
            filters,
            workspace: workspace.downgrade(),
            skeleton_type,
            path,
            cards: HashMap::new(),
            order: Vec::new(),
            report,
            stats: SetStats::default(),
            loaded: false,
            generation: 0,
            all_generation: 0,
            file_generation: HashMap::new(),
            pending: 0,
            checked_at: None,
            unparsed: HashSet::new(),
            _tick: cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(std::time::Duration::from_secs(30)).await;
                    if this.update(cx, |_, cx| cx.notify()).is_err() {
                        break;
                    }
                }
            }),
            all_lints: false,
            applied,
            goals_open: false,
            goal_inputs: Default::default(),
            keyword_editor: None,
            keywords,
            shown: Vec::new(),
            list: ListState::new(1, ListAlignment::Top, px(600.)),
            columns: 0,
            card_width: CARD_WIDTH,
            pane_width: 800.,
            list_width: px(0.),
            _subscriptions: subscriptions,
        };
        overview.load(Load::All, cx);
        overview
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The set's cards that parse, in collector-number order.
    pub fn read_cards(root: &Path) -> Vec<(PathBuf, Card)> {
        let mut cards: Vec<(PathBuf, Card)> = files::card_files(root)
            .into_iter()
            .filter_map(|path| {
                let text = std::fs::read_to_string(&path).ok()?;
                Some((path, Card::from_toml(&text).ok()?))
            })
            .collect();
        cards.sort_by_cached_key(|(_, card)| stats::collector_key(card));
        cards
    }

    /// Takes in a burst of changed paths: card files are read again; a
    /// change to the card folder itself or the project folder (a folder moved,
    /// deleted or renamed) reads the whole set again.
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
            } else if *path == root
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
        let task = cx.background_spawn(async move {
            let paths = match load {
                Load::All => files::card_files(&root),
                Load::Files(paths) => paths,
            };
            // The art folder (and the set's keywords) read once for all of them.
            let art = card::art_match::ArtFolders::new(&root);
            let keywords = card::project::load_set(&root).map(|set| set.keywords).unwrap_or_default();
            paths
                .into_iter()
                .map(|path| {
                    let read = match std::fs::read_to_string(&path).map(|text| Card::from_toml(&text)) {
                        Err(_) => Read::Gone,
                        Ok(Err(_)) => Read::Unparsed,
                        Ok(Ok(card)) => {
                            let mut lints = lint::lint_in_set(&card, &keywords);
                            lints.extend(lint::art::card_art_lints_in(&art, &card));
                            lints.sort_by_key(|lint| lint.severity);
                            let needs_art = card::art_missing::needs_art_in(&art, &card);
                            Read::Card(Cached { lints, card, needs_art })
                        }
                    };
                    (path, read)
                })
                .collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let read = task.await;
            this.update(cx, |this, cx| this.take_in(all, generation, read, cx)).ok();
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

    /// Sorts the cards and works out the numbers again; cheap next to
    /// reading and linting.
    fn rebuild(&mut self, cx: &mut Context<Self>) {
        let mut order: Vec<PathBuf> = self.cards.keys().cloned().collect();
        order.sort_by_cached_key(|path| stats::collector_key(&self.cards[path].card));
        self.order = order;
        self.apply_filter(false, cx);
    }

    /// Works out the cards shown, and the numbers for the whole set.
    /// `to_cards` (scrolls to the cards) after the filter changed.
    fn apply_filter(&mut self, to_cards: bool, cx: &mut Context<Self>) {
        self.shown = self
            .order
            .iter()
            .filter(|path| {
                self.cards.get(*path).is_some_and(|cached| self.applied.matches(&cached.card, cached.facts()))
            })
            .cloned()
            .collect();
        let cards = self.order.iter().map(|path| &self.cards[path].card);
        self.report = Report::of(&self.project.read(cx).set, cards.clone());
        self.stats = SetStats::of(cards);
        self.sync_list(to_cards);
        cx.notify();
    }

    /// Whether the lint list is the set's as it is now: checking while a
    /// read is on its way, out of date while a card file doesn't parse.
    pub(super) fn lint_freshness(&self) -> crate::lint_freshness::Freshness {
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

    /// The cards in collector-number order, with their lints.
    pub(super) fn cards_in_order(&self) -> impl Iterator<Item = (&PathBuf, &Cached)> {
        self.order.iter().filter_map(|path| Some((path, self.cards.get(path)?)))
    }
}

/// A small round count of a card's lints, coloured by the worst.
fn lint_badge(lints: &[Lint], colors: &theme::ThemeColors) -> Option<Div> {
    let worst = lints.first()?.severity;
    let color = header::severity_color(worst, colors);
    Some(
        div()
            .absolute()
            .top(pt(-2.))
            .right(pt(-2.))
            .min_w(pt(20.))
            .h(pt(20.))
            .px_1()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(color)
            .border_1()
            .border_color(hsla(0., 0., 1., 0.8))
            .text_size(theme::TEXT_UI_SM_SIZE)
            .font_weight(FontWeight::BOLD)
            .text_color(hsla(0., 0., 0.08, 1.))
            .child(lints.len().to_string()),
    )
}

#[cfg(test)]
mod tests {
    /// The overview's own drawing code, every file of it.
    const SOURCES: [&str; 10] = [
        include_str!("mod.rs"),
        include_str!("header.rs"),
        include_str!("panels.rs"),
        include_str!("grid.rs"),
        include_str!("goals.rs"),
        include_str!("progress.rs"),
        include_str!("flow.rs"),
        include_str!("flags.rs"),
        include_str!("filter_row.rs"),
        include_str!("card_menu.rs"),
    ];

    #[test]
    fn the_set_page_no_longer_draws_runs_boosters_printing_or_the_goals_bar() {
        // Built so this test doesn't find itself.
        let gone = [
            ["New Boosters", "…"].concat(),
            ["New Print Run", "…"].concat(),
            ["\"Print", "…\""].concat(),
            ["render_", "runs"].concat(),
            ["render_goals_", "bar"].concat(),
            ["render_goals_", "hint"].concat(),
            ["set.", "description"].concat(),
            ["step", "per("].concat(),
        ];
        for source in &SOURCES[1..] {
            for text in &gone {
                assert!(!source.contains(text.as_str()), "{text} is still on the set page");
            }
        }
        for text in &gone[..3] {
            assert!(!SOURCES[0].replace("tests {", "").split("mod tests").next().unwrap().contains(text.as_str()));
        }
        // The heading's actions, Edit Goals first.
        let header = SOURCES[1];
        let at = |label: &str| header.find(label).unwrap_or_else(|| panic!("no {label}"));
        assert!(
            at("\"overview-edit-goals\"") < at("\"overview-fill-gaps\"")
                && at("\"overview-fill-gaps\"") < at("\"overview-missing-art\"")
        );
        for label in ["Edit Goals", "Fill skeleton gaps", "Art for cards without art"] {
            at(label);
        }
    }
}
