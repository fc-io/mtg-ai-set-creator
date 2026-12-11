//! Queued prompts: a message sent while its chat's request is under way
//! (follow-up rounds and writing its changes included) waits under the
//! conversation, with the files it referenced with `@` then, and goes
//! by itself when the request is done, as if just sent: it is built from
//! the set as it is at that moment. Each queue belongs to its chat and
//! goes on there while another is shown; it is saved with the chat.
//!
//! A failed request doesn't hold the queue up. Stop pauses it, and a
//! queue read back from disk (the app quit) waits too: "Resume queue"
//! sends the next one. Changes of an earlier answer still waiting for
//! review don't hold it up either; the message that starts says so.

use gpui_kit::component::input::InlineToken;
use gpui_kit::*;

use super::{AgentPanel, Chat, run};
use crate::agent::review::ReviewStatus;
use crate::agent::threads::QueuedPrompt;
use crate::theme;

/// The characters of a queued message its row shows.
const ROW_CHARS: usize = 60;

impl AgentPanel {
    /// Queues `text` (with its `@` files, `references`) in the shown chat.
    pub(super) fn enqueue(&mut self, text: String, references: Vec<String>, cx: &mut Context<Self>) {
        self.chat.queue.push(QueuedPrompt { text, references });
        self.save_chat();
        cx.notify();
    }

    /// Sends chat `id`'s next queued message, once its request is done
    /// and the queue isn't paused; deferred, as the caller may be in the
    /// middle of landing an answer.
    pub(super) fn queue_next(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let ready = |chat: &Chat| !chat.answering() && !chat.queue_paused && !chat.queue.is_empty();
        if !self.chat_ref(id).is_some_and(ready) {
            return;
        }
        let id = id.to_string();
        cx.defer_in(window, move |this, window, cx| {
            let Some(chat) = this.chat_mut(&id).filter(|chat| ready(chat)) else { return };
            let next = chat.queue.remove(0);
            // A message of the user's own ends a stopped run's Continue.
            chat.job = None;
            let note = waiting_note(chat);
            let request = run::Request { references: next.references, note, ..run::Request::new(&next.text) };
            this.start(Some(id), request, window, cx);
        });
    }

    /// Sends the shown chat's queue again after Stop or a restart.
    pub(super) fn resume_queue(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.chat.queue_paused = false;
        if let Some(id) = self.chat.id.clone() {
            self.queue_next(&id, window, cx);
        }
        cx.notify();
    }

    /// Removes the shown chat's queued message `ix`.
    pub(super) fn unqueue(&mut self, ix: usize, cx: &mut Context<Self>) {
        if ix < self.chat.queue.len() {
            self.chat.queue.remove(ix);
            self.chat.queue_paused &= !self.chat.queue.is_empty();
            self.save_chat();
            cx.notify();
        }
    }

    /// Moves the shown chat's queued message `ix` back into the composer,
    /// its `@` files as tokens again; what the composer had takes its place
    /// in the queue.
    pub(super) fn edit_queued(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if ix >= self.chat.queue.len() {
            return;
        }
        let typed = self.composer.read(cx).value().trim().to_string();
        let queued = match typed.is_empty() {
            true => self.chat.queue.remove(ix),
            false => {
                let references = self.composer_references(&typed, cx);
                std::mem::replace(&mut self.chat.queue[ix], QueuedPrompt { text: typed, references })
            }
        };
        self.chat.queue_paused &= !self.chat.queue.is_empty();
        self.composer.update(cx, |composer, cx| {
            composer.set_value(queued.text.clone(), window, cx);
            for rel in &queued.references {
                let text = crate::agent::refs::token_text(rel);
                let found: Vec<usize> = queued.text.match_indices(&text).map(|(at, _)| at).collect();
                for at in found.into_iter().rev() {
                    let token = InlineToken::new(rel.clone(), text.clone());
                    composer.replace_range_with_token(at..at + text.len(), token, window, cx).ok();
                }
            }
            composer.focus(window, cx);
        });
        self.save_chat();
        cx.notify();
    }

