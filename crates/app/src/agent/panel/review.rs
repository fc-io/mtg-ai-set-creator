//! An answer's changes ([`crate::agent::review`]), written as soon as it
//! arrives ([`super::apply`]): one row per card or file, its name and
//! file. The name is a link that opens the card (or page, keyword, art
//! style; an archived one's Archive entry); the rest of the row opens its
//! field diff (before → after; a new card's fields; art asked for). Warnings ("⚠ Art prompt isn't in English") show without
//! opening it. The answer's Undo reverts them all.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{AgentPanel, Chat, Message};
use crate::agent::AgentAction;
use crate::agent::numbers;
use crate::agent::review::{self, FieldChange, ReviewItem, ReviewKind, ReviewStatus};
use crate::theme;

/// A value's length in the diff before it is cut.
const VALUE_CHARS: usize = 220;

impl AgentPanel {
    /// Puts `actions` in `message`'s list of changes, to be written by
    /// [`AgentPanel::apply_items`], except those that open a card; returns
    /// those. New cards are numbered past the set's and those not written
    /// yet in every chat's lists ([`crate::agent::numbers`]).
    pub(super) fn list_changes(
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

    /// Message `ix`'s changes: "3 changes" (or how far writing them got),
    /// a row each.
    pub(super) fn render_review(&self, ix: usize, message: &Message, cx: &mut Context<Self>) -> Option<AnyElement> {
        if message.review.is_empty() {
            return None;
        }
        let colors = theme::colors(cx);
        let n = message.review.len();
        let header = match self.applying_label(ix) {
            Some(applying) => applying,
            None if message.undone => format!("{n} change{}, undone", if n == 1 { "" } else { "s" }),
            None => format!("{n} change{}", if n == 1 { "" } else { "s" }),
        };
        let header = div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(header);
        let items: Vec<_> = message
            .review
            .iter()
            .enumerate()
            .map(|(i, item)| self.render_item(ix, i, item, message.undone, cx))
            .collect();
        Some(div().flex().flex_col().gap_1().mt_1().w_full().child(header).children(items).into_any_element())
    }

    /// Change `i` of message `ix`: its icon, name and file, a click
    /// opening its diff; warnings, art asked for and a print action's
    /// files (each opening its own diff) always show.
    fn render_item(&self, ix: usize, i: usize, item: &ReviewItem, undone: bool, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let icon = match item.kind {
            ReviewKind::Create => "+",
            ReviewKind::Update => "✎",
            ReviewKind::Art => "✦",
            ReviewKind::Lore => "¶",
            ReviewKind::Print => "▤",
            ReviewKind::Rename => "⇄",
            ReviewKind::Restore => "↺",
            ReviewKind::Deck => "❖",
        };
        // The Agent Instructions' update (`update_notes`) is written as print files are.
        let notes = format!("{}{}", crate::agent::memory::notes::TITLE, crate::agent::memory::notes::NOTES_FILE);
        let what = match item.kind == ReviewKind::Print {
            true if item.title == notes => "Agent Instructions",
            true if item.title.starts_with(crate::agent::set_settings::TITLE) => "Set",
            _ => item.what(),
        };
        let root = self.root.clone().unwrap_or_default();
        // A rename reads "Rename singe.toml → sveda.toml", the card's name after.
        // The file the name opens: a rename's new one; a print action's
        // files are listed under it, each its own.
        let opens = match item.rename() {
            Some((_, to)) => Some(to.to_string()),
            None if item.kind == ReviewKind::Print => None,
            None => Some(super::rounds::item_file(item, &root)).filter(|file| !file.is_empty()),
        };
        let (head, detail) = match item.rename() {
            Some((from, to)) => {
                let short = |file: &str| file.strip_prefix("card/").unwrap_or(file).to_string();
                (format!("{what} {} → {}", short(from), short(to)), item.title.clone())
            }
            None => {
                let file = super::rounds::item_file(item, &root);
                (
                    item.title.clone(),
                    match file.is_empty() {
                        true => what.to_string(),
                        false if item.kind == ReviewKind::Print => what.to_string(),
                        false if item.kind == ReviewKind::Deck => deck_detail(item, what),
                        false => format!("{what} · {}", file.trim_start_matches("card/")),
                    },
                )
            }
        };
        // Room for every item of a long list (up to 200 per round).
        let id = ix * 10_000 + i;
        let status = match item.status {
            ReviewStatus::Pending if self.applying_label(ix).is_some() => None,
            ReviewStatus::Pending => Some("not written"),
            ReviewStatus::Accepted if undone => Some("↶ undone"),
            ReviewStatus::Accepted => None,
            ReviewStatus::Rejected if item.kind == ReviewKind::Deck => Some("✕ cancelled"),
            ReviewStatus::Rejected => Some("✕ rejected"),
        };
        let dim = item.status != ReviewStatus::Accepted || undone;
        let warning = |change: &&FieldChange| change.field == review::WARNING;
        let details = item.changes.iter().any(|change| !warning(&change));
        let key = format!("item:{id}");
        let open = details && self.open_diffs.contains(&key);
        let title = div()
            .id(("review-title", id))
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .min_w_0()
            .test_support()
            .when(details, |el| {
                el.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                    if !this.open_diffs.remove(&key) {
                        this.open_diffs.insert(key.clone());
                    }
                    cx.notify();
                }))
            })
            .child(div().flex_none().w(px(10.)).text_color(colors.text_placeholder).child(match (details, open) {
                (false, _) => "",
                (true, false) => "▸",
                (true, true) => "▾",
            }))
            .child(div().flex_none().text_color(colors.border_focused).child(icon))
            .child(match opens {
                Some(rel) => name_link(id, head, rel, cx).into_any_element(),
                None => div().flex_none().text_color(colors.text).child(head).into_any_element(),
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_color(colors.text_placeholder)
                    .child(detail),
            )
            .children(status.map(|status| div().flex_none().text_color(colors.text_placeholder).child(status)));
        let lines: Vec<_> = item
            .changes
            .iter()
            .enumerate()
            .filter(|(_, change)| open || warning(change))
            .map(|(line, change)| change_line(id * 1000 + line, change, item.kind, cx))
            .collect();
        div()
            .id(("review-item", id))
            .flex()
            .flex_col()
            .gap_0p5()
            .px_1p5()
            .py_1()
            .rounded(px(4.))
            .border_1()
            .border_color(colors.border)
            .bg(colors.element_background)
            .text_size(theme::TEXT_UI_SM_SIZE)
            .when(dim, |el| el.opacity(0.55))
            .child(title)
            .children(lines)
            .children((item.kind == ReviewKind::Print).then(|| self.render_print_files(id, item, cx)))
            .when(item.art > 0, |el| {
                el.child(div().pl_2().text_color(colors.text_muted).child(format!(
                    "✦ Generate {} art image{}",
                    item.art,
                    if item.art == 1 { "" } else { "s" }
                )))
            })
            .into_any_element()
    }
}

