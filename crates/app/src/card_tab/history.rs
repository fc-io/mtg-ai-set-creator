//! The sidebar's "History": the card's last versions in the set's history
//! (`card::history`, kept by the workspace), newest first, each with what
//! changed and when. A click puts the card back as it was then, which is
//! itself a new version.

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::CardTab;
use super::sidebar::{CardCommand, section_header};
use crate::theme;

/// "just now", "5 min ago", "3 h ago", "2 d ago".
fn ago(time: i64, now: i64) -> String {
    let seconds = (now - time).max(0);
    match seconds {
        0..60 => "just now".into(),
        60..3600 => format!("{} min ago", seconds / 60),
        3600..86400 => format!("{} h ago", seconds / 3600),
        _ => format!("{} d ago", seconds / 86400),
    }
}

impl CardTab {
    pub fn set_history(&mut self, history: Vec<card::history::Entry>, cx: &mut Context<Self>) {
        if history != self.history {
            self.history = history;
            cx.notify();
        }
    }

    pub(super) fn render_history(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|time| time.as_secs() as i64)
            .unwrap_or_default();
        let rows: Vec<AnyElement> = self
            .history
            .iter()
            .enumerate()
            .map(|(ix, entry)| {
                let latest = ix == 0;
                let command = CardCommand::RestoreVersion(entry.id.clone());
                let tooltip: SharedString = format!(
                    "{} ({})\n{}",
                    entry.message,
                    &entry.id[..entry.id.len().min(7)],
                    if latest { "The latest version" } else { "Click to restore this version" }
                )
                .into();
                div()
                    .id(SharedString::from(format!("history-{}", entry.id)))
                    .flex()
                    .flex_col()
                    .px_2()
                    .py(px(3.))
                    .rounded(px(4.))
                    .when(!latest, |el| {
                        el.hover(|el| el.bg(colors.ghost_element_hover))
                            .cursor_pointer()
                            .on_click(cx.listener(move |_, _, _, cx| cx.emit(command.clone())))
                    })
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
                            .child(if latest {
                                format!("{} · latest", ago(entry.time, now))
                            } else {
                                ago(entry.time, now)
                            }),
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
            .when(rows.is_empty(), |el| {
                el.child(
                    div()
                        .px_2()
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(colors.text_placeholder)
                        .child("No versions yet"),
                )
            })
            .children(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::ago;

    #[test]
    fn says_how_long_ago() {
        assert_eq!(ago(100, 130), "just now");
        assert_eq!(ago(0, 300), "5 min ago");
        assert_eq!(ago(0, 7200), "2 h ago");
        assert_eq!(ago(0, 3 * 86400), "3 d ago");
    }
}
