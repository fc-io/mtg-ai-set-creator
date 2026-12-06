//! Drawing Issues: the heading with the severity filter and when the
//! lints were checked (and the flagged cards' toggle), the cards flagged
//! for review, and a section per kind of lint.

use crate::zoom::pt;
use card::lint::Severity;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{FLAGGED, Flagged, Group, IssuesView, ROWS_SHOWN};
use crate::cards_view::CardAction;
use crate::set_overview::{OverviewEvent, severity_color};
use crate::{icons, theme};

fn severity_name(severity: Severity, n: usize) -> &'static str {
    match (severity, n == 1) {
        (Severity::Error, true) => "error",
        (Severity::Error, false) => "errors",
        (Severity::Warn, true) => "warning",
        (Severity::Warn, false) => "warnings",
        (Severity::Info, true) => "suggestion",
        (Severity::Info, false) => "suggestions",
    }
}

/// "1 warning · 4 suggestions": a group's lints by severity (`self-name`
/// is a warning on most cards, a suggestion on instants and sorceries).
pub(super) fn group_counts(group: &Group) -> String {
    [Severity::Error, Severity::Warn, Severity::Info]
        .into_iter()
        .filter_map(|severity| {
            let n = group.issues.iter().filter(|issue| issue.lint.severity == severity).count();
            (n > 0).then(|| format!("{n} {}", severity_name(severity, n)))
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

/// A small bordered button.
fn button(id: impl Into<ElementId>, label: impl Into<SharedString>, colors: &theme::ThemeColors) -> Stateful<Div> {
    div()
        .id(id.into())
        .flex_none()
        .px_2()
        .py_0p5()
        .rounded(pt(4.))
        .border_1()
        .border_color(colors.border)
        .bg(colors.element_background)
        .text_size(theme::TEXT_UI_SM_SIZE)
        .text_color(colors.text)
        .hover(|el| el.bg(colors.ghost_element_hover))
        .cursor_pointer()
        .child(label.into())
}

/// A section's title line.
fn section_title(text: String, colors: &theme::ThemeColors) -> Div {
    div()
        .pt_5()
        .pb_1()
        .border_b_1()
        .border_color(colors.border)
        .text_size(theme::TEXT_UI_SM_SIZE)
        .text_color(colors.text_placeholder)
        .child(text)
}

impl IssuesView {
    fn render_filter(&self, counts: [usize; 3], cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let chips = [Severity::Error, Severity::Warn, Severity::Info].into_iter().enumerate().map(|(ix, severity)| {
            let on = self.shown.contains(&severity);
            let color = severity_color(severity, &colors);
            div()
                .id(("issues-severity", ix))
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .px_2()
                .py_0p5()
                .rounded(pt(4.))
                .border_1()
                .border_color(if on { color.opacity(0.8) } else { colors.border_variant })
                .when(on, |el| el.bg(color.opacity(0.12)))
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(if on { colors.text } else { colors.text_placeholder })
                .cursor_pointer()
                .hover(|el| el.bg(colors.ghost_element_hover))
                .on_click(cx.listener(move |this, _, _, cx| this.toggle(severity, cx)))
                .child(div().size(pt(8.)).rounded_full().bg(color))
                .child(format!("{} {}", counts[ix], severity_name(severity, counts[ix])))
        });
        div().flex().flex_row().flex_wrap().gap_2().children(chips)
    }

    fn render_group(&self, gx: usize, group: Group, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let id = group.id;
        let total = group.issues.len();
        let all = self.expanded.contains(id);
        let shown = if all { total } else { total.min(ROWS_SHOWN) };
        let cards = group.issues.iter().filter(|issue| card::project::is_card_file(&issue.path)).count();
        let rows: Vec<Stateful<Div>> = group
            .issues
            .iter()
            .take(shown)
            .enumerate()
            .map(|(ix, issue)| {
                let path = issue.path.clone();
                let on_card = card::project::is_card_file(&issue.path);
                div()
                    .id(("issue-row", gx * 10_000 + ix))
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
                        div()
                            .w(pt(180.))
                            .flex_none()
                            .overflow_hidden()
                            .text_color(colors.text)
                            .child(issue.name.clone()),
                    )
                    .child(
                        div().flex_1().min_w(pt(160.)).text_color(colors.text_muted).child(issue.lint.message.clone()),
                    )
                    .when_some(issue.lint.fix.as_ref().filter(|_| on_card), |el, fix| {
                        let tip: SharedString = fix.label.clone().into();
                        let path = issue.path.clone();
                        el.child(
                            button(("issue-row-fix", gx * 10_000 + ix), "Fix", &colors)
                                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.stop_propagation();
                                    cx.emit(OverviewEvent::QuickFix(id, Some(path.clone())));
                                })),
                        )
                    })
            })
            .collect();
        let fixable = group.fixable();
        let quick = group.quick_fixes();
        div()
            .flex()
            .flex_col()
            .gap_1()
            .pt_3()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(div().size(pt(9.)).rounded_full().bg(severity_color(group.severity, &colors)))
                    .child(div().text_color(colors.text).font_weight(FontWeight::SEMIBOLD).child(id))
                    .child(
                        div()
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .text_color(colors.text_placeholder)
                            .child(group_counts(&group)),
                    )
                    .when(quick > 0, |el| {
                        let label = group.issues.iter().find_map(|issue| issue.lint.fix.as_ref()).map(|fix| fix.label.clone());
                        let tip: SharedString = format!(
                            "Apply the fix{} on the {quick} card{} that have one, in one step you can undo in History",
                            label.map(|label| format!(" ({label})")).unwrap_or_default(),
                            if quick == 1 { "" } else { "s" }
                        )
                        .into();
                        el.child(
                            button(("issue-quick-fix", gx), format!("Fix all ({quick})"), &colors)
                                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                                .on_click(cx.listener(move |_, _, _, cx| cx.emit(OverviewEvent::QuickFix(id, None)))),
                        )
                    })
                    .when(fixable && quick == 0, |el| {
                        let tip: SharedString = format!(
                            "Ask the agent to fix the {cards} card{} with this lint; its changes wait in the review list",
                            if cards == 1 { "" } else { "s" }
                        )
                        .into();
                        el.child(
                            button(("issue-fix", gx), "✦ Fix all of this kind", &colors)
                                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                                .on_click(cx.listener(move |_, _, _, cx| cx.emit(OverviewEvent::FixLints(id)))),
                        )
                    }),
            )
            .child(div().flex().flex_col().gap_1().pl_4().children(rows))
            .when(total > ROWS_SHOWN, |el| {
                let label = if all { "Show fewer".to_string() } else { format!("Show all {total}") };
                el.child(
                    div()
                        .id(("issue-more", gx))
                        .pl_5()
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(colors.border_focused)
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.expanded.remove(id) {
                                this.expanded.insert(id);
                            }
                            cx.notify();
                        }))
                        .child(label),
                )
            })
    }

    /// The filter's "n flagged": shows or hides the flagged cards.
    fn render_flagged_chip(&self, count: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let colors = theme::colors(cx);
        let on = self.show_flagged;
        let color: Hsla = rgb(icons::FLAG_COLOR).into();
        div()
            .id("issues-flagged")
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .px_2()
            .py_0p5()
            .rounded(pt(4.))
            .border_1()
            .border_color(if on { color.opacity(0.8) } else { colors.border_variant })
            .when(on, |el| el.bg(color.opacity(0.12)))
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(if on { colors.text } else { colors.text_placeholder })
            .cursor_pointer()
            .hover(|el| el.bg(colors.ghost_element_hover))
            .on_click(cx.listener(|this, _, _, cx| this.toggle_flagged(cx)))
            .child(icons::flag(px(10.)))
            .child(format!("{count} flagged"))
    }

    /// The cards flagged for review, as a group like a lint kind's: the
    /// flag, its count and ✦ Review flagged, then a row per card (its name
    /// and mana cost, its note and the thread's last comments, Edit Note
    /// and Clear Flag in one column) that opens it on its Review view.
    fn render_flagged(&self, flagged: Vec<Flagged>, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let total = flagged.len();
        let all = self.expanded.contains(FLAGGED);
        let shown = if all { total } else { total.min(ROWS_SHOWN) };
        let small = |id: (&'static str, usize), label: &'static str| {
            button(id, label, &colors).px_1p5().py(px(0.)).justify_center()
        };
        let rows = flagged.into_iter().take(shown).enumerate().map(|(ix, card)| {
            let (open, edit, clear) = (card.path.clone(), card.path.clone(), card.path);
            let cost = (!card.cost.is_empty()).then(|| crate::agent::mana_text::line(&card.cost, px(12.)).flex_none());
            let comments = card.comments.into_iter().map(|line| {
                div()
                    .flex()
                    .flex_row()
                    .gap_1()
                    .child(div().flex_none().text_color(colors.text).child(format!("{}:", line.author)))
                    .child(crate::agent::mana_text::line(&line.text, px(11.)).min_w_0().text_color(colors.text_muted))
            });
            let count = (card.count > 0).then(|| {
                div().text_color(colors.text_placeholder).child(match card.count {
                    1 => "1 comment".to_string(),
                    n => format!("{n} comments"),
                })
            });
            div()
                .id(("flagged-row", ix))
                .flex()
                .flex_row()
                .items_start()
                .gap_2()
                .px_1()
                .py_0p5()
                .rounded(pt(3.))
                .text_size(theme::TEXT_UI_SM_SIZE)
                .hover(|el| el.bg(colors.ghost_element_hover))
                .cursor_pointer()
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(OverviewEvent::OpenReview(open.clone()))))
                .child(
                    div()
                        .w(pt(220.))
                        .flex_none()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_1p5()
                        .child(div().text_color(colors.text).font_weight(FontWeight::MEDIUM).child(card.name))
                        .children(cost),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(pt(160.))
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .when(card.note.is_some() || card.count == 0, |el| {
                            el.child(
                                div()
                                    .text_color(if card.note.is_some() {
                                        colors.text_muted
                                    } else {
                                        colors.text_placeholder
                                    })
                                    .child(card.note.unwrap_or_else(|| "(no note)".to_string())),
                            )
                        })
                        .children(comments)
                        .children(count),
                )
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .flex_col()
                        .items_stretch()
                        .gap_0p5()
                        .child(small(("flagged-edit", ix), "Edit note").on_click(cx.listener(move |_, _, _, cx| {
                            cx.stop_propagation();
                            cx.emit(OverviewEvent::Card(CardAction::Flag, edit.clone()));
                        })))
                        .child(small(("flagged-clear", ix), "Clear flag").on_click(cx.listener(move |_, _, _, cx| {
                            cx.stop_propagation();
                            cx.emit(OverviewEvent::Card(CardAction::ClearFlag, clear.clone()));
                        }))),
                )
        });
        div()
            .flex()
            .flex_col()
            .gap_1()
            .pt_3()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(icons::flag(px(11.)))
                    .child(div().text_color(colors.text).font_weight(FontWeight::SEMIBOLD).child("Flagged for review"))
                    .child(
                        div()
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .text_color(colors.text_placeholder)
                            .child(format!("{total} card{}", if total == 1 { "" } else { "s" })),
                    )
                    .child(
                        button("issues-review-flagged", "✦ Review flagged", &colors)
                            .tooltip(|window, cx| {
                                Tooltip::new(
                                    "Ask the agent to look at every flagged card's note and propose fixes to review",
                                )
                                .build(window, cx)
                            })
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(OverviewEvent::ReviewFlagged))),
                    ),
            )
            .child(div().flex().flex_col().gap_1().pl_4().children(rows.collect::<Vec<_>>()))
            .when(total > ROWS_SHOWN, |el| {
                let label = if all { "Show fewer".to_string() } else { format!("Show all {total}") };
                el.child(
                    div()
                        .id("flagged-more")
                        .pl_5()
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(colors.border_focused)
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            if !this.expanded.remove(FLAGGED) {
                                this.expanded.insert(FLAGGED);
                            }
                            cx.notify();
                        }))
                        .child(label),
                )
            })
    }
}

