//! The review list under an answer ([`crate::agent::review`]): per card its
//! field diff (before → after; a new card's fields; art asked for), Accept
//! and Reject, and Accept all / Reject all when there are more. Accepting
//! writes the card's changes as an answer's always are (chips, a history
//! commit, Undo); Accept all on a long list writes it a batch at a time
//! ([`super::apply`]).

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{AgentPanel, Chat, Message};
use crate::agent::numbers;
use crate::agent::review::{self, FieldChange, ReviewItem, ReviewKind, ReviewStatus};
use crate::agent::{AgentAction, Role};
use crate::settings::{self, Key};
use crate::theme;

/// A value's length in the diff before it is cut.
const VALUE_CHARS: usize = 220;

impl AgentPanel {
    /// Whether this answer's changes wait in the review list: the setting,
    /// or a request that always asks (a balance check's suggestions).
    pub(super) fn reviews(&self, force_review: bool) -> bool {
        force_review || settings::get(Key::AgentChanges).trim() != "apply"
    }

    /// Holds `actions` back in `message`'s review list, carrying out only
    /// those that open a card; returns those. New cards are numbered past
    /// the set's and those waiting in every chat's review list
    /// ([`crate::agent::numbers`]).
    pub(super) fn hold_for_review(
        &self,
        message: &mut Message,
        mut actions: Vec<AgentAction>,
        cx: &App,
    ) -> Vec<AgentAction> {
        let Some(root) = self.root.clone() else { return actions };
        if actions.iter().any(|action| matches!(action, AgentAction::CreateCard { .. })) {
            let mut taken = numbers::written(&root);
            let open: Vec<&Chat> = std::iter::once(&self.chat).chain(&self.background).collect();
            let ids: Vec<&str> = open.iter().filter_map(|chat| chat.id.as_deref()).collect();
            taken.extend(numbers::saved_pending(&root, &ids));
            taken.extend(numbers::pending(open.iter().flat_map(|chat| &chat.messages).flat_map(|m| &m.review)));
            numbers::number_new_cards(&mut actions, &mut taken);
        }
        let workspace = self.workspace.upgrade();
        let current = |path: &std::path::Path| match &workspace {
            Some(workspace) => workspace.read(cx).card_text_now(path, cx),
            None => std::fs::read_to_string(path).unwrap_or_default(),
        };
        let (now, items) = review::split(actions, &root, current);
        message.review = items;
        now
    }

    /// Accepts item `item` of message `ix`'s review list, or every pending
    /// one (`None`).
    pub(super) fn accept(&mut self, ix: usize, item: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.root.clone() else { return };
        if self.chat.applying.is_some() && item.is_none() {
            return;
        }
        let Some(message) = self.chat.messages.get(ix) else { return };
        // Every pending item of a long list: a batch now, the rest after.
        if item.is_none() && self.chat.applying.is_none() {
            let mut batches = super::apply::item_batches(&message.review, &root);
            if batches.len() > 1 {
                let total = batches.iter().map(Vec::len).sum();
                let first = batches.remove(0);
                let done = first.len();
                self.accept_items(ix, &first, true, window, cx);
                if let Some(id) = self.chat.id.clone() {
                    let left = super::apply::Left::Items(batches.into());
                    self.start_applying(&id, ix, left, (done, total), window, cx);
                }
                return;
            }
        }
        let Some(message) = self.chat.messages.get_mut(ix) else { return };
        // A print action takes the earlier ones it builds on with it.
        let chosen = item.map(|item| review::chain(&message.review, item, true));
        let actions = review::decide(
            &mut message.review,
            &root,
            |i| chosen.as_ref().is_none_or(|chosen| chosen.contains(&i)),
            false,
        );
        if actions.is_empty() {
            cx.notify();
            return;
        }
        let result = self.workspace.update(cx, |workspace, cx| workspace.apply_agent_actions(actions, window, cx));
        match result {
            Ok(Ok(applied)) => {
                if let Some(message) = self.chat.messages.get_mut(ix) {
                    message.applied.extend(applied);
                    message.undone = false;
                }
            }
            Ok(Err(err)) => self.chat.messages.push(Message::new(Role::Error, format!("Couldn't apply that: {err}"))),
            Err(_) => {}
        }
        self.save_chat();
        self.focus(window, cx);
        cx.notify();
    }

