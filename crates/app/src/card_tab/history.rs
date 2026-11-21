//! The sidebar's "History": the card's last versions in the set's history
//! (`card::history`, kept by the workspace), newest first, each with what
//! changed, when and by whom. A click opens the version in the tab's
//! History view ([`super::history_view`]), which diffs it against the
//! text now and can restore it.

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::CardTab;
use super::history_view::{ago, short};
use super::sidebar::section_header;
use crate::theme;

/// How many versions the sidebar lists; the History view lists them all.
const SHOWN: usize = 8;

impl CardTab {
    pub(super) fn render_history(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let now = card::archive::now();
        let rows: Vec<AnyElement> = self
            .history
            .entries
            .iter()
            .take(SHOWN)
            .enumerate()
            .map(|(ix, entry)| {
                let latest = ix == 0;
                let id = entry.id.clone();
                let tooltip: SharedString = format!(
                    "{} ({}, {})\nClick to compare it with the text now",
                    entry.message,
                    short(&entry.id),
                    entry.author.label()
                )
                .into();
                div()
                    .id(SharedString::from(format!("history-{}", entry.id)))
                    .flex()
                    .flex_col()
                    .px_2()
                    .py(px(3.))
                    .rounded(px(4.))
                    .hover(|el| el.bg(colors.ghost_element_hover))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| this.show_version(id.clone(), window, cx)))
                    .child(
                        div()
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .text_color(if latest { colors.text } else { colors.text_muted })
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(entry.message.clone()),
                    )
                    .child(
                        div()
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .text_color(colors.text_placeholder)
                            .child(format!(
                                "{}{} · {}",
                                ago(entry.time, now),
                                if latest { " · latest" } else { "" },
                                entry.author.label()
                            )),
                    )
                    .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
                    .into_any_element()
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .px_1()
            .child(section_header("History", cx))
            .when(self.history.entries.is_empty(), |el| {
                el.child(
                    div()
                        .px_2()
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(colors.text_placeholder)
                        .child("No versions yet"),
                )
            })
            .children(rows)
            .when(!self.history.entries.is_empty(), |el| {
                el.child(
                    div()
                        .id("all-versions")
                        .px_2()
                        .py(px(3.))
                        .rounded(px(4.))
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(colors.text_accent)
                        .hover(|el| el.bg(colors.ghost_element_hover))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.select_default_version(cx);
                            this.set_view(super::CardView::History, window, cx);
                        }))
                        .child("All versions and diffs…"),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::super::history_view::ago;

    #[test]
    fn says_how_long_ago() {
        assert_eq!(ago(100, 130), "just now");
        assert_eq!(ago(0, 300), "5 min ago");
        assert_eq!(ago(0, 7200), "2 h ago");
        assert_eq!(ago(0, 3 * 86400), "3 d ago");
    }
}