impl Render for IssuesView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let (counts, freshness, name, loaded) = {
            let set_cards = self.set_cards.read(cx);
            let name = set_cards.project().read(cx).display_name();
            (set_cards.counts(), set_cards.lint_freshness(), name, set_cards.loaded())
        };
        let groups = self.groups(cx);
        let shown: usize = groups.iter().map(|group| group.issues.len()).sum();
        let filter = self.render_filter(counts, cx);
        let lints: Vec<Div> =
            groups.into_iter().enumerate().map(|(gx, group)| self.render_group(gx, group, cx)).collect();
        let empty = (lints.is_empty() && loaded).then(|| {
            let total: usize = counts.iter().sum();
            let (text, color) = match total {
                0 => ("✓ No lints".to_string(), crate::set_overview::on_color()),
                _ => (format!("{total} lints, none of the kinds shown"), colors.text_placeholder),
            };
            div().pt_2().text_size(theme::TEXT_UI_SM_SIZE).text_color(color).child(text)
        });
        let flagged = self.flagged(cx);
        let flagged_count = flagged.len();
        let flagged_chip = self.render_flagged_chip(flagged_count, cx);
        let flagged = (self.show_flagged && flagged_count > 0).then(|| {
            div()
                .flex()
                .flex_col()
                .child(section_title(format!("FLAGGED FOR REVIEW · {flagged_count}"), &colors))
                .child(self.render_flagged(flagged, cx))
        });
        let no_flags = (self.show_flagged && flagged_count == 0 && loaded).then(|| {
            div().pt_5().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(format!(
                "No card is flagged for review. Flag one with Card ▸ Flag for Review… ({}).",
                crate::keys::label("secondary-shift-l")
            ))
        });
        div()
            .id("issues-view")
            .size_full()
            .bg(colors.editor_background)
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .px_6()
                    .py_5()
                    .text_color(colors.text)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(div().pr_2().text_size(pt(22.)).font_weight(FontWeight::SEMIBOLD).child("Issues"))
                            .child(div().text_color(colors.text_muted).child(name)),
                    )
                    .child(
                        div()
                            .pt_2()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap_3()
                            .child(filter)
                            .child(flagged_chip)
                            .child(freshness.element(cx)),
                    )
                    .when_some(self.message.clone(), |el, message| {
                        el.child(
                            div()
                                .pt_2()
                                .text_size(theme::TEXT_UI_SM_SIZE)
                                .text_color(crate::set_overview::on_color())
                                .child(message),
                        )
                    })
                    .children(flagged)
                    .child(section_title(format!("LINTS BY KIND · {shown} SHOWN"), &colors))
                    .children(lints)
                    .children(empty)
                    .children(no_flags)
                    .child(div().h(pt(40.))),
            )
    }
}
