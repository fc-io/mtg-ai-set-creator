//! The sidebar's flag (`card::flags`): a flagged card shows its note at the
//! top, with Edit Note… and Clear Flag; an unflagged one has "Flag for
//! review…" among the card's rows ([`CardTab::flag_row`]).

use crate::zoom::pt;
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

    /// A flagged card's note, with Edit Note… and Clear Flag.
    pub(super) fn render_flag(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let card = self.card.as_ref().filter(|card| card.is_flagged())?;
        let colors = theme::colors(cx);
        let amber: Hsla = rgb(icons::FLAG_COLOR).into();
        let note = card.flag_note().map(str::to_string);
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
                        .items_center()
                        .gap_1p5()
                        .child(icons::flag(px(12.)))
                        .child(div().font_weight(FontWeight::SEMIBOLD).text_color(amber).child("FLAGGED FOR REVIEW")),
                )
                .child(
                    div()
                        .text_color(if note.is_some() { colors.text } else { colors.text_muted })
                        .child(note.unwrap_or_else(|| "No note: look the card over.".into())),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_2()
                        .child(button("flag-edit", "Edit Note…", CardCommand::Flag))
                        .child(button("flag-clear", "Clear Flag", CardCommand::ClearFlag)),
                )
                .into_any_element(),
        )
    }
}
