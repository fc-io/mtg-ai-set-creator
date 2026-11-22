//! The overview's goals: the "Goals based on" dropdown (a preset: another
//! set's card counts used as targets), the size field and the
//! −/+ steppers that change one goal. Each change is a
//! [`GoalEdit`] the workspace writes into `set.toml`
//! (`card::targets_edit`), changing only the lines it names.

use card::presets;
use card::stats::CardType;
use card::targets_edit::GoalEdit;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Escape, Input};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::header::{OVER, hex, mark, stat_block};
use super::{OverviewEvent, SetOverview};
use crate::{dropdown, theme};

/// How much a shift-click steps.
const BIG_STEP: u32 = 10;

/// A − or + button: clicking steps `goal` by one (ten with shift) and
/// emits `edit(new)`.
fn step_button(
    id: &SharedString,
    label: &'static str,
    up: bool,
    goal: u32,
    edit: std::rc::Rc<dyn Fn(u32) -> GoalEdit>,
    colors: &theme::ThemeColors,
    cx: &mut Context<SetOverview>,
) -> Stateful<Div> {
    div()
        .id(SharedString::from(format!("{id}-{label}")))
        .w(px(14.))
        .h(px(16.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(3.))
        .text_size(theme::TEXT_UI_SM_SIZE)
        .text_color(colors.text_placeholder)
        .hover(|el| el.bg(colors.ghost_element_hover).text_color(colors.text))
        .cursor_pointer()
        .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
            let step = if event.modifiers().shift { BIG_STEP } else { 1 };
            let new = if up { goal.saturating_add(step) } else { goal.saturating_sub(step) };
            if new != goal {
                this.edit_goal(edit(new), cx);
            }
        }))
        .child(label)
}

/// `− n +`: clicking steps the goal by one (ten with shift) and emits
/// `edit(new)`. Explicit goals (set over the preset) show in the accent
/// colour.
pub(super) fn stepper(
    id: impl Into<SharedString>,
    goal: u32,
    explicit: bool,
    edit: impl Fn(u32) -> GoalEdit + 'static,
    colors: &theme::ThemeColors,
    cx: &mut Context<SetOverview>,
) -> Div {
    let id: SharedString = id.into();
    let edit: std::rc::Rc<dyn Fn(u32) -> GoalEdit> = std::rc::Rc::new(edit);
    div()
        .flex()
        .flex_row()
        .items_center()
        .child(step_button(&id, "−", false, goal, edit.clone(), colors, cx))
        .child(
            div()
                .min_w(px(22.))
                .flex()
                .justify_center()
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(if explicit { colors.border_focused } else { colors.text_muted })
                .when(explicit, |el| el.font_weight(FontWeight::SEMIBOLD))
                .child(goal.to_string()),
        )
        .child(step_button(&id, "+", true, goal, edit, colors, cx))
}

/// The sizes the size field takes.
pub(super) const SIZES: std::ops::RangeInclusive<u32> = 1..=1000;

/// What typing `text` into the size field asks for, with the set at
/// `size`: nothing when it is the same; the preset's own size, when the
/// set names a preset, removes `size`; any other size is written as the
/// stepper does.
pub(super) fn size_edit(
    text: &str,
    size: u32,
    preset_size: u32,
    names_preset: bool,
) -> Result<Option<GoalEdit>, String> {
    let n = text
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|n| SIZES.contains(n))
        .ok_or_else(|| format!("The size is a whole number from {} to {}", SIZES.start(), SIZES.end()))?;
    Ok(if n == size {
        None
    } else if names_preset && n == preset_size {
        Some(GoalEdit::FullSize)
    } else {
        Some(GoalEdit::Size(n))
    })
}

/// The hint under the goals bar.
pub(super) const GOALS_HINT: &str =
    "Uses another set's card counts as targets for yours. Your set's cards, name and frames are unaffected.";

/// The goals dropdown's label: "Goals based on: Zendikar (229 cards)", or
/// "Custom (based on Zendikar)" once a goal is set over it.
pub(super) fn goals_label(unknown: Option<&str>, custom: bool, name: &str, size: u32) -> String {
    if let Some(unknown) = unknown {
        format!("Goals based on: unknown set “{unknown}” (using Default)")
    } else if custom {
        format!("Custom (based on {name})")
    } else {
        format!("Goals based on: {name} ({size} cards)")
    }
}

