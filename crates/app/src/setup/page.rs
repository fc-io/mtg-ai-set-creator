//! What the setup pages share: the column, a card per option with its
//! status and numbered steps, status lines and links.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::theme;
use crate::zoom::pt;

pub(super) const OK: u32 = 0xa1c181;

/// The page: a title, an intro, then `body`.
pub(super) fn column(
    id: &'static str,
    title: &str,
    intro: &str,
    note: Option<SharedString>,
    buttons: Vec<AnyElement>,
    body: Vec<AnyElement>,
    cx: &App,
) -> Stateful<Div> {
    let colors = theme::colors(cx);
    div().id(id).size_full().overflow_y_scroll().bg(colors.editor_background).child(
        div()
            .flex()
            .flex_col()
            .gap_4()
            .max_w(pt(760.))
            .mx_auto()
            .px_8()
            .py_6()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .child(div().flex_1().text_xl().text_color(colors.text).child(title.to_string()))
                    .children(buttons),
            )
            .child(div().text_size(theme::TEXT_UI_SIZE).text_color(colors.text_muted).child(intro.to_string()))
            .children(note.map(|note| div().text_size(theme::TEXT_UI_SM_SIZE).text_color(rgb(OK)).child(note)))
            .children(body),
    )
}

/// A ✓ or – line, or "Checking…" while unknown.
pub(super) fn status_line(status: Option<(bool, String)>, cx: &App) -> Div {
    let colors = theme::colors(cx);
    let (color, mark, text): (Hsla, &str, String) = match status {
        Some((true, text)) => (rgb(OK).into(), "✓", text),
        Some((false, text)) => (colors.text_muted, "–", text),
        None => (colors.text_placeholder, "…", "Checking…".into()),
    };
    div()
        .flex()
        .flex_row()
        .gap_2()
        .text_size(theme::TEXT_UI_SM_SIZE)
        .text_color(color)
        .child(div().flex_none().child(mark))
        .child(div().flex_1().min_w_0().child(text))
}

/// An option's card: its title (and "In use"), what it is, its status,
/// the numbered steps and its buttons.
pub(super) fn card(
    title: &str,
    blurb: &str,
    in_use: bool,
    status: Div,
    steps: &[&str],
    buttons: Vec<AnyElement>,
    cx: &App,
) -> AnyElement {
    let colors = theme::colors(cx);
    div()
        .flex()
        .flex_col()
        .gap_2()
        .p_4()
        .rounded(px(6.))
        .border_1()
        .border_color(if in_use { colors.border_focused } else { colors.border })
        .bg(colors.panel_background)
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(div().text_size(theme::TEXT_UI_SIZE).text_color(colors.text).child(title.to_string()))
                .when(in_use, |el| {
                    el.child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.border_focused).child("In use"))
                }),
        )
        .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(blurb.to_string()))
        .child(status)
        .child(div().flex().flex_col().gap_1().pl_1().children(steps.iter().enumerate().map(|(ix, step)| {
            div()
                .flex()
                .flex_row()
                .gap_2()
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(colors.text)
                .child(div().flex_none().text_color(colors.text_placeholder).child(format!("{}.", ix + 1)))
                .child(step.to_string())
        })))
        .when(!buttons.is_empty(), |el| el.child(div().flex().flex_row().flex_wrap().gap_2().pt_1().children(buttons)))
        .into_any_element()
}

/// Blue text that underlines on hover.
pub(super) fn link(id: impl Into<ElementId>, text: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let colors = theme::colors(cx);
    div()
        .id(id)
        .text_size(theme::TEXT_UI_SM_SIZE)
        .text_color(colors.border_focused)
        .cursor_pointer()
        .hover(|el| el.underline())
        .child(text.into())
}
