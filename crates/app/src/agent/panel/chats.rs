//! The panel's chats on disk ([`crate::agent::threads`]): saving the chat
//! after each message, New chat, the list of past chats (open one, or
//! delete it) in the header.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use std::path::Path;

use super::{AgentPanel, Chat, Message};
use crate::agent::threads::{self, StoredApplied, StoredChat, StoredMessage};
use crate::agent::{Applied, Role, models};
use crate::theme;

/// Writes `chat` to its file in the set at `root`, giving it an id first;
/// a chat with no message yet isn't saved. Returns the id.
pub(super) fn save(root: Option<&Path>, chat: &mut Chat) -> String {
    let id = match (&chat.id, root) {
        (Some(id), _) => id.clone(),
        (None, root) => {
            let id = match root {
                Some(root) => threads::new_id(root),
                None => format!("unsaved-{}", threads::now()),
            };
            chat.id = Some(id.clone());
            chat.created = threads::now();
            id
        }
    };
    let Some(root) = root else { return id };
    if chat.messages.len() <= 1 {
        return id;
    }
    let first = chat.messages.iter().find(|message| message.role == Role::User);
    let stored = StoredChat {
        id: id.clone(),
        title: threads::title_from(first.map_or("", |message| &message.text)),
        created: chat.created,
        updated: threads::now(),
        agent: chat.choice.as_ref().map(models::Choice::key),
        messages: chat.messages.iter().skip(1).map(|message| store(root, message)).collect(),
        // Its anchor counts the stored messages: without the greeting.
        job: chat.job.clone().map(|mut job| {
            job.anchor = job.anchor.and_then(|anchor| anchor.checked_sub(1));
            job
        }),
        queue: chat.queue.clone(),
    };
    if let Err(err) = threads::save(root, &stored) {
        eprintln!("couldn't save the agent chat: {err:#}");
    }
    id
}

fn store(root: &Path, message: &Message) -> StoredMessage {
    StoredMessage {
        role: threads::role_name(message.role).into(),
        text: message.text.to_string(),
        time: message.time,
        backend: message.backend.clone(),
        applied: message
            .applied
            .iter()
            .map(|applied| StoredApplied {
                verb: applied.verb.into(),
                path: card::paths::rel(root, &applied.path),
                changes: applied.changes.clone(),
                before: applied.before.clone(),
                moved: applied.moved.iter().map(|(from, to)| (relative(root, from), relative(root, to))).collect(),
            })
            .collect(),
        undone: message.undone,
        review: message.review.clone(),
        similar: message.similar.clone(),
        sent: message.sent.clone(),
        references: message.references.clone(),
        note: message.note.clone(),
    }
}

fn unstore(root: &Path, stored: StoredMessage) -> Message {
    let mut message = Message::new(threads::role_from(&stored.role), stored.text);
    message.time = stored.time;
    message.backend = stored.backend;
    message.undone = stored.undone;
    message.review = stored.review;
    message.similar = stored.similar;
    message.sent = stored.sent;
    message.references = stored.references;
    message.note = stored.note;
    message.applied = stored
        .applied
        .into_iter()
        .map(|applied| Applied {
            verb: threads::verb_from(&applied.verb),
            path: root.join(applied.path),
            changes: applied.changes,
            before: applied.before,
            moved: applied.moved.into_iter().map(|(from, to)| (root.join(from), root.join(to))).collect(),
        })
        .collect();
    message
}

/// `path` relative to the set, with `/`.
fn relative(root: &Path, path: &Path) -> String {
    card::paths::rel(root, path)
}

impl AgentPanel {
    /// Writes the shown chat to its file.
    pub(super) fn save_chat(&mut self) {
        save(self.root.as_deref(), &mut self.chat);
    }

    fn greeting(&self) -> Message {
        Message::new(Role::Agent, self.backend.greeting().to_string())
    }

    /// Shows `chat`; the one shown before keeps waiting for its answer in
    /// the background, if it was.
    fn show(&mut self, chat: Chat, cx: &mut Context<Self>) {
        let before = std::mem::replace(&mut self.chat, chat);
        if before.busy() {
            self.background.push(before);
        }
        if let Some(id) = &self.chat.id {
            self.unread.remove(id);
        }
        self.chat_list = None;
        self.scroll.scroll_to_bottom();
        cx.notify();
    }

    /// Starts an empty chat (saved once its first message is sent).
    pub fn new_chat(&mut self, cx: &mut Context<Self>) {
        let chat = Chat::new(self.greeting());
        self.show(chat, cx);
    }

    /// Shows the chat `id` of the open set: the one in memory while its
    /// answer is on its way, else from its file.
    pub(super) fn open_chat(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.chat.is(id) {
            self.chat_list = None;
            cx.notify();
            return;
        }
        if let Some(ix) = self.background.iter().position(|chat| chat.is(id)) {
            let chat = self.background.remove(ix);
            self.show(chat, cx);
            return;
        }
        let Some(root) = self.root.clone() else { return };
        match threads::load(&root, id) {
            Ok(stored) => {
                let mut chat = Chat::new(self.greeting());
                chat.messages.extend(stored.messages.into_iter().map(|message| unstore(&root, message)));
                chat.id = Some(stored.id);
                chat.created = stored.created;
                chat.choice = stored.agent.as_deref().and_then(models::Choice::parse);
                // A job not stopped was running when the app quit: interrupted.
                chat.job = stored.job.map(|mut job| {
                    job.anchor = job.anchor.map(|anchor| anchor + 1);
                    job
                });
                // A queue from before waits for Resume queue.
                chat.queue_paused = !stored.queue.is_empty();
                chat.queue = stored.queue;
                self.show(chat, cx);
            }
            Err(err) => {
                eprintln!("couldn't read the agent chat {id}: {err:#}");
                self.new_chat(cx);
            }
        }
    }

