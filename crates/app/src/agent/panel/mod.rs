//! The agent panel in the right dock: the thread's messages, newest at the
//! bottom, and the composer, where enter sends and shift-enter starts a new
//! line. While the backend answers, its text streams into the thread with
//! animated dots, and Stop cancels it. What the answer changed shows as
//! chips ("Created card/ember_hound.toml") that open the card. Each set
//! keeps its chats on disk ([`super::threads`]); the header starts a new
//! one and lists the past ones ([`chats`]).

mod balance;
mod chats;
mod review;
mod run;
#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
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
    /// The reply's changes waiting to be accepted or rejected.
    review: Vec<super::review::ReviewItem>,
    /// Real cards a balance check found.
    similar: Vec<super::scryfall::RealCard>,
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
}

impl Chat {
    fn new(greeting: Message) -> Self {
        Self { id: None, created: 0, messages: vec![greeting], run: None }
    }

    fn is(&self, id: &str) -> bool {
        self.id.as_deref() == Some(id)
    }
}

pub struct AgentPanel {
    backend: Arc<dyn AgentBackend>,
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
    scroll: ScrollHandle,
    dots: usize,
    _dots_task: Option<Task<()>>,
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
            TextareaState::new(window, cx).placeholder("Ask the agent…").submit_on_enter(true).auto_grow(1, 8)
        });
        let subscriptions = vec![cx.subscribe_in(&composer, window, |this, _, event: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { shift: false, .. } = event {
                this.send(window, cx);
            }
        })];
        let greeting = Message::new(Role::Agent, backend.greeting().to_string());
        Self {
            backend,
            workspace,
            root: None,
            chat: Chat::new(greeting),
            background: Vec::new(),
            unread: HashSet::new(),
            chat_list: None,
            composer,
            scroll: ScrollHandle::new(),
            dots: 0,
            _dots_task: None,
            _subscriptions: subscriptions,
        }
    }

    /// The backend's name, as the header shows it.
    pub fn backend_name(&self) -> String {
        self.backend.name().to_string()
    }

    /// Answers from now on with `backend` (the settings changed); an
    /// answer under way finishes with the one it started with.
    pub fn set_backend(&mut self, backend: Arc<dyn AgentBackend>, cx: &mut Context<Self>) {
        self.backend = backend;
        cx.notify();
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
        if self.root.as_ref() == Some(&root) {
            return;
        }
        self.stop_all(cx);
        self.unread.clear();
        let latest = super::threads::list(&root).into_iter().next();
        self.root = Some(root);
        match latest {
            Some(chat) => self.open_chat(&chat.id, cx),
            None => self.new_chat(cx),
        }
    }

    fn relative<'a>(&self, path: &'a Path) -> std::borrow::Cow<'a, str> {
        match &self.root {
            Some(root) => path.strip_prefix(root).unwrap_or(path).to_string_lossy(),
            None => path.to_string_lossy(),
        }
    }

    fn render_chip(&self, id: (usize, usize), applied: &Applied, cx: &mut Context<Self>) -> Stateful<Div> {
        let colors = theme::colors(cx);
        let path = applied.path.clone();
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
                "Updated" => "✎",
                "Generating art for" => "✦",
                _ => "→",
            }))
            .child(format!("{} {}", applied.verb, self.relative(&applied.path)))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.workspace.update(cx, |workspace, cx| workspace.open_path(path.clone(), window, cx)).ok();
            }))
    }

    /// Undoes what message `ix` (an agent reply) changed.
    fn undo(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(message) = self.chat.messages.get(ix).filter(|message| !message.undone) else { return };
        let applied = message.applied.clone();
        let undone =
            self.workspace.update(cx, |workspace, cx| workspace.undo_agent_reply(&applied, window, cx)).unwrap_or(0);
        if let Some(message) = self.chat.messages.get_mut(ix) {
            message.undone = true;
            let root = self.root.clone().unwrap_or_default();
            super::review::decide(&mut message.review, &root, |_| false, true);
        }
        let note = format!("Undid that reply ({undone} file{}).", if undone == 1 { "" } else { "s" });
        self.chat.messages.push(Message::new(Role::Agent, note));
        self.save_chat();
        self.scroll.scroll_to_bottom();
        cx.notify();
    }

    fn render_undo(&self, ix: usize, message: &Message, cx: &mut Context<Self>) -> Option<AnyElement> {
        let undoable = message.applied.iter().any(|applied| applied.verb == "Created" || applied.before.is_some());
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
            el.text_color(colors.text_placeholder).child("↶ Undone").into_any_element()
        } else {
            el.border_1()
                .border_color(colors.border)
                .text_color(colors.text_muted)
                .cursor_pointer()
                .hover(|el| el.bg(colors.ghost_element_hover).text_color(colors.text))
                .child("↶ Undo this reply")
                .on_click(cx.listener(move |this, _, window, cx| this.undo(ix, window, cx)))
                .into_any_element()
        })
    }

    fn render_message(&self, ix: usize, message: &Message, cx: &mut Context<Self>) -> Stateful<Div> {
        let colors = theme::colors(cx);
        let chips: Vec<_> = message
            .applied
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
                    .children(applied.changes.iter().take(MAX_CHANGES_SHOWN).map(|change| {
                        let line = if super::mana_text::has_symbols(change) {
                            super::mana_text::line(change, px(12.))
                        } else {
                            div().child(change.clone())
                        };
                        line.pl_2().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted)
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
        bubble(ix, message.role, &message.text, cx)
            .when_some(similar, |el, similar| el.child(similar))
            .when_some(review, |el, review| el.child(review))
            .when(!chips.is_empty(), |el| el.child(div().flex().flex_row().flex_wrap().gap_1().mt_1().children(chips)))
            .when_some(undo, |el, undo| el.child(div().flex().mt_1().child(undo)))
    }

    /// The answer while it is on its way: the text so far and the dots.
    fn render_pending(&self, run: &run::Run, cx: &App) -> Stateful<Div> {
        let colors = theme::colors(cx);
        let text = actions::visible_text(&run.streamed);
        let dots = div().flex().flex_row().items_center().gap_1().children((0..3).map(|dot| {
            let lit = self.dots % 4 == dot;
            div().size(px(6.)).rounded_full().bg(colors.text_muted).opacity(if lit { 1.0 } else { 0.3 })
        }));
        let status = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(colors.text_placeholder)
            .child(dots)
            .child(if run.searching {
                "Looking for similar real cards on Scryfall"
            } else if text.is_empty() && run.streamed.is_empty() {
                "Thinking"
            } else if text.len() < run.streamed.trim().len() {
                "Preparing changes"
            } else {
                "Writing"
            });
        let el = if text.is_empty() { div().id("agent-pending") } else { bubble(usize::MAX, Role::Agent, text, cx) };
        el.child(div().mt_1().child(status))
    }
}

/// A message's label and bubble.
fn bubble(ix: usize, role: Role, text: &str, cx: &App) -> Stateful<Div> {
    let colors = theme::colors(cx);
    let user = role == Role::User;
    div()
        .id(("message", ix))
        .flex()
        .flex_col()
        .when(user, |el| el.items_end())
        .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).mb_0p5().child(match role {
            Role::User => "You",
            Role::Agent => "Agent",
            Role::Error => "Error",
        }))
        .when(!text.is_empty(), |el| {
            el.child(
                div()
                    .max_w(relative(0.92))
                    .px_2()
                    .py_1p5()
                    .rounded(px(6.))
                    .text_size(theme::TEXT_UI_SIZE)
                    .line_height(relative(1.45))
                    .when(user, |el| el.bg(colors.ghost_element_selected).text_color(colors.text))
                    .when(role == Role::Agent, |el| {
                        el.bg(colors.element_background)
                            .border_1()
                            .border_color(colors.border_variant)
                            .text_color(colors.text)
                    })
                    .when(role == Role::Error, |el| el.text_color(colors.error))
                    .children(
                        text.split('\n')
                            .map(|line| {
                                let line = line.replace("**", "");
                                if super::mana_text::has_symbols(&line) {
                                    super::mana_text::line(&line, px(14.)).min_h(px(8.))
                                } else {
                                    div().min_h(px(8.)).child(line)
                                }
                            })
                            .collect::<Vec<_>>(),
                    ),
            )
        })
}

