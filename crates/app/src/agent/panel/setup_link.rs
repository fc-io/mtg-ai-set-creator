//! "No AI connected": while the backend is the stub, a slim banner above
//! the composer, and a link under each of the stub's replies, open the
//! Connect an AI page ([`crate::setup`]).

use gpui_kit::*;

use super::{AgentPanel, Message, Role};
use crate::theme;
use crate::workspace::SetUpAi;

impl AgentPanel {
    /// Whether the banner shows: the backend is the stub.
    pub(super) fn shows_setup_banner(&self) -> bool {
        crate::setup::show_agent_banner(self.backend.name())
    }

    pub(super) fn render_setup_banner(&self, cx: &App) -> Option<AnyElement> {
        if !self.shows_setup_banner() {
            return None;
        }
        let colors = theme::colors(cx);
        Some(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_x_1()
                .px_3()
                .py_1p5()
                .border_t_1()
                .border_color(colors.border_variant)
                .bg(colors.editor_background)
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(colors.text_muted)
                .child("No AI connected — the built-in helper only understands simple commands.")
                .child(link("agent-setup-banner".into(), cx))
                .into_any_element(),
        )
    }

    /// The link under a reply of the stub's.
    pub(super) fn render_reply_setup_link(&self, ix: usize, message: &Message, cx: &App) -> Option<AnyElement> {
        (message.role == Role::Agent && crate::setup::show_agent_banner(&message.backend))
            .then(|| div().mt_1().child(link(("agent-setup-reply", ix).into(), cx)).into_any_element())
    }
}

fn link(id: ElementId, cx: &App) -> impl IntoElement + use<> {
    let colors = theme::colors(cx);
    div()
        .id(id)
        .text_size(theme::TEXT_UI_SM_SIZE)
        .text_color(colors.border_focused)
        .cursor_pointer()
        .hover(|el| el.underline())
        .child("Set up an AI →")
        .on_click(|_, window, cx| window.dispatch_action(Box::new(SetUpAi), cx))
        .test_support()
}
