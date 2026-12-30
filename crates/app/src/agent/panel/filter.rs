//! A search's side of the agent stream. The run owns this task just as it
//! owns the search: Stop drops both, including any outstanding approval.

use std::path::PathBuf;
use std::rc::Rc;

use futures::{
    StreamExt as _,
    channel::{mpsc, oneshot},
};
use gpui_kit::*;

use super::AgentPanel;
use crate::agent::AgentContext;
use crate::filters::{FilterState, cache::Event};
use crate::settings::{self, Key};
use crate::theme;

/// In Constructed, a collection can change without clearing its old filter.
fn collection(context: &AgentContext) -> Option<(String, Vec<(String, PathBuf)>)> {
    let play = context.play.as_ref()?;
    let folder = play.collection.as_ref()?;
    let codes = &play.collection_in(folder)?.format.sets;
    Some((folder.clone(), play.sets.roots_of(codes)))
}

pub(super) fn listen(
    id: &str,
    context: &AgentContext,
    ticket: Option<&(Entity<FilterState>, u64)>,
    window: &Window,
    cx: &Context<AgentPanel>,
) -> (mpsc::UnboundedSender<Event>, Task<()>) {
    let id = id.to_owned();
    let submitted = std::time::Instant::now();
    let target = ticket.map(|(state, generation)| (state.clone(), *generation, state.read(cx).with_search()));
    let sources = collection(context);
    let (sender, mut events) = mpsc::unbounded();
    let task = cx.spawn_in(window, async move |this, cx| {
        // Check before asking and again before spending or changing the preference.
        let current = |cx: &mut AsyncWindowContext| {
            this.update_in(cx, |panel, _, cx| {
                let Some((state, generation, criteria)) = &target else { return false };
                let filter = state.read(cx);
                if !panel.is_running(&id)
                    || filter.last_navigation.is_some_and(|last| last > submitted)
                    || filter.generation != *generation
                    || filter.with_search() != *criteria
                {
                    return false;
                }
                panel
                    .workspace
                    .read_with(cx, |workspace, cx| match &sources {
                        Some(_) => collection(&workspace.agent_context_without_cards(cx)) == sources,
                        None => workspace.card_filters() == *state,
                    })
                    .unwrap_or(false)
            })
            .unwrap_or(false)
        };
        while let Some(event) = events.next().await {
            match event {
                Event::Check(reply) => {
                    let _ = reply.send(current(cx));
                }
                Event::Confirm { cards, messages, reply } => {
                    if reply.is_canceled() || !current(cx) {
                        let _ = reply.send(false);
                        continue;
                    }
                    if !settings::get_bool(Key::AskLargeFilters) {
                        let _ = reply.send(true);
                        continue;
                    }
                    let (approval, answer) = Approval::new(cards, messages);
                    let shown = this.update_in(cx, |panel, _, cx| {
                        let run = panel.chat_mut(&id)?.run.as_mut()?;
                        run.filter_approval = Some(approval);
                        if panel.chat.is(&id) {
                            panel.scroll_to_bottom();
                        }
                        panel.workspace.update(cx, |workspace, cx| workspace.reveal_agent(cx)).ok()?;
                        cx.notify();
                        Some(())
                    });
                    if !matches!(shown, Ok(Some(()))) {
                        let _ = reply.send(false);
                        break;
                    }
                    let decision = answer.await.unwrap_or(Decision::Cancel);
                    let allow = decision != Decision::Cancel && !reply.is_canceled() && current(cx);
                    if reply.send(allow).is_ok() && allow && decision == Decision::Always {
                        let _ = this.update_in(cx, |panel, _, cx| {
                            let message = panel.chat_mut(&id)?.messages.last_mut()?;
                            if let Err(note) = remember(cx) {
                                message.filter_notice = Some(format!("Allowed this search only. {note}"));
                                cx.notify();
                            }
                            Some(())
                        });
                    }
                }
                Event::Progress { completed, total } => {
                    let alive = this.update_in(cx, |panel, _, cx| {
                        let run = panel.chat_mut(&id).and_then(|chat| chat.run.as_mut())?;
                        let groups = if total == 1 { "group" } else { "groups" };
                        run.filter_progress =
                            Some(format!("Checking cards… {completed} of {total} {groups} completed"));
                        if panel.chat.is(&id) {
                            panel.scroll_to_bottom();
                            cx.notify();
                        }
                        Some(())
                    });
                    if !matches!(alive, Ok(Some(()))) {
                        break;
                    }
                }
            }
        }
    });
    (sender, task)
}

