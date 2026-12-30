//! The same list in the compact dropdown and the Filters tab. Only a visible
//! list watches for changes or asks the cache to check its source snapshots.
use super::{
    FilterState,
    cache::{Recent, Source},
    semantic,
};
use crate::{agent::card_filter::reuse::canonical, theme, zoom::pt};
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::popover::{Popover, PopoverState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::path::PathBuf;

/// Changes shared by windows, including edits in a collection's set editor.
pub(super) enum Changed {
    Searched,
    Pinned(String, bool),
    Edited(PathBuf),
}
impl Global for Changed {}

struct SourcesChanged;
impl EventEmitter<SourcesChanged> for FilterState {}

#[derive(Clone, PartialEq)]
pub(super) struct Scope {
    roots: Vec<(String, PathBuf)>,
    complete: bool,
}

impl FilterState {
    pub(crate) fn follow_saved(&mut self, cx: &mut Context<Self>) {
        cx.observe_global::<Changed>(|s, cx| {
            match cx.global::<Changed>() {
                Changed::Pinned(query, pinned)
                    if s.ai.as_ref().is_some_and(|active| canonical(&active.query) == canonical(query)) =>
                {
                    s.pinned = *pinned;
                    cx.notify();
                }
                Changed::Edited(path)
                    if *path != s.root
                        && !s
                            .collection
                            .as_ref()
                            .is_some_and(|scope| scope.roots.iter().any(|(_, root)| root == path)) =>
                {
                    return;
                }
                _ => {}
            }
            s.history_changed(cx);
        })
        .detach();
    }

    pub(crate) fn set_edited(&self, cx: &mut Context<Self>) {
        cx.set_global(Changed::Edited(self.root.clone()));
    }

    pub(crate) fn history_scope(&mut self, codes: &[String], sets: &card::play::Sets, cx: &mut Context<Self>) {
        let roots: Vec<_> =
            codes.iter().filter_map(|code| Some((code.clone(), sets.get(code)?.path.clone()))).collect();
        let scope = Scope { complete: roots.len() == codes.len(), roots };
        if self.collection.as_ref() != Some(&scope) {
            self.collection = Some(scope);
            self.history_changed(cx);
        }
    }

    pub(super) fn history_changed(&self, cx: &mut Context<Self>) {
        cx.emit(SourcesChanged);
    }
}

#[derive(Default)]
struct Rows {
    entries: Vec<Recent>,
    loading: Option<Task<()>>,
}

impl Rows {
    fn new(state: Entity<FilterState>, cx: &mut Context<Self>) -> Self {
        cx.subscribe(&state, |rows, state, _: &SourcesChanged, cx| rows.load(&state, cx)).detach();
        let mut rows = Self::default();
        rows.load(&state, cx);
        rows
    }

    fn load(&mut self, state: &Entity<FilterState>, cx: &mut Context<Self>) {
        let s = state.read(cx);
        let (store, root, collection) = (s.store.clone(), s.root.clone(), s.collection.clone());
        let task = cx.background_spawn(async move {
            let (sources, complete) = match collection {
                None => (vec![Source::new(&root, None)], true),
                Some(scope) => (
                    scope.roots.into_iter().map(|(code, path)| Source::new(&path, Some(code))).collect(),
                    scope.complete,
                ),
            };
            let mut rows = store.history(&sources);
            if !complete {
                for row in &mut rows {
                    row.count = None;
                }
            }
            rows
        });
        // Replacing the task cancels delivery of an earlier scope's counts.
        // Don't leave any old counts on screen while the check is pending.
        self.loading = Some(cx.spawn(async move |this, cx| {
            let entries = task.await;
            this.update(cx, |rows, cx| {
                rows.entries = entries;
                rows.loading = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }
}

pub(crate) fn recent_filters(state: &Entity<FilterState>, compact: bool) -> impl IntoElement {
    let state = state.clone();
    let button = Button::new("recent-filters-trigger")
        .when(compact, |b| b.icon(gpui_kit::assets::IconName::Clock))
        .when(!compact, |b| b.label("Recent filters").dropdown_caret(true))
        .outline()
        .xsmall()
        .tooltip("Recent filters")
        .debug_selector(|| "recent-filters".into());
    Popover::new("recent-filters-menu").trigger(button).p_1().content(move |_, window, cx| {
        let width = crate::zoom::scaled(px(328.), cx).min(window.viewport_size().width - px(32.));
        div().w(width).child(List { state: state.clone(), menu: Some(cx.weak_entity()) })
    })
}

#[derive(IntoElement)]
pub(super) struct List {
    pub state: Entity<FilterState>,
    pub menu: Option<WeakEntity<PopoverState>>,
}

impl List {
    fn row(&self, ix: usize, entry: &Recent, checking: bool, cx: &App) -> Div {
        let c = theme::colors(cx);
        let status = match (checking, entry.count) {
            (true, _) => "Checking…".into(),
            (_, Some(n)) => format!("Ready · {}", crate::ui::count(n, "match", "matches")),
            (_, None) => "Needs refresh".into(),
        };
        let query = entry.query.clone();
        let tip = format!("Replace filters with: {query}");
        let state = self.state.clone();
        let menu = self.menu.clone();
        let pick = div()
            .id(("ai-apply", ix))
            .debug_selector(move || format!("recent-filter-pick-{ix}"))
            .flex_1()
            .min_w_0()
            .cursor_pointer()
            .px_2()
            .py_1()
            .rounded(pt(4.))
            .hover(move |el| el.bg(c.ghost_element_hover))
            .child(div().truncate().text_color(c.text).text_size(theme::TEXT_UI_SIZE).child(query.clone()))
            .child(
                div()
                    .truncate()
                    .when(self.menu.is_some() && !checking && entry.count.is_none(), |el| el.text_color(c.error))
                    .debug_selector({
                        let status = status.clone();
                        move || format!("recent-filter-{ix}-{status}")
                    })
                    .child(status),
            )
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .on_click(move |_, window, cx| {
                if semantic::ask(&state, format!("/recent-filter {query}"), window, cx)
                    && let Some(menu) = menu.as_ref().and_then(WeakEntity::upgrade)
                {
                    menu.update(cx, |menu, cx| menu.dismiss(window, cx));
                }
            });
        let state = self.state.clone();
        let (query, pinned) = (entry.query.clone(), entry.pinned);
        let pin = Button::new(("ai-remove", ix))
            .debug_selector(move || format!("recent-filter-{}-{ix}", if pinned { "unpin" } else { "pin" }))
            .label(if pinned { "Unpin" } else { "Pin" })
            .ghost()
            .xsmall()
            .on_click(move |_, _, cx| state.update(cx, |s, cx| s.keep(&query, !pinned, cx)));
        div().flex().items_center().gap_1().child(pick).child(pin)
    }
}

impl RenderOnce for List {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = ("recent-filter-list", self.state.entity_id());
        let rows = window.use_keyed_state(key, cx, |_, cx| Rows::new(self.state.clone(), cx));
        let rows = rows.read(cx);
        let c = theme::colors(cx);
        let checking = rows.loading.is_some();
        let height = crate::zoom::scaled(px(if self.menu.is_some() { 340. } else { 212. }), cx);
        let mut list = div()
            .id("recent-filter-scroll")
            .debug_selector(|| "recent-filter-list".into())
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(c.text_muted)
            .max_h(height.min(window.viewport_size().height * 0.6))
            .overflow_y_scroll()
            .when(self.menu.is_none(), |el| el.rounded(pt(6.)).border_1().border_color(c.border_variant).p_1());
        if self.menu.is_some()
            && let Some(message) = &self.state.read(cx).notice
        {
            list = list.child(div().px_2().py_1().child(message.clone()));
        }
        if rows.entries.is_empty() {
            let message = if checking {
                "Checking recent filters…"
            } else {
                "No recent filters yet. Ask the agent to filter cards."
            };
            list = list.child(div().px_2().py_1().child(message));
        }
        let mut group = None;
        for (ix, entry) in rows.entries.iter().enumerate() {
            if group != Some(entry.pinned) {
                group = Some(entry.pinned);
                list = list.child(div().px_2().py_1().font_weight(FontWeight::SEMIBOLD).child(if entry.pinned {
                    "Pinned"
                } else {
                    "Recent filters"
                }));
            }
            list = list.child(self.row(ix, entry, checking, cx));
        }
        list
    }
}

/// Test processes have no local index. Seed an isolated one through the real
/// stub search so that picking an entry also exercises loading after restart.
#[cfg(test)]
impl FilterState {
    pub(crate) fn seed_history(&mut self, folder: &std::path::Path, context: &crate::agent::AgentContext, query: &str) {
        use crate::agent::{
            card_filter::Request,
            models::{Choice, Engine},
        };
        self.store = super::cache::Store(Some(folder.to_owned()));
        futures::executor::block_on(self.store.search(
            context,
            Request::parse(&format!("/filter {query}"), None).unwrap(),
            &Choice::new(Engine::Stub, ""),
            futures::channel::mpsc::unbounded().0,
        ))
        .unwrap()
        .unwrap();
    }
}
