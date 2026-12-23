//! A Codex token failure in the chat offers browser sign-in. Only an
//! explicit click runs the configured CLI. No sign-in output, login URL
//! or UI state goes into the chat or the set.

use std::time::Duration;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{AgentPanel, Message, Role};
use crate::theme;

/// The CLI login is shared by the panel's chats. Dropping the task also
/// cancels the guarded child process.
#[derive(Default)]
pub(super) enum Reconnect {
    #[default]
    Ready,
    Waiting {
        _task: Task<()>,
    },
    Done,
    Failed,
    Missing,
}

/// Both the JSON event and stderr paths in codex_cli::Events::finish.
/// Older saved errors have no backend field. Never match a quoted error in
/// a user message, an assistant's answer, or a different CLI's failure.
fn needs_login(message: &Message) -> bool {
    if message.role != Role::Error {
        return false;
    }
    let Some(detail) = message
        .text
        .strip_prefix("The agent failed: Codex: ")
        .or_else(|| message.text.strip_prefix("The agent failed: the Codex CLI failed: "))
    else {
        return false;
    };
    let detail = detail.to_ascii_lowercase();
    detail.contains("refresh_token_revoked")
        || detail.contains("refresh_token_expired")
        || detail.contains("refresh_token_reused")
        || (detail.contains("refresh token")
            && ["revoked", "expired", "already been used", "sign in again"].iter().any(|s| detail.contains(s)))
}

/// Only the latest failure needs a button. A stopped multi-round job
/// appends a local Continue note after its error.
pub(super) fn target(messages: &[Message]) -> Option<usize> {
    let ix = messages.iter().rposition(|m| m.role != Role::Agent || !m.backend.is_empty())?;
    needs_login(&messages[ix]).then_some(ix)
}

impl Reconnect {
    pub(super) fn on_reply(&mut self, messages: &[Message], cx: &mut App) {
        if !messages.iter().any(needs_login) {
            return;
        }
        crate::setup::codex_needs_login(cx);
        if !matches!(self, Self::Waiting { .. }) {
            *self = Self::Ready;
        }
    }
}

async fn login() -> Reconnect {
    let Some(bin) = crate::agent::codex_cli::find_codex() else { return Reconnect::Missing };
    let mut command = crate::find_bin::command(&bin);
    command.arg("login");
    // Login owns the browser and credential store. In particular don't
    // show its stderr (which may contain an authorization URL).
    match crate::art::process::run_for(command, Vec::new(), Some(Duration::from_secs(300))).await {
        Ok(_) => Reconnect::Done,
        Err(_) => Reconnect::Failed,
    }
}

impl AgentPanel {
    fn start_login(&mut self, sign_in: impl Future<Output = Reconnect> + Send + 'static, cx: &mut Context<Self>) {
        if matches!(self.reconnect, Reconnect::Waiting { .. }) {
            return;
        }
        let login = cx.background_spawn(sign_in);
        let task = cx.spawn(async move |this, cx| {
            let result = login.await;
            this.update(cx, |this, cx| {
                if matches!(result, Reconnect::Done) {
                    crate::setup::refresh(cx);
                }
                this.reconnect = result;
                cx.notify();
            })
            .ok();
        });
        self.reconnect = Reconnect::Waiting { _task: task };
        cx.notify();
    }

