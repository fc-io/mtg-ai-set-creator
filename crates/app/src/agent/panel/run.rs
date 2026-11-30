//! Asking the backend: each chat has at most one answer on its way, and
//! keeps waiting for it while another chat is shown. The answer lands in
//! its own chat (and its file); the chat list marks it unread. Only Stop
//! (or switching sets, or quitting) cancels an answer.
//!
//! A request on its way holds the art gate ([`Run::hold`]): it goes with
//! the run, so whatever ends the run (the answer, an error, Stop, closing
//! the chat, switching sets, quitting) lets art go on; a follow-up round
//! takes it over from the round before.

use std::path::Path;
use std::time::{Duration, Instant};

use futures::StreamExt as _;
use gpui_kit::*;

use super::{AgentPanel, Chat, Message, apply, balance, rounds};
use crate::agent::{AgentAction, AgentContext, AgentReply, AgentRequest, Role, actions};
use crate::art::gate::Hold;

/// How often the thinking dots move, and so how often the pending
/// status's clock is drawn again.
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
    /// A follow-up round's status ("Round 2/5 · 18 cards so far").
    pub(super) round: Option<String>,
    /// When the request started (its first round, for a follow-up round).
    pub(super) started: Instant,
    /// Holds new art runs back while an agent request is on its way
    /// ([`crate::art::gate`]); none for a Scryfall lookup.
    pub(super) hold: Option<Hold>,
}

impl Run {
    pub(super) fn new(task: Task<()>) -> Self {
        Self {
            _task: task,
            _stream_task: None,
            streamed: String::new(),
            searching: false,
            round: None,
            started: Instant::now(),
            hold: None,
        }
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
    /// The files referenced with `@` (relative to the set), sent with it.
    pub(super) references: Vec<String>,
    /// It is a follow-up round of an earlier request ([`rounds`]).
    pub(super) round: Option<rounds::Round>,
}

/// How an answer is taken in, besides the answer.
struct Landing {
    /// The backend that answered.
    backend: String,
    force_review: bool,
    round: Option<rounds::Round>,
    /// The request asks for a fresh value of one field: no rounds.
    fresh: bool,
    /// The subfolder of `card/` the answer's new cards go in.
    folder: String,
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

    pub(super) fn chat_ref(&self, id: &str) -> Option<&Chat> {
        if self.chat.is(id) {
            return Some(&self.chat);
        }
        self.background.iter().find(|chat| chat.is(id))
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

    /// The pending status line: `label` ("Thinking"), the time the
    /// request has taken and, while it holds art back, what art does.
    pub(super) fn pending_status(&self, run: &Run, label: &str) -> String {
        let (going, waiting) = match run.hold {
            Some(_) => (self.art_gate.runs(), self.art_gate.waiting()),
            None => (0, 0),
        };
        pending_status(label, run.started.elapsed(), going, waiting)
    }

    /// Sends the composer's text in the shown chat.
    pub(super) fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let message = self.composer.read(cx).value().trim().to_string();
        if message.is_empty() || self.chat.run.is_some() {
            return;
        }
        let references = self.composer_references(&message, cx);
        self.mention = None;
        self.composer.update(cx, |composer, cx| composer.set_value("", window, cx));
        self.start(None, Request { references, ..Request::new(&message) }, window, cx);
    }

