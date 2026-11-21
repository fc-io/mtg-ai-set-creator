//! The agent panel in the right dock: the thread's messages, newest at the
//! bottom, and the composer, where enter sends.

use std::sync::Arc;

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{AgentBackend, AgentReply};
use crate::theme;
use crate::workspace::Workspace;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    User,
    Agent,
    Error,
}

struct Message {
    role: Role,
    text: SharedString,
}

pub struct AgentPanel {
    backend: Arc<dyn AgentBackend>,
    workspace: WeakEntity<Workspace>,
    messages: Vec<Message>,
    composer: Entity<InputState>,
    scroll: ScrollHandle,
    pending: Option<Task<()>>,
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
            InputState::new(window, cx).placeholder("Ask the agent… (try “help”)")
        });
        let subscriptions = vec![cx.subscribe_in(
            &composer,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    this.send(window, cx);
                }
            },
        )];
        Self {
            backend,
            workspace,
            messages: vec![Message {
                role: Role::Agent,
                text: "Hi! I can create and edit cards in this set. Say “help” to see what I understand."
                    .into(),
            }],
            composer,
            scroll: ScrollHandle::new(),
            pending: None,
            _subscriptions: subscriptions,
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.composer.update(cx, |composer, cx| composer.focus(window, cx));
    }

    /// Sends the composer's text to the backend, and carries out the
    /// actions of its reply.
    fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let message = self.composer.read(cx).value().trim().to_string();
        if message.is_empty() || self.pending.is_some() {
            return;
        }
        self.composer
            .update(cx, |composer, cx| composer.set_value("", window, cx));
        self.messages.push(Message {
            role: Role::User,
            text: message.clone().into(),
        });
        let Some(context) = self
            .workspace
            .read_with(cx, |workspace, cx| workspace.agent_context(cx))
            .ok()
        else {
            return;
        };
        let reply = self.backend.reply(context, message);
        let reply = cx.background_spawn(reply);
        self.pending = Some(cx.spawn_in(window, async move |this, cx| {
            let reply = reply.await;
            this.update_in(cx, |this, window, cx| {
                this.pending = None;
                this.receive(reply, window, cx);
            })
            .ok();
        }));
        self.scroll.scroll_to_bottom();
        cx.notify();
    }

    fn receive(
        &mut self,
        reply: anyhow::Result<AgentReply>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match reply {
            Ok(reply) => {
                self.messages.push(Message {
                    role: Role::Agent,
                    text: reply.text.into(),
                });
                let result = self.workspace.update(cx, |workspace, cx| {
                    workspace.apply_agent_actions(reply.actions, window, cx)
                });
                if let Ok(Err(err)) = result {
                    self.messages.push(Message {
                        role: Role::Error,
                        text: format!("Couldn't apply that: {err}").into(),
                    });
                }
            }
            Err(err) => self.messages.push(Message {
                role: Role::Error,
                text: format!("The agent failed: {err}").into(),
            }),
        }
        // Opening a card moves the focus to it; keep the conversation going.
        self.focus(window, cx);
        self.scroll.scroll_to_bottom();
        cx.notify();
    }

    fn render_message(&self, ix: usize, message: &Message, cx: &App) -> impl IntoElement {
        let colors = theme::colors(cx);
        let user = message.role == Role::User;
        div()
            .id(("message", ix))
            .flex()
            .flex_col()
            .when(user, |el| el.items_end())
            .child(
                div()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(colors.text_placeholder)
                    .mb_0p5()
                    .child(match message.role {
                        Role::User => "You",
                        Role::Agent => "Agent",
                        Role::Error => "Error",
                    }),
            )
            .child(
                div()
                    .max_w(relative(0.92))
                    .px_2()
                    .py_1p5()
                    .rounded(px(6.))
                    .text_size(theme::TEXT_UI_SIZE)
                    .line_height(relative(1.45))
                    .when(user, |el| {
                        el.bg(colors.ghost_element_selected)
                            .text_color(colors.text)
                    })
                    .when(message.role == Role::Agent, |el| {
                        el.bg(colors.element_background)
                            .border_1()
                            .border_color(colors.border_variant)
                            .text_color(colors.text)
                    })
                    .when(message.role == Role::Error, |el| {
                        el.text_color(colors.error)
                    })
                    .children(
                        message
                            .text
                            .split('\n')
                            .map(|line| div().child(line.replace("**", "")))
                            .collect::<Vec<_>>(),
                    ),
            )
    }
}

impl Render for AgentPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let messages: Vec<_> = self
            .messages
            .iter()
            .enumerate()
            .map(|(ix, message)| self.render_message(ix, message, cx).into_any_element())
            .collect();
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
                    .child(div().text_color(colors.text).child("Agent"))
                    .child(
                        div()
                            .text_color(colors.text_placeholder)
                            .child(self.backend.name().to_string()),
                    ),
            )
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
                    .when(self.pending.is_some(), |el| {
                        el.child(
                            div()
                                .text_size(theme::TEXT_UI_SM_SIZE)
                                .text_color(colors.text_placeholder)
                                .child("Thinking…"),
                        )
                    }),
            )
            .child(
                div()
                    .p_2()
                    .border_t_1()
                    .border_color(colors.border_variant)
                    .child(Input::new(&self.composer)),
            )
    }
}
