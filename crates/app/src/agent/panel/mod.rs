//! The agent panel in the right dock: the thread's messages, newest at the
//! bottom, and the composer, where enter sends and shift-enter starts a new
//! line. While the backend answers, its text streams into the thread with
//! animated dots, and Stop cancels it. What the answer changed shows as
//! chips ("Created card/ember_hound.toml") that open the card. Each set
//! keeps its chats on disk ([`super::threads`]); the header starts a new
//! one and lists the past ones ([`chats`]). An answer that says part of
//! its request is left starts a big job, which goes on in rounds by
//! itself until it is done, with safeguards and Continue ([`rounds`]); a
//! big answer is written a batch at a time ([`apply`]).
//!
//! Agent first: while any chat waits for an answer, the panel holds the
//! art gate ([`crate::art::gate`]), so Codex art starts no new runs; the
//! pending status says how long the answer has taken and what art is
//! doing meanwhile ([`run::pending_status`]).

#[cfg(test)]
mod applied_tests;
mod apply;
mod balance;
mod chats;
mod context;
#[cfg(test)]
mod context_tests;
mod filter;
mod header;
#[cfg(test)]
mod header_tests;
#[cfg(test)]
mod job_tests;
#[cfg(test)]
mod linked_run_tests;
mod links;
#[cfg(test)]
mod links_tests;
mod memory;
#[cfg(test)]
mod memory_tests;
mod mention;
mod messages_list;
mod model_menu;
mod navigation;
mod play_asks;
#[cfg(test)]
mod prompt_keys_tests;
mod queue;
#[cfg(test)]
mod queue_tests;
mod reconnect;
#[cfg(test)]
mod redo_tests;
mod repair;
#[cfg(test)]
mod repair_tests;
mod review;
mod review_print;
mod rounds;
mod run;
#[cfg(test)]
mod scroll_tests;
#[cfg(test)]
mod self_review_tests;
#[cfg(test)]
mod sent_cards_tests;
#[cfg(test)]
mod session_tests;
mod setup_link;
#[cfg(test)]
mod tests;
mod text;
mod tracked;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::component::input::{InputEvent, TextareaState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{AgentBackend, Applied, Role, actions};
use crate::theme;
use crate::workspace::Workspace;

/// The changed fields listed under an update's chip.
const MAX_CHANGES_SHOWN: usize = 6;

struct Message {
    role: Role,
    text: SharedString,
    /// Seconds since 1970.
    time: u64,
    /// The backend that answered (agent messages).
    backend: String,
    applied: Vec<Applied>,
    /// The reply's changes were undone.
    undone: bool,
    /// The reply's changes, one item per card or file ([`review`]).
    review: Vec<super::review::ReviewItem>,
    /// Real cards a balance check found.
    similar: Vec<super::scryfall::RealCard>,
    /// The message as sent, when the chat shows a shorter one.
    sent: Option<String>,
    /// The files a user message referenced with `@`, relative to the set.
    references: Vec<String>,
    /// A small note under it (kept from chats saved before: a queued
    /// message that started while changes waited for review).
    note: Option<String>,
    /// A problem saving this search's preference, shown here but not saved.
    filter_notice: Option<String>,
    /// What its request carried, for an answer ([`context`]); not saved.
    plan: Option<Arc<crate::agent::prompt::Plan>>,
}

impl Message {
    fn new(role: Role, text: impl Into<SharedString>) -> Self {
        Self {
            role,
            text: text.into(),
            time: super::threads::now(),
            backend: String::new(),
            applied: Vec::new(),
            undone: false,
            review: Vec::new(),
            similar: Vec::new(),
            sent: None,
            references: Vec::new(),
            note: None,
            filter_notice: None,
            plan: None,
        }
    }
}

/// A chat: the one shown, or one whose answer is on its way while
/// another is shown.
struct Chat {
    /// Its file (`None` until its first message is sent).
    id: Option<String>,
    created: u64,
    /// The greeting, then the chat's messages.
    messages: Vec<Message>,
    /// The answer being waited for; dropping it cancels the backend.
    run: Option<run::Run>,
    /// An answer's changes being written a batch at a time.
    applying: Option<apply::Applying>,
    /// More answers' changes to write after those.
    apply_queue: Vec<apply::Applying>,
    /// The backend and model its header picked; `None`: the default.
    choice: Option<super::models::Choice>,
    /// Who asked for the answer being written and which AI made it, for
    /// its history commits ([`crate::attribution`]).
    mark: Option<card::attribution::AgentMark>,
    /// Its big job: running in rounds, or stopped for Continue ([`rounds`]).
    job: Option<super::job::Job>,
    /// The job's next round, once the last one's changes are written.
    deferred: Option<rounds::Deferred>,
    /// The files an answer wrote are being checked ([`repair`]).
    checking: bool,
    /// The repair round of the last answer's problems, while it goes.
    repair: Option<repair::Repair>,
    /// Messages sent while it waited, to send in turn ([`queue`]).
    queue: Vec<super::threads::QueuedPrompt>,
    /// The queue waits for Resume queue (after Stop, or reopened).
    queue_paused: bool,
    /// Its CLI session ([`super::session`]).
    session: Option<super::session::ChatSession>,
    /// The summary of its older messages, for seeding a new session.
    compaction: Option<super::session::Compaction>,
}

impl Chat {
    fn new(greeting: Message) -> Self {
        Self {
            id: None,
            created: 0,
            messages: vec![greeting],
            run: None,
            applying: None,
            apply_queue: Vec::new(),
            choice: None,
            mark: None,
            job: None,
            deferred: None,
            checking: false,
            repair: None,
            queue: Vec::new(),
            queue_paused: false,
            session: None,
            compaction: None,
        }
    }

