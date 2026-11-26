//! Asking the backend: each chat has at most one answer on its way, and
//! keeps waiting for it while another chat is shown. The answer lands in
//! its own chat (and its file); the chat list marks it unread. Only Stop
//! (or switching sets, or quitting) cancels an answer.

use std::path::Path;
use std::time::Duration;

use futures::StreamExt as _;
use gpui_kit::*;

use super::{AgentPanel, Chat, Message, balance};
use crate::agent::{AgentAction, AgentContext, AgentReply, AgentRequest, Role, actions, review, threads};

/// How often the thinking dots move.
const DOTS_INTERVAL: Duration = Duration::from_millis(250);

/// A chat's answer on its way.
pub(super) struct Run {
    /// Waits for the answer; dropping it cancels the backend.
    pub(super) _task: Task<()>,
    pub(super) _stream_task: Option<Task<()>>,
    /// The answer's text so far, while it streams.
    pub(super) streamed: String,
    /// The work is a Scryfall lookup, not an answer.
    pub(super) searching: bool,
}

impl Run {
    pub(super) fn new(task: Task<()>) -> Self {
        Self { _task: task, _stream_task: None, streamed: String::new(), searching: false }
    }
}

/// A message to send, and how its answer is handled.
#[derive(Default)]
pub(super) struct Request {
    pub(super) message: String,
    /// What the chat shows instead of the message.
    pub(super) shown: Option<String>,
    /// The message asks for a fresh value of one field ([`AgentPanel::ask_fresh`]).
    pub(super) fresh: Option<card::fresh::FreshRequest>,
    /// The answer's changes go to the review list whatever the setting.
    pub(super) force_review: bool,
    /// The set page follows it ([`super::tracked`]).
    pub(super) track: bool,
    /// It is Continue under the chat's message at this index ([`super::more`]).
    pub(super) continues: Option<usize>,
}

/// How an answer is taken in, besides the answer.
struct Landing {
    /// The backend that answered.
    backend: String,
    force_review: bool,
    continues: Option<usize>,
}

impl Request {
    pub(super) fn new(message: &str) -> Self {
        Self { message: message.to_string(), ..Self::default() }
    }
}

impl AgentPanel {
    /// The chat `id`, shown or in the background.
    pub(super) fn chat_mut(&mut self, id: &str) -> Option<&mut Chat> {
        if self.chat.is(id) {
            return Some(&mut self.chat);
        }
        self.background.iter_mut().find(|chat| chat.is(id))
    }

    /// Whether the chat `id` waits for an answer.
    pub(super) fn is_running(&self, id: &str) -> bool {
        (self.chat.is(id) && self.chat.run.is_some())
            || self.background.iter().any(|chat| chat.is(id) && chat.run.is_some())
    }

    /// Whether any chat waits for an answer.
    pub fn is_busy(&self) -> bool {
        self.chat.run.is_some() || self.background.iter().any(|chat| chat.run.is_some())
    }

