//! Asking the backend: each chat has at most one answer on its way, and
//! keeps waiting for it while another chat is shown. The answer lands in
//! its own chat (and its file); the chat list marks it unread. Only Stop
//! (or switching sets, or quitting) cancels an answer.
//!
//! A request on its way holds the art gate ([`Run::hold`]): it goes with
//! the run, so whatever ends the run (the answer, an error, Stop, closing
//! the chat, switching sets, quitting) lets art go on; a big job's next
//! round ([`super::rounds`]) takes it over from the round before.

use std::path::Path;
use std::time::{Duration, Instant};

use futures::StreamExt as _;
use gpui_kit::*;

use card::attribution::AgentMark;

use super::{AgentPanel, Chat, Message, apply, balance};
use crate::agent::job::{Next, Stop};
use crate::agent::models::{Choice, Engine};
use crate::agent::{AgentAction, AgentContext, AgentReply, AgentRequest, Role, actions};
use crate::art::gate::Hold;

/// How often the thinking dots move, and so how often the pending
/// status's clock is drawn again.
const DOTS_INTERVAL: Duration = Duration::from_millis(250);

/// The least time between two redraws of an answer streaming in: at most
/// about 30 a second, however fast its chunks come (those that come
/// meanwhile are taken together).
const STREAM_REDRAW: Duration = Duration::from_millis(33);

/// A chat's answer on its way.
pub(super) struct Run {
    /// Waits for the answer; dropping it cancels the backend.
    pub(super) _task: Task<()>,
    pub(super) _stream_task: Option<Task<()>>,
    /// The answer's text so far, while it streams.
    pub(super) streamed: String,
    /// Its characters, counted as they come.
    pub(super) streamed_chars: usize,
    /// The work is a Scryfall lookup, not an answer.
    pub(super) searching: bool,
    /// A large search awaiting a click in this chat; never a saved message.
    pub(super) filter_approval: Option<super::filter::Approval>,
    /// Groups of cards checked by the AI for a filter.
    pub(super) filter_progress: Option<String>,
    /// The agent's tool calls so far ("Looking up 3 cards"), while it
    /// hasn't written any text ([`crate::agent::tools`]).
    pub(super) tools: Option<String>,
    /// A big job's round's status ("Round 7 · 68 done · about 312 left").
    pub(super) round: Option<String>,
    /// A repair round's status ("Fixing 2 problems", [`super::repair`]).
    pub(super) repair: Option<String>,
    /// The answer is in and being reviewed before it is written
    /// ([`crate::agent::self_review`]): "Reviewing the answer".
    pub(super) reviewing: bool,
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
            streamed_chars: 0,
            searching: false,
            filter_approval: None,
            filter_progress: None,
            tools: None,
            round: None,
            repair: None,
            reviewing: false,
            started: Instant::now(),
            hold: None,
        }
    }
}

/// A message to send, and how its answer is handled.
#[derive(Default)]
pub(super) struct Request {
    pub(super) translation_review: bool,
    pub(super) message: String,
    /// What the chat shows instead of the message.
    pub(super) shown: Option<String>,
    /// The message asks for a fresh value of one field ([`AgentPanel::ask_fresh`]).
    pub(super) fresh: Option<card::fresh::FreshRequest>,
    /// The set page follows it ([`super::tracked`]).
    pub(super) track: bool,
    /// The files referenced with `@` (relative to the set), sent with it.
    pub(super) references: Vec<String>,
    /// It is a round of the chat's big job ([`super::rounds`]).
    pub(super) round: bool,
    /// It waits this long before it goes (a failed round tried again).
    pub(super) delay: Option<Duration>,
    /// It asks to fix the problems the last answer brought, and says
    /// this while it runs ([`super::repair`]): no message of the user's
    /// in the chat, and no round of a job.
    pub(super) repair: Option<String>,
}

/// How an answer is taken in, besides the answer.
struct Landing {
    /// The backend that answered.
    backend: String,
    /// Who asked and which AI, for the answer's history commits.
    mark: AgentMark,
    /// How many of the chat's messages its session has seen once it has
    /// this request: the ones before and the user's message (a round has
    /// none); the answer, when it lands right after, makes one more.
    sent: usize,
    /// It answers a round of the chat's job.
    round: bool,
    /// The request asks for a fresh value of one field: no rounds.
    fresh: bool,
    /// The subfolder of `card/` the answer's new cards go in.
    folder: String,
    /// It answers a repair round ([`super::repair`]).
    repair: bool,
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