    pub(super) fn render_reconnect(&self, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let button = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .px_2()
                .py_1()
                .rounded(px(4.))
                .border_1()
                .border_color(colors.border_focused)
                .bg(colors.element_background)
                .text_color(colors.text)
                .cursor_pointer()
                .hover(|el| el.bg(colors.ghost_element_hover))
                .child(label)
                .test_support()
        };
        let row = div()
            .mt_1()
            .flex()
            .flex_col()
            .items_start()
            .gap_1()
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(colors.text_muted);
        match self.reconnect {
            Reconnect::Waiting { .. } => row
                .child("Sign in through your browser. If it didn’t open, cancel and run codex login in Terminal.")
                .child(button("agent-cancel-login", "Cancel sign-in").on_click(cx.listener(|this, _, _, cx| {
                    this.reconnect = Reconnect::Ready;
                    cx.notify();
                }))),
            Reconnect::Done => row.text_color(colors.text_accent).child(if self.chat.job.is_some() {
                "Codex reconnected. Choose Continue to resume."
            } else {
                "Codex reconnected. Send your message again."
            }),
            Reconnect::Missing => {
                row.child("Codex CLI not found.").child(super::setup_link::link("agent-login-setup".into(), cx))
            }
            Reconnect::Ready | Reconnect::Failed => row
                .when(matches!(self.reconnect, Reconnect::Failed), |el| {
                    el.child("Couldn’t sign in. Try again or run codex login in Terminal.")
                })
                .child(button("agent-reconnect-codex", "Reconnect Codex").on_click(cx.listener(|this, _, _, cx| {
                    this.start_login(login(), cx);
                }))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Gate, panel};
    use super::{Message, Reconnect, Role, needs_login, target};
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{TestAppContext, VisualTestContext};
    use std::sync::Arc;

    const REVOKED: &str = "The agent failed: Codex: Your access token could not be refreshed because your refresh token was revoked. Please log out and sign in again.";

    #[test]
    fn only_a_codex_refresh_failure_offers_login() {
        for text in [
            REVOKED,
            "The agent failed: the Codex CLI failed: error: refresh_token_reused",
            "The agent failed: Codex: Your refresh token has expired.",
        ] {
            assert!(needs_login(&Message::new(Role::Error, text)));
        }
        for text in [
            "The agent failed: Codex: network timeout",
            "The agent failed: Codex: rate limit exceeded",
            "The agent failed: Codex: unable to refresh token: offline",
            "The agent failed: Claude: refresh token was revoked",
            "Couldn't apply that: refresh_token_expired",
        ] {
            assert!(!needs_login(&Message::new(Role::Error, text)));
        }
        for role in [Role::User, Role::Agent] {
            assert!(!needs_login(&Message::new(role, REVOKED)));
        }
    }

    #[test]
    fn a_job_note_keeps_the_link_but_another_request_supersedes_it() {
        let mut messages =
            vec![Message::new(Role::Error, REVOKED), Message::new(Role::Agent, "Stopped. Continue to retry.")];
        assert_eq!(target(&messages), Some(0));
        messages.push(Message::new(Role::User, "Try again"));
        assert_eq!(target(&messages), None);
        messages.push(Message::new(Role::Error, REVOKED));
        assert_eq!(target(&messages), Some(3));
    }

    #[gpui_kit::test]
    fn login_is_cancellable_and_failure_allows_retry_without_editing_the_chat(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (panel, cx) = panel(&Arc::new(Gate::default()), dir.path(), cx);
        let drawn = |id: &'static str, cx: &mut VisualTestContext| {
            cx.run_until_parked();
            cx.update(|window, cx| window.render_frame(cx));
            cx.update(|window, _| window.try_find(id).is_some())
        };
        panel.update(cx, |this, cx| {
            let error = Message::new(Role::Error, REVOKED);
            this.reconnect = Reconnect::Done;
            this.reconnect.on_reply(std::slice::from_ref(&error), cx);
            assert!(matches!(this.reconnect, Reconnect::Ready));
            this.chat.messages.push(error);
            cx.notify();
        });
        assert!(drawn("agent-reconnect-codex", cx));
        panel.update(cx, |this, cx| {
            this.start_login(std::future::pending(), cx);
            this.start_login(async { panic!("duplicate login") }, cx);
        });
        assert!(drawn("agent-cancel-login", cx));
        assert!(!drawn("agent-reconnect-codex", cx));
        cx.update(|window, cx| window.click("agent-cancel-login", cx));
        assert!(drawn("agent-reconnect-codex", cx));
        panel.update(cx, |this, cx| this.start_login(async { Reconnect::Failed }, cx));
        assert!(drawn("agent-reconnect-codex", cx));
        panel.read_with(cx, |this, _| assert!(matches!(this.reconnect, Reconnect::Failed)));
        panel.update(cx, |this, cx| {
            this.reconnect = Reconnect::Done;
            cx.notify();
        });
        assert!(!drawn("agent-reconnect-codex", cx));
        assert_eq!(super::super::tests::texts(&panel, cx), [REVOKED]);
    }
}
