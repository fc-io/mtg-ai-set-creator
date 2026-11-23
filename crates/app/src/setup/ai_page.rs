//! The Connect an AI page: what an AI harness is, then a card per way to
//! connect one ([`AiOption`]) with what was found, the steps and buttons.
//! It never installs anything; "Use this" only writes the settings.

use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::*;

use super::page::{self, column, link, status_line};
use super::{AiOption, SetupEvent, SetupView};
use crate::theme;

const INTRO: &str = "The agent designs and edits cards, suggests rules text, writes lore and draws art. It runs \
     on an AI harness: a command-line tool such as OpenAI's Codex or Anthropic's Claude Code that you sign in to \
     with the plan you already pay for. The app runs it for you, inside the set's folder. For art you can also use \
     an API key or a free local model.";

impl SetupView {
    pub(super) fn render_ai(&mut self, cx: &mut Context<Self>) -> Stateful<Div> {
        let colors = theme::colors(cx);
        let found = super::found(cx);
        let in_use = match super::connected_agent(cx) {
            Some(name) => (true, format!("The agent uses {name}.")),
            None => (
                false,
                "No AI connected: the agent is the built-in helper, which only understands simple commands.".into(),
            ),
        };
        let top = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_3()
            .child(div().flex_1().child(status_line(Some(in_use), cx).text_size(theme::TEXT_UI_SIZE)))
            .child(
                Button::new("setup-check")
                    .label(if found.checking { "Checking…" } else { "Check Again" })
                    .ghost()
                    .small()
                    .on_click(cx.listener(|this, _, _, cx| this.check_again(cx))),
            )
            .child(
                Button::new("setup-terminal")
                    .label("Open Terminal")
                    .outline()
                    .small()
                    .on_click(cx.listener(|this, _, _, cx| this.open_terminal(cx))),
            )
            .into_any_element();
        let mut body = vec![top];
        for option in AiOption::ALL {
            let status = status_line(option.status(found.report.as_ref(), self.keys), cx);
            let buttons = self.ai_buttons(option, cx);
            body.push(page::card(option.title(), option.blurb(), option.in_use(), status, option.steps(), buttons, cx));
        }
        body.push(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(colors.text_placeholder)
                        .child("Nothing is installed for you: run the steps in Terminal, then Check Again."),
                )
                .child(
                    link("setup-ai-settings", "More options: Settings ▸ Agent and Art", cx)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(SetupEvent::OpenSettings)))
                        .test_support(),
                )
                .into_any_element(),
        );
        column("setup-ai", super::SetupPage::Ai.title(), INTRO, self.note.clone(), body, cx)
    }

    fn ai_buttons(&self, option: AiOption, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut buttons = Vec::new();
        if let Some(command) = option.install_command() {
            buttons.push(
                Button::new(SharedString::from(format!("setup-copy-{option:?}")))
                    .label("Copy install command")
                    .outline()
                    .small()
                    .on_click(cx.listener(move |this, _, _, cx| this.copy(command, cx)))
                    .into_any_element(),
            );
        }
        if option == AiOption::ApiKeys {
            buttons.push(
                Button::new("setup-keys-settings")
                    .label("Paste a key in Settings…")
                    .outline()
                    .small()
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(SetupEvent::OpenSettings)))
                    .into_any_element(),
            );
        }
        buttons.push(
            Button::new(SharedString::from(format!("setup-use-{option:?}")))
                .label("Use this")
                .primary()
                .small()
                .on_click(cx.listener(move |this, _, _, cx| this.use_option(option, cx)))
                .into_any_element(),
        );
        buttons
    }
}
