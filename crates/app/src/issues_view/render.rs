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
use crate::ui::{count, show_all_label, small_button, toggle_in};
use crate::{icons, theme};

/// "3 warnings": `n` lints of `severity`.
fn severity_count(severity: Severity, n: usize) -> String {
    match severity {
        Severity::Error => count(n, "error", "errors"),
        Severity::Warn => count(n, "warning", "warnings"),
        Severity::Info => count(n, "suggestion", "suggestions"),
    }
}

/// "1 warning · 4 suggestions": a group's lints by severity (`self-name`
/// is a warning on most cards, a suggestion on instants and sorceries).
pub(super) fn group_counts(group: &Group) -> String {
    [Severity::Error, Severity::Warn, Severity::Info]
        .into_iter()
        .filter_map(|severity| {
            let n = group.issues.iter().filter(|issue| issue.lint.severity == severity).count();
            (n > 0).then(|| severity_count(severity, n))
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

/// A filter's chip, tinted `color` while `on`: `lead` (a dot, an icon),
/// then what the caller adds.
fn toggle_chip(
    id: impl Into<ElementId>,
    on: bool,
    color: Hsla,
    lead: impl IntoElement,
    colors: &theme::ThemeColors,
) -> Stateful<Div> {
    div()
        .id(id.into())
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
        .child(lead)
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
    /// "Show all n" / "Show fewer" under a section cut short: shows all of
    /// `key`'s rows, or its first few again.
    fn show_all(
        &self,
        id: impl Into<ElementId>,
        key: &'static str,
        total: usize,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        div()
            .id(id.into())
            .pl_5()
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(theme::colors(cx).border_focused)
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                toggle_in(&mut this.expanded, key);
                cx.notify();
            }))
            .child(show_all_label(total, self.expanded.contains(key)))
    }

    fn render_filter(&self, counts: [usize; 3], cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let chips = [Severity::Error, Severity::Warn, Severity::Info].into_iter().enumerate().map(|(ix, severity)| {
            let color = severity_color(severity, &colors);
            let dot = div().size(pt(8.)).rounded_full().bg(color);
            toggle_chip(("issues-severity", ix), self.shown.contains(&severity), color, dot, &colors)
                .on_click(cx.listener(move |this, _, _, cx| this.toggle(severity, cx)))
                .child(severity_count(severity, counts[ix]))
        });
        div().flex().flex_row().flex_wrap().gap_2().children(chips)
    }

    fn render_group(&self, gx: usize, group: &Group, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let id = group.id;
        let term = matches!(id, card::lang::terms::OLD | card::lang::terms::CHECK);
        let total = group.issues.len();
        let all = self.expanded.contains(id);
        let shown = if all { total } else { total.min(ROWS_SHOWN) };
        let cards = group.issues.iter().filter(|issue| card::project::is_card_file(&issue.path)).count();
        let names = self.row_names(group.issues.iter().take(shown), cx);
        let rows: Vec<Stateful<Div>> = group
            .issues
            .iter()
            .take(shown)
            .zip(names)
            .enumerate()
            .map(|(ix, (issue, name))| {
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
                    .child(div().w(pt(180.)).flex_none().overflow_hidden().text_color(colors.text).child(name))
                    .child(
                        div().flex_1().min_w(pt(160.)).text_color(colors.text_muted).child(issue.lint.message.clone()),
                    )
                    .when(term && !on_card, |el| {
                        let source = issue.path.clone();
                        el.child(small_button(("issue-source", gx * 10_000 + ix), "Open keyword", cx).on_click(
                            cx.listener(move |_, _, _, cx| {
                                cx.stop_propagation();
                                cx.emit(OverviewEvent::Open(source.clone()));
                            }),
                        ))
                    })
                    .when_some(issue.lint.fix.as_ref().filter(|_| on_card || term), |el, fix| {
                        let tip: SharedString = fix.label.clone().into();
                        let path = issue.path.clone();
                        let fix = fix.clone();
                        el.child(
                            small_button(("issue-row-fix", gx * 10_000 + ix), "Fix", cx)
                                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.stop_propagation();
                                    if term {
                                        cx.emit(OverviewEvent::FixTerm(path.clone(), fix.clone()));
                                    } else {
                                        cx.emit(OverviewEvent::QuickFix(id, Some(path.clone())));
                                    }
                                })),
                        )
                    })
                    .when(term, |el| {
                        let path = issue.path.clone();
                        let message = issue.lint.message.clone();
                        el.child(
                            small_button(("issue-ignore", gx * 10_000 + ix), "Ignore", cx)
                                .tooltip(|window, cx| {
                                    Tooltip::new("Hide this finding in Issues until you reopen the set")
                                        .build(window, cx)
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.set_cards
                                        .update(cx, |cards, cx| cards.ignore_term(path.clone(), message.clone(), cx));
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
                    .child(div().text_color(colors.text).font_weight(FontWeight::SEMIBOLD).child(match id {
                        card::lang::terms::OLD => "Outdated terminology",
                        card::lang::terms::CHECK => "Check terminology",
                        _ => id,
                    }))
                    .child(
                        div()
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .text_color(colors.text_placeholder)
                            .child(group_counts(group)),
                    )
                    .when(!term && quick > 0, |el| {
                        let label =
                            group.issues.iter().find_map(|issue| issue.lint.fix.as_ref()).map(|fix| fix.label.clone());
                        let tip: SharedString = format!(
                            "Apply the fix{} on the {} that have one, in one step you can undo in History",
                            label.map(|label| format!(" ({label})")).unwrap_or_default(),
                            count(quick, "card", "cards")
                        )
                        .into();
                        el.child(
                            small_button(("issue-quick-fix", gx), format!("Fix all ({quick})"), cx)
                                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                                .on_click(cx.listener(move |_, _, _, cx| cx.emit(OverviewEvent::QuickFix(id, None))))
                                .test_support(),
                        )
                    })
                    .when(!term && fixable && quick == 0, |el| {
                        let tip: SharedString = format!(
                            "Ask the agent to fix the {} with this lint; its changes apply at once (Undo in the chat)",
                            count(cards, "card", "cards")
                        )
                        .into();
                        let fix = small_button(("issue-fix", gx), "✦ Fix all of this kind", cx);
                        el.child(
                            match crate::ai_gate::hint(crate::ai_gate::Need::Text, cx) {
                                Some(hint) => crate::ai_gate::lock(fix, hint),
                                None => fix
                                    .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(OverviewEvent::FixLints(id)))),
                            }
                            .test_support(),
                        )
                    }),
            )
            .child(div().flex().flex_col().gap_1().pl_4().children(rows))
            .when(total > ROWS_SHOWN, |el| el.child(self.show_all(("issue-more", gx), id, total, cx)))
    }

    /// The filter's "n flagged": shows or hides the flagged cards.
    fn render_flagged_chip(&self, count: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let colors = theme::colors(cx);
        let color: Hsla = rgb(icons::FLAG_COLOR).into();
        toggle_chip("issues-flagged", self.show_flagged, color, icons::flag(px(10.)), &colors)
            .on_click(cx.listener(|this, _, _, cx| this.toggle_flagged(cx)))
            .child(format!("{count} flagged"))
    }

    /// The cards flagged for review, as a group like a lint kind's: the
    /// flag, its count and ✦ Review flagged, then a row per card (its name
    /// and mana cost, the thread's last comments and Clear Flag) that opens
    /// it on its Review view.
    fn render_flagged(&self, flagged: &[Flagged], cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let total = flagged.len();
        let all = self.expanded.contains(FLAGGED);
        let shown = if all { total } else { total.min(ROWS_SHOWN) };
        let small = |id: (&'static str, usize), label: &'static str, cx: &App| {
            small_button(id, label, cx).px_1p5().py(px(0.)).justify_center()
        };
        let rows = flagged.iter().take(shown).enumerate().map(|(ix, card)| {
            let (open, clear) = (card.path.clone(), card.path.clone());
            let cost = (!card.cost.is_empty()).then(|| crate::agent::mana_text::line(&card.cost, px(12.)).flex_none());
            let comments = card.comments.iter().map(|line| {
                div()
                    .flex()
                    .flex_row()
                    .gap_1()
                    .child(div().flex_none().text_color(colors.text).child(format!("{}:", line.author)))
                    .child(crate::agent::mana_text::line(&line.text, px(11.)).min_w_0().text_color(colors.text_muted))
            });
            let count = (card.count > 0)
                .then(|| div().text_color(colors.text_placeholder).child(count(card.count, "comment", "comments")));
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
                        .child(div().text_color(colors.text).font_weight(FontWeight::MEDIUM).child(card.name.clone()))
                        .children(cost),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(pt(160.))
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .when(card.count == 0, |el| {
                            el.child(div().text_color(colors.text_placeholder).child("(no comments)"))
                        })
                        .children(comments)
                        .children(count),
                )
                .child(div().flex_none().flex().flex_col().items_stretch().gap_0p5().child(
                    small(("flagged-clear", ix), "Clear flag", cx).on_click(cx.listener(move |_, _, _, cx| {
                        cx.stop_propagation();
                        cx.emit(OverviewEvent::Card(CardAction::ClearFlag, clear.clone()));
                    })),
                ))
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
                            .child(count(total, "card", "cards")),
                    )
                    .child({
                        let review = small_button("issues-review-flagged", "✦ Review flagged", cx);
                        match crate::ai_gate::hint(crate::ai_gate::Need::Text, cx) {
                            Some(hint) => crate::ai_gate::lock(review, hint),
                            None => review
                                .tooltip(|window, cx| {
                                    Tooltip::new(
                                        "Ask the agent to look at every flagged card's thread and propose fixes to review",
                                    )
                                    .build(window, cx)
                                })
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(OverviewEvent::ReviewFlagged))),
                        }
                    }),
            )
            .child(div().flex().flex_col().gap_1().pl_4().children(rows.collect::<Vec<_>>()))
            .when(total > ROWS_SHOWN, |el| el.child(self.show_all("flagged-more", FLAGGED, total, cx)))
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
        let shown: usize = self.groups.iter().map(|group| group.issues.len()).sum();
        let ignored = self.set_cards.read(cx).ignored_terms();
        let translated = !self.set_cards.read(cx).project().read(cx).set.locale.is_english();
        let filter = self.render_filter(counts, cx);
        let lints: Vec<Div> =
            self.groups.iter().enumerate().map(|(gx, group)| self.render_group(gx, group, cx)).collect();
        let empty = (lints.is_empty() && loaded).then(|| {
            let total: usize = counts.iter().sum();
            let (text, color) = match total {
                0 => ("✓ No lints".to_string(), crate::set_overview::on_color()),
                _ => (format!("{total} lints, none of the kinds shown"), colors.text_placeholder),
            };
            div().pt_2().text_size(theme::TEXT_UI_SM_SIZE).text_color(color).child(text)
        });
        let flagged_count = self.flagged.len();
        let flagged_chip = self.render_flagged_chip(flagged_count, cx);
        let flagged = (self.show_flagged && flagged_count > 0).then(|| {
            div()
                .flex()
                .flex_col()
                .child(section_title(format!("FLAGGED FOR REVIEW · {flagged_count}"), &colors))
                .child(self.render_flagged(&self.flagged, cx))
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
                    .child(crate::ui::page_heading("Issues", name, cx))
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
                            .when(ignored > 0, |el| el.child(
                                small_button("restore-terms",format!("Show ignored ({ignored})"),cx)
                                    .on_click(cx.listener(|this,_,_,cx|this.set_cards.update(cx,|cards,cx|cards.restore_terms(cx))))))
                            .when(translated, |el| {
                                let review = small_button("review-translations","✦ Review translations",cx);
                                el.child(match crate::ai_gate::hint(crate::ai_gate::Need::Text, cx) {
                                    Some(hint) => crate::ai_gate::lock(review,hint),
                                    None => review.tooltip(|window,cx|Tooltip::new("Ask the agent to compare translations with the originals and dictionary. Reports only; no edits.").build(window,cx))
                                        .on_click(cx.listener(|_,_,_,cx|cx.emit(OverviewEvent::ReviewTranslations))),
                                })
                            })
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
