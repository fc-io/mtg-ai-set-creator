//! The set page, `set.toml` in the file tree (`⌘⇧O`): the set's name,
//! its actions and their progress, a summary linking to Cards, Issues and
//! the goals ([`summary`]), its numbers against its goals ([`header`];
//! Edit Goals opens `goals.toml`, whose Preview edits them,
//! [`crate::goals_view`]), the color × rarity skeleton (a cell opens
//! Cards filtered to it), the common curves, the archetypes and the set's
//! keywords ([`panels`], [`keywords`]). Every card is on Cards
//! ([`crate::cards_view`]), every lint and flag on Issues
//! ([`crate::issues_view`]); all three read the set's cards from the
//! workspace's [`SetCards`].

mod flow;
mod goals;
mod header;
mod keywords;
mod panels;
mod progress;
mod summary;

pub use goals::sum_note;
pub use header::{ON, OVER, UNDER, group_dot, hex, on_color, rarity_dot, rarity_label, severity_color, stat_block};
pub use progress::ProgressAction;

use std::path::{Path, PathBuf};

use card::design::Report;
use card::stats::{CardType, SetStats};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::project::Project;
use crate::set_cards::SetCards;
use crate::theme;

/// The set page's tab path: no file, a name of its own beside `set.toml`.
pub const TAB_FILE: &str = ".set-overview";

/// What Cards should show when it opens ([`OverviewEvent::OpenCards`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardsFocus {
    /// As the card filter is.
    Filter,
    /// Only the flagged cards.
    Flagged,
    /// A skeleton cell's cards: a color group and a rarity (indices into
    /// `ColorGroup::ALL` and `TARGET_RARITIES`), of one type or all.
    Cell { group: usize, rarity: usize, kind: Option<CardType> },
}