    /// Accepts the items `chosen` of message `ix`'s review list in one
    /// batch, opening the first card when `open`.
    fn accept_items(&mut self, ix: usize, chosen: &[usize], open: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.root.clone() else { return };
        let Some(message) = self.chat.messages.get_mut(ix) else { return };
        let actions = review::decide(&mut message.review, &root, |i| chosen.contains(&i), false);
        let result = self.workspace.update(cx, |workspace, cx| workspace.apply_agent_batch(actions, open, window, cx));
        match result {
            Ok(Ok(applied)) => {
                if let Some(message) = self.chat.messages.get_mut(ix) {
                    message.applied.extend(applied);
                    message.undone = false;
                }
            }
            Ok(Err(err)) => self.chat.messages.push(Message::new(Role::Error, format!("Couldn't apply that: {err}"))),
            Err(_) => {}
        }
        self.save_chat();
        cx.notify();
    }

    /// Rejects item `item` of message `ix`'s review list, or every pending
    /// one (`None`).
    pub(super) fn reject(&mut self, ix: usize, item: Option<usize>, cx: &mut Context<Self>) {
        let Some(message) = self.chat.messages.get_mut(ix) else { return };
        match item {
            // …and the later ones that build on it go with it.
            Some(item) => {
                for item in review::chain(&message.review, item, false) {
                    review::reject(&mut message.review, item);
                }
            }
            None => {
                let root = self.root.clone().unwrap_or_default();
                review::decide(&mut message.review, &root, |_| false, true);
            }
        }
        self.save_chat();
        cx.notify();
    }

    pub(super) fn render_review(&self, ix: usize, message: &Message, cx: &mut Context<Self>) -> Option<AnyElement> {
        if message.review.is_empty() {
            return None;
        }
        let colors = theme::colors(cx);
        let pending = message.review.iter().filter(|item| item.is_pending()).count();
        let applying = self.applying_label(ix);
        let bulk = pending > 1 && applying.is_none();
        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_2()
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(colors.text_muted)
            .child(match (pending, &applying) {
                (_, Some(applying)) => applying.clone(),
                (0, None) => "Reviewed".to_string(),
                (n, None) => format!("{n} change{} to review", if n == 1 { "" } else { "s" }),
            })
            .when(bulk, |el| el.child(bulk_buttons(ix, "top", cx)));
        let items: Vec<_> =
            message.review.iter().enumerate().map(|(i, item)| self.render_item(ix, i, item, cx)).collect();
        // A long list has them at its end too, where the reading stops.
        let footer = bulk.then(|| div().flex().flex_row().justify_end().child(bulk_buttons(ix, "bottom", cx)));
        Some(
            div()
                .flex()
                .flex_col()
                .gap_1p5()
                .mt_1()
                .w_full()
                .child(header)
                .children(items)
                .children(footer)
                .into_any_element(),
        )
    }

    fn render_item(&self, ix: usize, i: usize, item: &ReviewItem, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let icon = match item.kind {
            ReviewKind::Create => "+",
            ReviewKind::Update => "✎",
            ReviewKind::Art => "✦",
            ReviewKind::Lore => "¶",
            ReviewKind::Print => "▤",
            ReviewKind::Rename => "⇄",
        };
        let what = item.kind.label();
        // A rename reads "Rename singe.toml → sveda.toml", the card's name after.
        let (head, detail) = match item.rename() {
            Some((from, to)) => {
                let short = |file: &str| file.strip_prefix("card/").unwrap_or(file).to_string();
                (format!("{what} {} → {}", short(from), short(to)), item.title.clone())
            }
            None => (
                item.title.clone(),
                match item.file.is_empty() {
                    true => what.to_string(),
                    false if item.kind == ReviewKind::Print => what.to_string(),
                    false => format!("{what} · {}", item.file.trim_start_matches("card/")),
                },
            ),
        };
        // Room for every item of a long list (up to 200 per round).
        let id = ix * 10_000 + i;
        let decided = match item.status {
            ReviewStatus::Pending => None,
            ReviewStatus::Accepted => Some(("✓ Accepted", colors.border_focused)),
            ReviewStatus::Rejected => Some(("✕ Rejected", colors.text_placeholder)),
        };
        let actions = match decided {
            Some((label, color)) => div().text_color(color).child(label),
            None => div()
                .flex()
                .flex_row()
                .gap_1()
                .child(
                    button(("review-accept", id), "Accept", true, cx)
                        .on_click(cx.listener(move |this, _, window, cx| this.accept(ix, Some(i), window, cx))),
                )
                .child(
                    button(("review-reject", id), "Reject", false, cx)
                        .on_click(cx.listener(move |this, _, _, cx| this.reject(ix, Some(i), cx))),
                ),
        };
        let rejected = item.status == ReviewStatus::Rejected;
        let title = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .flex_1()
                    .min_w_0()
                    .child(div().flex_none().text_color(colors.border_focused).child(icon))
                    .child(div().flex_none().text_color(colors.text).child(head))
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_color(colors.text_placeholder)
                            .child(detail),
                    ),
            )
            .child(actions.flex_none().text_size(theme::TEXT_UI_SM_SIZE));
        let lines: Vec<_> = item
            .changes
            .iter()
            .enumerate()
            .map(|(line, change)| change_line(id * 1000 + line, change, item.kind, cx))
            .collect();
        div()
            .id(("review-item", id))
            .flex()
            .flex_col()
            .gap_0p5()
            .p_1p5()
            .rounded(px(4.))
            .border_1()
            .border_color(colors.border)
            .bg(colors.element_background)
            .text_size(theme::TEXT_UI_SM_SIZE)
            .when(rejected, |el| el.opacity(0.55))
            .child(title)
            .children(lines)
            .children((item.kind == ReviewKind::Print).then(|| self.render_print_files(id, item, cx)))
            .when(item.art > 0, |el| {
                el.child(div().text_color(colors.text_muted).child(format!(
                    "✦ Generate {} art image{}",
                    item.art,
                    if item.art == 1 { "" } else { "s" }
                )))
            })
            .into_any_element()
    }
}

