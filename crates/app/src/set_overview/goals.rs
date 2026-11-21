//! The overview's goals: the preset dropdown, the target size and the
//! −/+ steppers that change one goal. Each change is a
//! [`GoalEdit`] the workspace writes into `set.toml`
//! (`card::targets_edit`), changing only the lines it names.

use card::presets;
use card::stats::CardType;
use card::targets_edit::GoalEdit;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::Button;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::header::{OVER, hex, mark, stat_block};
use super::{OverviewEvent, SetOverview};
use crate::theme;

/// How much a shift-click steps.
const BIG_STEP: u32 = 10;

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
    let edit = std::rc::Rc::new(edit);
    let button = |label: &'static str, up: bool, cx: &mut Context<SetOverview>| {
        let edit = edit.clone();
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
    };
    div()
        .flex()
        .flex_row()
        .items_center()
        .child(button("−", false, cx))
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
        .child(button("+", true, cx))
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
        let label = if let Some(name) = targets.unknown_preset() {
            format!("Unknown preset “{name}” (using Default)")
        } else if resolved.custom {
            format!("Custom (based on {})", preset.name)
        } else {
            preset.name.clone()
        };
        let current = (!resolved.custom).then(|| preset.id.clone());
        let custom = resolved.custom;
        let this = cx.entity().downgrade();
        let dropdown = Button::new("goals-preset")
            .label(label)
            .outline()
            .small()
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, _| {
                let emit = |edit: GoalEdit| {
                    let this = this.clone();
                    move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                        this.update(cx, |this, cx| this.edit_goal(edit.clone(), cx)).ok();
                    }
                };
                let mut menu = menu;
                for preset in presets::all() {
                    let label = format!("{} · {} cards", preset.label(), preset.size);
                    menu = menu.item(
                        PopupMenuItem::new(label)
                            .checked(current.as_deref() == Some(preset.id.as_str()))
                            .on_click(emit(GoalEdit::Preset(preset.id.clone()))),
                    );
                }
                menu.item(PopupMenuItem::separator()).item(
                    PopupMenuItem::new("Custom: keep these goals, written out")
                        .checked(custom)
                        .on_click(emit(GoalEdit::Freeze)),
                )
            });
        let size = resolved.size;
        // "Zendikar · 229 cards, +20 basics", or scaled with a way back.
        let note = if resolved.scaled {
            format!("{} proportions scaled to {size}", preset.name)
        } else if preset.basics > 0 {
            format!("{} · {size} cards, +{} basics", preset.name, preset.basics)
        } else {
            format!("{} · {size} cards", preset.name)
        };
        let full_size = resolved.scaled.then(|| {
            Button::new("goals-full-size")
                .label(format!("Use full size ({})", preset.size))
                .outline()
                .small()
                .on_click(cx.listener(|this, _, _, cx| this.edit_goal(GoalEdit::FullSize, cx)))
        });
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
            .child(stepper("goal-size", size, targets.size.is_some(), GoalEdit::Size, &colors, cx))
            .child(div().text_color(if resolved.scaled { colors.text } else { colors.text_placeholder }).child(note))
            .children(full_size)
            .child(
                div()
                    .text_color(colors.text_placeholder)
                    .child("−/+ change a goal (⇧ by 10); blue goals are set over the preset"),
            )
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
        stat_block("CARD TYPES", &colors)
            .children(rows)
            .children(sum_note("Type", sum, report.targets.size))
    }
}