/// "Deck · Main Deck 64 cards → 60 cards · Sideboard 2 cards → 6 cards",
/// what a deck's row says beside its name.
fn deck_detail(item: &ReviewItem, what: &str) -> String {
    let sizes = card::decks::Part::ALL.into_iter().filter_map(|part| {
        let change = item.changes.iter().find(|change| change.field == part.title())?;
        let after = change.after.as_deref().unwrap_or_default();
        Some(match &change.before {
            Some(before) => format!("{} {before} → {after}", part.title()),
            None => format!("{} {after}", part.title()),
        })
    });
    // Moved: "ALP → Old in Both".
    let place = item.changes.iter().find(|change| change.field == crate::agent::play::PLACE).map(|change| {
        let after = change.after.as_deref().unwrap_or_default();
        change.before.as_ref().map_or(after.to_owned(), |before| format!("{before} → {after}"))
    });
    // Cards put in columns and rows: "column 5", "3 places".
    let spots: Vec<&str> = (item.changes.iter())
        .filter_map(|change| change.field.split_once(": ").map(|(_, spot)| spot))
        .filter(|spot| crate::agent::play::placing::is_spot(spot))
        .collect();
    let spots = match spots.as_slice() {
        [] => None,
        [one] => Some(one.to_string()),
        many => Some(format!("{} places", many.len())),
    };
    std::iter::once(what.to_string()).chain(place).chain(spots).chain(sizes).collect::<Vec<_>>().join(" · ")
}

/// A row's name as a link to `rel`: the link color, underlined on
/// hover, the file as its tooltip; a click opens it as the tree does and
/// leaves the diff as it is.
fn name_link(id: usize, name: String, rel: String, cx: &mut Context<AgentPanel>) -> impl IntoElement + use<> {
    let colors = theme::colors(cx);
    let tip = SharedString::from(rel.clone());
    div()
        .id(("review-open", id))
        .flex_none()
        .text_color(colors.border_focused)
        .cursor_pointer()
        .hover(|el| el.underline())
        .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(window, cx))
        .child(name)
        .test_support()
        .on_click(cx.listener(move |this, _, window, cx| {
            cx.stop_propagation();
            this.workspace.update(cx, |workspace, cx| workspace.open_set_file(&rel, window, cx)).ok();
        }))
}

/// One field: `field: before → after`, or a new card's `field: value`;
/// the values are selectable. `id` tells this line's views apart.
fn change_line(id: usize, change: &FieldChange, kind: ReviewKind, cx: &App) -> AnyElement {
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
    let row = div().id(("review-line", id)).flex().flex_row().items_start().gap_1().pl_2().w_full().test_support();
    let row = row.child(label);
    if kind == ReviewKind::Create || change.before.is_none() {
        return row.child(after(value(&change.after)).flex_1()).into_any_element();
    }
    let (old, new) = (value(&change.before), value(&change.after));
    if old.chars().count() + new.chars().count() <= 40 {
        let arrow = div().text_color(colors.text_placeholder).child("→");
        return row.child(before(old)).child(arrow).child(after(new)).into_any_element();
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
    .into_any_element()
}

fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max - 1).collect();
    out.push('…');
    out
}