    /// Sends `request` in the chat `id` (the shown one for `None`), streams
    /// its answer into that chat and carries out the answer's actions.
    pub(super) fn start(&mut self, id: Option<String>, request: Request, window: &mut Window, cx: &mut Context<Self>) {
        let mut context = self
            .workspace
            .read_with(cx, |workspace, cx| workspace.agent_context(cx))
            .unwrap_or_else(|_| AgentContext { root: self.root.clone().unwrap_or_default(), ..Default::default() });
        context.fresh = request.fresh;
        // The files referenced with @, read now (a round reads them again).
        if let Some(root) = self.root.as_deref().filter(|_| !request.references.is_empty()) {
            context.references = crate::agent::refs::attach(root, &request.references);
        }
        let root = self.root.clone();
        // Where new cards go: as the first answer's, for a round.
        let folder = match request.round.as_ref().and_then(|round| round.folder.clone()) {
            Some(folder) => folder,
            None => {
                let active = context.active.as_ref().map(|(path, _)| path.as_path());
                crate::agent::placement::new_card_folder(&context.root, active, &request.message, &request.references)
            }
        };
        let shown = id.as_deref().is_none_or(|id| self.chat.is(id));
        // A round goes on with the request's clock.
        let started = request.round.as_ref().and_then(|round| round.started).unwrap_or_else(Instant::now);
        // The chat's own pick, else the default backend.
        let choice = match &id {
            Some(id) => self.chat_ref(id).and_then(|chat| chat.choice.clone()),
            None => self.chat.choice.clone(),
        };
        let backend = choice.as_ref().map_or_else(|| self.backend.clone(), crate::agent::models::backend_for);
        let gate = self.art_gate.clone();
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
        // A follow-up round has no message of the user's in the chat.
        let round_status = request.round.as_ref().map(|round| {
            let anchor = chat.messages.get(round.anchor);
            rounds::status(round.n, anchor.map_or((0, 0), rounds::counts))
        });
        if request.round.is_none() {
            let mut user = Message::new(Role::User, request.shown.clone().unwrap_or_else(|| message.clone()));
            if request.shown.is_some() {
                user.sent = Some(message.clone());
            }
            user.references = request.references.clone();
            chat.messages.push(user);
        }
        let id = super::chats::save(root.as_deref(), chat);

        let (stream, mut chunks) = futures::channel::mpsc::unbounded();
        let name = backend.name().to_string();
        // AI prompt: agent-request (the backend adds the system prompt).
        // The cards' earlier versions are read from the history first (git).
        let reply = cx.background_spawn(async move {
            if context.fresh.is_none() {
                context.versions = crate::agent::card_history::collect(&context, &message);
            }
            backend.reply(AgentRequest { context, message, history, stream: Some(stream) }).await
        });
        let landing = Landing {
            backend: name,
            force_review: request.force_review,
            round: request.round,
            fresh: request.fresh.is_some(),
            folder,
        };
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
        chat.run = Some(Run {
            _stream_task: Some(stream_task),
            round: round_status,
            started,
            hold: Some(gate.hold()),
            ..Run::new(task)
        });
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

    /// Moves the thinking dots while any chat waits for an answer, which
    /// also ticks the pending status's clock ("Thinking… 0:42") while the
    /// answer waits silently. One ticker for every chat; it goes when no
    /// chat waits any more ([`Self::finished`], [`Self::stop`],
    /// [`Self::stop_all`], deleting a chat).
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
            self.background.retain(|chat| !chat.is(id) || chat.busy());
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
        self.drop_applying();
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
        // The hold goes at the end, after a next round took its own: no
        // art run starts between rounds.
        let (_hold, started) = match chat.run.take() {
            Some(run) => (run.hold, Some(run.started)),
            None => (None, None),
        };
        let root = self.root.clone();
        let reply = match reply {
            Ok(reply) => reply,
            Err(err) => {
                let error = Message::new(Role::Error, format!("The agent failed: {err:#}"));
                return self.land(id, vec![error], window, cx);
            }
        };
        let mut message = Message::new(Role::Agent, reply.text.clone());
        message.backend = landing.backend.clone();
        let made = reply.actions.iter().any(|action| !matches!(action, AgentAction::Open(_)));
        let mut actions = reply.actions.clone();
        for action in &mut actions {
            if let AgentAction::CreateCard { folder, .. } = action
                && folder.is_empty()
            {
                folder.clone_from(&landing.folder);
            }
        }
        let delivered = self.deliver(message, actions, reply.errors.clone(), landing.force_review, window, cx);
        let Some(chat) = self.chat_mut(id) else { return };
        // A round's answer goes under the first; another's is a message of its own.
        let anchor = match &landing.round {
            Some(round) if round.anchor < chat.messages.len() => {
                rounds::merge(&mut chat.messages[round.anchor], delivered.message);
                round.anchor
            }
            _ => {
                let at = chat.messages.len();
                let message = delivered.message;
                let shows = !message.text.is_empty() || !message.applied.is_empty() || !message.review.is_empty();
                if shows || !delivered.later.is_empty() {
                    chat.messages.push(message);
                }
                at
            }
        };
        let mut extra = delivered.extra;
        if !delivered.later.is_empty() && anchor < chat.messages.len() {
            let total = delivered.later.iter().map(Vec::len).sum::<usize>() + delivered.first;
            let left = apply::Left::Actions(delivered.later.into());
            self.start_applying(id, anchor, left, (delivered.first, total), window, cx);
        }
        // Something left: the next round, at once, unless the rounds are over.
        let next = match landing.fresh {
            true => Err(None),
            false => self.next_round(id, landing.round.as_ref(), anchor, &reply, made),
        };
        match next {
            Ok(mut round) => {
                round.folder = Some(landing.folder.clone());
                round.started = started;
                let message = self.round_message(id, &round, &reply);
                if let Some(chat) = self.chat_mut(id) {
                    chat.messages.extend(extra);
                    super::chats::save(root.as_deref(), chat);
                }
                let request = Request {
                    message,
                    force_review: landing.force_review,
                    references: round.references.clone(),
                    round: Some(round),
                    ..Default::default()
                };
                self.start(Some(id.to_string()), request, window, cx);
                cx.notify();
            }
            Err(note) => {
                extra.extend(note.map(|note| Message::new(Role::Agent, note)));
                self.land(id, extra, window, cx);
            }
        }
    }

