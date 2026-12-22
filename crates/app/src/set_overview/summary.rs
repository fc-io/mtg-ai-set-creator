//! The set page's summary under its heading: a line each for the cards
//! (opens Cards), the issues (errors, warnings, suggestions and flagged
//! cards; opens Issues) and the goals (what they're based on and how many
//! areas are under; opens `goals.toml`).

use crate::zoom::pt;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::*;

use super::{CardsFocus, OverviewEvent, SetOverview};
use crate::theme;

/// "3 rarities, 2 colours under goal", or "on goal everywhere": how many
/// of each area's rows are under their goals.
pub(crate) fn goals_status(report: &card::design::Report) -> String {
    let targets = &report.targets;
    let under = |actual: &[u32], goals: &[u32]| actual.iter().zip(goals).filter(|(a, g)| a < g).count();
    let areas = [
        (under(&report.rarities, &targets.rarities), "rarity", "rarities"),
        (under(&report.colors, &targets.colors), "colour", "colours"),
        (under(&report.types, &targets.types), "card type", "card types"),
        (under(&report.curve, &targets.curve), "mana value", "mana values"),
    ];
    let parts: Vec<String> = areas
        .iter()
        .filter(|(n, _, _)| *n > 0)
        .map(|(n, one, many)| format!("{n} {}", if *n == 1 { one } else { many }))
        .collect();
    if parts.is_empty() { "nothing under goal".into() } else { format!("{} under goal", parts.join(", ")) }
}

/// "0 errors · 137 warnings · 12 suggestions · 4 flagged".
pub(crate) fn issues_status(counts: [usize; 3], flagged: usize) -> String {
    let plural = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    let mut line = format!(
        "{} · {} · {}",
        plural(counts[0], "error", "errors"),
        plural(counts[1], "warning", "warnings"),
        plural(counts[2], "suggestion", "suggestions")
    );
    if flagged > 0 {
        line.push_str(&format!(" · {flagged} flagged"));
    }
    line
}

impl SetOverview {
    /// Match Cards overview, including the Search box. Statistics below
    /// the bar always describe the whole set.
    pub(super) fn card_filter(&self, cx: &mut Context<Self>) -> Div {
        let counts = self.filter_counts(cx);
        crate::filter_bar::inset("set-filter", &self.filters, counts, cx)
    }

    /// (cards shown, cards in the set) by the filter and the search.
    pub(crate) fn filter_counts(&self, cx: &App) -> (usize, usize) {
        let state = self.filters.read(cx);
        let filter = state.with_search();
        if &filter == state.filter() {
            state.counts()
        } else {
            let cards = self.set_cards.read(cx);
            let shown = cards.in_order().filter(|(_, c)| filter.matches(&c.card, c.facts())).count();
            (shown, cards.in_order().count())
        }
    }

    pub(super) fn render_summary(&self, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let (counts, flagged, cards, loaded) = {
            let set_cards = self.set_cards.read(cx);
            (set_cards.counts(), set_cards.flagged_count(), set_cards.in_order().count(), set_cards.loaded())
        };
        let report = &self.report;
        let preset = &report.targets.preset;
        let based_on = match report.targets.custom {
            true => format!("custom, based on {}", preset.name),
            false => format!("based on {}", preset.name),
        };
        let link = |id: &'static str, title: &'static str, line: String, tip: &'static str| {
            div()
                .id(id)
                .flex()
                .flex_row()
                .items_center()
                .gap_1p5()
                .px_2()
                .py_1()
                .rounded(pt(4.))
                .border_1()
                .border_color(colors.border_variant)
                .bg(colors.panel_background)
                .text_size(theme::TEXT_UI_SM_SIZE)
                .hover(|el| el.bg(colors.ghost_element_hover))
                .cursor_pointer()
                .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
                .child(div().text_color(colors.text_placeholder).child(title))
                .child(div().text_color(colors.text).child(line))
                .child(div().text_color(colors.text_accent).child("→"))
        };
        let cards_line = match loaded {
            true if !self.filters.read(cx).with_search().is_empty() => "View matching cards".into(),
            true => format!("{cards} cards in collector-number order"),
            false => "reading…".to_string(),
        };
        let issues_line = match loaded {
            true => issues_status(counts, flagged),
            false => "checking…".to_string(),
        };
        let issue_color = if counts[0] > 0 { colors.error } else { colors.text_muted };
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap_2()
            .child(
                link(
                    "summary-cards",
                    "CARDS OVERVIEW",
                    cards_line,
                    "Open matching cards. Set statistics and goals always cover the whole set.",
                )
                .on_click(cx.listener(|_, _, _, cx| cx.emit(OverviewEvent::OpenCards(CardsFocus::Filter)))),
            )
            .child(
                link("summary-issues", "ISSUES", issues_line, "Every lint by kind, and the flagged cards")
                    .border_color(issue_color.opacity(0.6))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(OverviewEvent::OpenIssues))),
            )
            .child(
                link(
                    "summary-goals",
                    "GOALS",
                    format!("{based_on} · {}", goals_status(report)),
                    "Edit the goals in goals.toml",
                )
                .on_click(cx.listener(|_, _, _, cx| cx.emit(OverviewEvent::EditGoals))),
            )
    }
}
