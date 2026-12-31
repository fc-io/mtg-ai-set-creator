//! The same list in the compact dropdown and the Filters tab. Only a visible
//! list watches for changes or asks the cache to check its source snapshots.
use super::{
    FilterState,
    cache::{Recent, Source, Status},
    semantic,
};
use crate::{theme, zoom::pt};
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::Button;
use gpui_kit::component::popover::{Popover, PopoverState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::path::PathBuf;

/// Changes shared by windows, including edits in a collection's set editor.
pub(super) enum Changed {
    Searched,
    Edited(PathBuf),
}
impl Global for Changed {}

struct SourcesChanged;
impl EventEmitter<SourcesChanged> for FilterState {}

#[derive(Clone, PartialEq)]
pub(super) struct Scope {
    roots: Vec<(String, PathBuf)>,
    pub(super) missing: Vec<String>,
}

impl FilterState {
    pub(crate) fn follow_history(&mut self, cx: &mut Context<Self>) {
        cx.observe_global::<Changed>(|s, cx| {
            if let Changed::Edited(path) = cx.global::<Changed>() {
                if *path != s.root
                    && !s.collection.as_ref().is_some_and(|scope| scope.roots.iter().any(|(_, root)| root == path))
                {
                    return;
                }
                s.validate(cx);
            } else {
                s.history_changed(cx);
            }
        })
        .detach();
    }

    pub(crate) fn set_edited(&self, cx: &mut Context<Self>) {
        cx.set_global(Changed::Edited(self.root.clone()));
    }

    pub(super) fn missing_sets(&self) -> Option<&[String]> {
        self.collection.as_ref().map(|scope| scope.missing.as_slice()).filter(|codes| !codes.is_empty())
    }

    pub(crate) fn history_scope(&mut self, codes: &[String], sets: &card::play::Sets, cx: &mut Context<Self>) {
        let roots: Vec<_> =
            codes.iter().filter_map(|code| Some((code.clone(), sets.get(code)?.path.clone()))).collect();
        let missing = codes.iter().filter(|code| sets.get(code).is_none()).cloned().collect();
        let scope = Scope { missing, roots };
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
                    scope.missing.is_empty(),
                ),
            };
            let mut rows = store.history(&sources);
            if !complete {
                for row in &mut rows {
                    row.status = Status::Unavailable;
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

const RECENT_LABEL: &str = "Recent AI filters";

pub(crate) fn recent_filters(state: &Entity<FilterState>, compact: bool) -> impl IntoElement {
    let state = state.clone();
    let button = Button::new("recent-filters-trigger")
        .when(compact, |b| b.icon(gpui_kit::assets::IconName::Clock))
        .when(!compact, |b| b.label(RECENT_LABEL).dropdown_caret(true))
        .outline()
        .xsmall()
        .tooltip(RECENT_LABEL)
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
        let (status, reason) = match (checking, entry.status) {
            (true, _) => ("Checking…".into(), None),
            (_, Status::Ready(n)) => (format!("Ready · {}", crate::ui::count(n, "match", "matches")), None),
            (_, stale) => {
                let why = match stale {
                    Status::Changed => "Set contents changed",
                    Status::Unchecked if self.state.read(cx).collection.is_some() => "Not checked in all sets",
                    Status::Unchecked => "Not checked in this set",
                    Status::Unavailable if self.state.read(cx).missing_sets().is_some() => "Relink missing sets first",
                    Status::Unavailable => "Check the set files",
                    Status::Ready(_) => unreachable!(),
                };
                ("Needs refresh".into(), Some(why))
            }
        };
        let query = entry.query.clone();
        let tip = match reason {
            Some(why) => format!("{query} · {why}"),
            None => format!("Replace filters with: {query}"),
        };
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
                    .flex()
                    .flex_wrap()
                    .gap_1()
                    .child(
                        div()
                            .when(self.menu.is_some() && reason.is_some(), |el| el.text_color(c.error))
                            .debug_selector({
                                let status = status.clone();
                                move || format!("recent-filter-{ix}-{status}")
                            })
                            .child(status),
                    )
                    .children(reason.map(|why| div().child(format!("· {why}")))),
            )
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .on_click(move |_, window, cx| {
                if semantic::ask(&state, format!("/recent-filter {query}"), window, cx)
                    && let Some(menu) = menu.as_ref().and_then(WeakEntity::upgrade)
                {
                    menu.update(cx, |menu, cx| menu.dismiss(window, cx));
                }
            });
        div().flex().child(pick)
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
                "Checking recent AI filters…"
            } else {
                "No recent AI filters yet. Ask the agent to filter cards."
            };
            list = list.child(div().px_2().py_1().child(message));
        }
        if self.menu.is_none() {
            list = list.child(div().px_2().py_1().font_weight(FontWeight::SEMIBOLD).child(RECENT_LABEL));
        }
        for (ix, entry) in rows.entries.iter().enumerate() {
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
