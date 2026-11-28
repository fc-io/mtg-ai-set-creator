//! The set page's Keywords panel: a summary of the set's own keywords
//! (one file each in `keywords/`, [`card::keywords`]), each with how it's
//! written and its reminder text. Clicking one opens the Keywords page on
//! it ([`crate::keywords_view`]), where it is edited and previewed; + New
//! keyword makes one there.

use crate::zoom::pt;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::header::stat_block;
use super::{OverviewEvent, SetOverview};
use crate::theme;

impl SetOverview {
    pub(super) fn render_keywords(&self, colors: &theme::ThemeColors, cx: &mut Context<Self>) -> Div {
        let keywords = self.project.read(cx).set.keywords.clone();
        let mut block = stat_block(format!("KEYWORDS · {}", keywords.len()), colors);
        if keywords.is_empty() {
            block =
                block.child(
                    div().max_w(pt(300.)).text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(
                        "The set's own keywords, one file each in keywords/, with reminder text drawn on cards.",
                    ),
                );
        }
        for (ix, keyword) in keywords.iter().enumerate() {
            let name = keyword.name.clone();
            block = block.child(
                div()
                    .id(("overview-keyword", ix))
                    .flex()
                    .flex_col()
                    .px_1()
                    .rounded(pt(3.))
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .hover(|el| el.bg(colors.ghost_element_hover))
                    .cursor_pointer()
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(OverviewEvent::OpenKeywords(Some(name.clone())))))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_2()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colors.text)
                                    .child(keyword.name.clone()),
                            )
                            .when(keyword.written() != keyword.name.trim(), |el| {
                                el.child(div().text_color(colors.text_muted).child(keyword.written().to_string()))
                            })
                            .when(!keyword.auto_reminder && !keyword.reminder.is_empty(), |el| {
                                el.child(div().text_color(colors.text_placeholder).child("· reminder not on cards"))
                            }),
                    )
                    .child(div().max_w(pt(420.)).text_color(colors.text_placeholder).line_clamp(2).child(
                        match (keyword.reminder.trim(), keyword.rules.trim()) {
                            ("", "") => "No reminder text".to_string(),
                            ("", rules) => rules.lines().next().unwrap_or("").to_string(),
                            (reminder, _) => format!("({reminder})"),
                        },
                    )),
            );
        }
        block.child(
            div()
                .flex()
                .flex_row()
                .gap_3()
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(colors.border_focused)
                .child(
                    div()
                        .id("overview-keywords-open")
                        .cursor_pointer()
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(OverviewEvent::OpenKeywords(None))))
                        .child("Keywords page →"),
                )
                .child(
                    div()
                        .id("overview-keyword-add")
                        .cursor_pointer()
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(OverviewEvent::NewKeyword)))
                        .child("+ New keyword"),
                ),
        )
    }
}
