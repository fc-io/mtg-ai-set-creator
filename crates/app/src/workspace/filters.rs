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

/// The originating view and its latest request. A replacement also expires on a native edit.
pub(crate) type FilterTicket = (Entity<FilterState>, u64);

impl Workspace {
    fn ai_target(&mut self, cx: &mut Context<Self>) -> Option<Entity<FilterState>> {
        match self.kind() {
            WorkspaceKind::Set => Some(self.filters.clone()),
            WorkspaceKind::Constructed => {
                let folder = self.active_collection(cx)?;
                self.collection_filters(&folder, cx)
            }
            WorkspaceKind::Limited => None,
        }
    }

    pub(crate) fn begin_filter(
        &mut self,
        message: &str,
        cx: &mut Context<Self>,
    ) -> Option<(crate::agent::card_filter::Request, Option<FilterTicket>)> {
        let target = self.ai_target(cx);
        let previous = target.as_ref().and_then(|state| state.read(cx).ai.as_ref()).map(|ai| ai.query.as_str());
        let request = crate::agent::card_filter::Request::parse(message, previous)?;
        let ticket = target.map(|state| {
            let generation = state.update(cx, |s, _| s.begin_ai(request.replace));
            (state, generation)
        });
        Some((request, ticket))
    }

    pub(crate) fn show_filter(
        &mut self,
        ticket: Option<FilterTicket>,
        matches: crate::filters::cache::Matches,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((state, generation)) = ticket else { return false };
        if !matches.stale.is_empty()
            || state.read(cx).generation != generation
            || self.ai_target(cx).as_ref() != Some(&state)
        {
            return false;
        }
        if let Some(folder) = self.active_collection(cx) {
            let Some(collection) = self.collection(&folder) else { return false };
            let codes = &collection.format.sets;
            let Some(play) = &self.constructed else { return false };
            if codes.len() != matches.portions.len()
                || !matches.portions.iter().all(|p| {
                    p.source.code.as_ref().is_some_and(|code| {
                        codes.contains(code) && play.sets.get(code).is_some_and(|set| p.source.is(&set.path))
                    })
                })
            {
                return false;
            }
            self.open_format_cards(&folder, window, cx);
            if !matches!(self.active_item(), Some(TabItem::FormatCards(view)) if view.read(cx).filters == state) {
                return false;
            }
        } else {
            if !self.is_set_editor() || matches.portions.first().is_none_or(|p| !p.source.is(&self.root(cx))) {
                return false;
            }
            self.open_cards(crate::set_overview::CardsFocus::Filter, window, cx);
            if !matches!(self.active_item(), Some(TabItem::Cards(_))) {
                return false;
            }
        }
        let replace = matches.replace;
        state.update(cx, |s, cx| s.activate(matches, cx));
        if replace {
            self.reset_filter_search(&state, window, cx);
        }
        true
    }

    /// A set searches in the sidebar. Constructed searches in each overview of
    /// this collection; the library sidebar and other collections are independent.
    fn reset_filter_search(&self, state: &Entity<FilterState>, window: &mut Window, cx: &mut Context<Self>) {
        let inputs = if self.is_set_editor() {
            vec![self.filter.clone()]
        } else {
            self.all_items()
                .filter_map(|item| match item {
                    TabItem::FormatCards(view) if view.read(cx).filters == *state => view.read(cx).search.clone(),
                    _ => None,
                })
                .collect()
        };
        for input in inputs {
            if !input.read(cx).value().is_empty() {
                input.update(cx, |input, cx| input.set_value("", window, cx));
            }
        }
    }

    pub(crate) fn card_filters(&self) -> Entity<FilterState> {
        self.filters.clone()
    }

    /// Makes the set's filter state, read from its `session.toml`.
    pub(super) fn load_filters(&mut self, root: &Path, cx: &mut Context<Self>) {
        self.tree_filters_open = false;
        self.filters = cx.new(|cx| {
            let mut state = FilterState::load(root);
            state.follow_history(cx);
            state.agent = Some(self.agent.downgrade());
            state
        });
        // Made again with the new filter when next asked for.
        self.shown_cards = None;
        self.filters_subscription = Some(cx.observe(&self.filters, |this, _, cx| {
            this.sync_filter_facts(cx);
            this.refresh_batch_confirm(cx);
            cx.notify();
        }));
    }

    /// Gives the filter state what it offers and counts, from the tree's
    /// index of the set, and works out the cards the tree hides; for each
    /// change to the filter or the index.
    pub(super) fn sync_filter_facts(&mut self, cx: &mut Context<Self>) {
        let words = self.search.type_words();
        let hidden = self.filters.update(cx, |state, cx| {
            // A removed type must not leave a selected, invisible filter.
            let available = |key: &String| card::filter::reserved_type(key) || words.contains(key);
            if !state.filter().types.iter().all(available) {
                state.change(|filter| filter.types.retain(available), cx);
            }
            let mut hidden = self.search.hidden_cards(state.filter());
            if let Some(ai) = &state.ai {
                hidden.extend(
                    self.search.shown_cards(state.filter()).into_iter().filter(|path| !ai.paths.contains_key(path)),
                );
            }
            let total = self.search.cards().count();
            state.set_facts(words, (total - hidden.len(), total), cx);
            hidden
        });
        self.hidden_cards = hidden;
    }

    /// Passes the search box's words on to the card views.
    pub(super) fn search_changed(&mut self, cx: &mut Context<Self>) {
        let query = self.filter_query(cx);
        let words = query.as_ref().map(|query| query.card_words()).unwrap_or_default();
        let flagged = query.is_some_and(|query| query.scope == super::tree_filter::Scope::Flagged);
        self.filters.update(cx, |state, cx| state.set_search(words, flagged, cx));
        cx.notify();
    }

    /// Shows the Filters tab, opening it if it isn't open.
    /// In Constructed, the active tab's collection's.
    pub(super) fn open_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.kind() {
            WorkspaceKind::Set => {}
            WorkspaceKind::Constructed => return self.open_collection_filters(window, cx),
            WorkspaceKind::Limited => return,
        }
        if self.show_existing(|tab, _| matches!(tab, TabItem::Filters(_)), window, cx) {
            return;
        }
        let item = self.new_filters(cx);
        self.add_tab(item, window, cx);
    }

    pub(super) fn new_filters(&mut self, cx: &mut Context<Self>) -> TabItem {
        let root = self.root(cx);
        let state = self.filters.clone();
        TabItem::Filters(cx.new(|cx| FiltersView::new(&root, None, state, cx)))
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
    }

    /// Search Files, a set's and Constructed's.
    pub(super) fn search_action(&self, el: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        el.on_action(cx.listener(|this, _: &FocusSearch, w, cx| this.focus_search(w, cx)))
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
        let state = self.filters.read(cx);
        let mut groups = state.filter().active_groups();
        if state.ai.is_some() {
            groups.push("AI filter".into());
        }
        let active = !groups.is_empty();
        let tip: SharedString = if active {
            format!("Filters (click to edit)\n{}", groups.join("\n")).into()
        } else {
            "Filters: by color, rarity, type, mana value, rules text, lints, art and flags".into()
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
