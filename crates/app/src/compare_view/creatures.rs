//! The Creature overview's charts: the creatures' count and average P/T,
//! power and toughness bars, the P/T grid, and stats by mana value (the
//! "vanilla test": what a creature of each mana value gets).

use std::rc::Rc;

use card::compare::creatures::{BUCKETS, CreatureStats, GRID, bucket_label, combo_label, combos};
use card::compare::{Comparison, Pair, Selection};
use card::stats::CURVE_MAX;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::CompareView;
use super::charts::{self, OnBar, average, count, count_color, note, paired_bars, panel, percent, row, wrapped_bars};
use crate::theme;
use crate::zoom::pt;

/// How far an average may be from the goal's and still be on it.
const AVERAGE_SLACK: f32 = 0.3;

fn avg_pair(a: card::compare::creatures::Average) -> Option<Pair> {
    Some(Pair { ours: a.ours?, goal: a.goal? })
}

impl CompareView {
    pub(super) fn render_creatures(&self, comparison: &Comparison, cx: &mut Context<Self>) -> Div {
        let stats = CreatureStats::of(comparison);
        if stats.creatures.ours == 0. && stats.creatures.goal == 0. {
            return self.render_empty("No creatures match the filter, yours or the goal's.", cx);
        }
        let colors = theme::colors(cx);
        let summary = self.render_creature_summary(comparison, &stats, cx);
        let labels: Vec<String> = (0..BUCKETS).map(bucket_label).collect();
        let selected = |pick: fn(&Selection) -> Option<usize>| {
            let current = self.selection.as_ref().and_then(pick);
            move |ix| current == Some(ix)
        };
        let on_power: OnBar = Rc::new(|this, ix, cx| this.select(Selection::Power(ix), cx));
        let on_toughness: OnBar = Rc::new(|this, ix, cx| this.select(Selection::Toughness(ix), cx));
        let power = panel("POWER", 300., &colors)
            .child(paired_bars(
                "creature-power",
                &labels,
                &stats.power,
                selected(|s| if let Selection::Power(p) = s { Some(*p) } else { None }),
                on_power,
                cx,
            ))
            .children(self.render_selection(|s| matches!(s, Selection::Power(_)), cx));
        let toughness = panel("TOUGHNESS", 300., &colors)
            .child(paired_bars(
                "creature-toughness",
                &labels,
                &stats.toughness,
                selected(|s| if let Selection::Toughness(t) = s { Some(*t) } else { None }),
                on_toughness,
                cx,
            ))
            .children(self.render_selection(|s| matches!(s, Selection::Toughness(_)), cx));
        let combos = self.render_combos(comparison, cx);
        let grid = self.render_grid(&stats, cx);
        let by_mv = self.render_by_mana_value(&stats, cx);
        div()
            .flex()
            .flex_col()
            .when(stats.creatures.ours == 0., |el| {
                el.child(note("None of your cards match the filter; only the goal's creatures show.", &colors).pb_2())
            })
            .child(row().child(summary))
            .child(row().child(power).child(toughness))
            .child(row().child(combos))
            .child(row().child(grid).child(by_mv))
    }