    /// Sends the composer's text in the shown chat.
    pub(super) fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let message = self.composer.read(cx).value().trim().to_string();
        if message.is_empty() || self.chat.run.is_some() {
            return;
        }
        self.composer.update(cx, |composer, cx| composer.set_value("", window, cx));
        self.start(None, Request::new(&message), window, cx);
    }

    /// Sends `request` in the chat `id` (the shown one for `None`), streams
    /// its answer into that chat and carries out the answer's actions.
    pub(super) fn start(&mut self, id: Option<String>, request: Request, window: &mut Window, cx: &mut Context<Self>) {
        let mut context = self
            .workspace
            .read_with(cx, |workspace, cx| workspace.agent_context(cx))
            .unwrap_or_else(|_| AgentContext { root: self.root.clone().unwrap_or_default(), ..Default::default() });
        context.fresh = request.fresh;
        let root = self.root.clone();
        let backend = self.backend.clone();
        let shown = id.as_deref().is_none_or(|id| self.chat.is(id));
        let chat = match &id {
            Some(id) => self.chat_mut(id),
            None => Some(&mut self.chat),
        };
        let Some(chat) = chat.filter(|chat| chat.run.is_none()) else { return };
        // A fresh value is asked for without the thread, which may quote
        // the field's old value.
        let history = match context.fresh {
            Some(_) => Vec::new(),
            None => {
                let thread: Vec<_> =
                    chat.messages.iter().skip(1).map(|message| (message.role, balance::thread_text(message))).collect();
                super::super::threads::capped_history(&thread)
            }
        };
        let message = request.message;
        let mut user = Message::new(Role::User, request.shown.clone().unwrap_or_else(|| message.clone()));
        user.continuing = request.continues.is_some();
        // Continue builds its message again from the chat; others may need theirs.
        if request.shown.is_some() && request.continues.is_none() {
            user.sent = Some(message.clone());
        }
        chat.messages.push(user);
        let id = super::chats::save(root.as_deref(), chat);

        let (stream, mut chunks) = futures::channel::mpsc::unbounded();
        let name = backend.name().to_string();
        // AI prompt: agent-request (the backend adds the system prompt).
        let reply =
            cx.background_spawn(backend.reply(AgentRequest { context, message, history, stream: Some(stream) }));
        let landing = Landing { backend: name, force_review: request.force_review, continues: request.continues };
        let track = request.track;
        let task = cx.spawn_in(window, {
            let id = id.clone();
            async move |this, cx| {
                let reply = reply.await;
                this.update_in(cx, |this, window, cx| this.receive(&id, reply, landing, window, cx)).ok();
            }
        });
        let stream_task = cx.spawn({
            let id = id.clone();
            async move |this, cx| {
                while let Some(chunk) = chunks.next().await {
                    let alive = this.update(cx, |this, cx| {
                        if let Some(run) = this.chat_mut(&id).and_then(|chat| chat.run.as_mut()) {
                            run.streamed.push_str(&chunk);
                            let streamed = run.streamed.chars().count();
                            this.track_stream(&id, streamed);
                        }
                        if this.chat.is(&id) {
                            this.scroll.scroll_to_bottom();
                            cx.notify();
                        }
                    });
                    if alive.is_err() {
                        break;
                    }
                }
            }
        });
        chat.run = Some(Run { _stream_task: Some(stream_task), ..Run::new(task) });
        if track {
            self.track_started(&id);
        }
        if shown {
            self.chat_list = None;
            self.scroll.scroll_to_bottom();
        }
        self.start_dots(cx);
        cx.notify();
    }

    /// Moves the thinking dots while any chat waits for an answer.
    pub(super) fn start_dots(&mut self, cx: &mut Context<Self>) {
        if self._dots_task.is_some() {
            return;
        }
        self._dots_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(DOTS_INTERVAL).await;
                let alive = this.update(cx, |this, cx| {
                    this.dots = this.dots.wrapping_add(1);
                    cx.notify();
                });
                if alive.is_err() {
                    break;
                }
            }
        }));
    }

    /// After a chat's answer is in (or stopped): puts a background chat
    /// back to its file, marking it unread, and stops the dots when no
    /// chat waits any more.
    pub(super) fn finished(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.chat.is(id) {
            // Opening a card moves the focus to it; keep the conversation going.
            self.focus(window, cx);
            self.scroll.scroll_to_bottom();
        } else if self.background.iter().any(|chat| chat.is(id)) {
            self.background.retain(|chat| !chat.is(id) || chat.run.is_some());
            self.unread.insert(id.to_string());
        }
        if !self.is_busy() {
            self._dots_task = None;
        }
        cx.notify();
    }

    /// Stops the shown chat's answer; dropping its task stops the backend.
    pub(super) fn stop(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.chat.id.clone().filter(|_| self.chat.run.is_some()) {
            self.track_end(&id, crate::set_progress::AgentOutcome::Stopped);
        }
        stop_chat(self.root.as_deref(), &mut self.chat);
        if !self.is_busy() {
            self._dots_task = None;
        }
        cx.notify();
    }

    /// Stops every chat's answer (switching sets, quitting).
    pub fn stop_all(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<String> = std::iter::once(&self.chat)
            .chain(&self.background)
            .filter(|chat| chat.run.is_some())
            .filter_map(|chat| chat.id.clone())
            .collect();
        for id in ids {
            self.track_end(&id, crate::set_progress::AgentOutcome::Stopped);
        }
        let root = self.root.clone();
        stop_chat(root.as_deref(), &mut self.chat);
        for mut chat in self.background.drain(..) {
            stop_chat(root.as_deref(), &mut chat);
        }
        self._dots_task = None;
        cx.notify();
    }

    fn receive(
        &mut self,
        id: &str,
        reply: anyhow::Result<AgentReply>,
        landing: Landing,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(chat) = self.chat_mut(id) else { return };
        chat.run = None;
        let root = self.root.clone();
        let new = match reply {
            Ok(reply) => {
                // Continue's answer carries on what is left, unless it made
                // nothing for errors (cut off, say): then Continue can try again.
                let made = !reply.actions.is_empty() || reply.errors.is_empty();
                if let Some(ix) = landing.continues.filter(|_| made) {
                    let earlier = self.chat_mut(id).and_then(|chat| chat.messages.get_mut(ix));
                    if let Some(rest) = earlier.and_then(|message| message.rest.as_mut()) {
                        rest.continued = true;
                    }
                }
                let mut message = Message::new(Role::Agent, reply.text);
                message.backend = landing.backend;
                let queued = review::store(&reply.overflow, &root.clone().unwrap_or_default());
                message.rest = threads::Rest::new(reply.more, queued);
                self.deliver(message, reply.actions, reply.errors, landing.force_review, window, cx)
            }
            Err(err) => vec![Message::new(Role::Error, format!("The agent failed: {err:#}"))],
        };
        self.track_end(id, super::tracked::outcome(&new));
        if let Some(chat) = self.chat_mut(id) {
            chat.messages.extend(new);
            super::chats::save(root.as_deref(), chat);
        }
        self.finished(id, window, cx);
    }

    /// Puts `actions` under `message`, in its review list or carried out
    /// (by the setting, or always to review), and returns it (unless it
    /// has nothing to show) with `errors` and a failure to apply as
    /// messages after it.
    pub(super) fn deliver(
        &mut self,
        mut message: Message,
        actions: Vec<AgentAction>,
        errors: Vec<String>,
        force_review: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Message> {
        let held = actions.iter().any(|action| !matches!(action, AgentAction::Open(_)));
        let actions = match held && self.reviews(force_review) {
            true => self.hold_for_review(&mut message, actions, cx),
            false => actions,
        };
        let result = self.workspace.update(cx, |workspace, cx| workspace.apply_agent_actions(actions, window, cx));
        let failed = match result {
            Ok(Ok(applied)) => {
                message.applied = applied;
                None
            }
            Ok(Err(err)) => Some(err),
            Err(_) => None,
        };
        let mut new = Vec::new();
        let shows = !message.text.is_empty() || !message.applied.is_empty() || !message.review.is_empty();
        if shows || message.rest.is_some() {
            new.push(message);
        }
        new.extend(errors.into_iter().map(|error| Message::new(Role::Error, error)));
        if let Some(err) = failed {
            new.push(Message::new(Role::Error, format!("Couldn't apply that: {err}")));
        }
        new
    }
}

/// Stops `chat`'s answer, keeping what it had written, and saves it.
pub(super) fn stop_chat(root: Option<&Path>, chat: &mut Chat) {
    let Some(run) = chat.run.take() else { return };
    let partial = actions::visible_text(&run.streamed).to_string();
    drop(run);
    if !partial.is_empty() {
        chat.messages.push(Message::new(Role::Agent, partial));
    }
    chat.messages.push(Message::new(Role::Error, "Stopped."));
    super::chats::save(root, chat);
}
