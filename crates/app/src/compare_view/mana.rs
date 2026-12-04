//! The Mana cost overview's charts, for the nonland cards: the mana value
//! curve (a bar opens Cards overview at that mana value), coloured pip
//! intensity, generic against coloured mana and X costs, and each colour
//! group's cost shapes.

use std::rc::Rc;

use card::compare::mana_costs::{INTENSITY, ManaCostStats, SHAPE_GROUPS, mv_label};
use card::compare::{Comparison, Pair, Selection};
use card::stats::{CURVE_MAX, ColorGroup};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::CompareView;
use super::charts::{self, OnBar, count, count_color, note, paired_bars, panel, row, share_row};
use crate::theme;
use crate::zoom::pt;

/// How many of a colour group's cost shapes are listed.
const SHAPES_SHOWN: usize = 8;

impl CompareView {
    pub(super) fn render_mana_costs(&self, comparison: &Comparison, cx: &mut Context<Self>) -> Div {
        let stats = ManaCostStats::of(comparison);
        if stats.cards.ours == 0. && stats.cards.goal == 0. {
            return self.render_empty("No nonland cards match the filter, yours or the goal's.", cx);
        }
        let colors = theme::colors(cx);
        let labels: Vec<String> = (0..=CURVE_MAX).map(mv_label).collect();
        let on_mv: OnBar = Rc::new(|this, v, cx| this.open_cards_at(v, false, cx));
        let curve = panel("MANA VALUE · NONLAND", 340., &colors)
            .child(paired_bars("mana-curve", &labels, &stats.curve, |_| false, on_mv, cx))
            .child(note(
                format!(
                    "{} nonland cards (goal {}), average mana value {:.2} (goal {:.2}). A bar shows its cards in Cards overview.",
                    count(stats.cards.ours),
                    count(stats.cards.goal),
                    stats.average.ours,
                    stats.average.goal
                ),
                &colors,
            ));
        let selected_pips = match &self.selection {
            Some(Selection::Pips(k)) => Some(*k),
            _ => None,
        };
        let intensity = panel("COLOURED PIPS · MOST OF ONE COLOUR", 340., &colors)
            .children(INTENSITY.iter().enumerate().map(|(k, label)| {
                let pair = stats.intensity[k];
                let on: OnBar = Rc::new(|this, k, cx| this.select(Selection::Pips(k), cx));
                share_row(
                    ("mana-pips", k),
                    *label,
                    pair.shares(stats.cards),
                    pair,
                    selected_pips == Some(k),
                    Some(on),
                    cx,
                )
            }))
            .children(self.render_selection(|s| matches!(s, Selection::Pips(_)), cx));
        let mix = self.render_mix(&stats, cx);
        let shapes = self.render_shapes(&stats, cx);
        div()
            .flex()
            .flex_col()
            .when(stats.cards.ours == 0., |el| {
                el.child(note("None of your cards match the filter; only the goal's costs show.", &colors).pb_2())
            })
            .child(row().child(curve).child(intensity))
            .child(row().child(mix))
            .child(row().child(shapes))
    }

    /// Generic against coloured mana, and X costs.
    fn render_mix(&self, stats: &ManaCostStats, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let share = stats.colored_share();
        let generic_share = Pair { ours: 1. - share.ours, goal: 1. - share.goal };
        let x_selected = self.selection == Some(Selection::X);
        let on_x: OnBar = Rc::new(|this, _, cx| this.select(Selection::X, cx));
        let per_card = |n: f32, cards: f32| if cards > 0. { n / cards } else { 0. };
        panel("GENERIC AND COLOURED MANA · X COSTS", 340., &colors)
            .child(share_row(("mana-mix", 0), "Coloured pips", share, stats.colored, false, None, cx))
            .child(share_row(("mana-mix", 1), "Generic mana", generic_share, stats.generic, false, None, cx))
            .child(share_row(("mana-mix", 2), "X costs", stats.x.shares(stats.cards), stats.x, x_selected, Some(on_x), cx))
            .child(note(
                format!(
                    "Per card: {:.1} coloured pips and {:.1} generic (goal {:.1} and {:.1}). A hybrid or {{2/W}} is one pip.",
                    per_card(stats.colored.ours, stats.cards.ours),
                    per_card(stats.generic.ours, stats.cards.ours),
                    per_card(stats.colored.goal, stats.cards.goal),
                    per_card(stats.generic.goal, stats.cards.goal),
                ),
                &colors,
            ))
            .children(self.render_selection(|s| *s == Selection::X, cx))
    }