    fn render_creature_summary(&self, comparison: &Comparison, stats: &CreatureStats, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let total = comparison.count(|_| true);
        let share = stats.creatures.shares(total);
        let figure = |label: &'static str, ours: String, goal: String, tint: Hsla| {
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .min_w(pt(120.))
                .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(label))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_baseline()
                        .gap_1p5()
                        .child(div().text_size(rems(1.25)).text_color(tint).child(ours))
                        .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(goal)),
                )
        };
        let avg = &stats.average;
        let pt_text = |p: Option<f32>, t: Option<f32>| format!("{}/{}", average(p), average(t));
        let sum_tint = avg_pair(avg.sum).map_or(colors.text, |pair| charts::verdict_color(pair, AVERAGE_SLACK * 2.));
        panel("CREATURES", 300., &colors).child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap_x_6()
                .gap_y_2()
                .child(figure(
                    "Creatures",
                    count(stats.creatures.ours),
                    format!("goal {}", count(stats.creatures.goal)),
                    count_color(stats.creatures),
                ))
                .child(figure(
                    "Share of the cards shown",
                    percent(share.ours),
                    format!("goal {}", percent(share.goal)),
                    charts::verdict_color(share, 0.05),
                ))
                .child(figure(
                    "Average power/toughness",
                    pt_text(avg.power.ours, avg.toughness.ours),
                    format!("goal {}", pt_text(avg.power.goal, avg.toughness.goal)),
                    sum_tint,
                ))
                .child(figure(
                    "Average P+T",
                    average(avg.sum.ours),
                    format!("goal {}", average(avg.sum.goal)),
                    sum_tint,
                )),
        )
    }

    /// A bar pair per P/T combination the goal has (6 and up folded into
    /// 6+), plus any only the set has; `*` ones last.
    fn render_combos(&self, comparison: &Comparison, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let bars = combos(comparison);
        let labels: Vec<String> = bars.iter().map(|b| combo_label(b.combo)).collect();
        let pairs: Vec<Pair> = bars.iter().map(|b| b.count).collect();
        let current = match &self.selection {
            Some(Selection::Combo(p, t)) => Some((*p, *t)),
            _ => None,
        };
        let keys: Vec<(u32, u32)> = bars.iter().map(|b| b.combo).collect();
        let selected = {
            let keys = keys.clone();
            move |ix: usize| current == Some(keys[ix])
        };
        let on_click: OnBar = Rc::new(move |this, ix, cx| {
            let (p, t) = keys[ix];
            this.select(Selection::Combo(p, t), cx)
        });
        panel("P/T", 300., &colors)
            .child(wrapped_bars("creature-pt", &labels, &pairs, 38., selected, on_click, cx))
            .when(pairs.iter().any(|p| p.goal == 0.), |el| {
                el.child(note("A combination the goal doesn't have shows with a goal of 0.", &colors))
            })
            .children(self.render_selection(|s| matches!(s, Selection::Combo(..)), cx))
    }

    /// Power down, toughness across: each cell the set's count over the
    /// goal's, shaded by how many either has and tinted by the goal.
    fn render_grid(&self, stats: &CreatureStats, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let most = stats.grid.iter().flatten().map(|p| p.ours.max(p.goal)).fold(0., f32::max).max(1.);
        let head = |text: String| {
            div()
                .w(pt(40.))
                .flex_none()
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(colors.text_placeholder)
                .flex()
                .justify_center()
                .child(text)
        };
        let header = div()
            .flex()
            .flex_row()
            .gap(pt(2.))
            .child(head("P \\ T".into()))
            .children((0..GRID).map(|t| head(bucket_label(t))));
        let selected = match &self.selection {
            Some(Selection::Cell(p, t)) => Some((*p, *t)),
            _ => None,
        };
        let rows = (0..GRID).map(|p| {
            let cells = (0..GRID).map(|t| {
                let pair = stats.grid[p][t];
                let empty = pair.ours == 0. && pair.goal == 0.;
                let heat = pair.ours.max(pair.goal) / most;
                div()
                    .id(("creature-cell", p * GRID + t))
                    .w(pt(40.))
                    .h(pt(30.))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .rounded(pt(3.))
                    .border_1()
                    .border_color(if selected == Some((p, t)) {
                        colors.text_accent
                    } else {
                        colors.border_variant.opacity(0.4)
                    })
                    .when(!empty, |el| {
                        el.bg(count_color(pair).opacity(0.1 + 0.5 * heat))
                            .cursor_pointer()
                            .hover(|el| el.border_color(colors.text_muted))
                            .on_click(cx.listener(move |this, _, _, cx| this.select(Selection::Cell(p, t), cx)))
                    })
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .when(!empty, |el| {
                        el.child(div().text_color(colors.text).line_height(rems(0.85)).child(count(pair.ours))).child(
                            div().text_color(colors.text_placeholder).line_height(rems(0.85)).child(count(pair.goal)),
                        )
                    })
            });
            div().flex().flex_row().gap(pt(2.)).child(head(bucket_label(p))).children(cells)
        });
        let variable = Pair {
            ours: stats.power[card::compare::creatures::VARIABLE].ours
                + stats.toughness[card::compare::creatures::VARIABLE].ours,
            goal: stats.power[card::compare::creatures::VARIABLE].goal
                + stats.toughness[card::compare::creatures::VARIABLE].goal,
        };
        panel("P/T GRID · YOURS OVER THE GOAL'S", 380., &colors)
            .child(div().flex().flex_col().gap(pt(2.)).child(header).children(rows))
            .when(variable.ours > 0. || variable.goal > 0., |el| {
                el.child(note("Creatures with * or X in their power or toughness aren't in the grid.", &colors))
            })
            .children(self.render_selection(|s| matches!(s, Selection::Cell(..)), cx))
    }

    /// Each mana value's creatures and their average stats, against the
    /// goal's; a row's mana value opens Cards overview at it.
    fn render_by_mana_value(&self, stats: &CreatureStats, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let cell = |w: f32| div().w(pt(w)).flex_none().flex().flex_row().items_baseline().gap_1();
        let header = div()
            .flex()
            .flex_row()
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(colors.text_placeholder)
            .child(cell(40.).child("MV"))
            .child(cell(86.).child("Creatures"))
            .child(cell(84.).child("Power"))
            .child(cell(84.).child("Toughness"))
            .child(cell(84.).child("P+T"));
        let figure = |ours: String, goal: String, tint: Hsla| {
            [div().text_color(tint).child(ours), div().text_color(colors.text_placeholder).child(goal)]
        };
        let avg_figure = |a: card::compare::creatures::Average, slack: f32| {
            let tint = avg_pair(a).map_or(colors.text, |pair| charts::verdict_color(pair, slack));
            figure(average(a.ours), average(a.goal), tint)
        };
        let rows = stats.by_mv.iter().enumerate().map(|(v, mv)| {
            let label = card::compare::mana_costs::mv_label(v);
            div()
                .id(("creature-mv", v))
                .flex()
                .flex_row()
                .py_0p5()
                .rounded(pt(3.))
                .text_size(theme::TEXT_UI_SM_SIZE)
                .cursor_pointer()
                .hover(|el| el.bg(colors.ghost_element_hover))
                .tooltip(move |window, cx| {
                    gpui_kit::component::tooltip::Tooltip::new("Show these creatures in Cards overview")
                        .build(window, cx)
                })
                .on_click(cx.listener(move |this, _, _, cx| this.open_cards_at(v, true, cx)))
                .child(cell(40.).text_color(colors.text_muted).child(label))
                .child(cell(86.).children(figure(count(mv.count.ours), count(mv.count.goal), count_color(mv.count))))
                .child(cell(84.).children(avg_figure(mv.power, AVERAGE_SLACK)))
                .child(cell(84.).children(avg_figure(mv.toughness, AVERAGE_SLACK)))
                .child(cell(84.).children(avg_figure(mv.sum, AVERAGE_SLACK * 2.)))
        });
        let sums: Vec<Pair> = stats
            .by_mv
            .iter()
            .map(|mv| Pair { ours: mv.sum.ours.unwrap_or(0.), goal: mv.sum.goal.unwrap_or(0.) })
            .collect();
        let labels: Vec<String> = (0..=CURVE_MAX).map(card::compare::mana_costs::mv_label).collect();
        let on_mv: OnBar = Rc::new(|this, v, cx| this.open_cards_at(v, true, cx));
        panel("BY MANA VALUE · AVERAGE STATS, YOURS AND THE GOAL'S", 400., &colors)
            .child(div().flex().flex_col().child(header).children(rows))
            .child(note("Average P+T at each mana value (the vanilla test):", &colors).pt_2())
            .child(average_bars(&labels, &sums, on_mv, cx))
    }
}

/// [`paired_bars`] of averages: one decimal, and no column selected.
fn average_bars(labels: &[String], sums: &[Pair], on_click: OnBar, cx: &mut Context<CompareView>) -> Div {
    paired_bars("creature-sum", labels, sums, |_| false, on_click, cx)
}