/// A dropdown item: "Zendikar (ZEN, 2009) — 229 cards · goals only".
pub(super) fn preset_item_label(label: &str, size: u32) -> String {
    format!("{label} — {size} cards · goals only")
}

/// A note under a panel whose goals don't add up to the set's size.
pub(super) fn sum_note(what: &str, sum: u32, size: u32) -> Option<Div> {
    (sum != size).then(|| {
        div()
            .max_w(px(220.))
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(hex(OVER))
            .child(format!("{what} goals add up to {sum}, not {size}"))
    })
}

impl SetOverview {
    /// The size field typed in: Enter or leaving it writes a valid size;
    /// anything else puts the set's size back, with a note.
    pub(super) fn commit_size(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.size_input.read(cx).value().to_string();
        let names_preset = self.project.read(cx).set.targets.as_ref().is_some_and(|t| t.preset.is_some());
        let resolved = &self.report.targets;
        match size_edit(&text, resolved.size, resolved.preset.size, names_preset) {
            Ok(Some(edit)) => self.edit_goal(edit, cx),
            Ok(None) => {}
            Err(note) => {
                self.size_note = Some(note);
                self.revert_size(window, cx);
            }
        }
    }

    /// Puts the set's size back in the size field (Esc, or a bad size).
    pub(super) fn revert_size(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let size = self.report.targets.size.to_string();
        self.size_input.update(cx, |input, cx| input.set_value(size, window, cx));
        cx.notify();
    }

    /// Keeps the size field showing the set's size while it isn't being
    /// typed in (`set.toml` changed, or a −/+ click).
    pub(super) fn sync_size_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.size_input.read(cx);
        let size = self.report.targets.size.to_string();
        if !input.focus_handle(cx).is_focused(window) && input.value() != size.as_str() {
            self.size_input.update(cx, |input, cx| input.set_value(size, window, cx));
        }
    }

    /// The size: `− [n] +`, the number typed in.
    fn size_field(&self, explicit: bool, colors: &theme::ThemeColors, cx: &mut Context<Self>) -> Div {
        let id = SharedString::from("goal-size");
        let size = self.report.targets.size;
        let edit: std::rc::Rc<dyn Fn(u32) -> GoalEdit> = std::rc::Rc::new(GoalEdit::Size);
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_0p5()
            .child(step_button(&id, "−", false, size, edit.clone(), colors, cx))
            .child(
                div()
                    .w(px(56.))
                    .when(explicit, |el| el.font_weight(FontWeight::SEMIBOLD))
                    .on_action(cx.listener(|this, _: &Escape, window, cx| {
                        this.size_note = None;
                        this.revert_size(window, cx);
                        window.blur(cx);
                    }))
                    .child(Input::new(&self.size_input).xsmall()),
            )
            .child(step_button(&id, "+", true, size, edit, colors, cx))
            .when_some(self.size_note.clone(), |el, note| el.child(div().pl_1().text_color(hex(OVER)).child(note)))
    }

    /// Asks the workspace to write `edit`, against the goals as they are.
    pub(super) fn edit_goal(&mut self, edit: GoalEdit, cx: &mut Context<Self>) {
        cx.emit(OverviewEvent::Goals(edit, Box::new(self.report.targets.clone())));
    }

    /// The goals bar: a preset dropdown, the size, and how the set stands.
    pub(super) fn render_goals_bar(&self, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let targets = self.project.read(cx).set.targets.clone().unwrap_or_default();
        let resolved = &self.report.targets;
        let preset = resolved.preset;
        let label = goals_label(targets.unknown_preset(), resolved.custom, &preset.name, preset.size);
        let current = (!resolved.custom).then(|| preset.id.clone());
        let custom = resolved.custom;
        let this = cx.entity().downgrade();
        let dropdown = Button::new("goals-preset").label(label).outline().small().dropdown_caret(true).dropdown_menu(
            move |menu, _, _| {
                let emit = |edit: GoalEdit| {
                    let this = this.clone();
                    move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                        this.update(cx, |this, cx| this.edit_goal(edit.clone(), cx)).ok();
                    }
                };
                let mut menu = menu;
                for preset in presets::all() {
                    let label = preset_item_label(&preset.label(), preset.size);
                    menu = menu.item(
                        dropdown::choice(label, current.as_deref() == Some(preset.id.as_str()))
                            .on_click(emit(GoalEdit::Preset(preset.id.clone()))),
                    );
                }
                menu.item(PopupMenuItem::separator()).item(
                    dropdown::choice("Custom: keep these goals, written out", custom).on_click(emit(GoalEdit::Freeze)),
                )
            },
        );
        // "Zendikar · 229 cards, +20 basics": the preset's own numbers,
        // whatever the size.
        let note = if preset.basics > 0 {
            format!("{} · {} cards, +{} basics", preset.name, preset.size, preset.basics)
        } else {
            format!("{} · {} cards", preset.name, preset.size)
        };
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .text_size(theme::TEXT_UI_SM_SIZE)
            .child(div().text_color(colors.text_placeholder).child("GOALS"))
            .child(dropdown)
            .child(div().pl_2().text_color(colors.text_muted).child("Size"))
            .child(self.size_field(targets.size.is_some(), &colors, cx))
            .child(div().text_color(colors.text_placeholder).child(note))
            .child(
                div()
                    .text_color(colors.text_placeholder)
                    .child("Type a size or use −/+ (⇧ by 10); blue goals are your own, set over the base"),
            )
    }

    /// The line under the goals bar saying what "Goals based on" does.
    pub(super) fn render_goals_hint(&self, cx: &mut Context<Self>) -> Div {
        div().text_size(theme::TEXT_UI_SM_SIZE).text_color(theme::colors(cx).text_placeholder).child(GOALS_HINT)
    }

    /// Card types against their goals.
    pub(super) fn render_types(&self, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let targets = self.project.read(cx).set.targets.clone().unwrap_or_default();
        let report = &self.report;
        let rows: Vec<Div> = CardType::ALL
            .iter()
            .enumerate()
            .map(|(ix, kind)| {
                let (actual, goal) = (report.types[ix], report.targets.types[ix]);
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .child(div().w(px(80.)).text_color(colors.text_muted).child(kind.label()))
                    .child(div().w(px(22.)).flex().justify_end().child(actual.to_string()))
                    .child(div().text_color(colors.text_placeholder).child("/"))
                    .child(stepper(
                        format!("goal-type-{ix}"),
                        goal,
                        targets.explicit_type(ix),
                        move |n| GoalEdit::Type(ix, n),
                        &colors,
                        cx,
                    ))
                    .child(mark(actual, goal))
            })
            .collect();
        let sum = report.targets.types.iter().sum();
        stat_block("CARD TYPES", &colors).children(rows).children(sum_note("Type", sum, report.targets.size))
    }
}

