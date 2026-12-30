//! A search's side of the agent stream. The run owns this task just as it
//! owns the search: Stop drops both, including any outstanding approval.

use std::path::PathBuf;

use futures::{StreamExt as _, channel::mpsc};
use gpui_kit::{AsyncWindowContext, Context, Entity, PromptLevel, Task, Window};

use super::AgentPanel;
use crate::agent::AgentContext;
use crate::filters::{FilterState, cache::Event};
use crate::settings::{self, Key};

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
    let target = ticket.map(|(state, generation)| (state.clone(), *generation, state.read(cx).with_search()));
    let sources = collection(context);
    let (sender, mut events) = mpsc::unbounded();
    let task = cx.spawn_in(window, async move |this, cx| {
        // Check before asking and again before spending or changing the preference.
        let current = |cx: &mut AsyncWindowContext| {
            this.update_in(cx, |panel, _, cx| {
                let Some((state, generation, criteria)) = &target else { return false };
                let filter = state.read(cx);
                if !panel.is_running(&id) || filter.generation != *generation || filter.with_search() != *criteria {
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
                Event::Confirm { cards, messages, reply } => {
                    if reply.is_canceled() || !current(cx) {
                        let _ = reply.send(false);
                        continue;
                    }
                    if !settings::get_bool(Key::AskLargeFilters) {
                        let _ = reply.send(true);
                        continue;
                    }
                    let answer = confirm(cards, messages, cx).await;
                    let allow = matches!(answer, Some(1 | 2)) && !reply.is_canceled() && current(cx);
                    if allow && answer == Some(2) {
                        remember(cx);
                    }
                    let _ = reply.send(allow);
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

async fn confirm(cards: usize, messages: usize, cx: &mut AsyncWindowContext) -> Option<usize> {
    let detail = format!(
        "Checking {cards} cards will send {messages} messages to AI. This can take a while and use a large part of your plan’s allowance."
    );
    cx.prompt(
        PromptLevel::Warning,
        "This search uses a lot of AI",
        Some(&detail),
        &["Cancel", "Allow Once", "Always Allow"],
    )
    .await
    .ok()
}

fn remember(cx: &mut AsyncWindowContext) {
    let key = Key::AskLargeFilters;
    let note = match settings::set(key, Some("false")) {
        Err(error) => format!("Couldn't save your preference: {error}"),
        Ok(()) if settings::get_bool(key) => "Your settings still require confirmation.".to_string(),
        Ok(()) => {
            let _ = cx.update(|_, cx| settings::watch::changed(cx));
            return;
        }
    };
    drop(cx.prompt(PromptLevel::Warning, "Allowed this search only", Some(&note), &["OK"]));
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use futures::channel::oneshot;

    use super::*;
    use crate::agent::panel::tests::{Gate, send};
    use gpui_kit::{TestAppContext, VisualTestContext};

    #[gpui_kit::test]
    fn a_search_asks_for_its_own_filter_and_stops_with_its_chat(cx: &mut TestAppContext) {
        // Feed events directly into a waiting run: no AI or writes to settings.
        let gate = Arc::new(Gate::default());
        let (workspace, panel, cx, _dir) = crate::workspace::tests::workspace_and_agent(&["Bolt"], gate.clone(), cx);
        let id = send(&panel, "waiting", cx);
        let (_, ticket) = workspace.update(cx, |ws, cx| ws.begin_filter("/filter creatures", cx)).unwrap();
        let events = panel.update_in(cx, |panel, window, cx| {
            let (events, task) = listen(&id, &AgentContext::default(), ticket.as_ref(), window, cx);
            panel.chat.run.as_mut().unwrap()._stream_task = Some(task);
            events
        });
        let ask = |cx: &mut VisualTestContext| {
            let (reply, result) = oneshot::channel();
            assert!(events.unbounded_send(Event::Confirm { cards: 150, messages: 5, reply }).is_ok());
            cx.run_until_parked();
            result
        };
        let enabled = settings::get_bool(Key::AskLargeFilters);
        let mut result = ask(cx);
        if enabled {
            let (title, detail) = cx.pending_prompt().unwrap();
            assert_eq!(title, "This search uses a lot of AI");
            assert!(detail.contains("150 cards") && detail.contains("5 messages to AI"));
            cx.simulate_prompt_answer("Cancel");
            cx.run_until_parked();
            assert_eq!(result.try_recv(), Ok(Some(false)));
            result = ask(cx);
            cx.simulate_prompt_answer("Allow Once");
            cx.run_until_parked();
        }
        assert_eq!(result.try_recv(), Ok(Some(true)));
        assert!(events.unbounded_send(Event::Progress { completed: 2, total: 5 }).is_ok());
        cx.run_until_parked();
        panel.read_with(cx, |panel, _| {
            let status = panel.pending_status(panel.chat.run.as_ref().unwrap(), "Thinking");
            assert!(status.starts_with("Checking cards… 2 of 5 groups completed"), "{status}");
        });

        // A late approval for a cleared filter must not start any work.
        let mut pending = enabled.then(|| ask(cx));
        ticket.unwrap().0.update(cx, |state, cx| state.clear(cx));
        if let Some(result) = &mut pending {
            cx.simulate_prompt_answer("Allow Once");
            cx.run_until_parked();
            assert_eq!(result.try_recv(), Ok(Some(false)));
        }
        assert_eq!(ask(cx).try_recv(), Ok(Some(false)));
        assert!(!cx.has_pending_prompt());
        panel.update(cx, |panel, cx| panel.stop(cx));
        cx.run_until_parked();
        assert!(events.is_closed() && !gate.waits("waiting"));
    }
}
