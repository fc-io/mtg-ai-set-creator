//! A print action's files in the review list ([`ReviewKind::Print`]):
//! one row per file, new, changed (`+12 −3 lines`) or archived, which
//! opens its TOML diff against the file as it is before the action (the
//! answer's earlier action on it, else the file now).

use gpui_kit::*;

use super::AgentPanel;
use crate::agent::review::{ReviewAction, ReviewItem, ReviewKind};
use crate::theme;

/// The most diff lines shown for one file.
const DIFF_LINES: usize = 240;

impl AgentPanel {
    /// The files of print item `item`, whose review id is `id`.
    pub(super) fn render_print_files(&self, id: usize, item: &ReviewItem, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let ix = id / 100;
        let message = self.chat.messages.get(ix);
        let position = message.and_then(|m| m.review.iter().position(|other| std::ptr::eq(other, item)));
        let mut rows = div().flex().flex_col().gap_0p5().pl_2();
        for action in &item.actions {
            let ReviewAction::Print { writes, .. } = action else { continue };
            for (w, write) in writes.iter().enumerate() {
                let before = match (message, position) {
                    (Some(message), Some(position)) => earlier_text(&message.review[..position], &write.file),
                    _ => None,
                }
                .or_else(|| self.root.as_ref().and_then(|root| std::fs::read_to_string(root.join(&write.file)).ok()));
                let (what, lines) = describe(before.as_deref(), write.text.as_deref());
                // Once decided the file holds the result: no diff to show.
                let label = match item.is_pending() {
                    true => format!("{} · {what}", write.file),
                    false => write.file.clone(),
                };
                let key = format!("{id}:{}", write.file);
                let open = self.open_diffs.contains(&key) && item.is_pending();
                let toggle = key.clone();
                let row = div()
                    .id(("print-file", id * 100 + w))
                    .flex()
                    .flex_row()
                    .gap_1()
                    .text_color(colors.text_muted)
                    .cursor_pointer()
                    .hover(|el| el.text_color(colors.text))
                    .child(if !item.is_pending() {
                        "·"
                    } else if open {
                        "▾"
                    } else {
                        "▸"
                    })
                    .child(div().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(label))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.open_diffs.remove(&toggle) {
                            this.open_diffs.insert(toggle.clone());
                        }
                        cx.notify();
                    }));
                rows = rows.child(row);
                if open {
                    rows = rows.child(diff_view(lines, cx));
                }
            }
        }
        rows.into_any_element()
    }
}

/// The text the last of `items` that writes `file` gave it.
fn earlier_text(items: &[ReviewItem], file: &str) -> Option<String> {
    items.iter().rev().filter(|item| item.kind == ReviewKind::Print).find_map(|item| {
        item.actions.iter().find_map(|action| match action {
            ReviewAction::Print { writes, .. } => {
                writes.iter().rev().find(|w| w.file == file).map(|w| w.text.clone().unwrap_or_default())
            }
            _ => None,
        })
    })
}

/// "new, 412 lines" / "+12 −3 lines" / "archived", and the diff's lines.
fn describe(before: Option<&str>, after: Option<&str>) -> (String, Vec<card::diff::DiffLine>) {
    match (before.filter(|text| !text.is_empty()), after) {
        (_, None) => ("archived".into(), card::diff::hunks(before.unwrap_or_default(), "", 2)),
        (None, Some(after)) => (format!("new, {} lines", after.lines().count()), card::diff::hunks("", after, 2)),
        (Some(before), Some(after)) => {
            let lines = card::diff::hunks(before, after, 2);
            let (added, removed) = card::diff::counts(&lines);
            (format!("+{added} −{removed} lines"), lines)
        }
    }
}

fn diff_view(lines: Vec<card::diff::DiffLine>, cx: &App) -> Div {
    let colors = theme::colors(cx);
    let more = lines.len().saturating_sub(DIFF_LINES);
    let mut view = div()
        .flex()
        .flex_col()
        .p_1()
        .rounded(px(3.))
        .overflow_hidden()
        .bg(colors.editor_background)
        .font_family(theme::BUFFER_FONT_FAMILY)
        .text_size(theme::TEXT_UI_SM_SIZE);
    for line in lines.into_iter().take(DIFF_LINES) {
        let (sign, color) = match line.kind {
            card::diff::LineKind::Added => ("+ ", colors.text),
            card::diff::LineKind::Removed => ("− ", colors.text_placeholder),
            card::diff::LineKind::Same => ("  ", colors.text_muted),
            card::diff::LineKind::Gap => {
                view = view.child(div().text_color(colors.text_placeholder).child(format!("… {}", line.text)));
                continue;
            }
        };
        view = view.child(div().text_color(color).whitespace_nowrap().child(format!("{sign}{}", line.text)));
    }
    if more > 0 {
        view = view.child(div().text_color(colors.text_placeholder).child(format!("… {more} more lines")));
    }
    view
}
