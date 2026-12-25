//! Drawing the configuration page of a print run or booster file (the
//! header's cog button opens it): the sections of [`super::run_config`]
//! as the Settings tab draws its own, each setting its label and help
//! beside its control (stacked in a narrow pane), and the footer's
//! Generate, Back and Discard Changes. Every control writes the recipe
//! as it changes; Discard Changes puts back the text the page opened with.

use crate::zoom::pt;
use card::print_run::Warning;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::switch::Switch;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::run_config::{self, Control, Section, Setting};
use super::run_menu::RunAction;
use super::{CardTab, CardView};
use crate::theme;

/// Narrower than this, a setting's control goes under its label.
const STACK_BELOW: f32 = 560.;

/// What the page needs to come back to.
#[derive(Default)]
pub(super) struct ConfigState {
    /// The view the cog button was clicked in.
    back_to: Option<CardView>,
    /// The file's text when the page opened, for Discard Changes.
    opened_with: Option<String>,
}

impl CardTab {
    /// Opens the configuration page.
    pub(super) fn configure(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.view != CardView::Configure {
            self.config.back_to = Some(self.view);
            self.config.opened_with = Some(self.shown_text(cx));
        }
        self.set_view(CardView::Configure, window, cx);
    }

    /// Back to the view the page was opened from, keeping the changes.
    pub(super) fn close_config(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let back = self.config.back_to.take().unwrap_or(CardView::Preview);
        self.config.opened_with = None;
        self.set_view(back, window, cx);
    }

    /// Puts back the text the page opened with, and goes back.
    fn discard_config(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = self.config.opened_with.clone() {
            self.change_text(|_| Ok(text), window, cx);
        }
        self.close_config(window, cx);
    }

    /// Whether the recipe changed since the page opened.
    fn config_changed(&self, cx: &App) -> bool {
        self.config.opened_with.as_ref().is_some_and(|text| *text != self.shown_text(cx))
    }