    /// The shown chat's queued messages, above the composer: "Queued · 1"
    /// rows with ✎ and ×, and "Resume queue (2)" while it waits.
    pub(super) fn render_queue(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.chat.queue.is_empty() {
            return None;
        }
        let colors = theme::colors(cx);
        let icon = |id: (&'static str, usize), label: &'static str| {
            div()
                .id(id)
                .flex_none()
                .px_1()
                .rounded(px(3.))
                .cursor_pointer()
                .text_color(colors.text_muted)
                .hover(|el| el.bg(colors.ghost_element_hover).text_color(colors.text))
                .child(label)
                .test_support()
        };
        let rows = self.chat.queue.iter().enumerate().map(|(ix, queued)| {
            div()
                .id(("agent-queued", ix))
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(div().flex_none().text_color(colors.text_placeholder).child(format!("Queued · {}", ix + 1)))
                .child(div().flex_1().min_w_0().truncate().text_color(colors.text_muted).child(row_text(&queued.text)))
                .child(
                    icon(("agent-queued-edit", ix), "✎")
                        .on_click(cx.listener(move |this, _, window, cx| this.edit_queued(ix, window, cx))),
                )
                .child(
                    icon(("agent-queued-remove", ix), "×")
                        .on_click(cx.listener(move |this, _, _, cx| this.unqueue(ix, cx))),
                )
                .test_support()
        });
        let resume = (self.chat.queue_paused && !self.chat.answering()).then(|| {
            div()
                .id("agent-queue-resume")
                .flex_none()
                .self_start()
                .px_2()
                .py_0p5()
                .rounded(px(4.))
                .border_1()
                .border_color(colors.border_focused)
                .text_color(colors.text)
                .cursor_pointer()
                .hover(|el| el.bg(colors.ghost_element_hover))
                .child(format!("Resume queue ({})", self.chat.queue.len()))
                .test_support()
                .on_click(cx.listener(|this, _, window, cx| this.resume_queue(window, cx)))
        });
        Some(
            div()
                .id("agent-queue")
                .flex()
                .flex_col()
                .gap_1()
                .px_3()
                .py_1p5()
                .border_t_1()
                .border_color(colors.border_variant)
                .text_size(theme::TEXT_UI_SM_SIZE)
                .children(rows)
                .children(resume)
                .test_support()
                .into_any_element(),
        )
    }
}

/// A queued message's first line, cut to [`ROW_CHARS`].
fn row_text(text: &str) -> String {
    let line = text.lines().next().unwrap_or("").trim();
    let more = line.chars().count() > ROW_CHARS || text.trim().lines().nth(1).is_some();
    let shown: String = line.chars().take(ROW_CHARS).collect();
    if more { format!("{}…", shown.trim_end()) } else { shown }
}

/// The note on a queued message that starts while `chat`'s earlier
/// answers still have changes waiting for review.
fn waiting_note(chat: &Chat) -> Option<String> {
    let pending =
        |message: &super::Message| message.review.iter().filter(|item| item.status == ReviewStatus::Pending).count();
    let counts: Vec<usize> = chat.messages.iter().map(pending).filter(|&n| n > 0).collect();
    let total: usize = counts.iter().sum();
    let from = if counts.len() == 1 { "the last answer" } else { "earlier answers" };
    match total {
        0 => None,
        1 => Some(format!("Starts now; 1 change from {from} is still waiting for review")),
        n => Some(format!("Starts now; {n} changes from {from} are still waiting for review")),
    }
}

#[cfg(test)]
mod tests {
    use super::row_text;

    #[test]
    fn a_queued_row_shows_the_first_line_cut_short() {
        assert_eq!(row_text("Make a red dragon"), "Make a red dragon");
        assert_eq!(row_text("First line\nsecond"), "First line…");
        assert_eq!(row_text(&"x".repeat(70)), format!("{}…", "x".repeat(60)));
    }
}
