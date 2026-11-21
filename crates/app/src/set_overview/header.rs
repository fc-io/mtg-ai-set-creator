//! The overview's header: the set's name, code, description and buttons,
//! the goals bar ([`super::goals`]), and its numbers against its goals:
//! cards, rarities, colours, card types, the mana curve and creatures at
//! common, each with an over/under mark and −/+ to change the goal.

use card::Rarity;
use card::design::{self, TARGET_RARITIES};
use card::lint::Severity;
use card::stats::{self, ColorGroup};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::goals::{stepper, sum_note};
use super::{OverviewEvent, SetOverview};
use crate::theme;
use card::targets_edit::GoalEdit;

pub(super) fn hex(rgb: u32) -> Hsla {
    rgba(rgb << 8 | 0xff).into()
}

/// Colour groups as swatches. Black is a lighter warm grey than black
/// mana's, so it shows on the dark theme; every swatch also has a rim.
pub(super) fn group_color(group: ColorGroup) -> Hsla {
    hex(match group {
        ColorGroup::White => 0xf3eccb,
        ColorGroup::Blue => 0x3d8fd6,
        ColorGroup::Black => 0x8a7c84,
        ColorGroup::Red => 0xd6532f,
        ColorGroup::Green => 0x3f9a57,
        ColorGroup::Multicolor => 0xd4b25b,
        ColorGroup::Colorless => 0xa9aeb3,
        ColorGroup::Land => 0xa07a52,
    })
}

/// A colour group's dot, rimmed so dark ones show on dark panels.
pub(super) fn group_dot(group: ColorGroup) -> Div {
    div().flex_none().size(px(9.)).rounded_full().bg(group_color(group)).border_1().border_color(hsla(0., 0., 1., 0.35))
}

pub(super) fn rarity_label(rarity: Rarity) -> &'static str {
    match rarity {
        Rarity::Common => "Common",
        Rarity::Uncommon => "Uncommon",
        Rarity::Rare => "Rare",
        Rarity::Mythic => "Mythic",
        Rarity::Special => "Special",
    }
}

pub(super) fn rarity_dot(rarity: Rarity) -> Hsla {
    hex(match rarity {
        Rarity::Common => 0x9a9a9a,
        Rarity::Uncommon => 0x9fb4c2,
        Rarity::Rare => 0xd4b25b,
        Rarity::Mythic => 0xe0612c,
        Rarity::Special => 0x8d5ab8,
    })
}

pub(super) fn severity_color(severity: Severity, colors: &theme::ThemeColors) -> Hsla {
    match severity {
        Severity::Error => colors.error,
        Severity::Warn => hex(0xe5c07b),
        Severity::Info => hex(0x61afef),
    }
}

/// Under target, on target and over target.
pub(super) const UNDER: u32 = 0xe06c75;
pub(super) const ON: u32 = 0x98c379;
pub(super) const OVER: u32 = 0xd19a66;

/// `▼ 5` under, `✓` on, `▲ 2` over target.
pub(super) fn mark(actual: u32, target: u32) -> Div {
    let (text, color) = match actual.cmp(&target) {
        std::cmp::Ordering::Less => (format!("▼{}", target - actual), UNDER),
        std::cmp::Ordering::Equal => ("✓".to_string(), ON),
        std::cmp::Ordering::Greater => (format!("▲{}", actual - target), OVER),
    };
    div().w(px(34.)).text_size(theme::TEXT_UI_SM_SIZE).text_color(hex(color)).child(text)
}

/// A labelled block of the stats row.
pub(super) fn stat_block(title: impl Into<SharedString>, colors: &theme::ThemeColors) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1p5()
        .p_3()
        .rounded(px(6.))
        .bg(colors.panel_background)
        .border_1()
        .border_color(colors.border_variant)
        .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(title.into()))
}

/// One row of a goal table: a swatch, a label, actual / goal (with its
/// stepper), a mark.
fn target_row(dot: Div, label: &'static str, actual: u32, goal: Div, target: u32, colors: &theme::ThemeColors) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_1p5()
        .text_size(theme::TEXT_UI_SM_SIZE)
        .child(dot)
        .child(div().w(px(72.)).text_color(colors.text_muted).child(label))
        .child(div().w(px(22.)).flex().justify_end().child(actual.to_string()))
        .child(div().text_color(colors.text_placeholder).child("/"))
        .child(goal)
        .child(mark(actual, target))
}

