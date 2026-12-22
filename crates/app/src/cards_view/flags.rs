//! Cards flagged for review on Cards (`card::flags`): a flag on each
//! flagged card in the grid ([`flag_badge`]), and in the heading "Flagged
//! (n)", which turns the card filter's Flagged on (or off again), and
//! "Review flagged", which asks the agent about every flagged card's note.

use crate::zoom::pt;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use card::Card;

use super::CardsView;
use crate::set_overview::OverviewEvent;
use crate::{icons, theme};

/// A flagged card's flag, at the grid card's top left.
pub(super) fn flag_badge(card: &Card, ix: usize, colors: &theme::ThemeColors) -> Option<Stateful<Div>> {
    if !card.is_flagged() {
        return None;
    }
    let tip = SharedString::from("Flagged for review");
    Some(
        div()
            .id(("cards-flag", ix))
            .absolute()
            .top(pt(-2.))
            .left(pt(-2.))
            .size(pt(22.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(colors.panel_background)
            .border_1()
            .border_color(rgb(icons::FLAG_COLOR))
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .child(icons::flag(px(12.))),
    )
}

impl CardsView {
    /// "Flagged (n)" and "Review flagged", while any card is flagged.
    pub(super) fn render_flag_links(&self, cx: &mut Context<Self>) -> Option<Div> {
        let count = self.set_cards.read(cx).flagged_count();
        if count == 0 {
            return None;
        }
        let colors = theme::colors(cx);
        let amber: Hsla = rgb(icons::FLAG_COLOR).into();
        let on = self.shown_cards.read(cx).filter().flagged;
        let tip: SharedString = match on {
            true => "Showing only the flagged cards: click to show every card".into(),
            false => "Show only the cards flagged for review".into(),
        };
        let link = div()
            .id("cards-flagged")
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .px_2()
            .py_0p5()
            .rounded(pt(4.))
            .border_1()
            .border_color(Hsla { a: if on { 0.8 } else { 0.4 }, ..amber })
            .when(on, |el| el.bg(Hsla { a: 0.15, ..amber }))
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(colors.text)
            .hover(|el| el.bg(colors.ghost_element_hover))
            .cursor_pointer()
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(OverviewEvent::ShowFlagged(!on))))
            .child(icons::flag(px(11.)))
            .child(format!("Flagged ({count})"));
        let review = div()
            .id("cards-review-flagged")
            .px_2()
            .py_0p5()
            .rounded(pt(4.))
            .border_1()
            .border_color(colors.border)
            .bg(colors.element_background)
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(colors.text)
            .hover(|el| el.bg(colors.ghost_element_hover))
            .cursor_pointer()
            .child("✦ Review flagged");
        let review = match crate::ai_gate::hint(crate::ai_gate::Need::Text, cx) {
            Some(hint) => crate::ai_gate::lock(review, hint),
            None => review
                .tooltip(|window, cx| {
                    Tooltip::new("Ask the agent to look at every flagged card's note and propose fixes to review")
                        .build(window, cx)
                })
                .on_click(cx.listener(|_, _, _, cx| cx.emit(OverviewEvent::ReviewFlagged))),
        };
        Some(div().flex().flex_row().items_center().gap_2().child(link).child(review))
    }
}

impl CardsView {
    /// The heading over the filter row: "Cards overview", the set's name, and the
    /// flag links while any card is flagged.
    pub(super) fn render_heading(&self, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let name = self.set_cards.read(cx).project().read(cx).display_name();
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .px_6()
            .pt_5()
            .pb_2()
            .child(
                div()
                    .pr_2()
                    .text_size(pt(22.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.text)
                    .child(self.title()),
            )
            .child(div().text_color(colors.text_muted).child(name))
            .children(self.render_flag_links(cx))
    }
}