    /// Deletes the chat `id`, stopping its answer if one is on its way.
    fn delete_chat(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(root) = self.root.clone() else { return };
        if let Err(err) = threads::delete(&root, id) {
            eprintln!("couldn't delete the agent chat {id}: {err:#}");
        }
        self.background.retain(|chat| !chat.is(id));
        self.unread.remove(id);
        if self.chat.is(id) {
            self.chat = Chat::new(self.greeting());
        }
        if !self.is_busy() {
            self._dots_task = None;
        }
        self.chat_list = Some(threads::list(&root));
        cx.notify();
    }

    fn toggle_chat_list(&mut self, cx: &mut Context<Self>) {
        self.chat_list = match (&self.chat_list, &self.root) {
            (None, Some(root)) => Some(threads::list(root)),
            _ => None,
        };
        cx.notify();
    }

    /// The header's "Chats" and "New chat" buttons.
    pub(super) fn render_chat_buttons(&self, cx: &mut Context<Self>) -> Div {
        let open = self.chat_list.is_some();
        let colors = theme::colors(cx);
        // Other chats waiting for an answer, or with one not read yet.
        let running = self.background.iter().filter(|chat| chat.run.is_some()).count();
        let note = match (running, self.unread.len()) {
            (0, 0) => None,
            (0, _) => Some(div().text_color(colors.border_focused).child("●")),
            (n, _) => Some(thinking(Some(n), self.dots).text_color(colors.text_placeholder)),
        };
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_0p5()
            .child(
                header_button("agent-chats", if open { "Chats ▴" } else { "Chats ▾" }, cx)
                    .children(note)
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_chat_list(cx))),
            )
            .child(
                header_button("agent-new-chat", "+ New chat", cx)
                    .on_click(cx.listener(|this, _, _, cx| this.new_chat(cx))),
            )
    }

    /// The set's past chats under the header, while open: the title (its
    /// first message), when it was last used, and × to delete it.
    pub(super) fn render_chat_list(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let chats = self.chat_list.as_ref()?;
        let colors = theme::colors(cx);
        let now = threads::now();
        let rows: Vec<_> = chats
            .iter()
            .enumerate()
            .map(|(ix, chat)| {
                let current = self.chat.is(&chat.id);
                let running = self.is_running(&chat.id);
                let unread = self.unread.contains(&chat.id);
                let open_id = chat.id.clone();
                let delete_id = chat.id.clone();
                div()
                    .id(("agent-chat", ix))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_1()
                    .cursor_pointer()
                    .when(current, |el| el.bg(colors.ghost_element_selected))
                    .hover(|el| el.bg(colors.ghost_element_hover))
                    .on_click(cx.listener(move |this, _, _, cx| this.open_chat(&open_id, cx)))
                    .child(
                        div().flex_none().size(px(6.)).rounded_full().when(unread, |el| el.bg(colors.border_focused)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_color(colors.text)
                            .child(chat.title.clone()),
                    )
                    .child(div().flex_none().text_color(colors.text_placeholder).child(match running {
                        true => thinking(None, self.dots).into_any_element(),
                        false => format!("{} · {}", chat.messages, threads::ago(chat.updated, now)).into_any_element(),
                    }))
                    .child(
                        div()
                            .id(("agent-chat-delete", ix))
                            .flex_none()
                            .px_1()
                            .rounded(px(3.))
                            .text_color(colors.text_placeholder)
                            .hover(|el| el.bg(colors.ghost_element_active).text_color(colors.error))
                            .child("×")
                            .tooltip(|window, cx| {
                                gpui_kit::component::tooltip::Tooltip::new("Delete chat").build(window, cx)
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.delete_chat(&delete_id, cx);
                            })),
                    )
            })
            .collect();
        Some(
            div()
                .id("agent-chat-list")
                .flex()
                .flex_col()
                .max_h(px(240.))
                .overflow_y_scroll()
                .py_1()
                .border_b_1()
                .border_color(colors.border_variant)
                .bg(colors.element_background)
                .text_size(theme::TEXT_UI_SM_SIZE)
                .child(div().px_3().py_0p5().text_color(colors.text_placeholder).child(if rows.is_empty() {
                    "No past chats in this set"
                } else {
                    "Past chats"
                }))
                .children(rows)
                .into_any_element(),
        )
    }
}

/// "thinking…" (with how many chats, `n`), its dots moving in a box of
/// their own so nothing beside it moves.
fn thinking(n: Option<usize>, dots: usize) -> Div {
    let label = match n {
        Some(n) => format!("{n} thinking"),
        None => "thinking".to_string(),
    };
    div().flex().flex_row().child(label).child(div().w(px(12.)).child(".".repeat(dots % 4)))
}

fn header_button(id: &'static str, label: &'static str, cx: &App) -> Stateful<Div> {
    let colors = theme::colors(cx);
    div()
        .id(id)
        .px_1p5()
        .py_0p5()
        .rounded(px(4.))
        .text_color(colors.text_muted)
        .cursor_pointer()
        .hover(|el| el.bg(colors.ghost_element_hover).text_color(colors.text))
        .child(label)
}