    /// Each colour group's most common cost shapes, yours beside the
    /// goal's (scaled).
    fn render_shapes(&self, stats: &ManaCostStats, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let groups = SHAPE_GROUPS.iter().copied().filter(|g| stats.shapes_of(*g).next().is_some()).map(|group| {
            let rows: Vec<_> = stats.shapes_of(group).take(SHAPES_SHOWN).collect();
            let more = stats.shapes_of(group).count().saturating_sub(SHAPES_SHOWN);
            let tallest = rows.iter().map(|r| r.count.ours.max(r.count.goal)).fold(0., f32::max).max(1.);
            let lines = rows.into_iter().enumerate().map(|(ix, shape)| {
                let selection = Selection::Shape(group, shape.shape.clone());
                let selected = self.selection.as_ref() == Some(&selection);
                let pair = shape.count;
                let bar = |n: f32, color: Hsla| {
                    div()
                        .h(pt(5.))
                        .w(relative(n / tallest))
                        .when(n > 0., |el| el.min_w(pt(2.)))
                        .rounded(pt(1.))
                        .bg(color)
                };
                div()
                    .id(SharedString::from(format!("mana-shape-{}-{ix}", group.letter())))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .px_1()
                    .rounded(pt(3.))
                    .border_1()
                    .border_color(if selected { colors.text_accent } else { colors.border_variant.opacity(0.) })
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .cursor_pointer()
                    .hover(|el| el.bg(colors.ghost_element_hover))
                    .on_click(cx.listener(move |this, _, _, cx| this.select(selection.clone(), cx)))
                    .child(div().w(pt(58.)).flex_none().text_color(colors.text).child(shape.shape.clone()))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(pt(1.))
                            .child(bar(pair.ours, count_color(pair).opacity(0.8)))
                            .child(bar(pair.goal, charts::goal_color(&colors))),
                    )
                    .child(
                        div()
                            .w(pt(22.))
                            .flex_none()
                            .flex()
                            .justify_end()
                            .text_color(colors.text)
                            .child(count(pair.ours)),
                    )
                    .child(
                        div()
                            .w(pt(26.))
                            .flex_none()
                            .flex()
                            .justify_end()
                            .text_color(colors.text_placeholder)
                            .child(count(pair.goal)),
                    )
            });
            div()
                .flex()
                .flex_col()
                .gap(pt(2.))
                .w(pt(196.))
                .flex_none()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1p5()
                        .pb_0p5()
                        .child(crate::set_overview::group_dot(group))
                        .child(
                            div()
                                .text_size(theme::TEXT_UI_SM_SIZE)
                                .text_color(colors.text_muted)
                                .child(group_name(group)),
                        ),
                )
                .children(lines)
                .when(more > 0, |el| el.child(note(format!("+ {more} more"), &colors)))
        });
        let shown = stats.cards;
        panel("COST SHAPES BY COLOUR · YOURS AND THE GOAL'S", 340., &colors)
            .child(div().flex().flex_row().flex_wrap().gap_x_5().gap_y_3().children(groups))
            .child(note(
                format!(
                    "{} of your nonland cards, {} of the goal's (scaled). A shape lists its cards.",
                    count(shown.ours),
                    count(shown.goal)
                ),
                &colors,
            ))
            .children(self.render_selection(|s| matches!(s, Selection::Shape(..)), cx))
    }
}

fn group_name(group: ColorGroup) -> &'static str {
    match group {
        ColorGroup::White => "White",
        ColorGroup::Blue => "Blue",
        ColorGroup::Black => "Black",
        ColorGroup::Red => "Red",
        ColorGroup::Green => "Green",
        ColorGroup::Multicolor => "Multicolour",
        ColorGroup::Colorless => "Colourless",
        ColorGroup::Land => "Land",
    }
}