impl Render for AgentPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let waiting = self.chat.run.is_some();
        let messages: Vec<_> = (0..self.chat.messages.len())
            .map(|ix| self.render_message(ix, &self.chat.messages[ix], cx).into_any_element())
            .collect();
        let button = div()
            .id("agent-send")
            .px_2()
            .py_0p5()
            .rounded(px(4.))
            .border_1()
            .border_color(colors.border)
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(colors.text)
            .cursor_pointer()
            .hover(|el| el.bg(colors.ghost_element_hover))
            .child(if waiting { "■ Stop" } else { "Send ⏎" })
            .on_click(cx.listener(|this, _, window, cx| {
                if this.chat.run.is_some() {
                    this.stop(cx);
                } else {
                    this.send(window, cx);
                }
            }));
        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(colors.panel_background)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .h(px(32.))
                    .px_3()
                    .border_b_1()
                    .border_color(colors.border_variant)
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1()
                            .min_w_0()
                            .child(div().text_color(colors.text).child("Agent"))
                            .child(self.render_chat_buttons(cx)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .text_color(colors.text_placeholder)
                            .child(div().size(px(6.)).rounded_full().bg(colors.border_focused))
                            .child(self.backend.name().to_string()),
                    ),
            )
            .children(self.render_chat_list(cx))
            .child(
                div()
                    .id("agent-messages")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .p_3()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .children(messages)
                    .when_some(self.chat.run.as_ref(), |el, run| el.child(self.render_pending(run, cx))),
            )
            .child(
                div()
                    .p_2()
                    .border_t_1()
                    .border_color(colors.border_variant)
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(Textarea::new(&self.composer))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .text_color(colors.text_placeholder)
                            .child("⏎ send · ⇧⏎ new line")
                            .child(button),
                    ),
            )
    }
}