const TITLE: &str = "This search uses a lot of AI";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Decision {
    Cancel,
    Once,
    Always,
}

pub(super) struct Approval {
    detail: String,
    answer: oneshot::Sender<Decision>,
    // A click from an old frame must never answer a new run, even in the same chat.
    token: Rc<()>,
}

impl Approval {
    fn new(cards: usize, messages: usize) -> (Self, oneshot::Receiver<Decision>) {
        let (answer, receiver) = oneshot::channel();
        let detail = format!(
            "Checking {cards} cards will send {messages} messages to AI. This can take a while and use a significant part of your plan’s allowance."
        );
        (Self { detail, answer, token: Rc::new(()) }, receiver)
    }

    pub(super) fn render(&self, cx: &mut Context<AgentPanel>) -> Stateful<Div> {
        let colors = theme::colors(cx);
        let button = |id: &'static str, label: &'static str, decision: Decision| {
            let token = self.token.clone();
            div()
                .id(id)
                .debug_selector(move || id.into())
                .min_w_0()
                .max_w_full()
                .whitespace_normal()
                .px_2()
                .py_0p5()
                .rounded(px(4.))
                .border_1()
                .border_color(if decision == Decision::Once { colors.border_focused } else { colors.border })
                .text_color(colors.text)
                .cursor_pointer()
                .hover(|el| el.bg(colors.ghost_element_hover))
                .child(label)
                .test_support()
                .on_click(cx.listener(move |panel, _, _, cx| {
                    let Some(run) = panel.chat.run.as_mut() else { return };
                    if let Some(approval) = run.filter_approval.take_if(|a| Rc::ptr_eq(&a.token, &token)) {
                        let _ = approval.answer.send(decision);
                        cx.notify();
                    }
                }))
        };
        div()
            .id("agent-filter-approval")
            .debug_selector(|| "agent-filter-approval".into())
            .flex()
            .flex_col()
            .w_full()
            .min_w_0()
            .gap_1p5()
            .p_2()
            .rounded(px(6.))
            .bg(colors.element_background)
            .border_1()
            .border_color(colors.border_variant)
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(colors.text_muted)
            .whitespace_normal()
            .child(
                div()
                    .text_size(theme::TEXT_UI_SIZE)
                    .text_color(colors.text)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(TITLE),
            )
            .child(div().child(self.detail.clone()))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_1()
                    .child(button("agent-filter-cancel", "Cancel", Decision::Cancel))
                    .child(button("agent-filter-once", "Allow Once", Decision::Once))
                    .child(button("agent-filter-always", "Always Allow", Decision::Always)),
            )
    }
}

