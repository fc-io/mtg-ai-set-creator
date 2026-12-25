//! The sidebar's "Lints": what `card::lint` finds in the card, worst
//! first, each with its fix as a button. A fix changes only the fields it
//! names in the TOML ([`card::lint::apply_fix`]), keeping the rest of the
//! file as it is, and is written like any edit; one may rename a file of
//! the set first ([`card::lint::apply_rename`]). The header says when
//! they were checked, or that they are out of date while the TOML doesn't
//! parse ([`crate::lint_freshness`]).

use crate::zoom::pt;
use card::lint::{self, Fix, Lint, Severity};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::CardTab;
use super::sidebar::section_header;
use crate::lint_freshness::Freshness;
use crate::theme;

/// Lints about a blank field, which "Suggest text for missing fields"
/// fills: each gets a button for it.
const MISSING_FIELD_LINTS: [&str; 7] = [
    "missing-art-prompt",
    "empty-rules",
    "pt-missing",
    "loyalty-missing",
    "defense-missing",
    "counter-missing",
    "face-name-missing",
];

fn severity_color(severity: Severity, colors: &theme::ThemeColors) -> Hsla {
    match severity {
        Severity::Error => colors.error,
        Severity::Warn => rgba(0xe5c07bff).into(),
        Severity::Info => rgba(0x61afefff).into(),
    }
}

impl CardTab {
    /// The card's lints, its art's, the set's keywords' and a missing
    /// translation's included; none while its TOML doesn't parse.
    pub fn lints(&self, cx: &App) -> Vec<Lint> {
        let set = &self.project.read(cx).set;
        let mut lints = self.card.as_ref().map(|card| lint::lint_for_set(card, set)).unwrap_or_default();
        lints.extend(self.art_lints.iter().cloned());
        lints.extend(self.lore.lints.iter().cloned());
        lints.sort_by_key(|lint| lint.severity);
        lints
    }

    /// Whether the lints shown are the text's now: out of date while it
    /// doesn't parse (they are the last text's that did), checking while
    /// the lore lints wait for the typing to stop.
    pub fn lint_freshness(&self) -> Freshness {
        let pending = self.preview_task.is_some();
        Freshness::of_card(self.parse_error.is_some(), pending, self.lints_checked)
    }

    /// Applies `fix` to the tab's text, renaming the file it renames first.
    fn apply_lint_fix(&mut self, fix: &Fix, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.project.read(cx).root.clone();
        if let Err(err) = lint::apply_rename(&root, fix) {
            eprintln!("mtg-ai-set-creator: can't apply \"{}\": {err}", fix.label);
            return;
        }
        match lint::apply_fix(&self.shown_text(cx), fix) {
            Ok(text) => self.set_text(&text, window, cx),
            Err(err) => eprintln!("mtg-ai-set-creator: can't apply \"{}\": {err}", fix.label),
        }
    }

    /// The lints, their messages selectable ([`crate::selectable`]).
    pub(super) fn render_lints(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let lints = self.lints(cx);
        let clean = lints.is_empty();
        let suggests = self.card.as_ref().is_some_and(|card| !card::missing::missing_fields(card).is_empty());
        let freshness = self.lint_freshness();
        let el = div()
            .id("lints")
            .flex()
            .flex_col()
            .px_1()
            .child(match freshness {
                // "checked just now" beside the header; why they are out of
                // date on a line of its own.
                Freshness::Stale(_) => div()
                    .flex()
                    .flex_col()
                    .child(section_header("Lints", cx))
                    .child(freshness.element(cx).px_2().pb_1()),
                _ => div()
                    .flex()
                    .flex_row()
                    .items_baseline()
                    .justify_between()
                    .gap_2()
                    .pr_2()
                    .child(section_header("Lints", cx))
                    .child(freshness.element(cx)),
            })
            .when(clean, |el| {
                el.child(
                    div()
                        .px_2()
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(rgba(0x98c379ff))
                        .child(if self.card.is_some() { "✓ No lints" } else { "Fix the TOML first" }),
                )
            })
            .children(lints.into_iter().enumerate().map(|(ix, lint)| {
                let dot = severity_color(lint.severity, &colors);
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .px_2()
                    .py_1()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_1p5()
                            .child(div().flex_none().mt(pt(4.)).size(pt(7.)).rounded_full().bg(dot))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_color(colors.text)
                                    .child(crate::selectable::text(("lint-message", ix), lint.message.clone())),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap_x_2()
                            .gap_y_0p5()
                            .ml(pt(13.))
                            .when_some(lint.fix.clone(), |el, fix| {
                                let label = format!("Fix: {}", fix.label);
                                el.child(
                                    div()
                                        .id(("lint-fix", ix))
                                        .px_1p5()
                                        .py_0p5()
                                        .rounded(pt(4.))
                                        .border_1()
                                        .border_color(colors.border)
                                        .bg(colors.element_background)
                                        .text_color(colors.text)
                                        .hover(|el| el.bg(colors.ghost_element_hover))
                                        .cursor_pointer()
                                        .on_click(
                                            cx.listener(move |this, _, window, cx| {
                                                this.apply_lint_fix(&fix, window, cx)
                                            }),
                                        )
                                        .child(label),
                                )
                            })
                            .when(suggests && MISSING_FIELD_LINTS.contains(&lint.id), |el| {
                                el.child(
                                    div()
                                        .id(("lint-suggest", ix))
                                        .px_1p5()
                                        .py_0p5()
                                        .rounded(pt(4.))
                                        .border_1()
                                        .border_color(colors.border)
                                        .bg(colors.element_background)
                                        .text_color(colors.text)
                                        .hover(|el| el.bg(colors.ghost_element_hover))
                                        .cursor_pointer()
                                        .child("✦ Suggest")
                                        .map(|el| match crate::ai_gate::hint(crate::ai_gate::Need::Text, cx) {
                                            Some(hint) => crate::ai_gate::lock(el, hint),
                                            None => el
                                                .tooltip(|window, cx| {
                                                    Tooltip::new("Suggest text for missing fields").build(window, cx)
                                                })
                                                .on_click(cx.listener(|_, _, _, cx| {
                                                    cx.emit(super::CardCommand::SuggestMissing)
                                                })),
                                        }),
                                )
                            })
                            .child(div().text_color(colors.text_placeholder).child(lint.id)),
                    )
            }));
        self.lint_text.region(el)
    }
}
