//! The empty center: a card each to connect an AI and GitHub, with why or
//! their status ([`super::welcome_state`]), above the shortcut hints.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::page::OK;
use super::{Welcome, welcome_state};
use crate::workspace::{SetUpAi, SetUpGitHub};
use crate::zoom::pt;
use crate::{keys, theme};

/// How wide a card may grow; two side by side, with the gap, need a pane
/// of about two [`CARD_MIN`]s, else they stack.
const CARD_MAX: f32 = 280.;
const CARD_MIN: f32 = 220.;
/// How wide the hints may run before they wrap.
const HINTS_MAX: f32 = 760.;

/// The shortcut hints: keys as the keymap writes them ([`crate::keys`])
/// and what they do.
fn hints() -> Vec<(String, &'static str)> {
    // ⌃R on macOS, as Zed's; Ctrl+R toggles the agent dock elsewhere.
    let switch = if cfg!(target_os = "macos") { "ctrl-r" } else { "alt-secondary-o" };
    vec![
        (keys::label("secondary-n"), "new card"),
        (keys::label("secondary-shift-o"), "set overview"),
        (keys::label(switch), "switch set"),
        (keys::label("secondary-o"), "open set folder"),
        (format!("{} / {}", keys::label("secondary-b"), keys::label("secondary-r")), "toggle docks"),
        (keys::label("secondary-e"), "preview/TOML"),
    ]
}

/// The welcome and the hints.
pub fn render(cx: &App) -> AnyElement {
    let colors = theme::colors(cx);
    let ai = super::ai_status(cx);
    let account = crate::github::account::get(cx);
    let github = account.signed_in.then(|| format!("signed in as {}", account.label()));
    let state = welcome_state(ai.is_some(), github.is_some(), super::first_launch());
    let welcome = match state {
        Welcome::Full => div()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .gap_3()
            .child(div().text_size(theme::TEXT_UI_SIZE).text_color(colors.text).child("Get started"))
            .child(
                // Side by side when both fit, else one above the other.
                div()
                    .w_full()
                    .max_w(pt(CARD_MAX * 2. + 12.))
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .justify_center()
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
            .w_full()
            .flex()
            .flex_row()
            .flex_wrap()
            .justify_center()
            .gap_x_2()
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
    frame(Some(welcome), "Open a card from the project tree", hints(), cx)
}

/// Constructed's empty center: its hints alone, as the editor's.
pub fn render_constructed(cx: &App) -> AnyElement {
    let hints = vec![
        (keys::label("secondary-n"), "new deck"),
        (keys::label("secondary-shift-n"), "new deck collection"),
        (keys::label("secondary-shift-c"), "cards overview"),
        (format!("{} / {}", keys::label("secondary-b"), keys::label("secondary-r")), "toggle docks"),
        (keys::label("secondary-e"), "preview/TOML"),
    ];
    frame(None, "Open a collection's Cards overview or a deck from the project tree", hints, cx)
}

/// Limited's, with no tab open. While no set is added: `get_one`, the
/// buttons that get one.
pub fn render_limited(get_one: Option<AnyElement>, cx: &App) -> AnyElement {
    let hints = vec![
        (format!("{} / {}", keys::label("secondary-b"), keys::label("secondary-r")), "toggle docks"),
        (keys::label("secondary-shift-p"), "command palette"),
    ];
    let lead = match &get_one {
        Some(_) => "Add a set to draft it and play its decks",
        None => "Open a set's Draft Lobby or one of its events from the project tree",
    };
    frame(get_one, lead, hints, cx)
}

fn frame(welcome: Option<AnyElement>, lead: &'static str, hints: Vec<(String, &'static str)>, cx: &App) -> AnyElement {
    let colors = theme::colors(cx);
    div()
        .size_full()
        .overflow_hidden()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_6()
        .px_4()
        .bg(colors.editor_background)
        .children(welcome)
        .child(
            div()
                .w_full()
                .max_w(pt(HINTS_MAX))
                .flex()
                .flex_col()
                .items_center()
                .gap_1()
                .text_color(colors.text_placeholder)
                .text_size(theme::TEXT_UI_SIZE)
                .child(lead)
                // A hint never breaks inside; the line breaks between them.
                .child(div().w_full().flex().flex_row().flex_wrap().justify_center().gap_x_4().children(
                    hints.into_iter().map(|(keys, what)| {
                        div().flex_none().whitespace_nowrap().child(
                            div()
                                .flex()
                                .flex_row()
                                .gap_1()
                                .child(div().text_color(colors.text_muted).child(keys))
                                .child(what),
                        )
                    }),
                )),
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
        .flex_grow(1.)
        .flex_shrink(1.)
        .flex_basis(pt(CARD_MIN))
        .min_w(px(0.))
        .max_w(pt(CARD_MAX))
        .overflow_hidden()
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