/// "✓ Accept all" and "✕ Reject all" for message `ix`'s review list, at
/// `place` ("top" or "bottom") of it.
fn bulk_buttons(ix: usize, place: &'static str, cx: &mut Context<AgentPanel>) -> Div {
    let (accept, reject) = match place {
        "top" => ("review-accept-all", "review-reject-all"),
        _ => ("review-accept-all-bottom", "review-reject-all-bottom"),
    };
    div()
        .flex()
        .flex_row()
        .gap_1()
        .child(
            button((accept, ix), "✓ Accept all", true, cx)
                .test_support()
                .on_click(cx.listener(move |this, _, window, cx| this.accept(ix, None, window, cx))),
        )
        .child(
            button((reject, ix), "✕ Reject all", false, cx)
                .test_support()
                .on_click(cx.listener(move |this, _, _, cx| this.reject(ix, None, cx))),
        )
}

/// One field: `field: before → after`, or a new card's `field: value`;
/// the values are selectable. `id` tells this line's views apart.
fn change_line(id: usize, change: &FieldChange, kind: ReviewKind, cx: &App) -> Div {
    let colors = theme::colors(cx);
    let value = |text: &Option<String>| match text {
        Some(text) => cut(&text.replace('\n', " / "), VALUE_CHARS),
        None => "—".to_string(),
    };
    let after =
        |text: String| div().min_w_0().child(super::text::literal(("review-after", id), &text, colors.text, cx));
    let before =
        |text: String| div().min_w_0().child(super::text::struck(("review-before", id), &text, colors.text_muted, cx));
    // A lore page's lines are `+ line` / `− line`, a print action's `• line`.
    let warning = change.field == crate::agent::review::WARNING;
    let label = match kind {
        _ if warning => change.field.clone(),
        ReviewKind::Lore | ReviewKind::Print => change.field.clone(),
        _ => format!("{}:", change.field),
    };
    let label = div().flex_none().text_color(colors.text_placeholder).child(label);
    let row = div().flex().flex_row().items_start().gap_1().pl_2().w_full().child(label);
    if kind == ReviewKind::Create || change.before.is_none() {
        return row.child(after(value(&change.after)).flex_1());
    }
    let (old, new) = (value(&change.before), value(&change.after));
    if old.chars().count() + new.chars().count() <= 40 {
        return row.child(before(old)).child(div().text_color(colors.text_placeholder).child("→")).child(after(new));
    }
    // Before above after, each wrapping in the space beside the label.
    row.child(
        div().flex().flex_col().flex_1().min_w_0().child(before(old)).child(
            div()
                .flex()
                .flex_row()
                .gap_1()
                .child(div().flex_none().text_color(colors.text_placeholder).child("→"))
                .child(after(new).flex_1()),
        ),
    )
}

fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max - 1).collect();
    out.push('…');
    out
}

fn button(id: impl Into<ElementId>, label: &'static str, primary: bool, cx: &App) -> Stateful<Div> {
    let colors = theme::colors(cx);
    div()
        .id(id)
        .px_1p5()
        .py_0p5()
        .rounded(px(4.))
        .border_1()
        .border_color(if primary { colors.border_focused } else { colors.border })
        .text_size(theme::TEXT_UI_SM_SIZE)
        .text_color(if primary { colors.text } else { colors.text_muted })
        .cursor_pointer()
        .hover(|el| el.bg(colors.ghost_element_hover).text_color(colors.text))
        .child(label)
}
