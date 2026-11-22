//! The set overview tab: the set's name and description, its numbers
//! against its targets ([`header`]), the colour × rarity skeleton, the
//! common curves, the archetypes and every lint ([`panels`]), and every
//! card as a small preview in collector-number order, badged with its
//! lints. Clicking a card opens its tab. The shared card filter and the
//! search box ([`crate::filters`]) narrow the cards; the numbers always
//! count the whole set. The grid draws only the rows in view ([`grid`]),
//! so large sets stay quick.
//!
//! The cards are cached, each with its lints: the workspace passes on the
//! watcher's paths ([`SetOverview::files_changed`]) and only the card files
//! named are read and linted again, off the UI thread.

mod goals;
mod grid;
mod header;
mod panels;
mod runs;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use card::design::Report;
use card::filter::{CardFilter, Facts};
use card::lint::{self, Lint};
use card::stats::{self, SetStats};
use card::{Card, project as files};
use gpui_kit::component::input::{InputEvent, InputState};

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
    /// Number the set's cards again, by colour.
    Renumber,
    /// Ask the agent for cards for the biggest skeleton gaps.
    FillGaps,
    /// Generate art for every card without any (after a confirmation).
    MissingArt,
    /// Open this print run's tab.
    OpenRun(PathBuf),
    /// New Print Run….
    NewPrintRun,
    NewBoosters,
    /// Print… (a run's PDF).
    Print,
    /// Change the set's goals in `set.toml`; the goals as they are now.
    Goals(card::targets_edit::GoalEdit, Box<card::targets::Resolved>),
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

pub struct SetOverview {
    project: Entity<Project>,
    path: PathBuf,
    /// Every card file that parses, by path.
    cards: HashMap<PathBuf, Cached>,
    /// `cards`' paths in collector-number order.
    order: Vec<PathBuf>,
    /// The set's print runs ([`runs`]).
    runs: Vec<runs::RunSummary>,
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
    /// Show every lint in the lint list, not only the first few.
    pub(super) all_lints: bool,
    /// The shared card filter and search as last applied.
    applied: CardFilter,
    /// The goals bar's size field, and why what was typed in it didn't take.
    pub(super) size_input: Entity<InputState>,
    pub(super) size_note: Option<String>,
    /// The paths the filter lets through, in collector-number order.
    pub(super) shown: Vec<PathBuf>,
    /// The scrolling list: the header and panels, then rows of cards.
    list: ListState,
    /// Cards per row, from the list's width.
    columns: usize,
    /// A card's width in the grid: less than [`CARD_WIDTH`] when one
    /// doesn't fit across the list.
    card_width: Pixels,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<OverviewEvent> for SetOverview {}

impl SetOverview {
    pub fn new(
        project: Entity<Project>,
        filters: Entity<FilterState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let root = project.read(cx).root.clone();
        let path = root.join(TAB_FILE);
        let applied = filters.read(cx).with_search();
        let size_input = cx.new(|cx| InputState::new(window, cx));
        let subscriptions = vec![
            cx.subscribe_in(&size_input, window, |this: &mut Self, input, event: &InputEvent, window, cx| {
                match event {
                    InputEvent::PressEnter { .. } | InputEvent::Blur => this.commit_size(window, cx),
                    // Typing again clears the note (putting the size back doesn't).
                    InputEvent::Change
                        if this.size_note.is_some()
                            && input.read(cx).value() != this.report.targets.size.to_string().as_str() =>
                    {
                        this.size_note = None;
                        cx.notify();
                    }
                    _ => {}
                }
            }),
            // `set.toml` changed: the targets may have.
            cx.observe(&project, |this: &mut Self, _, cx| this.rebuild(cx)),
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
        let mut overview = Self {
            project,
            path,
            cards: HashMap::new(),
            order: Vec::new(),
            runs: runs::read_runs(&root),
            report,
            stats: SetStats::default(),
            loaded: false,
            generation: 0,
            all_generation: 0,
            file_generation: HashMap::new(),
            all_lints: false,
            applied,
            size_input,
            size_note: None,
            shown: Vec::new(),
            list: ListState::new(1, ListAlignment::Top, px(600.)),
            columns: 0,
            card_width: CARD_WIDTH,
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
        let print_dirs = [card::print_run::Folder::Runs, card::print_run::Folder::Boosters]
            .map(|folder| card::print_run::dir(&root, folder));
        if paths.iter().any(|path| print_dirs.iter().any(|dir| path.starts_with(dir)) || *path == root) {
            let runs = runs::read_runs(&root);
            if runs != self.runs {
                self.runs = runs;
                cx.notify();
            }
        }
        for path in paths {
            // Art matches cards by name: an image added, renamed or removed
            // can change any card's art lints.
            if path.parent() == Some(art_dir.as_path()) && card::art_versions::is_image(path) {
                self.load(Load::All, cx);
                return;
            }
            if files::is_card_file(path) {
                changed.push(path.clone());
            } else if *path == cards_dir || *path == root || cards_dir.starts_with(path) {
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
            paths
                .into_iter()
                .map(|path| {
                    let card = std::fs::read_to_string(&path).ok().and_then(|text| Card::from_toml(&text).ok());
                    let cached = card.map(|card| {
                        let mut lints = lint::lint(&card);
                        lints.extend(lint::art::card_art_lints(&root, &card));
                        lints.sort_by_key(|lint| lint.severity);
                        let needs_art = card::art_missing::needs_art(&root, &card);
                        Cached { lints, card, needs_art }
                    });
                    (path, cached)
                })
                .collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let read = task.await;
            this.update(cx, |this, cx| this.take_in(all, generation, read, cx)).ok();
        })
        .detach();
    }

    fn take_in(&mut self, all: bool, generation: u64, read: Vec<(PathBuf, Option<Cached>)>, cx: &mut Context<Self>) {
        let newer = |this: &Self, path: &PathBuf| this.file_generation.get(path).is_some_and(|&g| g > generation);
        if all {
            if generation != self.all_generation {
                return;
            }
            let mut cards = HashMap::new();
            for (path, cached) in read {
                if newer(self, &path) {
                    continue;
                }
                if let Some(cached) = cached {
                    cards.insert(path, cached);
                }
            }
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
            for (path, cached) in read {
                if self.file_generation.get(&path) != Some(&generation) || self.all_generation > generation {
                    continue;
                }
                match cached {
                    Some(cached) => self.cards.insert(path, cached),
                    None => self.cards.remove(&path),
                };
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
            .top(px(-2.))
            .right(px(-2.))
            .min_w(px(20.))
            .h(px(20.))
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
