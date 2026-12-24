//! The context inspector: under each answer, "Context ▸" opens what its
//! request carried ([`crate::agent::prompt::Plan`], as the backend made
//! it: [`crate::agent::AgentReply::plan`]): the size against the budget,
//! the request's kind and the effort its setup asks for, and a row per
//! part with its size and what happened to it (smaller, left out by the
//! budget, skipped for the kind or a big job's round, sent to a resumed
//! session as one line). A row opens to the part's text as it went.
//! Read-only, and kept only while the chat is in memory: a reopened chat
//! has none.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{AgentPanel, Message};
use crate::agent::prompt::{Plan, Section};
use crate::agent::prompt_parts::Trimmed;
use crate::theme;

/// The most characters of a part's text shown when it is opened.
const SHOWN_CHARS: usize = 20_000;

/// "34,567": characters as the inspector shows them.
pub(super) fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (ix, digit) in digits.chars().enumerate() {
        if ix > 0 && (digits.len() - ix).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// The inspector's first line: "34,567 of 142,000 characters (about
/// 8,600 tokens) · design · effort high".
pub(super) fn headline(plan: &Plan) -> String {
    let mut out = format!(
        "{} of {} characters (about {} tokens)",
        thousands(plan.used()),
        thousands(plan.budget),
        thousands(plan.used() / 4)
    );
    if !plan.kind.is_empty() {
        out.push_str(&format!(" · {}", plan.kind));
    }
    if let Some(effort) = plan.effort {
        out.push_str(&format!(" · effort {effort} unless picked"));
    }
    out
}

/// What happened to a part, after its size: "", "smaller (was 30,255)",
/// "left out (was 30,255)", "skipped: translate", "unchanged: one line".
pub(super) fn status(section: &Section) -> String {
    if let Some(why) = section.skipped {
        return match why {
            "round" => "skipped: a big job's round".into(),
            kind => format!("skipped for {kind}"),
        };
    }
    if section.unchanged {
        return "unchanged: sent as one line".into();
    }
    match section.trimmed {
        Some(Trimmed { from, left_out: true }) => format!("left out to fit (was {})", thousands(from)),
        Some(Trimmed { from, left_out: false }) => format!("smaller to fit (was {})", thousands(from)),
        None => String::new(),
    }
}

/// The parts the inspector lists: those with text and those skipped.
pub(super) fn rows(plan: &Plan) -> Vec<&Section> {
    plan.sections.iter().filter(|section| !section.text.trim().is_empty() || section.skipped.is_some()).collect()
}

impl AgentPanel {
    /// Under message `ix`, an answer: "Context ▸", and when open, what its
    /// request carried.
    pub(super) fn render_context(&self, ix: usize, message: &Message, cx: &mut Context<Self>) -> Option<AnyElement> {
        let plan = message.plan.as_ref()?;
        let colors = theme::colors(cx);
        let key = format!("context:{ix}");
        let open = self.open_diffs.contains(&key);
        let toggle = div()
            .id(("context-toggle", ix))
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(colors.text_placeholder)
            .cursor_pointer()
            .hover(|el| el.text_color(colors.text))
            .child(if open { "Context ▾" } else { "Context ▸" })
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.open_diffs.remove(&key) {
                    this.open_diffs.insert(key.clone());
                }
                cx.notify();
            }))
            .test_support();
        let el = div().id(("context", ix)).flex().flex_col().gap_0p5().mt_1().child(toggle);
        if !open {
            return Some(el.into_any_element());
        }
        let mut lines = vec![headline(plan)];
        lines.push(match plan.resumed {
            true => format!(
                "In the chat's session: the thread is the session's; {} characters of thread and message",
                thousands(plan.request_chars)
            ),
            false => format!("The thread and the message: {} characters", thousands(plan.request_chars)),
        });
        let head = lines.into_iter().enumerate().map(|(n, line)| {
            div()
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(if n == 0 { colors.text } else { colors.text_muted })
                .child(line)
        });
        let rows: Vec<AnyElement> =
            rows(plan).into_iter().enumerate().map(|(row, section)| self.context_row(ix, row, section, cx)).collect();
        Some(
            el.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .px_1p5()
                    .py_1()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(colors.border_variant)
                    .bg(colors.element_background)
                    .children(head)
                    .children(rows),
            )
            .into_any_element(),
        )
    }

    /// One part's row: its label, size and status; open, its text.
    fn context_row(&self, ix: usize, row: usize, section: &Section, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let id = ix * 100 + row;
        let key = format!("context:{ix}:{}", section.key);
        let has_text = !section.text.trim().is_empty();
        let open = has_text && self.open_diffs.contains(&key);
        let status = status(section);
        let size = if section.skipped.is_some() { "—".to_string() } else { thousands(section.chars()) };
        let line = div()
            .id(("context-row", id))
            .flex()
            .flex_row()
            .justify_between()
            .gap_2()
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(if section.skipped.is_some() { colors.text_placeholder } else { colors.text_muted })
            .when(has_text, |el| {
                el.cursor_pointer().hover(|el| el.text_color(colors.text)).on_click(cx.listener(
                    move |this, _, _, cx| {
                        if !this.open_diffs.remove(&key) {
                            this.open_diffs.insert(key.clone());
                        }
                        cx.notify();
                    },
                ))
            })
            .child(div().min_w_0().child(format!(
                "{} {} · {}",
                if open {
                    "▾"
                } else if has_text {
                    "▸"
                } else {
                    " "
                },
                section.label,
                section.priority.label()
            )))
            .child(div().flex_none().child(match status.is_empty() {
                true => size,
                false => format!("{size} · {status}"),
            }))
            .test_support();
        let text = open.then(|| {
            let shown: String = section.text.trim().chars().take(SHOWN_CHARS).collect();
            let cut = section.text.trim().chars().count() > SHOWN_CHARS;
            let text = if cut { format!("{shown}\n…") } else { shown };
            div()
                .pl_3()
                .max_h(px(320.))
                .overflow_hidden()
                .text_size(theme::TEXT_UI_SM_SIZE)
                .child(super::text::literal(("context-text", id), &text, colors.text_muted, cx))
        });
        div().flex().flex_col().child(line).children(text).into_any_element()
    }
}
