//! The set's cards that the shared card filter and the search box let
//! through ([`crate::filters`]), in collector-number order: one per open
//! set, kept by the workspace beside its [`SetCards`], worked out again when
//! the cards or the filter change (not as a view draws). Cards lists them,
//! the set page counts them and the Creature and Mana cost overviews
//! compare them.

use std::path::PathBuf;

use card::filter::CardFilter;
use gpui_kit::*;

use crate::filters::FilterState;
use crate::set_cards::SetCards;

/// The cards shown changed; `filter` when the filter or search did (Cards
/// then scrolls to the cards), not only the cards.
pub struct ShownChanged {
    pub filter: bool,
}

pub struct ShownCards {
    set_cards: Entity<SetCards>,
    /// The filter with the search, as last applied.
    applied: CardFilter,
    filters: Entity<FilterState>,
    ai: Option<std::sync::Arc<crate::filters::cache::Matches>>,
    /// The paths it lets through, in collector-number order.
    shown: Vec<PathBuf>,
    /// How many cards the set has.
    total: usize,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<ShownChanged> for ShownCards {}

impl ShownCards {
    pub fn new(set_cards: Entity<SetCards>, filters: Entity<FilterState>, cx: &mut Context<Self>) -> Self {
        let subscriptions = [
            cx.observe(&set_cards, |this: &mut Self, _, cx| {
                this.filters.update(cx, |state, cx| state.validate(cx));
                this.apply(false, cx);
            }),
            // More filters opened or closed, or the types offered, change
            // nothing here.
            cx.observe(&filters, |this: &mut Self, filters, cx| {
                let filter = filters.read(cx).with_search();
                let ai = filters.read(cx).ai.clone();
                let changed = match (&ai, &this.ai) {
                    (None, None) => false,
                    (Some(a), Some(b)) => !std::sync::Arc::ptr_eq(a, b),
                    _ => true,
                };
                if filter != this.applied || changed {
                    this.ai = ai;
                    this.applied = filter;
                    this.apply(true, cx);
                }
            }),
        ];
        let mut this = Self {
            set_cards,
            applied: filters.read(cx).with_search(),
            ai: filters.read(cx).ai.clone(),
            filters,
            shown: Vec::new(),
            total: 0,
            _subscriptions: subscriptions,
        };
        this.apply(false, cx);
        this
    }

    /// The filter with the search, as applied.
    pub fn filter(&self) -> &CardFilter {
        &self.applied
    }

    /// The paths the filter lets through, in collector-number order.
    pub fn shown(&self) -> &[PathBuf] {
        &self.shown
    }

    /// (cards shown, cards in the set).
    pub fn counts(&self) -> (usize, usize) {
        (self.shown.len(), self.total)
    }

    fn apply(&mut self, filter: bool, cx: &mut Context<Self>) {
        let set_cards = self.set_cards.read(cx);
        self.shown = set_cards
            .in_order()
            .filter(|(path, cached)| {
                self.ai.as_ref().is_none_or(|ai| ai.paths.contains_key(*path))
                    && self.applied.matches(&cached.card, cached.facts())
            })
            .map(|(path, _)| path.clone())
            .collect();
        self.total = set_cards.len();
        cx.emit(ShownChanged { filter });
        cx.notify();
    }
}
