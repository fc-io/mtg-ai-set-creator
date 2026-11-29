//! The set page's goals, read-only (`goals.toml`'s Preview edits them,
//! [`crate::goals_view`]): a goal's number, the note under a panel whose
//! goals don't add up, and the card types panel.

use crate::zoom::pt;
use card::stats::CardType;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::SetOverview;
use super::header::{OVER, hex, mark, stat_block};
use crate::theme;

/// A goal on the set page, read-only (`goals.toml`'s Preview changes it);
/// your own goals, set over the base, in blue.
pub(super) fn goal_value(goal: u32, explicit: bool, colors: &theme::ThemeColors) -> Div {
    div()
        .min_w(pt(22.))
        .text_size(theme::TEXT_UI_SM_SIZE)
        .text_color(if explicit { colors.border_focused } else { colors.text_muted })
        .when(explicit, |el| el.font_weight(FontWeight::SEMIBOLD))
        .child(goal.to_string())
}

/// A note under a panel whose goals don't add up to the set's size.
pub fn sum_note(what: &str, sum: u32, size: u32) -> Option<Div> {
    (sum != size).then(|| {
        div()
            .max_w(pt(220.))
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(hex(OVER))
            .child(format!("{what} goals add up to {sum}, not {size}"))
    })
}

/// How the types are counted, short, with the whole rule as its tooltip
/// (`card::stats::TYPE_RULE`): the types overlap, so they never get a
/// "goals add up to" note.
pub(super) fn type_rule_note(colors: &theme::ThemeColors) -> Stateful<Div> {
    div()
        .id("card-types-rule")
        .max_w(pt(220.))
        .text_size(theme::TEXT_UI_SM_SIZE)
        .text_color(colors.text_placeholder)
        .child("Once per type: an artifact creature is in both ⓘ")
        .tooltip(|window, cx| gpui_kit::component::tooltip::Tooltip::new(card::stats::TYPE_RULE).build(window, cx))
}

impl SetOverview {
    /// Card types against their goals.
    pub(super) fn render_types(&self, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let targets = self.project.read(cx).set.targets.clone().unwrap_or_default();
        let report = &self.report;
        let rows: Vec<Div> = CardType::ALL
            .iter()
            .enumerate()
            .map(|(ix, kind)| {
                let (actual, goal) = (report.types[ix], report.targets.types[ix]);
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .child(div().w(pt(80.)).text_color(colors.text_muted).child(kind.label()))
                    .child(div().w(pt(22.)).flex().justify_end().child(actual.to_string()))
                    .child(div().text_color(colors.text_placeholder).child("/"))
                    .child(goal_value(goal, targets.explicit_type(ix), &colors))
                    .child(mark(actual, goal))
            })
            .collect();
        stat_block("CARD TYPES", &colors).children(rows).child(type_rule_note(&colors))
    }
}