    /// The end of a request: `new` messages after its answer, the set
    /// page told and the chat saved.
    fn land(&mut self, id: &str, new: Vec<Message>, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root.clone();
        if let Some(chat) = self.chat_mut(id) {
            chat.messages.extend(new);
            super::chats::save(root.as_deref(), chat);
        }
        // What the request's answers did: the messages after the user's last.
        let outcome = self.chat_ref(id).map(|chat| {
            let start = chat.messages.iter().rposition(|message| message.role == Role::User).map_or(0, |ix| ix + 1);
            super::tracked::outcome(&chat.messages[start..])
        });
        if let Some(outcome) = outcome {
            self.track_end(id, outcome);
        }
        self.finished(id, window, cx);
    }

    /// Puts `actions` under `message`, in its review list or carried out
    /// (by the setting, or always to review): the first batch at once,
    /// the rest for [`apply`] ([`Delivered::later`]); `errors` and a
    /// failure to apply become messages to show after it.
    pub(super) fn deliver(
        &mut self,
        mut message: Message,
        actions: Vec<AgentAction>,
        errors: Vec<String>,
        force_review: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Delivered {
        let held = actions.iter().any(|action| !matches!(action, AgentAction::Open(_)));
        let actions = match held && self.reviews(force_review) {
            true => self.hold_for_review(&mut message, actions, cx),
            false => actions,
        };
        let mut batches = actions::batches(actions).into_iter();
        let now = batches.next().unwrap_or_default();
        let first = now.len();
        let result = self.workspace.update(cx, |workspace, cx| workspace.apply_agent_actions(now, window, cx));
        let failed = match result {
            Ok(Ok(applied)) => {
                message.applied = applied;
                None
            }
            Ok(Err(err)) => Some(err),
            Err(_) => None,
        };
        let mut extra: Vec<Message> = errors.into_iter().map(|error| Message::new(Role::Error, error)).collect();
        if let Some(err) = failed {
            extra.push(Message::new(Role::Error, format!("Couldn't apply that: {err}")));
        }
        Delivered { message, extra, first, later: batches.collect() }
    }
}

/// An answer taken in ([`AgentPanel::deliver`]).
pub(super) struct Delivered {
    pub(super) message: Message,
    /// Errors to show after it.
    pub(super) extra: Vec<Message>,
    /// How many actions the first batch had.
    pub(super) first: usize,
    /// The batches still to write, after the first.
    pub(super) later: Vec<Vec<AgentAction>>,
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

/// The pending status: "Thinking… 0:42", with what art does meanwhile
/// (`going` Codex art runs, one image each, and `waiting` ones held back):
/// "Thinking… 0:42 · art is generating (3 images)".
pub(super) fn pending_status(label: &str, elapsed: Duration, going: usize, waiting: usize) -> String {
    let images = |n: usize| if n == 1 { "1 image".to_string() } else { format!("{n} images") };
    let art = match (going, waiting) {
        (0, 0) => String::new(),
        (0, waiting) => format!(" · art waits for the answer ({})", images(waiting)),
        (going, 0) => format!(" · art is generating ({})", images(going)),
        (going, waiting) => format!(" · art is generating ({}, {waiting} waiting)", images(going)),
    };
    format!("{label}… {}{art}", clock(elapsed))
}

/// "0:42", "12:05", "1:02:03".
fn clock(elapsed: Duration) -> String {
    let secs = elapsed.as_secs();
    let (hours, minutes, seconds) = (secs / 3600, secs / 60 % 60, secs % 60);
    match hours {
        0 => format!("{minutes}:{seconds:02}"),
        _ => format!("{hours}:{minutes:02}:{seconds:02}"),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::pending_status;

    #[test]
    fn the_pending_status_says_the_time_and_what_art_does() {
        let secs = Duration::from_secs;
        assert_eq!(pending_status("Thinking", secs(42), 0, 0), "Thinking… 0:42");
        assert_eq!(pending_status("Writing", secs(725), 0, 0), "Writing… 12:05");
        assert_eq!(pending_status("Thinking", secs(3723), 0, 0), "Thinking… 1:02:03");
        assert_eq!(pending_status("Thinking", secs(42), 3, 0), "Thinking… 0:42 · art is generating (3 images)");
        assert_eq!(pending_status("Thinking", secs(5), 1, 0), "Thinking… 0:05 · art is generating (1 image)");
        assert_eq!(pending_status("Thinking", secs(5), 0, 2), "Thinking… 0:05 · art waits for the answer (2 images)");
        assert_eq!(
            pending_status("Round 2/5 · 18 cards so far", secs(61), 2, 1),
            "Round 2/5 · 18 cards so far… 1:01 · art is generating (2 images, 1 waiting)"
        );
    }
}
