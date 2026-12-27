//! What a card's view shows in its place: its outline while it is drawn,
//! or why it couldn't be.

use gpui_kit::*;

/// What a view shows while it waits for a card past [`super::HOLD`]: the card's
/// outline in the theme's quiet colors, without its color or name, so
/// nothing flashes when the card comes.
pub fn skeleton(width: Pixels, height: Pixels, cx: &App) -> impl IntoElement {
    let colors = crate::theme::colors(cx);
    div()
        .debug_selector(|| "card-outline".into())
        .w(width)
        .h(height)
        .flex_none()
        .rounded(super::corner_radius(width))
        .bg(colors.element_background.opacity(0.5))
        .border_1()
        .border_color(colors.border_variant)
}

/// What a view shows for a card that failed to draw: the card's outline
/// with the error in it.
pub(super) fn failed_card(width: Pixels, height: Pixels, message: SharedString, cx: &App) -> impl IntoElement {
    let colors = crate::theme::colors(cx);
    div()
        .w(width)
        .h(height)
        .flex_none()
        .flex()
        .flex_col()
        .justify_center()
        .gap_1()
        .p(width * 0.06)
        .overflow_hidden()
        .rounded(super::corner_radius(width))
        .bg(colors.element_background.opacity(0.5))
        .border_1()
        .border_color(colors.error)
        .text_xs()
        .child(div().text_color(colors.error).child("Couldn't draw this card"))
        .child(div().text_color(colors.text_muted).child(message))
}
