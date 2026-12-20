//! What both overviews draw with: the legend, bars of the set's count
//! beside the goal's (the set's coloured as the set page colours a goal:
//! under, on or over), share rows and the numbers' formats.

use std::rc::Rc;

use card::compare::{Pair, Verdict};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::CompareView;
use crate::set_overview::{ON, OVER, UNDER, hex};
use crate::theme;
use crate::zoom::pt;

/// What a bar does when clicked: its index.
pub(super) type OnBar = Rc<dyn Fn(&mut CompareView, usize, &mut Context<CompareView>)>;

/// How far from the goal a count may be and still be on it: half a card,
/// or 15% of the goal.
pub(super) fn slack(goal: f32) -> f32 {
    (goal * 0.15).max(0.5)
}

pub(super) fn verdict_color(pair: Pair, slack: f32) -> Hsla {
    hex(match pair.verdict(slack) {
        Verdict::Under => UNDER,
        Verdict::On => ON,
        Verdict::Over => OVER,
    })
}

/// A count's colour against its goal.
pub(super) fn count_color(pair: Pair) -> Hsla {
    verdict_color(pair, slack(pair.goal))
}

/// The goal's colour: a muted grey-blue, the same on every chart.
pub(super) fn goal_color(colors: &theme::ThemeColors) -> Hsla {
    colors.text_muted.opacity(0.45)
}

/// A count: whole numbers as they are, a typical set's average to one
/// decimal under ten, else rounded.
pub(super) fn count(n: f32) -> String {
    if (n - n.round()).abs() < 0.05 || n >= 10. { format!("{:.0}", n) } else { format!("{n:.1}") }
}

pub(super) fn percent(share: f32) -> String {
    format!("{:.0}%", share * 100.)
}

/// An average, or `–` for none.
pub(super) fn average(value: Option<f32>) -> String {
    value.map_or("–".into(), |v| format!("{v:.1}"))
}

/// Your cards, coloured by the goal, and the goal's bar.
pub(super) fn legend(colors: &theme::ThemeColors) -> Div {
    let swatch = |color: Hsla| div().flex_none().size(pt(9.)).rounded(pt(2.)).bg(color);
    let item = |swatches: Vec<Div>, text: &'static str| {
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .children(swatches)
            .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(text))
    };
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .gap_x_4()
        .child(item(
            vec![swatch(hex(UNDER)), swatch(hex(ON)), swatch(hex(OVER))],
            "Your cards: under, on or over the goal",
        ))
        .child(item(vec![swatch(goal_color(colors))], "The goal set"))
}

/// A chart's panel, as the set page's (`stat_block`), filling its share
/// of the row and at least `min_width` wide.
pub(super) fn panel(title: impl Into<SharedString>, min_width: f32, colors: &theme::ThemeColors) -> Div {
    crate::set_overview::stat_block(title, colors).flex_1().min_w(pt(min_width))
}

/// Columns of two bars, the set's (coloured by the goal) and the goal's,
/// with both counts over them ("12 / 14.3": yours, then the goal's) and
/// the label under them. `selected` columns are outlined; `on_click` gets
/// the column's index.
pub(super) fn paired_bars(
    id: &'static str,
    labels: &[String],
    pairs: &[Pair],
    selected: impl Fn(usize) -> bool,
    on_click: OnBar,
    cx: &mut Context<CompareView>,
) -> Div {
    let tallest = pairs.iter().map(|p| p.ours.max(p.goal)).fold(0., f32::max).max(1.);
    let columns: Vec<_> = (0..pairs.len())
        .map(|ix| bar_column((id, ix), &labels[ix], pairs[ix], tallest, selected(ix), on_click.clone(), cx))
        .collect();
    div().flex().flex_row().gap_0p5().children(columns.into_iter().map(|c| c.flex_1().min_w(pt(30.))))
}

/// [`paired_bars`] for many columns: each `width` wide, wrapping onto
/// more lines rather than squeezing the labels.
pub(super) fn wrapped_bars(
    id: &'static str,
    labels: &[String],
    pairs: &[Pair],
    width: f32,
    selected: impl Fn(usize) -> bool,
    on_click: OnBar,
    cx: &mut Context<CompareView>,
) -> Div {
    let tallest = pairs.iter().map(|p| p.ours.max(p.goal)).fold(0., f32::max).max(1.);
    let columns: Vec<_> = (0..pairs.len())
        .map(|ix| bar_column((id, ix), &labels[ix], pairs[ix], tallest, selected(ix), on_click.clone(), cx))
        .collect();
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .gap_0p5()
        .gap_y_2()
        .children(columns.into_iter().map(|c| c.w(pt(width)).flex_none()))
}