impl SetOverview {
    pub(super) fn render_header(&self, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let goals_bar = self.render_goals_bar(cx);
        let types = self.render_types(cx);
        let project = self.project.read(cx);
        let name = project.display_name();
        let code = project.set.code.clone();
        let description = project.set.description.clone();
        let goals = project.set.targets.clone().unwrap_or_default();
        let report = &self.report;
        let targets = &report.targets;
        let button = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .px_2()
                .py_0p5()
                .rounded(px(4.))
                .border_1()
                .border_color(colors.border)
                .bg(colors.element_background)
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(colors.text)
                .hover(|el| el.bg(colors.ghost_element_hover))
                .cursor_pointer()
                .child(label)
        };

        // Basic lands count toward no goal.
        let counted = (report.cards - report.basics) as u32;
        let size = stat_block("CARDS", &colors)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_end()
                    .gap_1()
                    .child(div().text_size(px(28.)).font_weight(FontWeight::SEMIBOLD).child(counted.to_string()))
                    .child(div().pb_1().text_color(colors.text_placeholder).child(format!("/ {}", targets.size)))
                    .child(div().pb_1().child(mark(counted, targets.size))),
            )
            .when(report.basics > 0, |el| {
                el.child(
                    div()
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(colors.text_placeholder)
                        .child(format!("+ {} basic lands", report.basics)),
                )
            })
            .when(!report.has_targets, |el| {
                el.child(
                    div()
                        .max_w(px(120.))
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(colors.text_placeholder)
                        .child("No [targets] in set.toml: defaults"),
                )
            });

        let rarity_rows: Vec<Div> = TARGET_RARITIES
            .iter()
            .enumerate()
            .map(|(ix, rarity)| {
                let goal = targets.rarities[ix];
                let edit = stepper(
                    format!("goal-rarity-{ix}"),
                    goal,
                    goals.explicit_rarity(ix),
                    move |n| GoalEdit::Rarity(ix, n),
                    &colors,
                    cx,
                );
                target_row(
                    div().flex_none().size(px(9.)).rounded_full().bg(rarity_dot(*rarity)),
                    rarity_label(*rarity),
                    report.rarities[ix],
                    edit,
                    goal,
                    &colors,
                )
            })
            .collect();
        let rarities = stat_block("RARITY", &colors).children(rarity_rows).children(sum_note(
            "Rarity",
            targets.rarities.iter().sum(),
            targets.size,
        ));

        // Colour distribution: one bar, a segment per group, then a table.
        let total = report.cards.max(1) as f32;
        let color_bar = div()
            .flex()
            .flex_row()
            .w(px(200.))
            .h(px(10.))
            .rounded(px(3.))
            .overflow_hidden()
            .bg(colors.element_background)
            .children(
                ColorGroup::ALL
                    .iter()
                    .zip(report.colors)
                    .filter(|(_, n)| *n > 0)
                    .map(|(group, n)| div().h_full().w(relative(n as f32 / total)).bg(group_color(*group))),
            );
        let color_rows: Vec<Div> = ColorGroup::ALL
            .iter()
            .enumerate()
            .map(|(ix, group)| {
                let goal = targets.colors[ix];
                let edit = stepper(
                    format!("goal-color-{ix}"),
                    goal,
                    goals.explicit_color(ix),
                    move |n| GoalEdit::Color(ix, n),
                    &colors,
                    cx,
                );
                target_row(group_dot(*group), design::group_name(*group), report.colors[ix], edit, goal, &colors)
            })
            .collect();
        let colours = stat_block("COLOURS", &colors).child(color_bar).children(color_rows).children(sum_note(
            "Colour",
            targets.color_total(),
            targets.size,
        ));

        // Mana curve of the nonland cards: a column per mana value, its
        // goal a tick across the bar, with −/+ under each.
        let curve_data = report.curve;
        let tallest = curve_data.iter().zip(targets.curve).map(|(n, g)| (*n).max(g)).max().unwrap_or(0).max(1) as f32;
        let bar_height = |n: u32| px(2. + 48. * n as f32 / tallest);
        let explicit_curve = goals.explicit_curve();
        let curve_columns: Vec<Div> = curve_data
            .iter()
            .enumerate()
            .map(|(value, &n)| {
                let goal = targets.curve[value];
                let label = if value == stats::CURVE_MAX { format!("{value}+") } else { value.to_string() };
                let tint = match n.cmp(&goal) {
                    std::cmp::Ordering::Less => UNDER,
                    std::cmp::Ordering::Equal => ON,
                    std::cmp::Ordering::Greater => OVER,
                };
                let goal_button = |up: bool, cx: &mut Context<Self>| {
                    div()
                        .id(SharedString::from(format!("goal-curve-{value}-{up}")))
                        .w(px(22.))
                        .flex()
                        .justify_center()
                        .rounded(px(3.))
                        .text_color(colors.text_placeholder)
                        .hover(|el| el.bg(colors.ghost_element_hover).text_color(colors.text))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                            let step = if event.modifiers().shift { 10 } else { 1 };
                            let new = if up { goal + step } else { goal.saturating_sub(step) };
                            if new != goal {
                                this.edit_goal(GoalEdit::Curve(value, new), cx);
                            }
                        }))
                        .child(if up { "+" } else { "−" })
                };
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_0p5()
                    .w(px(26.))
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .child(div().text_color(colors.text_muted).child(n.to_string()))
                    .child(
                        div()
                            .relative()
                            .w(px(16.))
                            .h(px(50.))
                            .flex()
                            .flex_col()
                            .justify_end()
                            .child(div().w_full().h(bar_height(n)).rounded_t(px(2.)).bg(hex(tint).opacity(0.75)))
                            .child(
                                div()
                                    .absolute()
                                    .left(px(-3.))
                                    .w(px(22.))
                                    .h(px(2.))
                                    .bottom(bar_height(goal) - px(1.))
                                    .bg(colors.text),
                            ),
                    )
                    .child(div().text_color(colors.text_placeholder).child(label))
                    .child(goal_button(true, cx))
                    .child(
                        div()
                            .text_color(if explicit_curve { colors.border_focused } else { colors.text_muted })
                            .child(goal.to_string()),
                    )
                    .child(goal_button(false, cx))
            })
            .collect();
        let curve = stat_block("MANA CURVE · NONLAND · GOAL —", &colors)
            .child(div().flex().flex_row().items_end().gap_0p5().children(curve_columns))
            .children(sum_note("Curve", targets.curve.iter().sum(), targets.size.saturating_sub(targets.colors[7])));

        // Creatures among commons, against the target share.
        let share = report.creature_share();
        let target_share = targets.creature_share;
        let creatures = stat_block("CREATURES AT COMMON", &colors)
            .child(
                div()
                    .relative()
                    .w(px(150.))
                    .h(px(10.))
                    .rounded(px(3.))
                    .overflow_hidden()
                    .bg(colors.element_background)
                    .child(div().h_full().w(relative(share)).bg(hex(0x3f9a57)))
                    .child(div().absolute().top_0().bottom_0().left(relative(target_share)).w(px(2.)).bg(colors.text)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_1()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .child(format!("{} of {} commons", report.common_creatures, report.commons))
                    .child(mark(report.common_creatures, report.creature_target())),
            )
            .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(format!(
                "{:.0}% (target {:.0}%)",
                share * 100.,
                target_share * 100.
            )))
            .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(format!(
                "All rarities: {} creatures, {} other",
                self.stats.creatures, self.stats.non_creatures
            )));

        div()
            .flex()
            .flex_col()
            .gap_3()
            .px_6()
            .pt_5()
            .pb_4()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        div().text_size(px(22.)).font_weight(FontWeight::SEMIBOLD).text_color(colors.text).child(name),
                    )
                    .when(!code.is_empty(), |el| {
                        el.child(
                            div()
                                .px_1p5()
                                .rounded(px(4.))
                                .bg(colors.element_background)
                                .text_size(theme::TEXT_UI_SM_SIZE)
                                .text_color(colors.text_muted)
                                .child(code),
                        )
                    })
                    .child(div().flex_1())
                    .child(
                        button("overview-fill-gaps", "✦ Fill skeleton gaps")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(OverviewEvent::FillGaps))),
                    )
                    .child(
                        button("overview-missing-art", "✦ Art for cards without art")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(OverviewEvent::MissingArt))),
                    )
                    .child(
                        button("overview-renumber", "Renumber cards")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(OverviewEvent::Renumber))),
                    )
                    .child(
                        button("overview-pick-order", "Pick order")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(OverviewEvent::PickOrder))),
                    )
                    .child(
                        button("overview-print", "Print…")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(OverviewEvent::Print))),
                    )
                    .child(
                        button("overview-edit-set", "Edit set.toml")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(OverviewEvent::EditSet))),
                    ),
            )
            .when(!description.is_empty(), |el| {
                el.child(div().text_size(theme::TEXT_UI_SIZE).text_color(colors.text_muted).child(description))
            })
            .child(goals_bar)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_start()
                    .gap_3()
                    .text_color(colors.text)
                    .child(div().flex().flex_col().gap_3().child(size).child(rarities))
                    .child(colours)
                    .child(types)
                    .child(div().flex().flex_col().gap_3().child(curve).child(creatures)),
            )
    }
}