#[cfg(test)]
mod tests {
    use super::{goals_label, preset_item_label, size_edit};
    use card::targets_edit::GoalEdit;

    #[test]
    fn the_dropdown_says_what_the_goals_are_based_on() {
        assert_eq!(goals_label(None, false, "Zendikar", 229), "Goals based on: Zendikar (229 cards)");
        assert_eq!(goals_label(None, false, "Default", 261), "Goals based on: Default (261 cards)");
        assert_eq!(goals_label(None, true, "Zendikar", 229), "Custom (based on Zendikar)");
        assert!(goals_label(Some("alara"), false, "Default", 261).contains("“alara”"));
        assert_eq!(preset_item_label("Zendikar", 229), "Zendikar — 229 cards · goals only");
    }

    #[test]
    fn a_typed_size_is_checked_and_written() {
        assert_eq!(size_edit(" 60 ", 229, 229, true), Ok(Some(GoalEdit::Size(60))));
        assert_eq!(size_edit("229", 229, 229, true), Ok(None));
        // The preset's own size removes `size`; with no preset named it is
        // written out.
        assert_eq!(size_edit("229", 60, 229, true), Ok(Some(GoalEdit::FullSize)));
        assert_eq!(size_edit("229", 60, 229, false), Ok(Some(GoalEdit::Size(229))));
        assert_eq!(size_edit("1", 60, 229, true), Ok(Some(GoalEdit::Size(1))));
        assert_eq!(size_edit("1000", 60, 229, true), Ok(Some(GoalEdit::Size(1000))));
        for bad in ["", "0", "1001", "-5", "12.5", "sixty", "6 0"] {
            assert!(size_edit(bad, 60, 229, true).is_err(), "{bad:?}");
        }
    }
}
