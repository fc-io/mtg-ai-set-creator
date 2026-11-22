//! The overview's design panels: the colour × rarity skeleton (counts vs
//! targets, empty slots highlighted), each colour's common curve against
//! its target, the archetypes (signpost uncommon? commons tagged?) and
//! every card's lints.

use crate::zoom::pt;
use card::design::{self, TARGET_RARITIES};
use card::lint::Severity;
use card::stats::ColorGroup;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::header::{self, ON, OVER, UNDER, group_dot, hex, stat_block};
use super::{OverviewEvent, SetOverview};
use crate::theme;

/// Lints listed before "Show all".
const LINTS_SHOWN: usize = 12;

/// A skeleton cell: `actual/target`, tinted by how it compares; an empty
/// slot that should have cards gets a red outline.
fn cell(actual: u32, target: u32, colors: &theme::ThemeColors) -> Div {
    let tint = match actual.cmp(&target) {
        std::cmp::Ordering::Less => UNDER,
        std::cmp::Ordering::Equal => ON,
        std::cmp::Ordering::Greater => OVER,
    };
    let empty = actual == 0 && target > 0;
    div()
        .w(pt(64.))
        .h(pt(22.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(pt(3.))
        .text_size(theme::TEXT_UI_SM_SIZE)
        .when(target > 0 || actual > 0, |el| el.bg(hex(tint).opacity(if empty { 0.08 } else { 0.22 })))
        .border_1()
        .border_color(if empty { hex(UNDER) } else { colors.border_variant.opacity(0.) })
        .when(empty, |el| el.border_dashed())
        .child(div().text_color(colors.text).child(actual.to_string()))
        .child(div().text_color(colors.text_placeholder).child(format!("/{target}")))
}

fn head(text: impl Into<SharedString>, width: Rems, colors: &theme::ThemeColors) -> Div {
    div()
        .w(width)
        .flex()
        .justify_center()
        .text_size(theme::TEXT_UI_SM_SIZE)
        .text_color(colors.text_placeholder)
        .child(text.into())
}

fn row_label(group: ColorGroup, colors: &theme::ThemeColors) -> Div {
    div()
        .w(pt(92.))
        .flex()
        .flex_row()
        .items_center()
        .gap_1p5()
        .text_size(theme::TEXT_UI_SM_SIZE)
        .text_color(colors.text_muted)
        .child(group_dot(group))
        .child(design::group_name(group))
}

impl SetOverview {
    pub(super) fn render_panels(&self, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        div()
            .flex()
            .flex_col()
            .gap_3()
            .px_6()
            .pb_4()
            .border_b_1()
            .border_color(colors.border_variant)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_start()
                    .gap_3()
                    .text_color(colors.text)
                    .child(self.render_skeleton(&colors))
                    .child(self.render_common_curves(&colors))
                    .child(self.render_archetypes(&colors)),
            )
            .child(self.render_lints(&colors, cx))
    }

    fn render_skeleton(&self, colors: &theme::ThemeColors) -> Div {
        let report = &self.report;
        let header_row = div()
            .flex()
            .flex_row()
            .gap_1()
            .child(div().w(pt(92.)))
            .children(TARGET_RARITIES.iter().map(|r| head(header::rarity_label(*r), pt(64.), colors)));
        let rows = ColorGroup::ALL.iter().enumerate().map(|(g, group)| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .child(row_label(*group, colors))
                .children((0..4).map(|r| cell(report.skeleton[g][r], report.skeleton_targets[g][r], colors)))
        });
        let empty: usize = (0..8)
            .flat_map(|g| (0..4).map(move |r| (g, r)))
            .map(|(g, r)| report.skeleton_targets[g][r].saturating_sub(report.skeleton[g][r]) as usize)
            .sum();
        stat_block(format!("SKELETON · {empty} EMPTY SLOTS"), colors).child(header_row).children(rows)
    }

    fn render_common_curves(&self, colors: &theme::ThemeColors) -> Div {
        let report = &self.report;
        let header_row =
            div().flex().flex_row().gap_1().child(div().w(pt(92.))).children((0..card::stats::CURVE_MAX).map(|v| {
                let label = if v == card::stats::CURVE_MAX - 1 { format!("{v}+") } else { v.to_string() };
                head(label, pt(34.), colors)
            }));
        let rows = ColorGroup::ALL[..5].iter().enumerate().map(|(g, group)| {
            div().flex().flex_row().items_center().gap_1().child(row_label(*group, colors)).children(
                (0..card::stats::CURVE_MAX).map(|v| {
                    let (actual, target) = (report.common_curve[g][v], report.targets.common_curve[g][v]);
                    cell(actual, target, colors).w(pt(34.))
                }),
            )
        });
        stat_block("COMMON CURVE BY COLOUR (MANA VALUE)", colors).child(header_row).children(rows)
    }

    fn render_archetypes(&self, colors: &theme::ThemeColors) -> Div {
        let archetypes = &self.report.archetypes;
        let block = stat_block("ARCHETYPES · SIGNPOST · COMMONS", colors);
        if archetypes.is_empty() {
            return block.child(
                div()
                    .max_w(pt(260.))
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(colors.text_placeholder)
                    .child("No [[archetypes]] in set.toml yet (docs/set-format.md)."),
            );
        }
        block.children(archetypes.iter().map(|archetype| {
            let dots = card::targets::pair_colors(&archetype.pair)
                .map(|pair| pair.map(|c| ColorGroup::ALL[c as usize]))
                .map(|[a, b]| div().flex().flex_row().gap_0p5().child(group_dot(a)).child(group_dot(b)));
            let signpost = archetype.signposts.first().cloned();
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_1p5()
                .text_size(theme::TEXT_UI_SM_SIZE)
                .children(dots)
                .child(div().w(pt(22.)).text_color(colors.text).child(archetype.pair.clone()))
                .child(div().w(pt(110.)).overflow_hidden().text_color(colors.text_muted).child(archetype.name.clone()))
                .child(match signpost {
                    Some(name) => div().w(pt(140.)).overflow_hidden().text_color(hex(ON)).child(format!("✓ {name}")),
                    None => div().w(pt(140.)).text_color(hex(UNDER)).child("✗ no signpost"),
                })
                .child(
                    div()
                        .text_color(if archetype.commons == 0 { hex(UNDER) } else { colors.text })
                        .child(format!("{} C", archetype.commons)),
                )
        }))
    }

    fn render_lints(&self, colors: &theme::ThemeColors, cx: &mut Context<Self>) -> Div {
        // Set-wide art lints: names sharing a key, images matching no card.
        let root = self.project.read(cx).root.clone();
        let in_order: Vec<_> = self.cards_in_order().collect();
        let cards: Vec<&card::Card> = in_order.iter().map(|(_, cached)| &cached.card).collect();
        let shared = card::lint::art::shared_key_lints(&cards);
        let unmatched: Vec<(std::path::PathBuf, String, card::lint::Lint)> =
            card::lint::art::unmatched_art_lints(&root, &cards)
                .into_iter()
                .map(|(image, lint)| (root.join(&image), image, lint))
                .collect();
        let mut all: Vec<(&std::path::PathBuf, &str, &card::lint::Lint)> = in_order
            .iter()
            .flat_map(|(path, cached)| cached.lints.iter().map(move |lint| (*path, cached.card.name.as_str(), lint)))
            .chain(
                in_order
                    .iter()
                    .zip(&shared)
                    .filter_map(|((path, cached), lint)| Some((*path, cached.card.name.as_str(), lint.as_ref()?))),
            )
            .chain(unmatched.iter().map(|(path, image, lint)| (path, image.as_str(), lint)))
            .collect();
        all.sort_by_key(|(_, _, lint)| lint.severity);
        let counts = [Severity::Error, Severity::Warn, Severity::Info]
            .map(|s| all.iter().filter(|(_, _, lint)| lint.severity == s).count());
        let total = all.len();
        let shown = if self.all_lints { total } else { total.min(LINTS_SHOWN) };
        let title = format!("LINTS · {} ERRORS · {} WARNINGS · {} SUGGESTIONS", counts[0], counts[1], counts[2]);
        let block = stat_block(title, colors);
        if total == 0 {
            return block.child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(hex(ON)).child("✓ No lints"));
        }
        block
            .children(all.into_iter().take(shown).enumerate().map(|(ix, (path, name, lint))| {
                let path = path.clone();
                div()
                    .id(("overview-lint", ix))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_1()
                    .rounded(pt(3.))
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .hover(|el| el.bg(colors.ghost_element_hover))
                    .cursor_pointer()
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(OverviewEvent::Open(path.clone()))))
                    .child(
                        div().flex_none().size(pt(8.)).rounded_full().bg(header::severity_color(lint.severity, colors)),
                    )
                    .child(
                        div().w(pt(150.)).flex_none().overflow_hidden().text_color(colors.text).child(name.to_string()),
                    )
                    .child(div().w(pt(150.)).flex_none().text_color(colors.text_placeholder).child(lint.id))
                    .child(div().flex_1().text_color(colors.text_muted).child(lint.message.clone()))
            }))
            .when(total > LINTS_SHOWN, |el| {
                let label = if self.all_lints { "Show fewer".to_string() } else { format!("Show all {total}") };
                el.child(
                    div()
                        .id("overview-lints-more")
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(colors.border_focused)
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.all_lints = !this.all_lints;
                            cx.notify();
                        }))
                        .child(label),
                )
            })
    }
}
