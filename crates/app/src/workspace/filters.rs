//! The shared card filter in the workspace ([`crate::filters`]): one
//! [`FilterState`] per set, the search box feeding it its words, the
//! Filters tab, and the funnel button in the search box that opens it,
//! tinted with a count while any filter is on.

use gpui_kit::assets::IconName;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;

use super::*;
use crate::filters::{FilterState, FiltersView};
use crate::theme;

actions!(workspace, [OpenFilters, ClearFilters, FocusSearch]);

impl Workspace {
    /// Makes the set's filter state, read from its `session.toml`.
    pub(super) fn load_filters(&mut self, root: &Path, cx: &mut Context<Self>) {
        self.filters = cx.new(|_| FilterState::load(root));
        self.filters_subscription = Some(cx.observe(&self.filters, |this, _, cx| {
            this.sync_filter_facts(cx);
            cx.notify();
        }));
        self.sync_filter_facts(cx);
    }

    /// Gives the filter state what it offers and counts, from the tree's
    /// index of the set.
    pub(super) fn sync_filter_facts(&mut self, cx: &mut Context<Self>) {
        let words = card::filter::type_words(self.search.cards());
        let counts = self.search.card_counts(self.filters.read(cx).filter());
        self.filters.update(cx, |state, cx| state.set_facts(words, counts, cx));
    }

    /// Passes the search box's words on to the card views.
    pub(super) fn search_changed(&mut self, cx: &mut Context<Self>) {
        let words = self.filter_query(cx).map(|query| query.card_words()).unwrap_or_default();
        self.filters.update(cx, |state, cx| state.set_search(words, cx));
        cx.notify();
    }

    /// Shows the Filters tab, opening it if it isn't open.
    pub(super) fn open_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ix) = self.tabs.iter().position(|tab| matches!(tab, TabItem::Filters(_))) {
            self.activate(ix, window, cx);
            return;
        }
        let root = self.root(cx);
        let state = self.filters.clone();
        let view = cx.new(|cx| FiltersView::new(&root, state, cx));
        let at = if self.tabs.is_empty() { 0 } else { self.active + 1 };
        self.tabs.insert(at, TabItem::Filters(view));
        self.activate(at, window, cx);
    }

    /// Clears the card filter and the search.
    pub(super) fn clear_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.filters.update(cx, |state, cx| state.clear(cx));
        self.filter.update(cx, |input, cx| input.set_value("", window, cx));
        self.search_changed(cx);
    }

    /// Puts the cursor in the search box, showing the project panel.
    pub(super) fn focus_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.left_open = true;
        self.filter.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    pub(super) fn filter_actions(&self, el: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        el.on_action(cx.listener(|this, _: &OpenFilters, w, cx| this.open_filters(w, cx)))
            .on_action(cx.listener(|this, _: &ClearFilters, w, cx| this.clear_filters(w, cx)))
            .on_action(cx.listener(|this, _: &FocusSearch, w, cx| this.focus_search(w, cx)))
    }

    /// The search box's magnifying glass.
    pub(super) fn search_icon(&self, cx: &App) -> impl IntoElement {
        let colors = theme::colors(cx);
        svg().path(IconName::Search.path()).flex_none().size(px(13.)).text_color(colors.icon_muted)
    }

    /// The funnel at the search box's end: opens the Filters tab; tinted,
    /// with the number of parts that filter, while any does.
    pub(super) fn filter_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let groups = self.filters.read(cx).filter().active_groups();
        let active = !groups.is_empty();
        let tip: SharedString = if active {
            format!("Filters (click to edit)\n{}", groups.join("\n")).into()
        } else {
            "Filters: by colour, rarity, type, mana value, lints and art".into()
        };
        let accent = colors.text_accent;
        div()
            .id("search-filter-button")
            .relative()
            .flex_none()
            .size(px(20.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(4.))
            .cursor_pointer()
            .when(active, |el| el.bg(Hsla { a: 0.22, ..accent }).border_1().border_color(Hsla { a: 0.55, ..accent }))
            .when(!active, |el| el.hover(|el| el.bg(colors.ghost_element_hover)))
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, window, cx| {
                cx.stop_propagation();
                this.open_filters(window, cx)
            }))
            .child(svg().path(IconName::Funnel.path()).size(px(12.)).text_color(if active {
                accent
            } else {
                colors.icon_muted
            }))
            .when(active, |el| {
                el.child(
                    div()
                        .absolute()
                        .top(px(-5.))
                        .right(px(-5.))
                        .min_w(px(13.))
                        .h(px(13.))
                        .px(px(2.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(accent)
                        .text_size(px(9.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(colors.panel_background)
                        .child(groups.len().to_string()),
                )
            })
    }
}