    fn is(&self, id: &str) -> bool {
        self.id.as_deref() == Some(id)
    }

    /// It waits for an answer or writes one, or has a queued message
    /// to send next: it stays in memory.
    fn busy(&self) -> bool {
        self.answering() || (!self.queue.is_empty() && !self.queue_paused)
    }

    fn needs_approval(&self) -> bool {
        self.run.as_ref().is_some_and(|run| run.filter_approval.is_some())
    }

    /// A request of its own is under way, follow-up rounds and writing
    /// its changes included: a message sent now is queued.
    fn answering(&self) -> bool {
        self.run.is_some() || self.applying.is_some() || self.deferred.is_some() || self.checking
    }
}

pub struct AgentPanel {
    reconnect: reconnect::Reconnect,
    /// The first message, when not the backend's (Constructed's).
    greeting: Option<&'static str>,
    /// The default backend: chats without a pick of their own ask it.
    backend: Arc<dyn AgentBackend>,
    /// What the default backend is, for the header ([`model_menu`]).
    default_choice: Option<super::models::Choice>,
    /// The installed backends' models, once asked for.
    models: Option<super::models::Available>,
    /// The header's "Custom…" model field, while it shows.
    custom: Option<model_menu::Custom>,
    /// The composer's `@` picker, while it shows ([`mention`]).
    mention: Option<mention::Mention>,
    /// The set's files the picker offers, while it shows.
    candidates: Option<Vec<super::refs::Candidate>>,
    workspace: WeakEntity<Workspace>,
    /// The open project, whose chats these are.
    root: Option<PathBuf>,
    /// The chat shown.
    chat: Chat,
    /// Chats with an answer on its way that aren't shown; each goes back
    /// to its file when the answer is in.
    background: Vec<Chat>,
    /// Chats whose answer came while another was shown.
    unread: HashSet<String>,
    /// The set's past chats, newest first, while the list shows.
    chat_list: Option<Vec<super::threads::ChatSummary>>,
    composer: Entity<TextareaState>,
    /// What the composer says while its text is too long to send
    /// ([`super::threads::too_long`]).
    too_long: Option<String>,
    /// The messages, focused by a click in them so ⌘C copies what is
    /// selected there (not the composer's selection).
    messages_focus: FocusHandle,
    /// The chat's messages, drawn as far as they're in view ([`messages_list`]).
    messages_list: ListState,
    dots: usize,
    _dots_task: Option<Task<()>>,
    /// The message whose Copy was just clicked, for a moment.
    copied: Option<usize>,
    _copied_task: Option<Task<()>>,
    /// The answers' changes whose diff is shown ([`review`]): an item's
    /// fields, a print file's TOML.
    open_diffs: HashSet<String>,
    /// The answers' Markdown with their cards linked ([`links`]).
    links: links::Links,
    /// The request the set page follows ([`tracked`]).
    tracked: Option<tracked::Tracked>,
    /// Held while a request is on its way ([`run::Run::hold`]).
    art_gate: Arc<crate::art::gate::ArtGate>,
    /// Whether answers' changes are checked ([`repair`]); `None`: as the
    /// setting says (tests set it).
    checks: Option<bool>,
    /// Whether answers are reviewed before they are written, over the
    /// setting (tests; [`crate::agent::self_review`]).
    review: Option<bool>,
    /// The rule for the Agent Instructions a repeated rejection suggests
    /// ([`memory`]).
    suggestion: Option<crate::agent::memory::rejected::Suggestion>,
    _subscriptions: Vec<Subscription>,
}

impl AgentPanel {
    pub fn new(
        backend: Arc<dyn AgentBackend>,
        workspace: WeakEntity<Workspace>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let composer = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("Ask the agent… (@ to reference a file)")
                .submit_on_enter(true)
                .auto_grow(1, 8)
        });
        let weak = cx.entity().downgrade();
        let subscriptions = vec![
            cx.subscribe_in(&composer, window, |this, _, event: &InputEvent, window, cx| match event {
                // Enter with the picker open inserts its file instead.
                InputEvent::PressEnter { shift: false, .. } if this.mention.is_none() => this.send(window, cx),
                InputEvent::Change => {
                    this.check_length(cx);
                    this.update_mention(cx)
                }
                InputEvent::Blur => {
                    this.mention = None;
                    this.candidates = None;
                    cx.notify();
                }
                _ => {}
            }),
            // The picker's keys, before the composer's bindings take them.
            cx.intercept_keystrokes({
                let this = weak;
                move |event, window, cx| {
                    let taken = this.update(cx, |this, cx| this.mention_key(&event.keystroke, window, cx));
                    if taken.unwrap_or(false) {
                        cx.stop_propagation();
                    }
                }
            }),
        ];
        let greeting = Message::new(Role::Agent, backend.greeting().to_string());
        Self {
            greeting: None,
            backend,
            reconnect: Default::default(),
            default_choice: None,
            models: super::models::cached(),
            custom: None,
            mention: None,
            candidates: None,
            workspace,
            root: None,
            chat: Chat::new(greeting),
            background: Vec::new(),
            unread: HashSet::new(),
            chat_list: None,
            composer,
            too_long: None,
            messages_focus: cx.focus_handle(),
            messages_list: messages_list::new_state(),
            dots: 0,
            _dots_task: None,
            copied: None,
            _copied_task: None,
            open_diffs: HashSet::new(),
            links: Default::default(),
            tracked: None,
            art_gate: crate::art::gate::global(),
            checks: None,
            review: None,
            suggestion: None,
            _subscriptions: subscriptions,
        }
    }

    /// The default backend.
    pub fn backend(&self) -> Arc<dyn AgentBackend> {
        self.backend.clone()
    }

    /// The backend's name, as the header shows it.
    pub fn backend_name(&self) -> String {
        self.backend.name().to_string()
    }

    /// Answers from now on with `backend` (the settings changed), which
    /// is `choice`; an answer under way finishes with the one it started
    /// with, and a chat with a pick of its own keeps it.
    pub fn set_backend(
        &mut self,
        backend: Arc<dyn AgentBackend>,
        choice: Option<super::models::Choice>,
        cx: &mut Context<Self>,
    ) {
        self.backend = backend;
        if choice.is_some() {
            self.default_choice = choice;
        }
        cx.notify();
    }

    /// Asks the installed CLIs for their models, in the background, for
    /// the header's menu.
    pub fn refresh_models(&mut self, cx: &mut Context<Self>) {
        let task = cx.background_spawn(async { super::models::detect() });
        cx.spawn(async move |this, cx| {
            let found = task.await;
            this.update(cx, |this, cx| {
                this.models = Some(found);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.composer.update(cx, |composer, cx| composer.focus(window, cx));
    }

    /// Sends `prompt` in the shown chat as if typed, once the caller (such
    /// as the workspace, which the agent reads) is done; does nothing while
    /// the shown chat waits for an answer.
    pub fn ask(&mut self, prompt: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.ask_with(run::Request::new(prompt), window, cx);
    }

    /// Sends `prompt`, a request for a fresh value of one field of the
    /// active card ([`super::fresh`]): its prompt leaves out the field's
    /// value and the thread, and its answer may set only the field.
    pub fn ask_fresh(
        &mut self,
        prompt: &str,
        request: card::fresh::FreshRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ask_with(run::Request { fresh: Some(request), ..run::Request::new(prompt) }, window, cx);
    }

    /// Sends `prompt`, shown in the chat as `shown` (Review Flagged Cards,
    /// Fix lints).
    pub fn ask_shown(&mut self, prompt: &str, shown: String, window: &mut Window, cx: &mut Context<Self>) {
        let request = run::Request { shown: Some(shown), ..run::Request::new(prompt) };
        self.ask_with(request, window, cx);
    }

    pub fn review_translations(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // AI prompt: review-translations
        self.ask_with(
            run::Request {
                translation_review: true,
                shown: Some("Review translations (read-only)".into()),
                ..run::Request::new(super::translation_review::INSTRUCTIONS)
            },
            window,
            cx,
        );
    }

    /// Sends `prompt` with the set's files `references` (set-relative), as
    /// if referenced with `@` (Lore: Add Creature Types to Pages…).
    pub fn ask_with_files(
        &mut self,
        prompt: &str,
        references: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ask_with(run::Request { references, ..run::Request::new(prompt) }, window, cx);
    }

    fn ask_with(&mut self, request: run::Request, window: &mut Window, cx: &mut Context<Self>) {
        if self.chat.run.is_some() {
            return;
        }
        cx.defer_in(window, move |this, window, cx| this.start(None, request, window, cx));
    }

    /// Switches to the project at `root` and its latest chat, stopping the
    /// answers about the previous one: they would write into the set now
    /// open.
    pub fn set_project(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        self.open_chats(root, None, cx);
    }

    /// Keep the mode's chat history, but greet the player in a new chat.
    pub fn open_play_chats(&mut self, root: PathBuf, greeting: &'static str, cx: &mut Context<Self>) {
        self.open_chats(root, Some(greeting), cx);
    }

    fn open_chats(&mut self, root: PathBuf, play_greeting: Option<&'static str>, cx: &mut Context<Self>) {
        if self.root.as_ref() == Some(&root) {
            return;
        }
        self.stop_all(cx);
        self.unread.clear();
        self.greeting = play_greeting;
        let latest = if play_greeting.is_none() { super::threads::list(&root).into_iter().next() } else { None };
        self.root = Some(root);
        match latest {
            Some(chat) => self.open_chat(&chat.id, cx),
            None => self.new_chat(cx),
        }
        self.suggestion = None;
        self.refresh_memory(cx);
    }

    fn relative<'a>(&self, path: &'a Path) -> std::borrow::Cow<'a, str> {
        match &self.root {
            Some(root) => card::paths::rel(root, path).into(),
            None => path.to_string_lossy(),
        }
    }

    fn render_chip(&self, id: (usize, usize), applied: &Applied, cx: &mut Context<Self>) -> Stateful<Div> {
        let colors = theme::colors(cx);
        let rel = self.relative(&applied.path).into_owned();
        div()
            .id(("chip", id.0 * 1000 + id.1))
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .px_1p5()
            .py_0p5()
            .rounded(px(4.))
            .border_1()
            .border_color(colors.border)
            .bg(colors.element_background)
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(colors.text_muted)
            .cursor_pointer()
            .hover(|el| el.bg(colors.ghost_element_hover).text_color(colors.text))
            .child(div().text_color(colors.border_focused).child(match applied.verb {
                "Created" => "+",
                "Copied" => "⧉",
                "Updated" | "Changed" => "✎",
                "Generating art for" => "✦",
                "Renamed" | "Moved" => "⇄",
                "Made" => "+",
                "Restored" => "↺",
                "Commented on" => "✎",
                _ => "→",
            }))
            .child(format!("{} {}", applied.verb, self.relative(&applied.path)))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.workspace.update(cx, |workspace, cx| workspace.open_set_file(&rel, window, cx)).ok();
            }))
    }

    /// Undoes what message `ix` (an agent reply) changed.
    fn undo(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(message) = self.chat.messages.get(ix).filter(|message| !message.undone) else { return };
        let mut applied = message.applied.clone();
        let undone = self
            .workspace
            .update(cx, |workspace, cx| workspace.undo_agent_reply(&mut applied, window, cx))
            .unwrap_or(0);
        // Nothing could be: the status bar says why, and it can be tried again.
        if undone == 0 {
            return cx.notify();
        }
        if let Some(message) = self.chat.messages.get_mut(ix) {
            message.undone = true;
            message.applied = applied;
            let root = self.root.clone().unwrap_or_default();
            super::review::decide(&mut message.review, &root, |_| false, true);
        }
        let note = format!("Undid that reply ({undone} file{}).", if undone == 1 { "" } else { "s" });
        self.chat.messages.push(Message::new(Role::Agent, note));
        self.save_chat();
        self.scroll_to_bottom();
        cx.notify();
    }

    /// Makes what the Undo of message `ix` took back again, and says what it
    /// couldn't.
    fn redo(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(message) = self.chat.messages.get(ix).filter(|message| message.undone) else { return };
        let mut applied = message.applied.clone();
        let redone = self.workspace.update(cx, |workspace, cx| workspace.redo_agent_reply(&mut applied, window, cx));
        let Ok(Some(redone)) = redone else { return cx.notify() };
        if let Some(message) = self.chat.messages.get_mut(ix).filter(|_| redone.done > 0) {
            message.undone = false;
            message.applied = applied;
        }
        let files = crate::ui::count(redone.done, "file", "files");
        let left = redone.left.join(", ");
        let note = match (redone.done, redone.left.is_empty()) {
            (_, true) => format!("Redid that reply ({files})."),
            (0, false) => format!("Couldn't redo that reply: {left}."),
            (_, false) => format!("Redid that reply ({files}). Left as it is now: {left}."),
        };
        self.chat.messages.push(Message::new(Role::Agent, note));
        self.save_chat();
        self.scroll_to_bottom();
        cx.notify();
    }

    /// Tests: ↶ Undo this reply under the shown chat's last answer that
    /// changed something.
    #[cfg(test)]
    pub fn undo_last(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let undoable = |message: &Message| !message.undone && !message.applied.is_empty();
        let ix = self.chat.messages.iter().rposition(undoable).expect("an answer to undo");
        self.undo(ix, window, cx);
    }

    /// Tests: ↷ Redo under the shown chat's last answer undone.
    #[cfg(test)]
    pub fn redo_last(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ix = self.chat.messages.iter().rposition(|message| message.undone).expect("an answer to redo");
        self.redo(ix, window, cx);
    }

    /// Tests: what the shown chat's messages but the person's say.
    #[cfg(test)]
    pub fn said(&self) -> Vec<String> {
        let own = self.chat.messages.iter().filter(|message| message.role != Role::User);
        own.map(|message| message.text.to_string()).collect()
    }

    fn render_undo(&self, ix: usize, message: &Message, cx: &mut Context<Self>) -> Option<AnyElement> {
        // Once all of it is written.
        if self.applying_label(ix).is_some() {
            return None;
        }
        let undoable = message.applied.iter().any(|applied| {
            matches!(applied.verb, "Created" | "Copied")
                || applied.before.is_some()
                || !applied.moved.is_empty()
                || applied.play.is_some()
        });
        if !undoable {
            return None;
        }
        let colors = theme::colors(cx);
        let el = div()
            .id(("undo", ix))
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .px_1p5()
            .py_0p5()
            .rounded(px(4.))
            .text_size(theme::TEXT_UI_SM_SIZE);
        Some(if message.undone {
            let redo = message.applied.iter().any(|applied| applied.back.is_some());
            el.text_color(colors.text_placeholder)
                .child("↶ Undone")
                .when(redo, |el| {
                    el.child("·").child(
                        div()
                            .id(("redo", ix))
                            .px_1p5()
                            .rounded(px(4.))
                            .border_1()
                            .border_color(colors.border)
                            .text_color(colors.text_muted)
                            .cursor_pointer()
                            .hover(|el| el.bg(colors.ghost_element_hover).text_color(colors.text))
                            .debug_selector(move || format!("agent-redo {ix}"))
                            .child("↷ Redo")
                            .on_click(cx.listener(move |this, _, window, cx| this.redo(ix, window, cx))),
                    )
                })
                .into_any_element()
        } else {
            el.border_1()
                .border_color(colors.border)
                .text_color(colors.text_muted)
                .cursor_pointer()
                .hover(|el| el.bg(colors.ghost_element_hover).text_color(colors.text))
                .debug_selector(move || format!("agent-undo {ix}"))
                .child("↶ Undo this reply")
                .on_click(cx.listener(move |this, _, window, cx| this.undo(ix, window, cx)))
                .into_any_element()
        })
    }

    /// Shows the end of the chat: its latest message, and the answer
    /// being written.
    pub(super) fn scroll_to_bottom(&self) {
        self.messages_list.scroll_to_end();
    }

    fn render_message(&self, ix: usize, message: &Message, reconnect: bool, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        // An answer's changes list shows what its chips would.
        let shown = if message.review.is_empty() { message.applied.as_slice() } else { &[] };
        let chips: Vec<_> = shown
            .iter()
            .enumerate()
            .map(|(chip, applied)| {
                // An update's changed fields, compactly, under its chip.
                div()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .max_w_full()
                    .child(self.render_chip((ix, chip), applied, cx))
                    .children(applied.changes.iter().take(MAX_CHANGES_SHOWN).enumerate().map(|(line, change)| {
                        let id = ("chip-change", (ix * 1000 + chip) * 100 + line);
                        div().pl_2().text_size(theme::TEXT_UI_SM_SIZE).child(text::literal(
                            id,
                            change,
                            colors.text_muted,
                            cx,
                        ))
                    }))
                    .when(applied.changes.len() > MAX_CHANGES_SHOWN, |el| {
                        el.child(
                            div()
                                .pl_2()
                                .text_size(theme::TEXT_UI_SM_SIZE)
                                .text_color(colors.text_placeholder)
                                .child(format!("and {} more", applied.changes.len() - MAX_CHANGES_SHOWN)),
                        )
                    })
            })
            .collect();
        let undo = self.render_undo(ix, message, cx);
        let review = self.render_review(ix, message, cx);
        let similar = self.render_similar(ix, message, cx);
        let copy = self.render_copy(ix, format!("message-{ix}").into(), cx);
        let setup = self.render_reply_setup_link(ix, message, cx);
        let references = self.render_references(ix, message, cx);
        let context = self.render_context(ix, message, cx);
        // A big answer carried out directly, while it is written.
        let applying = self
            .applying_label(ix)
            .filter(|_| message.review.is_empty())
            .map(|label| div().mt_1().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(label));
        let linked = (message.role == Role::Agent)
            .then(|| (self.linked_markdown(ix, &message.text, cx), self.workspace.clone()));
        let el = bubble(ix, message.role, &message.text, Some(copy), linked, cx)
            .when_some(similar, |el, similar| el.child(similar))
            .when_some(review, |el, review| el.child(review))
            .when(!chips.is_empty(), |el| el.child(div().flex().flex_row().flex_wrap().gap_1().mt_1().children(chips)))
            .when_some(undo, |el, undo| el.child(div().flex().mt_1().child(undo)))
            .children(applying)
            .children(references)
            .children(message.note.as_ref().map(|note| {
                div().mt_0p5().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(note.clone())
            }))
            .children(message.filter_notice.as_ref().map(|note| {
                div().mt_1().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.error).child(note.clone())
            }))
            .children(setup)
            .children(context)
            .when(reconnect, |el| el.child(self.render_reconnect(cx)));
        text::with_menu(el, ix, cx)
    }

    /// The answer while it is on its way: the text so far and the dots.
    fn render_pending(&self, run: &run::Run, cx: &mut Context<Self>) -> Stateful<Div> {
        if let Some(approval) = &run.filter_approval {
            return approval.render(cx);
        }
        let colors = theme::colors(cx);
        let text = actions::visible_text(&run.streamed);
        let dots = div().flex().flex_row().items_center().gap_1().children((0..3).map(|dot| {
            let lit = self.dots % 4 == dot;
            div().size(px(6.)).rounded_full().bg(colors.text_muted).opacity(if lit { 1.0 } else { 0.3 })
        }));
        let label = if run.searching {
            "Looking for similar real cards on Scryfall"
        } else if run.reviewing {
            "Reviewing the answer"
        } else if let Some(round) = &run.round {
            round.as_str()
        } else if let Some(repair) = &run.repair {
            repair.as_str()
        } else if text.is_empty()
            && let Some(tools) = &run.tools
        {
            tools.as_str()
        } else if text.is_empty() && run.streamed.is_empty() {
            "Thinking"
        } else if text.len() < run.streamed.trim().len() {
            "Preparing changes"
        } else {
            "Writing"
        };
        let status = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(colors.text_placeholder)
            .child(dots)
            // A round's status is in the run's strip, above the composer.
            .when(run.round.is_none(), |el| el.child(self.pending_status(run, label)));
        let el = if text.is_empty() {
            div().id("agent-pending")
        } else {
            let linked = Some((self.linked_pending(text, cx), self.workspace.clone()));
            bubble(usize::MAX, Role::Agent, text, None, linked, cx)
        };
        el.child(div().mt_1().child(status))
    }
}

