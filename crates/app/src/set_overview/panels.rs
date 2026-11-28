//! The overview's design panels: the colour × rarity skeleton (counts vs
//! targets, empty slots highlighted; all cards or one card type,
//! `card::type_skeleton`), each colour's common curve against
//! its target, the archetypes (signpost uncommon? commons tagged?) and
//! every card's lints.

use crate::zoom::pt;
use card::design::{self, TARGET_RARITIES};
use card::lint::Severity;
use card::stats::{CardType, ColorGroup};
use card::type_skeleton;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::Button;
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::header::{self, ON, OVER, UNDER, group_dot, hex, stat_block};
use super::{OverviewEvent, SetOverview};
use crate::{dropdown, theme};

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
        .flex_1()
        .min_w(pt(56.))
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

/// The skeleton's type dropdown: "All types", "Creatures"; the type
/// counted as `Other` (battles, kindred) is "Other types".
pub(super) fn skeleton_type_label(kind: Option<CardType>) -> String {
    match kind {
        None => "All types".into(),
        Some(CardType::Other) => "Other types (battles…)".into(),
        Some(kind) => format!("{}s", kind.label()),
    }
}

/// A table's column heading, as wide as the cells under it: at least
/// `width`, sharing out the room left.
fn head(text: impl Into<SharedString>, width: Rems, colors: &theme::ThemeColors) -> Div {
    div()
        .flex_1()
        .min_w(width)
        .flex()
        .justify_center()
        .text_size(theme::TEXT_UI_SM_SIZE)
        .text_color(colors.text_placeholder)
        .child(text.into())
}

