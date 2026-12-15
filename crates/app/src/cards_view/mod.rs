//! Cards: every card of the set as a small preview in collector-number
//! order, badged with its lints, its flag and its back face, in a tab of
//! its own that the file tree shows as "Cards overview" beside `set.toml` (no file:
//! [`TAB_FILE`] is only its name). Clicking a card opens its tab;
//! right-clicking it shows its menu ([`card_menu`]). The heading has
//! Flagged (n) and ✦ Review flagged ([`flags`]); the shared card filter
//! and the search box ([`crate::filters`]), and the filter row above the
//! grid ([`filter_row`]), narrow the cards. The grid draws only the rows in
//! view ([`grid`]), so large sets stay quick, and keeps its scroll position
//! while cards change. The cards come from the workspace's [`SetCards`].
//!
//! Cards overview 2 ([`TAB_FILE_2`], dev builds only) is the same view
//! with the compact, complete filter bar ([`crate::filter_bar`]) in place
//! of the filter row: a prototype for review.

mod card_menu;
pub mod filter_row;
mod flags;
mod grid;

pub use card_menu::CardAction;

use std::path::{Path, PathBuf};

use card::filter::CardFilter;
use card::lint::Lint;
use gpui_kit::*;

use crate::filters::FilterState;
use crate::set_cards::SetCards;
use crate::set_overview::OverviewEvent;
use crate::theme;
use crate::zoom::pt;

/// Cards' tab path: no file, and the file tree's "Cards overview" row.
pub const TAB_FILE: &str = ".mtg/cards";
/// Cards overview 2's (dev builds only).
pub const TAB_FILE_2: &str = ".mtg/cards2";

/// How wide each card is drawn in the grid.
const CARD_WIDTH: Pixels = px(176.);

pub struct CardsView {
    set_cards: Entity<SetCards>,
    /// The shared card filter, which the filter row changes ([`filter_row`]).
    filters: Entity<FilterState>,
    path: PathBuf,
    /// Cards overview 2: the compact filter bar for the filter row.
    compact_bar: bool,
    /// The shared card filter and search as last applied.
    applied: CardFilter,
    /// The paths the filter lets through, in collector-number order.
    pub(super) shown: Vec<PathBuf>,
    /// How many cards the set has.
    total: usize,
    /// The scrolling list: the heading, the filter row, then rows of cards.
    list: ListState,
    /// Cards per row, from the list's width.
    columns: usize,
    /// A card's width in the grid: less than [`CARD_WIDTH`] when one
    /// doesn't fit across the list.
    card_width: Pixels,
    /// The list's width as last drawn, none before the first draw; the
    /// list's items can't ask it while it draws them.
    list_width: Pixels,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<OverviewEvent> for CardsView {}

impl CardsView {
    /// Cards overview, or with `compact_bar` Cards overview 2.
    pub fn new(
        set_cards: Entity<SetCards>,
        filters: Entity<FilterState>,
        compact_bar: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let root = set_cards.read(cx).project().read(cx).root.clone();
        let applied = filters.read(cx).with_search();
        let subscriptions = vec![
            cx.observe(&set_cards, |this: &mut Self, _, cx| this.apply_filter(false, cx)),
            // A changed filter shows its cards.
            cx.observe(&filters, |this: &mut Self, filters, cx| {
                let filter = filters.read(cx).with_search();
                if filter != this.applied {
                    this.applied = filter;
                    this.apply_filter(true, cx);
                } else {
                    // More filters opened or closed.
                    cx.notify();
                }
            }),
        ];
        let mut view = Self {
            set_cards,
            filters,
            path: root.join(if compact_bar { TAB_FILE_2 } else { TAB_FILE }),
            compact_bar,
            applied,
            shown: Vec::new(),
            total: 0,
            list: ListState::new(1, ListAlignment::Top, px(600.)),
            columns: 0,
            card_width: CARD_WIDTH,
            list_width: px(0.),
            _subscriptions: subscriptions,
        };
        view.apply_filter(false, cx);
        view
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Cards overview 2, with the compact filter bar.
    pub fn compact_bar(&self) -> bool {
        self.compact_bar
    }

    /// Its tab's and heading's title.
    pub fn title(&self) -> &'static str {
        if self.compact_bar { "Cards overview 2" } else { "Cards overview" }
    }

    /// Works out the cards shown. `to_cards` (scrolls to the cards) after
    /// the filter changed.
    fn apply_filter(&mut self, to_cards: bool, cx: &mut Context<Self>) {
        let set_cards = self.set_cards.read(cx);
        self.shown = set_cards
            .in_order()
            .filter(|(_, cached)| self.applied.matches(&cached.card, cached.facts()))
            .map(|(path, _)| path.clone())
            .collect();
        self.total = set_cards.in_order().count();
        self.sync_list(to_cards);
        cx.notify();
    }

    /// How many cards are shown, of how many.
    #[cfg(test)]
    pub fn counts(&self) -> (usize, usize) {
        (self.shown.len(), self.total)
    }
}

/// A small round count of a card's lints, coloured by the worst.
fn lint_badge(lints: &[Lint], colors: &theme::ThemeColors) -> Option<Div> {
    let worst = lints.first()?.severity;
    let color = crate::set_overview::severity_color(worst, colors);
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