/// A message's label (with `copy` beside it, shown on hover) and bubble;
/// its text is selectable ([`text`]): an agent's as Markdown, the rest
/// as written. `linked`: the text as Markdown with its card links, which
/// open in the workspace ([`links`]).
fn bubble(
    ix: usize,
    role: Role,
    text: &str,
    copy: Option<Stateful<Div>>,
    linked: Option<(String, WeakEntity<Workspace>)>,
    cx: &App,
) -> Stateful<Div> {
    let colors = theme::colors(cx);
    let user = role == Role::User;
    let color = match role {
        Role::Error => colors.error,
        _ => colors.text,
    };
    let label = div()
        .flex()
        .flex_row()
        .items_center()
        .gap_1()
        .mb_0p5()
        .when(user, |el| el.flex_row_reverse())
        .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(match role {
            Role::User => "You",
            Role::Agent => "Agent",
            Role::Error => "Error",
        }))
        .children(copy);
    div()
        .id(("message", ix))
        .debug_selector(move || format!("agent-message {ix}"))
        .group(SharedString::from(format!("message-{ix}")))
        .flex()
        .flex_col()
        .when(user, |el| el.items_end())
        .child(label)
        .when(!text.is_empty(), |el| {
            el.child(
                div()
                    .id(("message-box", ix))
                    .max_w(relative(0.92))
                    .px_2()
                    .py_1p5()
                    .rounded(px(6.))
                    .text_size(theme::TEXT_UI_SIZE)
                    .line_height(relative(1.45))
                    .when(user, |el| el.bg(colors.ghost_element_selected))
                    .when(role == Role::Agent, |el| {
                        el.bg(colors.element_background).border_1().border_color(colors.border_variant)
                    })
                    .child(match linked {
                        Some((markdown, workspace)) => {
                            self::text::linked_view(("message-text", ix), markdown, color, workspace, cx)
                        }
                        None => {
                            let markdown = super::mana_text::to_markdown(text, role != Role::Agent);
                            self::text::view(("message-text", ix), markdown, color, cx)
                        }
                    })
                    .test_support(),
            )
        })
}

