//! The sidebar's flag (`card::flags`): a flagged card shows the last
//! comments of its review thread at the top (`card::reviews`, cut as
//! Issues cuts them), Open Thread (to reply there) and Clear Flag; an
//! unflagged one has "Flag for review…" among the card's rows
//! ([`CardTab::flag_row`]), and a resolved thread a line to open it. A
//! constructed deck's sidebar shows the same.

use crate::zoom::pt;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::CardTab;
use super::sidebar::{CardCommand, Row};
use crate::{icons, theme};

impl CardTab {
    /// "Flag for review…" for a card that isn't flagged.
    pub(super) fn flag_row(&self) -> Option<Row> {
        let card = self.card.as_ref()?;
        (!card.is_flagged())
            .then(|| Row::new("Flag for review…", crate::keys::label("secondary-shift-l"), CardCommand::Flag))
    }

    /// A flagged card's last comments, with Open Thread and Clear Flag; a
    /// resolved thread's count.
    pub(super) fn render_flag(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.has_review() || (self.is_card() && self.card.is_none()) {
            return None;
        }
        let what = if self.deck().is_some() { "deck" } else { "card" };
        let colors = theme::colors(cx);
        let comments = self.comments();
        if !self.is_flagged(cx) {
            return (!comments.is_empty()).then(|| {
                div()
                    .id("sidebar-thread-resolved")
                    .mx_2()
                    .mt_2()
                    .px_2()
                    .py_1()
                    .rounded(pt(6.))
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(colors.text_muted)
                    .hover(|el| el.bg(colors.ghost_element_hover))
                    .cursor_pointer()
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(CardCommand::OpenReview)))
                    .child(format!("✓ Review resolved · {} · Open thread", count(comments.len())))
                    .into_any_element()
            });
        }
        let amber: Hsla = rgb(icons::FLAG_COLOR).into();
        let now = card::archive::now();
        let latest = card::reviews::latest(comments, card::reviews::PREVIEW_COMMENTS, card::reviews::PREVIEW_CHARS);
        let button = |id: &'static str, label: &'static str, command: CardCommand| {
            div()
                .id(id)
                .px_1p5()
                .py_0p5()
                .rounded(pt(4.))
                .border_1()
                .border_color(colors.border)
                .bg(colors.element_background)
                .text_color(colors.text)
                .hover(|el| el.bg(colors.ghost_element_hover))
                .cursor_pointer()
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(command.clone())))
                .child(label)
        };
        let lines = latest.into_iter().map(|line| {
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_1()
                        .child(div().font_weight(FontWeight::SEMIBOLD).text_color(colors.text).child(line.author))
                        .child(
                            div().text_color(colors.text_placeholder).child(super::history_view::ago(line.time, now)),
                        ),
                )
                .child(crate::agent::mana_text::line(&line.text, px(11.)).text_color(colors.text_muted))
        });
        Some(
            div()
                .id("sidebar-flag")
                .flex()
                .flex_col()
                .gap_1p5()
                .mx_2()
                .mt_2()
                .p_2()
                .rounded(pt(6.))
                .border_1()
                .border_color(Hsla { a: 0.5, ..amber })
                .bg(Hsla { a: 0.1, ..amber })
                .text_size(theme::TEXT_UI_SM_SIZE)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        // The count goes under the heading in a sidebar too
                        // narrow for both, never into the border.
                        .flex_wrap()
                        .items_center()
                        .gap_x_1p5()
                        .child(icons::flag(px(12.)))
                        .child(div().font_weight(FontWeight::SEMIBOLD).text_color(amber).child("FLAGGED FOR REVIEW"))
                        .when(!comments.is_empty(), |el| {
                            el.child(
                                div()
                                    .id("sidebar-flag-count")
                                    .flex_none()
                                    .whitespace_nowrap()
                                    .text_color(colors.text_placeholder)
                                    .child(count(comments.len()))
                                    .test_support(),
                            )
                        }),
                )
                .when(comments.is_empty(), |el| {
                    el.child(div().text_color(colors.text_muted).child(format!("No comments: look the {what} over.")))
                })
                .children(lines)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .gap_1p5()
                        .child(button("flag-thread", "Open Thread", CardCommand::OpenReview))
                        .child(button("flag-clear", "Clear Flag", CardCommand::ClearFlag)),
                )
                .test_support()
                .into_any_element(),
        )
    }
}

/// "1 comment", "3 comments".
fn count(n: usize) -> String {
    if n == 1 { "1 comment".into() } else { format!("{n} comments") }
}