/// What the set page, Cards and Issues ask the workspace for.
pub enum OverviewEvent {
    /// Open this card's tab.
    Open(PathBuf),
    /// Open this card's tab on its review thread.
    OpenReview(PathBuf),
    /// Open `set.toml`'s tab (on its Preview, the settings).
    EditSet,
    /// Open `goals.toml` (made if the set has none yet).
    EditGoals,
    /// Open Cards, showing these.
    OpenCards(CardsFocus),
    /// Open Issues.
    OpenIssues,
    /// Ask the agent for cards for the biggest skeleton gaps.
    FillGaps,
    /// Generate art for every card without any (after a confirmation).
    MissingArt,
    /// Stop, retry or look at a running action ([`progress`]).
    Progress(ProgressAction),
    /// Show only the flagged cards (the card filter's Flagged), or every
    /// card again.
    ShowFlagged(bool),
    /// Ask the agent to review every flagged card.
    ReviewFlagged,
    /// Ask for a read-only comparison of translations and originals.
    ReviewTranslations,
    /// Recheck the selected fix against the source before applying it.
    FixTerm(PathBuf, card::lint::Fix),
    /// Ask the agent to fix every lint of this id (applied at once).
    FixLints(&'static str),
    /// Apply the one-click fixes of the lint of this id: every card's, or
    /// this card's only (Issues' "Fix all (n)" and a row's "Fix").
    QuickFix(&'static str, Option<PathBuf>),
    /// A card's right-click menu, or a flag's buttons on Issues.
    Card(crate::cards_view::CardAction, PathBuf),
    /// Opens the Keywords page, the keyword of this name shown, from the
    /// Keywords panel ([`keywords`]).
    OpenKeywords(Option<String>),
    /// Makes a new keyword file in `keywords/` and opens it.
    NewKeyword,
}

pub struct SetOverview {
    project: Entity<Project>,
    set_cards: Entity<SetCards>,
    /// The cards the shared filter and search let through, which the
    /// filter row counts.
    shown_cards: Entity<crate::shown_cards::ShownCards>,
    filters: Entity<crate::filters::FilterState>,
    /// The workspace, whose running actions the heading shows ([`progress`]).
    workspace: WeakEntity<crate::workspace::Workspace>,
    /// Those actions as the page last drew them.
    progress: progress::Progress,
    /// The card type the skeleton shows; none for all
    /// (`card::type_skeleton`), kept in `session.toml`.
    pub(super) skeleton_type: Option<CardType>,
    path: PathBuf,
    /// The set against its targets, and its stats, as `set_cards` last had them.
    report: Report,
    stats: SetStats,
    /// The pane's width in points at 100% (the width over the zoom), which
    /// the panels flow across ([`flow`]).
    pub(super) pane_width: f32,
    /// The page as a one-item list, which knows its width.
    list: ListState,
    /// How often it was drawn, for the view cache's guard
    /// (`workspace::view_cache_tests`).
    #[cfg(test)]
    pub(crate) renders: usize,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<OverviewEvent> for SetOverview {}

impl SetOverview {
    pub fn new(
        set_cards: Entity<SetCards>,
        shown_cards: Entity<crate::shown_cards::ShownCards>,
        filters: Entity<crate::filters::FilterState>,
        workspace: &Entity<crate::workspace::Workspace>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let project = set_cards.read(cx).project().clone();
        let root = project.read(cx).root.clone();
        let subscriptions = vec![
            // A running action moved on (not any workspace change: it
            // follows every key in a card tab).
            cx.observe(workspace, |this: &mut Self, _, cx| {
                if this.progress_moved(cx) {
                    cx.notify();
                }
            }),
            cx.observe(&set_cards, |this: &mut Self, _, cx| this.take_report(cx)),
            cx.observe(&shown_cards, |_, _, cx| cx.notify()),
            // The set's name, keywords and archetypes.
            cx.observe(&project, |_, _, cx| cx.notify()),
        ];
        let report = Report::of(&project.read(cx).set, std::iter::empty());
        let mut overview = Self {
            project,
            set_cards,
            shown_cards,
            filters,
            workspace: workspace.downgrade(),
            progress: Default::default(),
            skeleton_type: crate::workspace::load_skeleton_type(&root),
            path: root.join(TAB_FILE),
            report,
            stats: SetStats::default(),
            pane_width: 800.,
            list: ListState::new(1, ListAlignment::Top, px(600.)),
            #[cfg(test)]
            renders: 0,
            _subscriptions: subscriptions,
        };
        overview.take_report(cx);
        overview
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn take_report(&mut self, cx: &mut Context<Self>) {
        let set_cards = self.set_cards.read(cx);
        self.report = set_cards.report().clone();
        self.stats = set_cards.stats().clone();
        self.list.remeasure();
        cx.notify();
    }
}

impl Render for SetOverview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(test)]
        {
            self.renders += 1;
        }
        self.progress = self.progress_now(cx);
        let colors = theme::colors(cx);
        let mut width = self.list.viewport_bounds().size.width;
        if width <= px(0.) {
            width = window.viewport_size().width * 0.55;
        }
        let pane_width = f32::from(width / crate::zoom::get(cx));
        if pane_width != self.pane_width {
            self.pane_width = pane_width;
        }
        // The page changes height (goals, progress): measure it each frame.
        self.list.remeasure_items(0..1);
        let list_width = self.list.viewport_bounds().size.width;
        let redraw = crate::ui::redraw_at_new_width(list_width, cx);
        div().on_children_prepainted(redraw).id("set-overview").size_full().bg(colors.editor_background).child(
            list(
                self.list.clone(),
                cx.processor(move |this, _, _, cx| {
                    let header = this.render_header(cx);
                    let panels = this.render_panels(cx);
                    // As wide as the pane, whatever the panels' content: a
                    // list item otherwise takes its content's width. Wide
                    // tables scroll inside their panels.
                    div()
                        .flex()
                        .flex_col()
                        .map(|el| if list_width > px(0.) { el.w(list_width) } else { el.w_full() })
                        .child(header)
                        .child(panels)
                        .into_any_element()
                }),
            )
            .size_full(),
        )
    }
}

#[cfg(test)]
mod tests;