/// One column of [`paired_bars`], `tallest` its bars' full height.
fn bar_column(
    id: (&'static str, usize),
    label: &str,
    pair: Pair,
    tallest: f32,
    selected: bool,
    on_click: OnBar,
    cx: &mut Context<CompareView>,
) -> Stateful<Div> {
    let colors = theme::colors(cx);
    let bar = |n: f32, color: Hsla| {
        div().w(pt(11.)).h(relative(n / tallest)).when(n > 0., |el| el.min_h(pt(2.))).rounded_t(pt(2.)).bg(color)
    };
    let ix = id.1;
    div()
        .id(id)
        .debug_selector(move || format!("{}-{ix}", id.0))
        .flex()
        .flex_col()
        .items_center()
        .gap_0p5()
        .py_0p5()
        .rounded(pt(4.))
        .cursor_pointer()
        .border_1()
        .border_color(if selected { colors.text_accent } else { colors.border_variant.opacity(0.) })
        .hover(|el| el.bg(colors.ghost_element_hover))
        .on_click(cx.listener(move |this, _, _, cx| on_click(this, ix, cx)))
        .text_size(theme::TEXT_UI_SM_SIZE)
        // Yours / the goal's, over the bars (thin spaces keep a narrow
        // column's line short).
        .child(
            div()
                .flex()
                .flex_row()
                .whitespace_nowrap()
                .child(div().text_color(colors.text).child(count(pair.ours)))
                .child(
                    div().text_color(colors.text_placeholder).child(format!("\u{2009}/\u{2009}{}", count(pair.goal))),
                ),
        )
        .child(
            div()
                .h(pt(84.))
                .flex()
                .flex_row()
                .items_end()
                .gap(pt(2.))
                .child(bar(pair.ours, count_color(pair).opacity(0.8)))
                .child(bar(pair.goal, goal_color(&colors))),
        )
        .child(div().text_color(colors.text_muted).whitespace_nowrap().child(label.to_string()))
}

/// A row of shares: the label, the set's bar over the goal's (each its
/// side's share), and both percentages; the set's coloured by the goal.
pub(super) fn share_row(
    id: (&'static str, usize),
    label: impl Into<SharedString>,
    shares: Pair,
    counts: Pair,
    selected: bool,
    on_click: Option<OnBar>,
    cx: &mut Context<CompareView>,
) -> Stateful<Div> {
    let colors = theme::colors(cx);
    let bar = |share: f32, color: Hsla| {
        div()
            .h(pt(7.))
            .w(relative(share.clamp(0., 1.)))
            .when(share > 0., |el| el.min_w(pt(2.)))
            .rounded(pt(2.))
            .bg(color)
    };
    let tint = verdict_color(shares, 0.03);
    let ix = id.1;
    div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .px_1()
        .py_0p5()
        .rounded(pt(4.))
        .border_1()
        .border_color(if selected { colors.text_accent } else { colors.border_variant.opacity(0.) })
        .text_size(theme::TEXT_UI_SM_SIZE)
        .when_some(on_click, |el, on_click| {
            el.cursor_pointer()
                .hover(|el| el.bg(colors.ghost_element_hover))
                .on_click(cx.listener(move |this, _, _, cx| on_click(this, ix, cx)))
        })
        .child(div().w(pt(132.)).flex_none().text_color(colors.text_muted).child(label.into()))
        .child(
            div()
                .flex_1()
                .min_w(pt(80.))
                .flex()
                .flex_col()
                .gap(pt(2.))
                .child(bar(shares.ours, tint.opacity(0.8)))
                .child(bar(shares.goal, goal_color(&colors))),
        )
        .child(
            div()
                .w(pt(92.))
                .flex_none()
                .flex()
                .flex_row()
                .justify_end()
                .gap_1()
                .child(div().text_color(colors.text).child(format!(
                    "{} ({})",
                    percent(shares.ours),
                    count(counts.ours)
                )))
                .child(div().text_color(colors.text_placeholder).child(percent(shares.goal))),
        )
}

/// A small note under a chart.
pub(super) fn note(text: impl Into<SharedString>, colors: &theme::ThemeColors) -> Div {
    div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(text.into())
}

/// Panels in a row that wraps in a narrow pane.
pub(super) fn row() -> Div {
    div().flex().flex_row().flex_wrap().gap_3().pb_3()
}

/// A summary panel's figure: its label over the set's value, big and
/// tinted, beside the goal's ("goal 16").
pub(super) fn figure(
    label: impl Into<SharedString>,
    ours: String,
    goal: String,
    tint: Hsla,
    colors: &theme::ThemeColors,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_0p5()
        .min_w(pt(120.))
        .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(label.into()))
        .child(
            div()
                .flex()
                .flex_row()
                .items_baseline()
                .gap_1p5()
                .child(div().text_size(rems(1.25)).text_color(tint).child(ours))
                .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(goal)),
        )
}

/// A summary panel ("CREATURES"): its figures in a wrapping row.
pub(super) fn summary(
    title: impl Into<SharedString>,
    figures: impl IntoIterator<Item = Div>,
    colors: &theme::ThemeColors,
) -> Div {
    panel(title, 300., colors).child(div().flex().flex_row().flex_wrap().gap_x_6().gap_y_2().children(figures))
}