impl Render for AgentPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let waiting = self.chat.run.is_some() || self.chat.deferred.is_some();
        // While a request is under way, Send queues the message ([`queue`]).
        let queues = self.chat.answering();
        let button = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .px_2()
                .py_0p5()
                .rounded(px(4.))
                .border_1()
                .border_color(colors.border)
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(colors.text)
                .cursor_pointer()
                .hover(|el| el.bg(colors.ghost_element_hover))
                .child(label)
                .test_support()
        };
        let send = button("agent-send", if queues { "Queue ⏎" } else { "Send ⏎" })
            .on_click(cx.listener(|this, _, window, cx| this.send(window, cx)));
        let stop =
            waiting.then(|| button("agent-stop", "■ Stop").on_click(cx.listener(|this, _, _, cx| this.stop(cx))));
        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(colors.panel_background)
            .child(self.render_header(cx))
            .children(self.render_custom(cx))
            .children(self.render_chat_list(cx))
            .child(
                div()
                    .id("agent-messages")
                    .key_context("AgentMessages")
                    .track_focus(&self.messages_focus)
                    .on_mouse_down(MouseButton::Left, {
                        let focus = self.messages_focus.clone();
                        move |_, window, cx| window.focus(&focus, cx)
                    })
                    .on_action(|_: &gpui_kit::component::input::Copy, window, cx| {
                        let text = gpui_kit::base::TextSelection::selected_text(window, cx);
                        match text.trim() {
                            "" => cx.propagate(),
                            text => cx.write_to_clipboard(ClipboardItem::new_string(text.to_string())),
                        }
                    })
                    .flex_1()
                    .min_h_0()
                    .child(self.render_messages_list(cx)),
            )
            .children(self.render_job(cx))
            .children(self.render_setup_banner(cx))
            .children(self.render_queue(cx))
            .children(self.render_memory(cx))
            .child(
                div()
                    .p_2()
                    .border_t_1()
                    .border_color(colors.border_variant)
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .children(self.render_mention(cx))
                    .child(crate::textarea_keys::textarea(&self.composer))
                    .children(
                        self.too_long
                            .clone()
                            .map(|note| div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.error).child(note)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            // Keep Stop and Queue together below the hint in a narrow dock.
                            .flex_wrap()
                            .gap_1()
                            .items_center()
                            .justify_between()
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .text_color(colors.text_placeholder)
                            .child(format!(
                                "{} {} · {} new line",
                                crate::keys::label("enter"),
                                if queues { "queue" } else { "send" },
                                crate::keys::label("shift-enter")
                            ))
                            .child(div().flex().flex_row().flex_none().gap_1().children(stop).child(send)),
                    ),
            )
    }
}
