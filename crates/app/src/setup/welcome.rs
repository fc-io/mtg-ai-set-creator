//! The empty centre: a card each to connect an AI and GitHub, with why or
//! their status ([`super::welcome_state`]), above the shortcut hints.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::page::OK;
use super::{Welcome, welcome_state};
use crate::theme;
use crate::workspace::{SetUpAi, SetUpGitHub};
use crate::zoom::pt;

const HINTS: &str =
    "⌘N new card · ⌘⇧O set overview · ⌃R switch set · ⌘O open set folder · ⌘B / ⌘R toggle docks · ⌘E preview/TOML";

/// The welcome and the hints.
pub fn render(cx: &App) -> AnyElement {
    let colors = theme::colors(cx);
    let ai = super::ai_status(cx);
    let account = crate::github::account::get(cx);
    let github = account.signed_in.then(|| format!("signed in as {}", account.label()));
    let state = welcome_state(ai.is_some(), github.is_some(), super::first_launch());
    let welcome = match state {
        Welcome::Full => div()
            .flex()
            .flex_col()
            .items_center()
            .gap_3()
            .child(div().text_size(theme::TEXT_UI_SIZE).text_color(colors.text).child("Get started"))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_3()
                    .child(card(
                        "welcome-ai",
                        "Connect an AI",
                        "The agent designs and edits cards, suggests text, writes lore and draws art. It works \
                         with the Codex or Claude CLI you already pay for, or API keys.",
                        ai.map(|line| format!("AI: {line} ✓")),
                        || Box::new(SetUpAi),
                        cx,
                    ))
                    .child(card(
                        "welcome-github",
                        "Connect GitHub",
                        "Back up your sets, share them and design together, and open sets from GitHub.",
                        github.map(|line| format!("GitHub: {line} ✓")),
                        || Box::new(SetUpGitHub),
                        cx,
                    )),
            )
            .into_any_element(),
        Welcome::Collapsed => div()
            .flex()
            .flex_row()
            .gap_2()
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(colors.text_placeholder)
            .child(format!("AI: {} ✓ · GitHub: {} ✓ ·", ai.unwrap_or_default(), account.label()))
            .child(
                div()
                    .id("welcome-set-up")
                    .text_color(colors.border_focused)
                    .cursor_pointer()
                    .hover(|el| el.underline())
                    .child("Set up…")
                    .on_click(|_, window, cx| window.dispatch_action(Box::new(SetUpAi), cx)),
            )
            .into_any_element(),
    };
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_6()
        .bg(colors.editor_background)
        .child(welcome)
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_1()
                .text_color(colors.text_placeholder)
                .text_size(theme::TEXT_UI_SIZE)
                .child("Open a card from the project tree")
                .child(HINTS),
        )
        .into_any_element()
}

/// A card that opens its page: the title, why (or the status once done)
/// and "Set up →".
fn card(
    id: &'static str,
    title: &'static str,
    why: &'static str,
    done: Option<String>,
    action: fn() -> Box<dyn Action>,
    cx: &App,
) -> Stateful<Div> {
    let colors = theme::colors(cx);
    let is_done = done.is_some();
    div()
        .id(id)
        .flex()
        .flex_col()
        .gap_1p5()
        .w(pt(280.))
        .p_4()
        .rounded(px(6.))
        .border_1()
        .border_color(colors.border)
        .bg(colors.panel_background)
        .cursor_pointer()
        .hover(|el| el.border_color(colors.border_focused))
        .on_click(move |_, window, cx| window.dispatch_action(action(), cx))
        .child(div().text_size(theme::TEXT_UI_SIZE).text_color(colors.text).child(title))
        .map(|el| match done {
            Some(status) => el.child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(rgb(OK)).child(status)),
            None => el.child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(why)),
        })
        .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.border_focused).child(if is_done {
            "Details →"
        } else {
            "Set up →"
        }))
}
