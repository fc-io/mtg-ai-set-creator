//! Cards: every card of the set as a small preview in collector-number
//! order, badged with its lints, its flag and its back face, in a tab of
//! its own that the file tree shows as "Cards overview" beside `set.toml` (no file:
//! [`TAB_FILE`] is only its name). Clicking a card opens its tab;
//! right-clicking it shows its menu ([`card_menu`]). The heading has
//! Flagged (n) and ✦ Review flagged ([`flags`]); the shared card filter
//! and the search box ([`crate::filters`]), and the filter row above the
//! grid ([`crate::filter_bar`]), narrow the cards. The grid draws only the rows in
//! view ([`grid`]), so large sets stay quick, and keeps its scroll position
//! while cards change. The cards come from the workspace's [`SetCards`].

mod card_menu;
mod flags;
pub(crate) mod grid;

pub use card_menu::CardAction;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use card::SetMeta;
use card::lint::Severity;
use gpui_kit::*;

use crate::filters::FilterState;
use crate::set_cards::SetCards;
use crate::set_overview::OverviewEvent;
use crate::shown_cards::{ShownCards, ShownChanged};
use crate::theme;
use crate::zoom::pt;

/// Cards' tab path: no file, and the file tree's "Cards overview" row.
pub const TAB_FILE: &str = ".mtg/cards";
/// How wide each card is drawn in the grid.
pub(crate) const CARD_WIDTH: Pixels = px(176.);

pub struct CardsView {
    set_cards: Entity<SetCards>,
    /// The shared card filter, which the filter row changes ([`crate::filter_bar`]).
    filters: Entity<FilterState>,
    path: PathBuf,
    /// The cards the shared filter and search let through.
    shown_cards: Entity<ShownCards>,
    /// Their paths as last taken in, which the grid's rows index.
    pub(super) shown: Vec<PathBuf>,
    /// The set's settings and folder as last taken in (with the cards:
    /// `SetCards` follows the project), shared by the cards' images.
    set: Arc<SetMeta>,
    root: Arc<Path>,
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
    /// The list's top item when the cards ahead were last asked for
    /// ([`grid`]'s `look_ahead`).
    ahead_top: Option<(usize, bool)>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<OverviewEvent> for CardsView {}

impl CardsView {
    pub fn new(
        set_cards: Entity<SetCards>,
        shown_cards: Entity<ShownCards>,
        filters: Entity<FilterState>,
        cx: &mut Context<Self>,
    ) -> Self {
        let root = set_cards.read(cx).project().read(cx).root.clone();
        let subscriptions = vec![
            // A changed filter shows its cards.
            cx.subscribe(&shown_cards, |this: &mut Self, _, event: &ShownChanged, cx| {
                this.take_shown(event.filter, cx)
            }),
            // More filters opened or closed.
            cx.observe(&filters, |_, _, cx| cx.notify()),
        ];
        let mut view = Self {
            set_cards,
            filters,
            path: root.join(TAB_FILE),
            shown_cards,
            shown: Vec::new(),
            set: Arc::default(),
            root: Arc::from(root.as_path()),
            list: ListState::new(1, ListAlignment::Top, grid::OVERDRAW),
            columns: 0,
            card_width: CARD_WIDTH,
            list_width: px(0.),
            ahead_top: None,
            _subscriptions: subscriptions,
        };
        crate::card_image::follow_scrolling(&view.list, cx.entity_id());
        view.take_shown(false, cx);
        view
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Its tab's and heading's title.
    pub fn title(&self) -> &'static str {
        "Cards overview"
    }

    /// Takes in the cards shown. `to_cards` (scrolls to the cards) after
    /// the filter changed.
    fn take_shown(&mut self, to_cards: bool, cx: &mut Context<Self>) {
        self.shown = self.shown_cards.read(cx).shown().to_vec();
        let set = &self.set_cards.read(cx).project().read(cx).set;
        if *set != *self.set {
            self.set = Arc::new(set.clone());
        }
        self.sync_list(to_cards);
        cx.notify();
    }

    /// How many cards are shown, of how many.
    pub fn counts(&self, cx: &App) -> (usize, usize) {
        (self.shown.len(), self.shown_cards.read(cx).counts().1)
    }
}

/// A small round count of a card's lints, colored by the worst; none
/// without a lint.
fn lint_badge(count: usize, worst: Option<Severity>, colors: &theme::ThemeColors) -> Option<Div> {
    let worst = worst?;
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
            .child(count.to_string()),
    )
}
