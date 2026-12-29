//! A section of the active tab's deck that fills the window
//! (`crate::deck_sections::expand`): the workspace then draws its title bar
//! and that deck, and none of its docks, tabs and bars, but its banners and
//! dialogs as ever. What the status bar would say stands beside the deck's
//! name.
//!
//! It lasts only while that deck's preview is the active tab
//! ([`Workspace::expanded_deck`], asked at every draw, so whatever opened
//! something else, a key, the agent or a menu, the window is never left
//! without it), and a command on what is out of sight puts it back first
//! ([`Workspace::back_to_the_page_first`]).
use super::super::flags::FlagForReview;
use super::super::panes::*;
use super::super::*;
use super::actions::*;
use crate::card_tab::CardView;
use crate::deck_sections::expand::{self, ExpandDeckArea};
use crate::deck_view::DeckView;
use crate::deck_view::quick_add::QuickAdd;

impl Workspace {
    /// The deck a section of which fills the window; any other one's goes
    /// back to its page.
    pub(in crate::workspace) fn expanded_deck(&mut self, cx: &mut Context<Self>) -> Option<Entity<DeckView>> {
        let expanded: Vec<_> = self
            .open_deck_views()
            .into_iter()
            .map(|(_, deck)| deck)
            .filter(|deck| deck.read(cx).is_expanded())
            .collect();
        if expanded.is_empty() {
            return None;
        }
        let shown = self.previewed_deck(cx);
        let mut out = None;
        for deck in expanded {
            match shown.as_ref() == Some(&deck) {
                true => out = Some(deck),
                false => deck.update(cx, |deck, cx| deck.collapse(cx)),
            }
        }
        out
    }

    /// The deck whose preview is the active tab.
    pub(in crate::workspace) fn previewed_deck(&self, cx: &App) -> Option<Entity<DeckView>> {
        let tab = self.active_card_tab()?.read(cx);
        tab.deck().filter(|_| tab.view() == CardView::Preview).cloned()
    }

    /// Back to the page, if a section fills the window; whether one did.
    pub(crate) fn leave_expanded(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(deck) = self.expanded_deck(cx) else { return false };
        deck.update(cx, |deck, cx| deck.collapse(cx));
        cx.notify();
        true
    }

    /// The window under its title bar: `deck`'s section.
    pub(in crate::workspace) fn render_expanded(
        &self,
        deck: Entity<DeckView>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let (width, said) = (f32::from(window.viewport_size().width), self.status_message(cx));
        deck.update(cx, |deck, _| deck.lay_out_expanded(width, said));
        // What had the keys may be out of sight now (the agent's box, a
        // dialog closed since that gave them back to it): the deck has them.
        let (this, keys) = (cx.entity(), deck.focus_handle(cx));
        let keep = move |_: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
            window.defer(cx, move |window, cx| {
                let this = this.read(cx);
                let shows = |focused: FocusHandle| this.focus_handle.contains(&focused, window);
                let whole = this.previewed_deck(cx).is_some_and(|deck| deck.read(cx).is_expanded());
                if whole && !window.focused(cx).is_some_and(shows) {
                    keys.focus(window, cx);
                }
            });
        };
        div()
            .flex_1()
            .min_h_0()
            .relative()
            .child(canvas(keep, |_, _, _, _| {}).absolute().size_0())
            .child(crate::zoom::zoomed(deck, crate::zoom::get(cx)))
    }

    /// The key and the View menu's.
    pub(super) fn expand_action(&self, el: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        el.on_action(cx.listener(|this, _: &ExpandDeckArea, window, cx| {
            if !expand::free_to(window) {
                return;
            }
            match this.previewed_deck(cx) {
                Some(deck) => deck.update(cx, |deck, cx| expand::toggle_focused(deck, window, cx)),
                None => this.notice = Some("Open a deck's Preview first".into()),
            }
            cx.notify();
        }))
        .on_action(cx.listener(|this, _: &expand::ZoomDeckAreaOut, window, cx| this.zoom_deck_area(false, window, cx)))
        .on_action(cx.listener(|this, _: &expand::ZoomDeckAreaIn, window, cx| this.zoom_deck_area(true, window, cx)))
        // Quick add's key: into the field of the section last used.
        .on_action(cx.listener(|this, _: &QuickAdd, window, cx| {
            match this.previewed_deck(cx) {
                Some(deck) => deck.update(cx, |deck, cx| deck.go_to_quick_add(window, cx)),
                None => this.notice = Some("Open a deck's Preview first".into()),
            }
            cx.notify();
        }))
    }

    fn zoom_deck_area(&self, closer: bool, window: &Window, cx: &mut Context<Self>) {
        if expand::free_to(window)
            && let Some(deck) = self.previewed_deck(cx)
        {
            deck.update(cx, |v, cx| expand::zoom_focused(v, closer, cx));
        } else {
            cx.propagate();
        }
    }

    /// While a section fills the window: a command on what is out of sight
    /// goes back first, then does what it does.
    pub(super) fn back_to_the_page_first(&self, el: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        macro_rules! first {
            ($el:expr, $($action:ty),* $(,)?) => {
                $el$(.capture_action(cx.listener(|this, _: &$action, _, cx| {
                    this.leave_expanded(cx);
                })))*
            };
        }
        first!(
            el,
            ToggleLeftDock,
            ToggleRightDock,
            FocusProjectPanel,
            FocusAgent,
            FocusSearch,
            ShowFlaggedCards,
            ToggleCardSidebar,
            ToggleCardView,
            ActivateNextTab,
            ActivatePreviousTab,
            CloseActiveTab,
            CloseOtherTabs,
            CloseTabsToTheLeft,
            CloseTabsToTheRight,
            CloseCleanTabs,
            CloseAllTabs,
            CloseAllTabsAndPanes,
            ReopenClosedTab,
            TogglePinTab,
            ToggleReadOnlyTab,
            SplitLeft,
            SplitRight,
            SplitUp,
            SplitDown,
            ClosePane,
            ActivatePaneLeft,
            ActivatePaneRight,
            ActivatePaneUp,
            ActivatePaneDown,
            MoveTabToNextPane,
            FlagForReview,
            DrawSeven,
            RenameDeck,
            RenameCollection,
        )
    }

    /// Escape where the keys are the workspace's own, no part of it's.
    pub(in crate::workspace) fn escape_expanded(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if event.keystroke.key != "escape" || event.keystroke.modifiers.modified() {
            return false;
        }
        if !self.focus_handle.is_focused(window) {
            return false;
        }
        match self.expanded_deck(cx) {
            Some(deck) => deck.update(cx, |deck, cx| expand::escape(deck, window, cx)),
            None => false,
        }
    }
}