fn row_label(group: ColorGroup, colors: &theme::ThemeColors) -> Div {
    div()
        .flex_none()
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

/// A table at least `min_width` wide that scrolls sideways inside its
/// panel when the panel is narrower, rather than the whole page.
fn table(id: &'static str, min_width: f32, rows: impl IntoIterator<Item = Div>) -> Stateful<Div> {
    div()
        .id(id)
        .w_full()
        .overflow_x_scroll()
        .restrict_scroll_to_axis()
        .child(div().min_w(pt(min_width)).flex().flex_col().gap_1p5().children(rows))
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
            .text_color(colors.text)
            .children(self.render_design_panels(&colors, cx))
            .child(self.render_keywords(&colors, cx))
            .child(self.render_lints(&colors, cx))
    }

    /// The skeleton, the common curve and the archetypes: side by side
    /// with room for three; with room for two, the skeleton beside the
    /// archetypes (about as tall) and the common curve across under them;
    /// else one under another.
    fn render_design_panels(&self, colors: &theme::ThemeColors, cx: &mut Context<Self>) -> Vec<Div> {
        let skeleton_lines = 10.1 + if self.skeleton_type.is_some() { 2. } else { 0. };
        let skeleton = (self.render_skeleton(colors, cx), super::flow::lines(skeleton_lines));
        let curves = (self.render_common_curves(colors), super::flow::lines(6.));
        let archetypes = (self.render_archetypes(colors), self.archetype_height());
        match super::flow::wide_columns(self.pane_width) {
            2 => vec![super::flow::flow(vec![skeleton, archetypes], 2), curves.0],
            columns => vec![super::flow::flow(vec![skeleton, curves, archetypes], columns)],
        }
    }

    fn render_skeleton(&self, colors: &theme::ThemeColors, cx: &mut Context<Self>) -> Div {
        let report = &self.report;
        let (actual, targets) = match self.skeleton_type {
            Some(kind) => {
                let cards = self.cards_in_order().map(|(_, cached)| &cached.card);
                let goal = report.targets.types[kind.index()];
                (type_skeleton::counts(cards, kind), type_skeleton::targets(&report.skeleton_targets, kind, goal))
            }
            None => (report.skeleton, report.skeleton_targets),
        };
        let header_row = div()
            .flex()
            .flex_row()
            .gap_1()
            .child(div().flex_none().w(pt(92.)))
            .children(TARGET_RARITIES.iter().map(|r| head(header::rarity_label(*r), pt(56.), colors)));
        let rows = ColorGroup::ALL.iter().enumerate().map(|(g, group)| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .child(row_label(*group, colors))
                .children((0..4).map(|r| cell(actual[g][r], targets[g][r], colors)))
        });
        let empty: usize = (0..8)
            .flat_map(|g| (0..4).map(move |r| (g, r)))
            .map(|(g, r)| targets[g][r].saturating_sub(actual[g][r]) as usize)
            .sum();
        let title = match self.skeleton_type {
            Some(kind) => format!("SKELETON · {}S · {empty} EMPTY SLOTS", kind.label().to_uppercase()),
            None => format!("SKELETON · {empty} EMPTY SLOTS"),
        };
        let note = self.skeleton_type.map(|kind| {
            let goal = report.targets.types[kind.index()];
            let have: u32 = actual.iter().flatten().sum();
            div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(format!(
                "{have} of {goal} {}s. Each cell's goal is the type's goal shared out by the cells' goals{}.",
                kind.key(),
                if kind == CardType::Land { ", in the Land row" } else { ", outside the Land row" }
            ))
        });
        stat_block(title, colors)
            .child(div().flex().child(self.render_skeleton_type(cx)))
            .child(table("overview-skeleton", 92. + 4. * 60., std::iter::once(header_row).chain(rows)))
            .children(note)
    }

    /// "Type: All types ▾": the card type the skeleton shows.
    fn render_skeleton_type(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.skeleton_type;
        let label = format!("Type: {}", skeleton_type_label(current));
        let this = cx.entity().downgrade();
        Button::new("skeleton-type").label(label).outline().small().dropdown_caret(true).dropdown_menu(
            move |menu, _, _| {
                let pick = |kind: Option<CardType>| {
                    let this = this.clone();
                    move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                        this.update(cx, |this, cx| this.set_skeleton_type(kind, cx)).ok();
                    }
                };
                let mut menu =
                    menu.item(dropdown::choice(skeleton_type_label(None), current.is_none()).on_click(pick(None)));
                for kind in CardType::ALL {
                    menu = menu.item(
                        dropdown::choice(skeleton_type_label(Some(kind)), current == Some(kind))
                            .on_click(pick(Some(kind))),
                    );
                }
                menu
            },
        )
    }

    /// Shows `kind`'s cards in the skeleton, and keeps the choice.
    fn set_skeleton_type(&mut self, kind: Option<CardType>, cx: &mut Context<Self>) {
        if self.skeleton_type != kind {
            self.skeleton_type = kind;
            crate::workspace::save_skeleton_type(&self.project.read(cx).root, kind);
            cx.notify();
        }
    }

    fn render_common_curves(&self, colors: &theme::ThemeColors) -> Div {
        let report = &self.report;
        let header_row = div().flex().flex_row().gap_1().child(div().flex_none().w(pt(92.))).children(
            (0..card::stats::CURVE_MAX).map(|v| {
                let label = if v == card::stats::CURVE_MAX - 1 { format!("{v}+") } else { v.to_string() };
                head(label, pt(30.), colors)
            }),
        );
        let rows = ColorGroup::ALL[..5].iter().enumerate().map(|(g, group)| {
            div().flex().flex_row().items_center().gap_1().child(row_label(*group, colors)).children(
                (0..card::stats::CURVE_MAX).map(|v| {
                    let (actual, target) = (report.common_curve[g][v], report.targets.common_curve[g][v]);
                    cell(actual, target, colors).min_w(pt(30.))
                }),
            )
        });
        let min_width = 92. + card::stats::CURVE_MAX as f32 * 34.;
        stat_block("COMMON CURVE BY COLOUR (MANA VALUE)", colors).child(table(
            "overview-common-curve",
            min_width,
            std::iter::once(header_row).chain(rows),
        ))
    }

    /// The archetypes panel's estimated height (`flow`).
    fn archetype_height(&self) -> f32 {
        super::flow::lines(self.report.archetypes.len().max(2) as f32 * 0.84)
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
                .child(
                    div()
                        .flex_1()
                        .min_w(pt(80.))
                        .overflow_hidden()
                        .text_color(colors.text_muted)
                        .child(archetype.name.clone()),
                )
                .child(match signpost {
                    Some(name) => {
                        div().flex_1().min_w(pt(100.)).overflow_hidden().text_color(hex(ON)).child(format!("✓ {name}"))
                    }
                    None => div().flex_1().min_w(pt(100.)).text_color(hex(UNDER)).child("✗ no signpost"),
                })
                .child(
                    div()
                        .flex_none()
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
        // When they were checked, or which cards' are out of date.
        let block = stat_block(title, colors).child(self.lint_freshness().element(cx));
        if total == 0 {
            return block.child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(hex(ON)).child("✓ No lints"));
        }
        let rows: Vec<Stateful<Div>> = all
            .into_iter()
            .take(shown)
            .enumerate()
            .map(|(ix, (path, name, lint))| {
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
                    .child(div().flex_1().min_w(pt(160.)).text_color(colors.text_muted).child(lint.message.clone()))
            })
            .collect();
        block
            .child(
                div()
                    .id("overview-lints")
                    .w_full()
                    .overflow_x_scroll()
                    .restrict_scroll_to_axis()
                    .child(div().min_w(pt(500.)).flex().flex_col().gap_1p5().children(rows)),
            )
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