fn remember(cx: &mut App) -> Result<(), String> {
    let key = Key::AskLargeFilters;
    settings::set(key, Some("false")).map_err(|error| format!("Couldn't save your preference: {error}"))?;
    if settings::get_bool(key) {
        return Err("Your settings still require confirmation.".to_string());
    }
    settings::watch::changed(cx);
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use futures::channel::{mpsc, oneshot};
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};

    use super::{Approval, Decision, TITLE, listen};
    use crate::agent::panel::tests::{Gate, send, stored};
    use crate::agent::{AgentContext, panel::AgentPanel};
    use crate::filters::{FilterState, cache::Event};
    use crate::settings::{self, Key};

    fn draw(cx: &mut VisualTestContext) {
        cx.run_until_parked();
        cx.update(|window, cx| window.render_frame(cx));
        assert!(!cx.has_pending_prompt());
    }

    fn click(id: &'static str, cx: &mut VisualTestContext) {
        let at = cx.debug_bounds(id).unwrap_or_else(|| panic!("{id} isn't drawn")).center();
        cx.simulate_click(at, Modifiers::default());
        draw(cx);
    }

    // Feed events directly into a waiting run: no AI or writes to settings.
    fn stream(
        panel: &Entity<AgentPanel>,
        id: &str,
        ticket: Option<&(Entity<FilterState>, u64)>,
        cx: &mut VisualTestContext,
    ) -> mpsc::UnboundedSender<Event> {
        panel.update_in(cx, |panel, window, cx| {
            let (events, task) = listen(id, &AgentContext::default(), ticket, window, cx);
            panel.chat.run.as_mut().unwrap()._stream_task = Some(task);
            events
        })
    }

    fn ask(events: &mpsc::UnboundedSender<Event>, cx: &mut VisualTestContext) -> oneshot::Receiver<bool> {
        let (reply, result) = oneshot::channel();
        assert!(events.unbounded_send(Event::Confirm { cards: 150, messages: 5, reply }).is_ok());
        draw(cx);
        result
    }

    #[gpui_kit::test]
    fn a_search_asks_for_its_own_filter_and_stops_with_its_chat(cx: &mut TestAppContext) {
        let gate = Arc::new(Gate::default());
        let (workspace, panel, cx, dir) = crate::workspace::tests::workspace_and_agent(&["Bolt"], gate.clone(), cx);
        let id = send(&panel, "waiting", cx);
        let (_, ticket) = workspace.update(cx, |ws, cx| ws.begin_filter("/filter creatures", cx)).unwrap();
        let events = stream(&panel, &id, ticket.as_ref(), cx);
        // A saved filter or Refresh can start while the agent is hidden.
        cx.dispatch_action(crate::workspace::ToggleRightDock);
        draw(cx);
        assert!(cx.debug_bounds("agent-panel").is_none());
        let enabled = settings::get_bool(Key::AskLargeFilters);
        let mut result = ask(&events, cx);
        if enabled {
            assert!(cx.debug_bounds("agent-filter-approval").is_some());
            assert_eq!(TITLE, "This search uses a lot of AI");
            panel.update_in(cx, |panel, window, cx| {
                let detail = &panel.chat.run.as_ref().unwrap().filter_approval.as_ref().unwrap().detail;
                assert!(detail.contains("150 cards") && detail.contains("5 messages to AI"));
                panel.save_chat();
                panel.focus(window, cx);
            });
            assert_eq!(stored(dir.path(), &id), ["waiting"]);
            assert_eq!(result.try_recv(), Ok(None));
            cx.simulate_keystrokes("enter");
            draw(cx);
            assert_eq!(result.try_recv(), Ok(None));
            click("agent-filter-cancel", cx);
            assert_eq!(result.try_recv(), Ok(Some(false)));
            assert!(cx.debug_bounds("agent-filter-approval").is_none());
            result = ask(&events, cx);
            click("agent-filter-once", cx);
        }
        assert_eq!(result.try_recv(), Ok(Some(true)));
        assert!(events.unbounded_send(Event::Progress { completed: 2, total: 5 }).is_ok());
        draw(cx);
        panel.read_with(cx, |panel, _| {
            let status = panel.pending_status(panel.chat.run.as_ref().unwrap(), "Thinking");
            assert!(status.starts_with("Checking cards… 2 of 5 groups completed"), "{status}");
        });

        // A late approval for a cleared filter must not start any work.
        let mut pending = enabled.then(|| ask(&events, cx));
        ticket.unwrap().0.update(cx, |state, cx| state.clear(cx));
        if let Some(result) = &mut pending {
            click("agent-filter-once", cx);
            assert_eq!(result.try_recv(), Ok(Some(false)));
        }
        assert_eq!(ask(&events, cx).try_recv(), Ok(Some(false)));
        assert!(cx.debug_bounds("agent-filter-approval").is_none());
        panel.update(cx, |panel, cx| panel.stop(cx));
        draw(cx);
        assert!(events.is_closed() && !gate.waits("waiting"));
    }

    #[gpui_kit::test]
    fn switching_chats_keeps_approval_with_its_run_and_stop_drops_it(cx: &mut TestAppContext) {
        let gate = Arc::new(Gate::default());
        let (workspace, panel, cx, _dir) = crate::workspace::tests::workspace_and_agent(&["Bolt"], gate.clone(), cx);
        let id = send(&panel, "waiting", cx);
        let missing = stream(&panel, &id, None, cx);
        assert_eq!(ask(&missing, cx).try_recv(), Ok(Some(false)));
        assert!(cx.debug_bounds("agent-filter-approval").is_none());
        if !settings::get_bool(Key::AskLargeFilters) {
            return;
        }
        let (_, ticket) = workspace.update(cx, |ws, cx| ws.begin_filter("/filter creatures", cx)).unwrap();
        let events = stream(&panel, &id, ticket.as_ref(), cx);
        let mut result = ask(&events, cx);
        assert!(cx.debug_bounds("agent-filter-approval").is_some());
        panel.update(cx, |panel, cx| panel.new_chat(cx));
        draw(cx);
        assert!(cx.debug_bounds("agent-filter-approval").is_none());
        assert_eq!(result.try_recv(), Ok(None));
        assert!(cx.debug_bounds("agent-chats-approval").is_some());
        panel.update(cx, |panel, cx| panel.open_chat(&id, cx));
        draw(cx);
        assert!(cx.debug_bounds("agent-filter-approval").is_some());
        cx.update(|window, cx| window.click("agent-stop", cx));
        draw(cx);
        assert!(result.try_recv().is_err());
        assert!(events.is_closed() && !gate.waits("waiting"));
        assert!(cx.debug_bounds("agent-filter-approval").is_none());
    }

    #[gpui_kit::test]
    fn even_the_narrowest_panel_fits_all_choices_and_always_requires_a_click(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let gate = Arc::new(Gate::default());
        let (panel, cx) = crate::agent::panel::tests::panel(&gate, dir.path(), cx);
        let width = px(crate::workspace::resize::MIN_WIDTH);
        cx.simulate_resize(size(width, px(700.)));
        send(&panel, "waiting", cx);
        // Capture the real button's decision before it reaches the preference writer.
        let (approval, mut answer) = Approval::new(150, 5);
        panel.update(cx, |panel, cx| {
            panel.chat.run.as_mut().unwrap().filter_approval = Some(approval);
            panel.scroll_to_bottom();
            cx.notify();
        });
        draw(cx);
        let card = cx.debug_bounds("agent-filter-approval").unwrap();
        assert!(card.left() >= px(0.) && card.right() <= width, "{card:?}");
        for id in ["agent-filter-cancel", "agent-filter-once", "agent-filter-always"] {
            let bounds = cx.debug_bounds(id).unwrap_or_else(|| panic!("{id} isn't drawn"));
            assert!(bounds.left() >= card.left() && bounds.right() <= card.right(), "{id}: {bounds:?} in {card:?}");
            assert!(bounds.top() >= px(0.) && bounds.bottom() <= card.bottom(), "{id}: {bounds:?} in {card:?}");
        }
        for id in ["agent-stop", "agent-send"] {
            let bounds = cx.debug_bounds(id).unwrap_or_else(|| panic!("{id} isn't drawn"));
            assert!(bounds.left() >= px(0.) && bounds.right() <= width, "{id}: {bounds:?}");
        }
        assert_eq!(answer.try_recv(), Ok(None));
        click("agent-filter-always", cx);
        assert_eq!(answer.try_recv(), Ok(Some(Decision::Always)));
    }
}