    /// The pending status line: `label` ("Thinking", or a round's
    /// status), the time the request has taken and, while it holds art
    /// back, what art does.
    pub(super) fn pending_status(&self, run: &Run, label: &str) -> String {
        let (going, waiting) = match run.hold {
            Some(_) => (self.art_gate.runs(), self.art_gate.waiting()),
            None => (0, 0),
        };
        let status = match (&run.filter_progress, &run.round) {
            (Some(progress), _) => round_status(progress, run.started.elapsed(), going, waiting),
            (_, Some(round)) if round == label => round_status(label, run.started.elapsed(), going, waiting),
            _ => pending_status(label, run.started.elapsed(), going, waiting),
        };
        match self.chat.queue.len() {
            0 => status,
            queued => format!("{status} · {queued} queued"),
        }
    }

    /// Whether the composer's text is too long to send
    /// ([`threads::too_long`]); it says so under it while it is.
    pub(super) fn check_length(&mut self, cx: &mut Context<Self>) -> bool {
        let note = crate::agent::threads::too_long(self.composer.read(cx).value().trim());
        if self.too_long != note {
            self.too_long = note;
            cx.notify();
        }
        self.too_long.is_some()
    }

    /// Sends the composer's text in the shown chat, or queues it while
    /// the chat's request is under way ([`super::queue`]). A text too long
    /// isn't sent, queued or kept: it stays in the composer, to shorten.
    pub(super) fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let message = self.composer.read(cx).value().trim().to_string();
        if message.is_empty() || self.check_length(cx) {
            return;
        }
        let references = self.composer_references(&message, cx);
        self.mention = None;
        if self.chat.answering() {
            self.composer.update(cx, |composer, cx| composer.set_value("", window, cx));
            return self.enqueue(message, references, cx);
        }
        // A message of the user's own ends a stopped run's Continue.
        self.chat.job = None;
        self.composer.update(cx, |composer, cx| composer.set_value("", window, cx));
        self.start(None, Request { references, ..Request::new(&message) }, window, cx);
    }

    /// Sends `request` in the chat `id` (the shown one for `None`), streams
    /// its answer into that chat and carries out the answer's actions.
    pub(super) fn start(&mut self, id: Option<String>, request: Request, window: &mut Window, cx: &mut Context<Self>) {
        // The cards are read with the rest in the background, below.
        let (mut context, read_cards) =
            match self.workspace.read_with(cx, |workspace, cx| workspace.agent_context_without_cards(cx)) {
                Ok(context) => (context, true),
                Err(_) => (AgentContext { root: self.root.clone().unwrap_or_default(), ..Default::default() }, false),
            };
        context.fresh = request.fresh;
        // The files referenced with @, read now (a round reads them again).
        if let Some(root) = self.root.as_deref().filter(|_| !request.references.is_empty()) {
            context.references = crate::agent::other_sets::refs::attach(root, &context.other_sets, &request.references);
        }
        let root = self.root.clone();
        // A round of the chat's big job: its folder, clock and status.
        let job = match (&id, request.round) {
            (Some(id), true) => self.chat_ref(id).and_then(|chat| chat.job.as_ref()),
            _ => None,
        };
        // Where new cards go: as the first answer's, for a round.
        let folder = match job {
            Some(job) => job.folder.clone(),
            None => {
                let active = context.active.as_ref().map(|(path, _)| path.as_path());
                crate::agent::placement::new_card_folder(&context.root, active, &request.message, &request.references)
            }
        };
        let shown = id.as_deref().is_none_or(|id| self.chat.is(id));
        // A round goes on with the run's clock.
        let started = job.and_then(|job| job.started).unwrap_or_else(Instant::now);
        // A round gets only its own items ([`crate::agent::round_scope`]).
        if let Some(job) = job {
            let done = job.done.iter().map(|done| done.file.clone()).collect();
            context.round = Some(crate::agent::round_scope::Round { done });
        }
        let round_status = job.map(|job| job.status(false));
        // The chat's own pick, else the default backend.
        let choice = match &id {
            Some(id) => self.chat_ref(id).and_then(|chat| chat.choice.clone()),
            None => self.chat.choice.clone(),
        };
        let backend = choice.as_ref().map_or_else(|| self.backend.clone(), crate::agent::models::backend_for);
        let eligible = !request.round
            && !request.track
            && !request.translation_review
            && request.repair.is_none()
            && request.fresh.is_none()
            && request.shown.is_none()
            && context.limited.is_none();
        let (navigation, ticket) = if eligible {
            self.workspace.update(cx, |workspace, cx| workspace.view_review(&request.message, cx)).ok().unzip()
        } else {
            (None, None)
        };
        let ticket = ticket.flatten();
        let filter_choice = choice.clone().or_else(|| self.default_choice.clone());
        let offline = backend.name() == crate::agent::stub::NAME;
        let unavailable = offline
            && match &choice {
                Some(explicit) => explicit.engine != Engine::Stub,
                None => {
                    filter_choice.as_ref().is_some_and(|c| c.engine != Engine::Stub)
                        || crate::agent::models::needs_provider()
                }
            };
        let shortcut = if offline && request.references.is_empty() {
            navigation.as_ref().and_then(|r| r.proposal.clone())
        } else {
            None
        };
        if !offline {
            context.navigation = navigation;
        }
        let examples = backend.wants_examples();
        let mark = self.answer_mark(id.as_deref(), choice, backend.name(), &request, cx);
        // Reviewed before it is written: an answer to a message, not a
        // job's round, a repair or a fresh value.
        let translation_review = request.translation_review;
        let review = !translation_review
            && self.review_on()
            && !context.in_play_mode()
            && !request.round
            && request.repair.is_none()
            && request.fresh.is_none();
        let workspace = self.workspace.clone();
        let gate = self.art_gate.clone();
        let chat = match &id {
            Some(id) => self.chat_mut(id),
            None => Some(&mut self.chat),
        };
        let Some(chat) = chat.filter(|chat| chat.run.is_none()) else { return };
        // A fresh value is asked for without the thread, which may quote
        // the field's old value. The whole chat goes: the prompt keeps what
        // fits its budget (`threads::capped_history`).
        let history = match context.fresh {
            Some(_) => Vec::new(),
            None => chat.messages.iter().skip(1).map(|message| (message.role, balance::thread_text(message))).collect(),
        };
        // The app's question its last answer ended with.
        let last = chat.messages.last().filter(|last| last.role == Role::Agent);
        context.question = last.and_then(|last| crate::agent::archiving::Question::in_answer(&last.text));
        if let Some(play) = context.play.as_mut() {
            let last = chat.messages.last().filter(|last| last.role == Role::Agent);
            play.swap = last.and_then(|last| crate::agent::play::desk::swap::Question::in_answer(&last.text));
            play.question = last.and_then(|last| {
                crate::agent::play::deleted::Question::in_answer(
                    &last.text,
                    i64::try_from(last.time).unwrap_or(i64::MAX),
                )
            });
        }
        let message = request.message;
        if let Some(play) = context.play.as_mut() {
            // A round and a repair go on with what the player last wrote.
            let own = chat.messages.iter().rev().find(|message| message.role == Role::User);
            let own = own.filter(|_| request.round || request.repair.is_some());
            play.message = own.map_or_else(|| message.clone(), |own| own.sent.clone().unwrap_or(own.text.to_string()));
        }
        // A job's round and a repair have no message of the user's in the chat.
        if !request.round && request.repair.is_none() {
            let mut user = Message::new(Role::User, request.shown.clone().unwrap_or_else(|| message.clone()));
            if request.shown.is_some() {
                user.sent = Some(message.clone());
            }
            user.references = request.references.clone();
            chat.messages.push(user);
        }
        let sent = chat.messages.len() - 1;
        let id = super::chats::save(root.as_deref(), chat);
        // Its CLI session goes on with it; a fresh value is one-shot.
        let session = context.fresh.is_none().then(|| crate::agent::session::ChatState {
            id: id.clone(),
            session: chat.session.clone(),
            compaction: chat.compaction.clone(),
        });

        let (stream, mut chunks) = futures::channel::mpsc::unbounded();
        // A reviewed request streams normal chat first and may then ask
        // for approval or report card-search progress on the same run.
        let (target, filter_task) = (shortcut.is_some() || context.navigation.is_some())
            .then(|| {
                let (events, task) = super::filter::listen(&id, &context, ticket.as_ref(), window, cx);
                let choice = filter_choice.unwrap_or_else(|| {
                    if examples { crate::agent::models::default_choice() } else { Choice::new(Engine::Stub, "") }
                });
                let store = ticket
                    .as_ref()
                    .map(|(state, _)| state.read(cx).store.clone())
                    .unwrap_or_else(crate::filters::cache::Store::local);
                (super::navigation::Target { context: context.clone(), choice, events, store }, task)
            })
            .unzip();
        let criteria = ticket.as_ref().map(|(state, _)| state.read(cx).with_search());
        let name = backend.name().to_string();
        // AI prompt: agent-request (the backend adds the system prompt).
        // The cards' earlier versions are read from the history first (git).
        let delay = request.delay.map(|delay| cx.background_executor().timer(delay));
        let reply = cx.background_spawn(async move {
            if let Some(delay) = delay {
                delay.await;
            }
            if request.references.is_empty()
                && let Some(replay) = target.as_ref().and_then(|t| t.replay(&message))
            {
                return Ok(replay);
            }
            anyhow::ensure!(
                !unavailable,
                "The selected AI is unavailable. Reconnect it or select the built-in helper."
            );
            if let Some(shortcut) = shortcut {
                return target.expect("shortcut has a target").execute(AgentReply::default(), shortcut).await;
            }
            // Constructed's says it all itself, with its format's cards.
            if let Some(play) = context.play.as_mut() {
                play.load();
            }
            // Limited's its set's drafts.
            if let Some(limited) = context.limited.as_mut() {
                limited.load();
            }
            let read_cards = read_cards && !context.in_play_mode();
            if read_cards {
                context.cards = crate::workspace::Workspace::agent_cards(&context.root, &context.set);
            }
            // Nothing behind a link out of the set nobody allowed here.
            crate::agent::linked::leave_out(&mut context);
            if translation_review {
                // AI prompt: review-translations
                let message = crate::agent::translation_review::request(&context);
                let request = AgentRequest { context, message, history, stream: Some(stream), chat: session };
                return backend
                    .reply(request)
                    .await
                    .map(|reply| (crate::agent::translation_review::report(reply), None));
            }
            if context.fresh.is_none() && !context.in_play_mode() {
                context.versions = crate::agent::card_history::collect(&context, &message);
                context.edited = crate::agent::working_on::collect_edited(&context.root);
                // Real cards like the one asked for, within a few seconds.
                if examples && context.round.is_none() {
                    context.examples = crate::agent::examples::collect(&context, &message);
                }
                context.memory = crate::agent::memory::collect(&context, &message);
            }
            let request = AgentRequest { context, message, history, stream: Some(stream), chat: session };
            let reply = crate::agent::self_review::reply(&*backend, request, review).await?;
            if let Some(nav) = reply.navigation.clone() {
                anyhow::ensure!(
                    reply.actions.is_empty() && reply.errors.is_empty(),
                    "A view action can't be combined with edits."
                );
                let Some(target) = target else { anyhow::bail!("This request cannot open a view.") };
                return target.execute(reply, nav).await;
            }
            Ok((reply, None))
        });
        let landing = Landing {
            backend: name,
            mark,
            sent,
            round: request.round,
            fresh: request.fresh.is_some(),
            folder,
            repair: request.repair.is_some(),
        };
        let track = request.track;
        let task = cx.spawn_in(window, {
            let id = id.clone();
            async move |this, cx| {
                let _filter_task = filter_task;
                let reply = reply.await.map(|(mut reply, outcome)| {
                    if let Some(outcome) = outcome
                        && !workspace
                            .update_in(cx, |workspace, window, cx| {
                                let Some((state, _)) = &ticket else { return false };
                                let state = state.clone();
                                if state.read(cx).last_navigation.is_some_and(|last| last > started)
                                    || Some(state.read(cx).with_search()) != criteria
                                {
                                    return false;
                                }
                                if !workspace.show_navigation(
                                    ticket,
                                    outcome.view,
                                    outcome.found,
                                    outcome.clear,
                                    window,
                                    cx,
                                ) {
                                    return false;
                                }
                                state.update(cx, |s, _| s.last_navigation = Some(started));
                                true
                            })
                            .unwrap_or(false)
                    {
                        reply.text =
                            "The active collection or filter changed. Run the search again to show its matches.".into();
                    }
                    reply
                });
                this.update_in(cx, |this, window, cx| this.receive(&id, reply, landing, window, cx)).ok();
            }
        });
        let stream_task = {
            cx.spawn({
                let id = id.clone();
                async move |this, cx| {
                    while let Some(chunk) = chunks.next().await {
                        // Those that came since the last redraw, taken together.
                        let mut batch = vec![chunk];
                        while let Ok(chunk) = chunks.try_recv() {
                            batch.push(chunk);
                        }
                        let alive = this.update(cx, |this, cx| {
                            let mut streamed = None;
                            if let Some(run) = this.chat_mut(&id).and_then(|chat| chat.run.as_mut()) {
                                for chunk in batch {
                                    if let Some(status) = crate::agent::tools::status_of(&chunk) {
                                        run.tools = Some(status.to_string());
                                        continue;
                                    }
                                    // The review's text isn't shown, only its status.
                                    if chunk == crate::agent::self_review::REVIEWING {
                                        run.reviewing = true;
                                        run.streamed.clear();
                                        run.streamed_chars = 0;
                                    } else if !run.reviewing {
                                        run.streamed.push_str(&chunk);
                                        run.streamed_chars += chunk.chars().count();
                                    }
                                    streamed = Some(run.streamed_chars);
                                }
                            }
                            if let Some(streamed) = streamed {
                                this.track_stream(&id, streamed);
                            }
                            if this.chat.is(&id) {
                                this.scroll_to_bottom();
                                cx.notify();
                            }
                        });
                        if alive.is_err() {
                            break;
                        }
                        cx.background_executor().timer(STREAM_REDRAW).await;
                    }
                }
            })
        };
        chat.run = Some(Run {
            _stream_task: Some(stream_task),
            round: round_status,
            repair: request.repair,
            started,
            hold: Some(gate.hold()),
            ..Run::new(task)
        });
        if track {
            self.track_started(&id);
        }
        if shown {
            self.chat_list = None;
            self.scroll_to_bottom();
        }
        self.start_dots(cx);
        cx.notify();
    }

    /// Who asks for `request` in chat `id` (the shown one if `None`) and
    /// which AI answers: the chat's `choice`, else the default's, with the
    /// CLI's default model and effort when none was picked
    /// ([`crate::attribution::agent_mark`]). A round asks what the job's
    /// message asked.
    fn answer_mark(
        &self,
        id: Option<&str>,
        choice: Option<Choice>,
        backend: &str,
        request: &Request,
        cx: &App,
    ) -> AgentMark {
        let choice = choice.or_else(|| self.default_choice.clone());
        let default_model = choice.as_ref().and_then(|choice| match choice.engine {
            Engine::Codex => self
                .models
                .as_ref()
                .and_then(|models| models.default_model(Engine::Codex).map(String::from))
                .or_else(crate::agent::models::codex_default_model),
            _ => None,
        });
        let chat = match id {
            Some(id) => self.chat_ref(id),
            None => Some(&self.chat),
        };
        let asked = match request.round || request.repair.is_some() {
            false => request.shown.clone().unwrap_or_else(|| request.message.clone()),
            true => chat
                .and_then(|chat| chat.messages.iter().rev().find(|message| message.role == Role::User))
                .map(|message| message.text.to_string())
                .unwrap_or_default(),
        };
        let requester = crate::attribution::requester(self.root.as_deref().unwrap_or(Path::new("")), cx);
        let effort = self.codex_effort();
        crate::attribution::agent_mark(
            choice.as_ref(),
            backend,
            default_model.as_deref(),
            effort.as_deref(),
            &requester,
            &asked,
        )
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
            self.scroll_to_bottom();
        } else if self.background.iter().any(|chat| chat.is(id)) {
            self.background.retain(|chat| !chat.is(id) || chat.busy());
            self.unread.insert(id.to_string());
        }
        self.queue_next(id, window, cx);
        if !self.is_busy() {
            self._dots_task = None;
        }
        cx.notify();
    }

    /// Stops the shown chat's answer; dropping its task stops the backend.
    /// A big job's run stops with it, for Continue.
    pub(super) fn stop(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.chat.id.clone().filter(|_| self.chat.run.is_some()) {
            self.track_end(&id, crate::set_progress::AgentOutcome::Stopped);
        }
        // Its queue waits for Resume queue.
        self.chat.queue_paused = !self.chat.queue.is_empty();
        stop_chat(self.root.as_deref(), &mut self.chat, Stop::Stopped);
        if !self.is_busy() {
            self._dots_task = None;
        }
        cx.notify();
    }

    /// Stops every chat's answer (switching sets, quitting); their runs
    /// are interrupted, for Continue.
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
        self.chat.queue_paused = !self.chat.queue.is_empty();
        stop_chat(root.as_deref(), &mut self.chat, Stop::Interrupted);
        for mut chat in self.background.drain(..) {
            stop_chat(root.as_deref(), &mut chat, Stop::Interrupted);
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
        let (hold, started) = match chat.run.take() {
            Some(run) => (run.hold, Some(run.started)),
            None => (None, None),
        };
        let root = self.root.clone();
        let job = (landing.round, landing.folder.as_str());
        let mut reply = match reply {
            Ok(reply) => reply,
            // A job's round is tried again once.
            Err(err) if landing.round && self.round_failed(id, &err, hold, window, cx) => return,
            // A repair that failed: what is left shows, and the request goes on.
            Err(err) if landing.repair => {
                let error = Message::new(Role::Error, format!("The agent failed: {err:#}"));
                return self.repair_failed(id, error, window, cx);
            }
            Err(err) => {
                let error = Message::new(Role::Error, format!("The agent failed: {err:#}"));
                return self.land(id, vec![error], window, cx);
            }
        };
        // Its session, kept before anything else: a retried round goes on in it.
        let carried = reply.session.is_some();
        let notice = self.keep_session(id, &mut reply, landing.sent);
        // An answer whose actions didn't parse is kept for a look.
        if let (Some(raw), Some(root)) = (reply.raw.take(), root.as_deref()) {
            keep_failed(root, &raw, &mut reply.errors);
        }
        let made = reply.actions.iter().any(|action| !matches!(action, AgentAction::Open(_)));
        // Cut off or broken before any change: the round again, asking for
        // fewer, or saying where the JSON broke.
        if !landing.fresh && !landing.repair && (reply.cut_off.is_some() || reply.bad_json.is_some()) && !made {
            return self.retry_answer(id, &reply, job, started, hold, window, cx);
        }
        let mut message = Message::new(Role::Agent, reply.text.clone());
        message.backend = landing.backend.clone();
        message.plan = reply.plan.clone();
        // What reviewing it before writing it did, under it.
        message.note = match (notice, reply.review.as_ref().map(|review| review.note())) {
            (Some(notice), Some(review)) => Some(format!("{notice}\n{review}")),
            (notice, review) => notice.or(review),
        };
        let mut actions = reply.actions.clone();
        for action in &mut actions {
            if let AgentAction::CreateCard { folder, .. } = action
                && folder.is_empty()
            {
                folder.clone_from(&landing.folder);
            }
        }
        let items = match landing.fresh {
            true => Vec::new(),
            false => crate::agent::job::done_items(&actions, root.as_deref().unwrap_or(Path::new("")), &landing.folder),
        };
        // What the run reported it ran with: the model's real id, the
        // effort and the CLI's version.
        let mark = match &reply.ran {
            Some(ran) => crate::attribution::ran(landing.mark.clone(), ran),
            None => landing.mark.clone(),
        };
        if let Some(chat) = self.chat_mut(id) {
            chat.mark = Some(mark.clone());
        }
        let delivered = self.deliver(message, actions, reply.errors.clone(), &mark, window, cx);
        let Some(chat) = self.chat_mut(id) else { return };
        let at = chat.messages.len();
        let message = delivered.message;
        let shows = !message.text.is_empty() || !message.applied.is_empty() || !message.review.is_empty();
        let at = (shows || !delivered.later.is_empty()).then(|| {
            chat.messages.push(message);
            at
        });
        // The session has seen its answer, when it lands right after the
        // message (the greeting is no message of the chat's file).
        // The CLI saw its own action, not the app's count, cancellation or
        // stale-result notice. Let the next turn pick up that outcome.
        if let Some(session) =
            chat.session.as_mut().filter(|_| carried && reply.navigation.is_none() && at == Some(landing.sent + 1))
        {
            session.seen = landing.sent + 1;
        }
        let mut extra = delivered.extra;
        if let Some(at) = at.filter(|_| !delivered.later.is_empty()) {
            let total = delivered.later.iter().map(Vec::len).sum::<usize>() + delivered.first;
            let left = apply::Left::Actions(delivered.later.into());
            self.start_applying(id, at, left, (delivered.first, total), window, cx);
        }
        // Its changes are written at once, a batch at a time.
        if let Some(at) = at {
            self.apply_items(id, at, window, cx);
        }
        // A repair's answer: checked once written, or now when it wrote nothing.
        if landing.repair {
            return self.repair_answered(id, at, extra, window, cx);
        }
        // Something left: the next round, at once, unless the run stops.
        let next = match landing.fresh {
            true => None,
            false => self.job_after(id, &reply, items, job, started),
        };
        match next {
            Some(Next::Round) => {
                if let Some(chat) = self.chat_mut(id) {
                    chat.messages.extend(extra);
                    super::chats::save(root.as_deref(), chat);
                }
                self.next_round(id, hold, None, window, cx);
                cx.notify();
            }
            Some(Next::Stop(note)) => {
                extra.push(Message::new(Role::Agent, note));
                self.land(id, extra, window, cx);
            }
            Some(Next::Done) | None => self.land(id, extra, window, cx),
        }
    }

    /// Keeps what `reply` did to chat `id`'s CLI session: the session,
    /// having seen the `sent` messages up to the one answered, and a new
    /// summary of the older ones. The line to show under the answer, when
    /// it went on in a new session.
    fn keep_session(&mut self, id: &str, reply: &mut AgentReply, sent: usize) -> Option<String> {
        let outcome = reply.session.take()?;
        let chat = self.chat_mut(id)?;
        chat.session = Some(crate::agent::session::ChatSession { seen: sent, ..outcome.session });
        if let Some(compaction) = outcome.compaction {
            chat.compaction = Some(compaction);
        }
        outcome.notice
    }

    /// The end of a request: `new` messages after its answer, the set
    /// page told and the chat saved.
    pub(super) fn land(&mut self, id: &str, new: Vec<Message>, window: &mut Window, cx: &mut Context<Self>) {
        self.reconnect.on_reply(&new, cx);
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

    /// Puts `actions` under `message` as its list of changes, which
    /// [`AgentPanel::apply_items`] writes; opening a card is carried out
    /// here: the first batch at once, the rest for [`apply`]
    /// ([`Delivered::later`]). `errors` and a failure to apply become
    /// messages to show after it.
    pub(super) fn deliver(
        &mut self,
        mut message: Message,
        actions: Vec<AgentAction>,
        errors: Vec<String>,
        mark: &AgentMark,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Delivered {
        let held = actions.iter().any(|action| !matches!(action, AgentAction::Open(_)));
        let actions = match held {
            true => self.list_changes(&mut message, actions, cx),
            false => actions,
        };
        let mut batches = actions::batches(actions).into_iter();
        let now = batches.next().unwrap_or_default();
        let first = now.len();
        let result = self.workspace.update(cx, |workspace, cx| workspace.apply_agent_actions(now, mark, window, cx));
        let failed = match result {
            Ok(Ok(applied)) => {
                message.applied = applied;
                None
            }
            // Stopped partway: what it changed before is the message's, for
            // Undo.
            Ok(Err(err)) => match err.downcast::<crate::agent::Stopped>() {
                Ok(stopped) => {
                    message.applied = stopped.applied;
                    Some(stopped.error.context("stopped partway (what it changed before is listed, to undo)"))
                }
                Err(err) => Some(err),
            },
            Err(_) => None,
        };
        let root = self.root.clone().unwrap_or_default();
        let words = |error: &str| Message::new(Role::Error, crate::agent::plain_words::error(&root, error));
        let mut extra: Vec<Message> = errors.iter().map(|error| words(error)).collect();
        if let Some(err) = failed {
            if message.applied.is_empty() {
                message.text = crate::agent::plain_words::not_written(&message.text).into();
            }
            // With its causes: "stopped partway (…): couldn't update …".
            extra.push(words(&format!("Couldn't apply that: {err:#}")));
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

/// Keeps the answer `raw`, whose actions didn't parse, in the set at
/// `root` ([`crate::agent::failed`]); the first of `errors` (what went
/// wrong) says where.
fn keep_failed(root: &Path, raw: &str, errors: &mut [String]) {
    let kept = match crate::agent::failed::keep(root, raw) {
        Ok(path) => format!("The whole answer is kept in {}.", card::paths::rel(root, &path)),
        Err(err) => {
            eprintln!("couldn't keep the agent's answer: {err:#}");
            return;
        }
    };
    if let Some(first) = errors.first_mut() {
        *first = format!("{}. {kept}", first.trim_end_matches('.'));
    }
}

/// Stops `chat`'s answer, keeping what it had written, and its big job's
/// run (`why`: Stop, or interrupted), and saves it.
pub(super) fn stop_chat(root: Option<&Path>, chat: &mut Chat, why: Stop) {
    // A check under way, or its repair round, ends with it.
    chat.checking = false;
    chat.repair = None;
    let deferred = chat.deferred.take().is_some();
    let Some(run) = chat.run.take() else {
        // Between rounds, while the last one's changes are written.
        if deferred && let Some(job) = chat.job.as_mut() {
            job.stopped = Some(why);
            chat.messages.push(Message::new(Role::Error, "Stopped."));
            super::chats::save(root, chat);
        }
        return;
    };
    let partial = actions::visible_text(&run.streamed).to_string();
    drop(run);
    if !partial.is_empty() {
        chat.messages.push(Message::new(Role::Agent, partial));
    }
    if let Some(job) = chat.job.as_mut().filter(|job| job.stopped.is_none()) {
        job.stopped = Some(why);
    }
    chat.messages.push(Message::new(Role::Error, "Stopped."));
    super::chats::save(root, chat);
}

/// The pending status: "Thinking… 0:42", with what art does meanwhile
/// (`going` Codex art runs, one image each, and `waiting` ones held back):
/// "Thinking… 0:42 · art is generating (3 images)".
pub(super) fn pending_status(label: &str, elapsed: Duration, going: usize, waiting: usize) -> String {
    format!("{label}… {}{}", clock(elapsed), art_status(going, waiting))
}

/// A big job's round's pending status: "Round 7 · 68 done · about 312
/// left · 14:32", the run's time, with what art does.
pub(super) fn round_status(label: &str, elapsed: Duration, going: usize, waiting: usize) -> String {
    format!("{label} · {}{}", clock(elapsed), art_status(going, waiting))
}

/// " · art is generating (3 images)", or nothing.
fn art_status(going: usize, waiting: usize) -> String {
    let images = |n: usize| if n == 1 { "1 image".to_string() } else { format!("{n} images") };
    match (going, waiting) {
        (0, 0) => String::new(),
        (0, waiting) => format!(" · art waits for the answer ({})", images(waiting)),
        (going, 0) => format!(" · art is generating ({})", images(going)),
        (going, waiting) => format!(" · art is generating ({}, {waiting} waiting)", images(going)),
    }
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

    use super::{pending_status, round_status};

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
            round_status("Round 7 · 68 done · about 312 left", secs(872), 0, 0),
            "Round 7 · 68 done · about 312 left · 14:32"
        );
        assert_eq!(
            round_status("Round 2 · 12 done", secs(61), 2, 1),
            "Round 2 · 12 done · 1:01 · art is generating (2 images, 1 waiting)"
        );
    }
}
