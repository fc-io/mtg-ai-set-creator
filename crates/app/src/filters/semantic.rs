//! The AI chip is separate from ordinary criteria. It never writes a
//! result list into the project's session file or changes the cards.
use super::{
    FilterState,
    cache::{Matches, Store},
};
use crate::{theme, zoom::pt};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::*;
use std::sync::Arc;

struct SavedChanged;
impl Global for SavedChanged {}

impl FilterState {
    /// A filter saved in one window is immediately available in the others.
    pub(crate) fn follow_saved(&mut self, cx: &mut Context<Self>) {
        cx.observe_global::<SavedChanged>(|s, cx| {
            s.saved = Store::local().saved();
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn collection_sources(&mut self, codes: &[String], sets: &card::play::Sets, cx: &mut Context<Self>) {
        let Some(ai) = &mut self.ai else { return };
        let removed = ai
            .portions
            .iter()
            .filter(|part| {
                part.source.code.as_ref().is_none_or(|code| {
                    !codes.contains(code) || sets.get(code).is_none_or(|set| !part.source.is(&set.path))
                })
            })
            .map(|part| part.source.root().to_path_buf())
            .collect::<Vec<_>>();
        let missing: Vec<_> = codes
            .iter()
            .filter(|code| {
                !ai.portions.iter().any(|part| {
                    part.source.code.as_ref() == Some(code) && !removed.iter().any(|root| root == part.source.root())
                })
            })
            .cloned()
            .collect();
        if !removed.is_empty() || missing != ai.stale {
            let ai = Arc::make_mut(ai);
            ai.invalidate(&removed);
            ai.stale = missing;
            cx.notify();
        }
    }

    pub(crate) fn begin_ai(&mut self, replace: bool) -> u64 {
        self.generation += 1;
        self.replacing = replace;
        self.generation
    }

    pub(super) fn cancel_replacement(&mut self) {
        if self.replacing {
            self.generation += 1;
            self.replacing = false;
        }
    }

    pub(crate) fn activate(&mut self, found: Matches, cx: &mut Context<Self>) {
        self.replacing = false;
        if found.replace {
            self.change(card::filter::CardFilter::clear, cx);
            self.set_search(String::new(), false, cx);
        }
        self.checking = None;
        self.ai = Some(Arc::new(found));
        self.notice = None;
        self.saved = Store::local().saved();
        cx.notify();
    }

    pub(crate) fn clear_ai(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        self.replacing = false;
        self.checking = None;
        self.notice = None;
        if self.ai.take().is_some() {
            cx.notify();
        }
    }

    pub(crate) fn validate(&mut self, cx: &mut Context<Self>) {
        let Some(ai) = self.ai.clone() else { return };
        let check = ai.clone();
        let task = cx.background_spawn(async move { check.invalid() });
        self.checking = Some(cx.spawn(async move |this, cx| {
            let invalid = task.await;
            if !invalid.is_empty() {
                this.update(cx, |s, cx| {
                    if let Some(active) = s.ai.as_mut().filter(|current| Arc::ptr_eq(current, &ai)) {
                        Arc::make_mut(active).invalidate(&invalid);
                        cx.notify();
                    }
                })
                .ok();
            }
        }));
    }

    fn keep(&mut self, query: &str, keep: bool, cx: &mut Context<Self>) {
        let store = Store::local();
        self.notice = store.save(query, keep).err().map(|e| format!("Couldn't save filter: {e}"));
        cx.set_global(SavedChanged);
        cx.notify();
    }

    fn ask(&mut self, query: &str, refresh: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(agent) = self.agent.as_ref().and_then(WeakEntity::upgrade) else { return };
        if agent.read(cx).is_busy() {
            self.notice = Some("Wait for the current agent request to finish.".into());
            cx.notify();
            return;
        }
        let command = if refresh { "/refresh-filter" } else { "/filter" };
        // AI prompt: card-filter
        agent.update(cx, |agent, cx| agent.ask(&format!("{command} {query}"), window, cx));
    }
}

fn action(
    id: (&'static str, usize),
    label: String,
    cx: &App,
    run: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let c = theme::colors(cx);
    div()
        .id(id)
        .px_1p5()
        .py_0p5()
        .rounded(pt(4.))
        .cursor_pointer()
        .text_color(c.text_accent)
        .text_size(theme::TEXT_UI_SM_SIZE)
        .hover(move |s| s.bg(c.ghost_element_hover))
        .on_click(move |_, window, cx| run(window, cx))
        .child(label)
}

pub(crate) fn search_bar(
    id: &'static str,
    state: &Entity<FilterState>,
    side: Pixels,
    narrow: bool,
    cx: &App,
) -> Option<Div> {
    let s = state.read(cx);
    let ai = s.ai.as_ref()?;
    let c = theme::colors(cx);
    let mut row = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_1()
        .px(side)
        .pb_1p5()
        .text_size(theme::TEXT_UI_SM_SIZE)
        .text_color(c.text_muted);
    let shared = state.clone();
    let label = ai.query.clone();
    let tip = format!("Remove filter: {label}");
    let chip = action(
        (id, 780),
        format!("{}  ×", label.chars().take(if narrow { 22 } else { 48 }).collect::<String>()),
        cx,
        move |_, cx| {
            shared.update(cx, |s, cx| s.clear_ai(cx));
        },
    )
    .bg(c.ghost_element_hover)
    .debug_selector(|| "ai-filter-chip".into())
    .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx));
    row = row.child(chip);
    if !narrow {
        let saved = s.saved.contains(&label);
        let shared = state.clone();
        row = row.child(
            action((id, 781), if saved { "Unsave" } else { "Save" }.into(), cx, move |_, cx| {
                shared.update(cx, |s, cx| s.keep(&label, !saved, cx));
            })
            .debug_selector(|| "ai-filter-save".into()),
        );
        let shared = state.clone();
        let label = ai.query.clone();
        let stale = !ai.stale.is_empty();
        row = row.child(action((id, 782), "Refresh".into(), cx, move |w, cx| {
            shared.update(cx, |s, cx| s.ask(&label, !stale, w, cx));
        }));
    }
    if id == "set-filter" {
        row = row.child("Goals still count the whole set.");
    }
    if !ai.stale.is_empty() {
        row = row.child(format!("Needs refresh: {}", ai.stale.join(", ")));
    }
    if let Some(notice) = &s.notice {
        row = row.child(notice.clone());
    }
    Some(row)
}

pub(super) fn section(state: &Entity<FilterState>, cx: &App) -> Div {
    let s = state.read(cx);
    let c = theme::colors(cx);
    let mut panel = div()
        .flex()
        .flex_col()
        .gap_1()
        .pb_3()
        .text_size(theme::TEXT_UI_SM_SIZE)
        .text_color(c.text_muted)
        .child(div().text_color(c.text).font_weight(FontWeight::SEMIBOLD).child("AI filters"))
        .child("Ask the agent “Show all burn spells” or use /filter followed by a description.");
    panel = panel.children(search_bar("saved-ai", state, px(0.), false, cx));
    if s.ai.is_none()
        && let Some(message) = &s.notice
    {
        panel = panel.child(message.clone());
    }
    for (ix, q) in s.saved.iter().enumerate() {
        if s.ai.as_ref().is_some_and(|active| &active.query == q) {
            continue;
        }
        let (shared, query) = (state.clone(), q.clone());
        let apply = action(("ai-apply", ix), q.clone(), cx, move |w, cx| {
            shared.update(cx, |s, cx| s.ask(&query, false, w, cx))
        });
        let (shared, query) = (state.clone(), q.clone());
        let remove = action(("ai-remove", ix), "Unsave".into(), cx, move |_, cx| {
            shared.update(cx, |s, cx| s.keep(&query, false, cx))
        });
        panel = panel.child(div().flex().flex_wrap().items_center().gap_2().child(apply).child(remove));
    }
    if let Some(ai) = &s.ai {
        let mut hits = ai.paths.values().collect::<Vec<_>>();
        hits.sort_by_key(|h| &h.name);
        panel = panel.child(format!("{} matches before other filters", hits.len()));
        if !hits.is_empty() {
            panel = panel.child(
                div()
                    .id("ai-explanations")
                    .max_h(pt(150.))
                    .overflow_y_scroll()
                    .children(hits.into_iter().map(|hit| div().child(format!("{} · {}", hit.name, hit.why)))),
            );
        }
    }
    panel
}
