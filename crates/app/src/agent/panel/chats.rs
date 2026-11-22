//! The panel's chats on disk ([`crate::agent::threads`]): saving the chat
//! after each message, New chat, the list of past chats (open one, or
//! delete it) in the header.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{AgentPanel, Message};
use crate::agent::threads::{self, StoredApplied, StoredChat, StoredMessage};
use crate::agent::{Applied, Role};
use crate::theme;

impl AgentPanel {
    /// Writes the chat to its file; a chat with no message yet isn't saved.
    pub(super) fn save_chat(&mut self) {
        let Some(root) = self.root.clone() else { return };
        if self.messages.len() <= 1 {
            return;
        }
        let id = match &self.chat_id {
            Some(id) => id.clone(),
            None => {
                let id = threads::new_id(&root);
                self.chat_id = Some(id.clone());
                self.chat_created = threads::now();
                id
            }
        };
        let first = self.messages.iter().find(|message| message.role == Role::User);
        let chat = StoredChat {
            id,
            title: threads::title_from(first.map_or("", |message| &message.text)),
            created: self.chat_created,
            updated: threads::now(),
            messages: self.messages.iter().skip(1).map(|message| self.store(message)).collect(),
        };
        if let Err(err) = threads::save(&root, &chat) {
            eprintln!("couldn't save the agent chat: {err:#}");
        }
    }

    fn store(&self, message: &Message) -> StoredMessage {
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
                    path: self.relative(&applied.path).into_owned(),
                    changes: applied.changes.clone(),
                    before: applied.before.clone(),
                })
                .collect(),
            undone: message.undone,
            review: message.review.clone(),
            similar: message.similar.clone(),
        }
    }

    fn unstore(&self, stored: StoredMessage) -> Message {
        let root = self.root.clone().unwrap_or_default();
        let mut message = Message::new(threads::role_from(&stored.role), stored.text);
        message.time = stored.time;
        message.backend = stored.backend;
        message.undone = stored.undone;
        message.review = stored.review;
        message.similar = stored.similar;
        message.applied = stored
            .applied
            .into_iter()
            .map(|applied| Applied {
                verb: threads::verb_from(&applied.verb),
                path: root.join(applied.path),
                changes: applied.changes,
                before: applied.before,
            })
            .collect();
        message
    }

    fn greeting(&self) -> Message {
        Message::new(Role::Agent, self.backend.greeting().to_string())
    }

    /// Starts an empty chat (saved once its first message is sent).
    pub fn new_chat(&mut self, cx: &mut Context<Self>) {
        self.cancel(cx);
        self.messages = vec![self.greeting()];
        self.chat_id = None;
        self.chat_created = 0;
        self.chats = None;
        cx.notify();
    }

    /// Shows the chat `id` of the open set.
    pub(super) fn open_chat(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(root) = self.root.clone() else { return };
        match threads::load(&root, id) {
            Ok(chat) => {
                self.cancel(cx);
                let mut messages = vec![self.greeting()];
                messages.extend(chat.messages.into_iter().map(|message| self.unstore(message)));
                self.messages = messages;
                self.chat_id = Some(chat.id);
                self.chat_created = chat.created;
                self.chats = None;
                self.scroll.scroll_to_bottom();
            }
            Err(err) => {
                eprintln!("couldn't read the agent chat {id}: {err:#}");
                self.new_chat(cx);
            }
        }
        cx.notify();
    }

    fn delete_chat(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(root) = self.root.clone() else { return };
        if let Err(err) = threads::delete(&root, id) {
            eprintln!("couldn't delete the agent chat {id}: {err:#}");
        }
        if self.chat_id.as_deref() == Some(id) {
            self.new_chat(cx);
        }
        self.chats = Some(threads::list(&root));
        cx.notify();
    }

    fn toggle_chat_list(&mut self, cx: &mut Context<Self>) {
        self.chats = match (&self.chats, &self.root) {
            (None, Some(root)) => Some(threads::list(root)),
            _ => None,
        };
        cx.notify();
    }

    /// The header's "Chats" and "New chat" buttons.
    pub(super) fn render_chat_buttons(&self, cx: &mut Context<Self>) -> Div {
        let open = self.chats.is_some();
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_0p5()
            .child(
                header_button("agent-chats", if open { "Chats ▴" } else { "Chats ▾" }, cx)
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
        let chats = self.chats.as_ref()?;
        let colors = theme::colors(cx);
        let now = threads::now();
        let rows: Vec<_> = chats
            .iter()
            .enumerate()
            .map(|(ix, chat)| {
                let current = self.chat_id.as_deref() == Some(chat.id.as_str());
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
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_color(colors.text)
                            .child(chat.title.clone()),
                    )
                    .child(div().flex_none().text_color(colors.text_placeholder).child(format!(
                        "{} · {}",
                        chat.messages,
                        threads::ago(chat.updated, now)
                    )))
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
