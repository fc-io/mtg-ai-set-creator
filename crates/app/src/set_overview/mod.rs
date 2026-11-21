//! The set overview tab: the set's name and description, its numbers
//! against its targets ([`header`]), the colour × rarity skeleton, the
//! common curves, the archetypes and every lint ([`panels`]), and every
//! card as a small preview in collector-number order, badged with its
//! lints. Clicking a card opens its tab.
//!
//! The cards are cached, each with its lints: the workspace passes on the
//! watcher's paths ([`SetOverview::files_changed`]) and only the card files
//! named are read and linted again, off the UI thread.

mod goals;
mod header;
mod panels;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use card::design::Report;
use card::lint::{self, Lint};
use card::stats::{self, SetStats};
use card::{Card, project as files};
use gpui_kit::prelude::FluentBuilder as _;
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
    /// Open the Pick Order tab (creating `pickorder.toml` if need be).
    PickOrder,
    /// Write the print PDF.
    Print,
    /// Change the set's goals in `set.toml`; the goals as they are now.
    Goals(card::targets_edit::GoalEdit, Box<card::targets::Resolved>),
}

/// A card as the overview keeps it: parsed, with its lints.
pub(super) struct Cached {
    pub card: Card,
    pub lints: Vec<Lint>,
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
    _subscription: Subscription,
}

impl EventEmitter<OverviewEvent> for SetOverview {}

impl SetOverview {
    pub fn new(project: Entity<Project>, cx: &mut Context<Self>) -> Self {
        let path = project.read(cx).root.join(TAB_FILE);
        // `set.toml` changed: the targets may have.
        let subscription = cx.observe(&project, |this: &mut Self, _, cx| this.rebuild(cx));
        let report = Report::of(&project.read(cx).set, std::iter::empty());
        let mut overview = Self {
            project,
            path,
            cards: HashMap::new(),
            order: Vec::new(),
            report,
            stats: SetStats::default(),
            loaded: false,
            generation: 0,
            all_generation: 0,
            file_generation: HashMap::new(),
            all_lints: false,
            _subscription: subscription,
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
    /// change to `cards/` itself or the project folder (a folder moved,
    /// deleted or renamed) reads the whole set again.
    pub fn files_changed(&mut self, paths: &HashSet<PathBuf>, cx: &mut Context<Self>) {
        let root = self.project.read(cx).root.clone();
        let cards_dir = root.join(files::CARDS_DIR);
        let art_dir = root.join(files::ART_DIR);
        let mut changed = Vec::new();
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
                    let card = std::fs::read_to_string(&path)
                        .ok()
                        .and_then(|text| Card::from_toml(&text).ok());
                    let cached = card.map(|card| {
                        let mut lints = lint::lint(&card);
                        lints.extend(lint::art::card_art_lints(&root, &card));
                        lints.sort_by_key(|lint| lint.severity);
                        Cached { lints, card }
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

    fn take_in(
        &mut self,
        all: bool,
        generation: u64,
        read: Vec<(PathBuf, Option<Cached>)>,
        cx: &mut Context<Self>,
    ) {
        let newer = |this: &Self, path: &PathBuf| {
            this.file_generation.get(path).is_some_and(|&g| g > generation)
        };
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
        let cards = self.order.iter().map(|path| &self.cards[path].card);
        self.report = Report::of(&self.project.read(cx).set, cards.clone());
        self.stats = SetStats::of(cards);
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

impl Render for SetOverview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let header = self.render_header(cx);
        let panels = self.render_panels(cx);
        let (set, root) = {
            let project = self.project.read(cx);
            (project.set.clone(), project.root.clone())
        };
        let cards: Vec<_> = self
            .cards_in_order()
            .enumerate()
            .map(|(ix, (path, cached))| {
                let slot = format!("overview:{}", path.display());
                let image = crate::card_image::view(&cached.card, &set, &root, CARD_WIDTH, slot, window, cx);
                let path = path.clone();
                div()
                    .id(("overview-card", ix))
                    .relative()
                    .p_1()
                    .rounded(px(10.))
                    .hover(|el| el.bg(colors.ghost_element_hover))
                    .cursor_pointer()
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(OverviewEvent::Open(path.clone()))
                    }))
                    .child(image)
                    .children(lint_badge(&cached.lints, &colors))
            })
            .collect();
        let empty = cards.is_empty();
        let loaded = self.loaded;
        div()
            .id("set-overview")
            .size_full()
            .overflow_y_scroll()
            .bg(colors.editor_background)
            .child(header)
            .child(panels)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap_3()
                    .p_6()
                    .children(cards)
                    .when(empty, |el| {
                        el.text_color(colors.text_placeholder).child(if loaded {
                            "No cards yet — ⌘N makes one."
                        } else {
                            "Reading cards…"
                        })
                    }),
            )
    }
}