    pub(super) fn render_run_config(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let Some(state) = &self.run else {
            return div().p_6().text_color(colors.text_muted).child(self.run_missing_note()).into_any_element();
        };
        let recipe = &state.run.recipe;
        let boosters = recipe.kind.boosters();
        let made = state.run.generated.as_ref().map(|g| g.groups.len() as u32);
        let stack = f32::from(self.width()) < STACK_BELOW;
        let sections: Vec<AnyElement> = run_config::sections(recipe, &state.run.print, &state.runs, made)
            .into_iter()
            .map(|section| self.render_config_section(section, stack, cx))
            .collect();
        let stale = state.warnings.iter().any(Warning::stale);
        let problems: Vec<String> = state
            .warnings
            .iter()
            .filter(|w| matches!(w, Warning::Problem(_) | Warning::RunMissing { .. }))
            .map(|w| format!("⚠ {w}"))
            .collect();
        let changed = self.config_changed(cx);
        let name = if recipe.name.is_empty() { self.title(cx).to_string() } else { recipe.name.clone() };
        div()
            .id("run-config")
            .size_full()
            .overflow_y_scroll()
            .bg(colors.editor_background)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .max_w(pt(760.))
                    .mx_auto()
                    .px(pt(if stack { 16. } else { 32. }))
                    .py_6()
                    .child(div().text_xl().text_color(colors.text).child(if boosters {
                        format!("Booster configuration · {name}")
                    } else {
                        format!("Print run settings · {name}")
                    }))
                    .child(div().pt_1().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(
                        if boosters {
                            "Changes save to the file as you make them; the boosters show as out of date until you generate them."
                        } else {
                            "Changes save to the file as you make them; the run shows as out of date until you generate it."
                        },
                    ))
                    .children(problems.into_iter().map(|p| {
                        div().pt_2().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.error).child(p)
                    }))
                    .children(sections)
                    .child(self.render_config_footer(boosters, stale, changed, cx)),
            )
            .into_any_element()
    }

    fn render_config_section(&self, section: Section, stack: bool, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let rows: Vec<AnyElement> =
            section.settings.into_iter().map(|setting| self.render_config_row(setting, stack, cx)).collect();
        div()
            .flex()
            .flex_col()
            .pt_6()
            .child(
                div()
                    .pb_1()
                    .border_b_1()
                    .border_color(colors.border)
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(colors.text_placeholder)
                    .child(section.title.to_uppercase()),
            )
            .child(div().pt_2().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(section.help))
            .children(rows)
            .into_any_element()
    }

    fn render_config_row(&self, setting: Setting, stack: bool, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let control = self.render_config_control(setting.control, cx);
        let text = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap_0p5()
            .child(div().text_size(theme::TEXT_UI_SIZE).text_color(colors.text).child(setting.label))
            .children(setting.help.lines().map(|line| {
                div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(line.to_string())
            }));
        let controls =
            div().flex().flex_row().flex_wrap().items_center().gap_2().text_size(theme::TEXT_UI_SM_SIZE).child(control);
        let row = div().flex().py_3().border_b_1().border_color(colors.border_variant);
        if stack {
            row.flex_col().gap_2().child(text).child(controls).into_any_element()
        } else {
            row.flex_row()
                .items_start()
                .gap_6()
                .child(text)
                .child(controls.justify_end().w(pt(300.)).flex_none())
                .into_any_element()
        }
    }

    fn render_config_control(&self, control: Control, cx: &mut Context<Self>) -> AnyElement {
        match control {
            Control::Menu(menu) => self.render_run_menu(menu, cx).into_any_element(),
            Control::Field(id) => {
                let field = self
                    .run
                    .as_ref()
                    .and_then(|s| super::run_fields::fields(&s.run.recipe).into_iter().find(|f| f.id == id));
                // The row's label says what it is.
                field
                    .and_then(|f| self.render_run_field(super::run_fields::Field { before: "", after: "", ..f }, cx))
                    .unwrap_or_else(|| div().into_any_element())
            }
            Control::Switch { id, on, action } => Switch::new(id)
                .checked(on)
                .on_click(cx.listener(move |this, _: &bool, window, cx| this.run_action(action.clone(), window, cx)))
                .into_any_element(),
            Control::SizeRuns(Some(n)) => Button::new("run-size")
                .label(format!("Size Runs for {n}"))
                .outline()
                .small()
                .on_click(cx.listener(move |this, _, window, cx| this.ask_size_runs(n, window, cx)))
                .into_any_element(),
            Control::SizeRuns(None) => div()
                .text_color(theme::colors(cx).text_placeholder)
                .child("Set a number of boosters first")
                .into_any_element(),
            Control::Reshuffle(seed) => {
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(div().text_color(theme::colors(cx).text_muted).child(seed.to_string()))
                    .child(
                        Button::new("run-reshuffle").label("Reshuffle").outline().small().on_click(
                            cx.listener(|this, _, window, cx| this.run_action(RunAction::Reshuffle, window, cx)),
                        ),
                    )
                    .into_any_element()
            }
            Control::EditToml => Button::new("run-edit-toml")
                .label("Edit in TOML")
                .outline()
                .small()
                .on_click(cx.listener(|this, _, window, cx| {
                    this.config.back_to = None;
                    this.config.opened_with = None;
                    this.set_view(CardView::Toml, window, cx);
                }))
                .into_any_element(),
        }
    }

    /// Generate, Back and Discard Changes, and whether the print is
    /// out of date.
    fn render_config_footer(&self, boosters: bool, stale: bool, changed: bool, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let generated = self.run.as_ref().is_some_and(|s| s.run.generated.is_some());
        let note = match (generated, stale) {
            (false, _) => "Not generated yet.",
            (true, true) => "Out of date: generate to apply these settings.",
            (true, false) => "Up to date.",
        };
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .pt_6()
            .child(
                Button::new("config-generate")
                    .label(if boosters { "Generate Boosters" } else { "Generate Print Run" })
                    .primary()
                    .small()
                    .tooltip(if boosters {
                        "Collate the boosters from the print runs with these settings, then show them"
                    } else {
                        "Make the run's copies with these settings, then show them"
                    })
                    .on_click(cx.listener(|this, _, window, cx| this.generate_then(true, window, cx))),
            )
            .child(
                Button::new("config-back")
                    .label("Back")
                    .outline()
                    .small()
                    .tooltip("Back to the preview, keeping the changes (generate later)")
                    .on_click(cx.listener(|this, _, window, cx| this.close_config(window, cx))),
            )
            .when(changed, |el| {
                el.child(
                    Button::new("config-discard")
                        .label("Discard Changes")
                        .ghost()
                        .small()
                        .tooltip("Put the settings back as they were when this page opened")
                        .on_click(cx.listener(|this, _, window, cx| this.discard_config(window, cx))),
                )
            })
            .child(
                div()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(if stale { rgb(0xdec184).into() } else { colors.text_placeholder })
                    .child(note),
            )
    }
}
