//! The goal settings, `goals.toml`'s Preview (the set page's Edit Goals
//! opens it): Settings-like, a section per goal group with a line of
//! instructions: what the goals are based on (a preset), the size, the
//! rarities, colours, card types, mana curve, creatures at common and
//! each colour's common curve. Every goal is a number field (`− [n] +`,
//! ⇧ steps by ten): Enter or leaving the field writes a valid number into
//! `goals.toml` ([`card::targets_edit::apply_goals`]), Esc or a bad one puts the goal
//! back with a note. Your own goals, set over the base, show in blue with
//! a ↺ that puts the base back; Reset All to Base takes them all out.
//! Which fields the page has is data ([`fields`]), tested without a window.

use crate::zoom::pt;
use std::collections::HashMap;

use card::design::{self, TARGET_RARITIES};
use card::stats::{self, CardType, ColorGroup};
use card::targets_edit::{Goal, GoalEdit};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Escape, Input, InputEvent, InputState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::GoalsView;
use super::labels::{GOALS_HINT, goals_label, preset_item_label, size_edit};
use crate::set_overview::{group_dot, rarity_dot, rarity_label, sum_note};
use crate::{dropdown, theme};

/// Shift-click on − or + steps this much.
const BIG_STEP: u32 = 10;

/// A section of the page: its title, its instructions and its rows.
pub(super) struct GoalSection {
    pub title: &'static str,
    pub help: &'static str,
    pub rows: Vec<GoalRow>,
}

/// A row of number fields, with one ↺ for the lot.
pub(super) struct GoalRow {
    pub label: String,
    /// What the row is: a rarity's or colour group's dot.
    pub dot: Option<Dot>,
    /// Each field, with its label over it when the row has several.
    pub goals: Vec<(String, Goal)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Dot {
    Rarity(usize),
    Color(usize),
}

fn row(label: impl Into<String>, dot: Option<Dot>, goal: Goal) -> GoalRow {
    GoalRow { label: label.into(), dot, goals: vec![(String::new(), goal)] }
}

fn value_label(value: usize, max: usize) -> String {
    if value == max { format!("{value}+") } else { value.to_string() }
}

/// The page's sections below "Goals based on" and the size, in order.
pub(super) fn fields() -> Vec<GoalSection> {
    let rarities = TARGET_RARITIES
        .iter()
        .enumerate()
        .map(|(ix, r)| row(rarity_label(*r), Some(Dot::Rarity(ix)), Goal::Rarity(ix)))
        .collect();
    let colors = ColorGroup::ALL
        .iter()
        .enumerate()
        .map(|(ix, g)| row(design::group_name(*g), Some(Dot::Color(ix)), Goal::Color(ix)))
        .collect();
    let types = CardType::ALL.iter().enumerate().map(|(ix, t)| row(t.label(), None, Goal::Type(ix))).collect();
    let curve = GoalRow {
        label: "Mana value".into(),
        dot: None,
        goals: (0..=stats::CURVE_MAX).map(|v| (value_label(v, stats::CURVE_MAX), Goal::Curve(v))).collect(),
    };
    let common_curves = ColorGroup::ALL[..5]
        .iter()
        .enumerate()
        .map(|(c, g)| GoalRow {
            label: design::group_name(*g).into(),
            dot: Some(Dot::Color(c)),
            goals: (0..stats::CURVE_MAX)
                .map(|v| (value_label(v, stats::CURVE_MAX - 1), Goal::CommonCurve(c, v)))
                .collect(),
        })
        .collect();
    vec![
        GoalSection { title: "Rarity", help: "How many cards of each rarity.", rows: rarities },
        GoalSection {
            title: "Colours",
            help: "How many cards of each colour group: one colour, multicolour (two or more), colourless \
                   (artifacts and the like) and lands. Basic lands count toward no goal.",
            rows: colors,
        },
        GoalSection {
            title: "Card types",
            help: "How many cards of each type. A card counts once for each type it has (an artifact \
                   creature is an artifact and a creature), so these can add up to more than the size.",
            rows: types,
        },
        GoalSection {
            title: "Mana curve",
            help: "How many nonland cards at each mana value. The curve is written as one list, so ↺ puts \
                   the whole curve back.",
            rows: vec![curve],
        },
        GoalSection {
            title: "Creatures at common",
            help: "The share of commons that are creatures; most sets aim for about 55–60%.",
            rows: vec![row("Creatures", None, Goal::CreatureShare)],
        },
        GoalSection {
            title: "Common curve by colour",
            help: "Each colour's commons by mana value. A row is the curve's shape: it is scaled to the \
                   colour's commons, so it always adds up to them.",
            rows: common_curves,
        },
    ]
}

/// Every goal the page has a field for.
pub(super) fn all_goals() -> Vec<Goal> {
    let mut goals = vec![Goal::Size];
    goals.extend(fields().into_iter().flat_map(|s| s.rows).flat_map(|r| r.goals).map(|(_, g)| g));
    goals
}

/// The goal inputs, made as the page first draws, and the note under a
/// field whose typing didn't do.
#[derive(Default)]
pub(super) struct GoalInputs {
    inputs: HashMap<Goal, (Entity<InputState>, Subscription)>,
    note: Option<(Goal, String)>,
}

impl GoalsView {
    /// Makes the fields' inputs, and shows the goals in those not being
    /// typed in (`goals.toml` changed, or − / +).
    pub(super) fn sync_goal_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for goal in all_goals() {
            let value = goal.value(&self.resolved).to_string();
            if !self.inputs.inputs.contains_key(&goal) {
                let input = cx.new(|cx| InputState::new(window, cx).default_value(value.clone()));
                let sub =
                    cx.subscribe_in(&input, window, move |this: &mut Self, input, event: &InputEvent, window, cx| {
                        match event {
                            InputEvent::PressEnter { .. } | InputEvent::Blur => this.commit_goal(goal, window, cx),
                            // Typing again clears the note (putting the number back doesn't).
                            InputEvent::Change
                                if this.inputs.note.as_ref().is_some_and(|(g, _)| *g == goal)
                                    && input.read(cx).value() != goal.value(&this.resolved).to_string().as_str() =>
                            {
                                this.inputs.note = None;
                                cx.notify();
                            }
                            _ => {}
                        }
                    });
                self.inputs.inputs.insert(goal, (input, sub));
                continue;
            }
            let input = &self.inputs.inputs[&goal].0;
            let state = input.read(cx);
            if !state.focus_handle(cx).is_focused(window) && state.value() != value.as_str() {
                input.update(cx, |input, cx| input.set_value(value, window, cx));
            }
        }
    }

    /// What setting `goal` to `n` writes: the size goes back to the
    /// preset's own size by taking `size` out, as typing it does.
    fn goal_edit(&self, goal: Goal, n: u32) -> Option<GoalEdit> {
        let resolved = &self.resolved;
        if goal == Goal::Size {
            let names_preset = self.targets.preset.is_some();
            return size_edit(&n.to_string(), resolved.size, resolved.preset.size, names_preset).ok().flatten();
        }
        (n != goal.value(resolved)).then(|| goal.set(n))
    }

    /// Enter or leaving `goal`'s field: a valid, changed number is written;
    /// a bad one puts the goal back, with a note.
    fn commit_goal(&mut self, goal: Goal, window: &mut Window, cx: &mut Context<Self>) {
        let Some((input, _)) = self.inputs.inputs.get(&goal) else { return };
        let text = input.read(cx).value().to_string();
        let range = goal.range();
        match text.trim().parse::<u32>().ok().filter(|n| range.contains(n)) {
            Some(n) => {
                if let Some(edit) = self.goal_edit(goal, n) {
                    self.edit_goal(edit, cx);
                }
            }
            None => {
                let note = format!("A whole number from {} to {}", range.start(), range.end());
                self.inputs.note = Some((goal, note));
                self.revert_goal(goal, window, cx);
            }
        }
    }

    fn revert_goal(&mut self, goal: Goal, window: &mut Window, cx: &mut Context<Self>) {
        let Some((input, _)) = self.inputs.inputs.get(&goal) else { return };
        let value = goal.value(&self.resolved).to_string();
        input.clone().update(cx, |input, cx| input.set_value(value, window, cx));
        cx.notify();
    }

    /// `− [n] +` for `goal`, blue when it's your own.
    fn goal_field(&self, goal: Goal, explicit: bool, cx: &mut Context<Self>) -> AnyElement {
        let Some((input, _)) = self.inputs.inputs.get(&goal) else { return div().into_any_element() };
        let colors = theme::colors(cx);
        let id = format!("{goal:?}");
        let step = |label: &'static str, up: bool| {
            div()
                .id(SharedString::from(format!("goal-{id}-{label}")))
                .w(pt(14.))
                .h(pt(16.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(pt(3.))
                .text_color(colors.text_placeholder)
                .hover(|el| el.bg(colors.ghost_element_hover).text_color(colors.text))
                .cursor_pointer()
                .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                    let value = goal.value(&this.resolved);
                    let by = if event.modifiers().shift { BIG_STEP } else { 1 };
                    let range = goal.range();
                    let new = if up { value.saturating_add(by) } else { value.saturating_sub(by) };
                    let new = new.clamp(*range.start(), *range.end());
                    this.inputs.note = None;
                    if let Some(edit) = this.goal_edit(goal, new) {
                        this.edit_goal(edit, cx);
                    }
                }))
                .child(label)
        };
        div()
            .flex()
            .flex_row()
            .items_center()
            .child(step("−", false))
            .child(
                div()
                    .w(pt(if goal == Goal::Size { 52. } else { 40. }))
                    .when(explicit, |el| el.text_color(colors.border_focused).font_weight(FontWeight::SEMIBOLD))
                    .on_action(cx.listener(move |this, _: &Escape, window, cx| {
                        this.inputs.note = None;
                        this.revert_goal(goal, window, cx);
                        window.blur(cx);
                    }))
                    .child(Input::new(input).xsmall()),
            )
            .child(step("+", true))
            .into_any_element()
    }

    /// ↺: the goals back to the base, shown when any of them is your own.
    fn reset_button(&self, id: String, reset: Option<Goal>, cx: &mut Context<Self>) -> AnyElement {
        let Some(goal) = reset else { return div().w(pt(22.)).into_any_element() };
        Button::new(SharedString::from(id))
            .label("↺")
            .ghost()
            .xsmall()
            .tooltip("Back to the base")
            .on_click(cx.listener(move |this, _, _, cx| this.edit_goal(GoalEdit::Reset(goal), cx)))
            .into_any_element()
    }

    fn render_goal_row(&self, ix: usize, row: GoalRow, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let targets = self.targets.clone();
        let several = row.goals.len() > 1;
        let reset = row.goals.iter().map(|(_, g)| *g).find(|g| g.is_explicit(&targets));
        let dot = row.dot.map(|dot| match dot {
            Dot::Rarity(ix) => div().flex_none().size(pt(9.)).rounded_full().bg(rarity_dot(TARGET_RARITIES[ix])),
            Dot::Color(ix) => group_dot(ColorGroup::ALL[ix]),
        });
        let fields: Vec<AnyElement> = row
            .goals
            .iter()
            .map(|(label, goal)| {
                let field = self.goal_field(*goal, goal.is_explicit(&targets), cx);
                if several {
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_0p5()
                        .child(div().text_color(colors.text_placeholder).child(label.clone()))
                        .child(field)
                        .into_any_element()
                } else {
                    field
                }
            })
            .collect();
        let note = self
            .inputs
            .note
            .as_ref()
            .filter(|(g, _)| row.goals.iter().any(|(_, goal)| goal == g))
            .map(|(_, note)| note.clone());
        let percent = row.goals.first().is_some_and(|(_, g)| *g == Goal::CreatureShare);
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .py_1p5()
            .border_b_1()
            .border_color(colors.border_variant)
            .text_size(theme::TEXT_UI_SM_SIZE)
            .child(
                div()
                    .w(pt(120.))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .children(dot)
                    .child(div().text_color(colors.text).child(row.label)),
            )
            .child(div().flex().flex_row().items_end().gap_1().children(fields))
            .when(percent, |el| el.child(div().text_color(colors.text_muted).child("% of commons")))
            .child(self.reset_button(format!("goal-reset-{ix}"), reset, cx))
            .when_some(note, |el, note| el.child(div().text_color(colors.error).child(note)))
            .into_any_element()
    }

    fn render_goal_section(
        &self,
        title: &str,
        help: &str,
        body: Vec<AnyElement>,
        note: Option<Div>,
        cx: &mut Context<Self>,
    ) -> Div {
        let colors = theme::colors(cx);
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
                    .child(title.to_uppercase()),
            )
            .child(div().py_2().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(help.to_string()))
            .children(body)
            .children(note.map(|n| n.pt_1()))
    }

    /// "Goals based on": the presets, and Custom.
    fn render_preset_dropdown(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let resolved = &self.resolved;
        let preset = resolved.preset;
        let label = goals_label(self.targets.unknown_preset(), resolved.custom, &preset.name, preset.size);
        let current = (!resolved.custom).then(|| preset.id.clone());
        let custom = resolved.custom;
        let this = cx.entity().downgrade();
        Button::new("goals-preset").label(label).outline().small().dropdown_caret(true).dropdown_menu(
            move |menu, _, _| {
                let emit = |edit: GoalEdit| {
                    let this = this.clone();
                    move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                        this.update(cx, |this, cx| this.edit_goal(edit.clone(), cx)).ok();
                    }
                };
                let mut menu = menu;
                for preset in card::presets::all() {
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
        )
    }

    /// The page.
    pub(super) fn render_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let name = self.name.clone();
        let targets = self.targets.clone();
        let resolved = self.resolved.clone();
        let custom = targets.is_custom() || targets.size.is_some();

        let based_on = self.render_goal_section(
            "Goals based on",
            GOALS_HINT,
            vec![div().flex().flex_row().py_1p5().child(self.render_preset_dropdown(cx)).into_any_element()],
            None,
            cx,
        );
        let preset = resolved.preset;
        let size_note = if preset.basics > 0 {
            format!("{} · {} cards, +{} basics", preset.name, preset.size, preset.basics)
        } else {
            format!("{} · {} cards", preset.name, preset.size)
        };
        let size_reset = targets.size.is_some().then_some(Goal::Size);
        let size_error = self.inputs.note.as_ref().filter(|(g, _)| *g == Goal::Size).map(|(_, n)| n.clone());
        let size_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .py_1p5()
            .border_b_1()
            .border_color(colors.border_variant)
            .text_size(theme::TEXT_UI_SM_SIZE)
            .child(div().w(pt(120.)).text_color(colors.text).child("Cards"))
            .child(self.goal_field(Goal::Size, targets.size.is_some(), cx))
            .child(div().text_color(colors.text_placeholder).child(size_note))
            .child(self.reset_button("goal-reset-size".into(), size_reset, cx))
            .when_some(size_error, |el, note| el.child(div().text_color(colors.error).child(note)));
        let size = self.render_goal_section(
            "Size",
            "How many cards the set has when done, basic lands not counted. The other goals keep their \
             numbers when it changes.",
            vec![size_row.into_any_element()],
            None,
            cx,
        );

        let mut sections = vec![based_on, size];
        for (s, section) in fields().into_iter().enumerate() {
            let note = match section.title {
                "Rarity" => sum_note("Rarity", resolved.rarities.iter().sum(), resolved.size),
                "Colours" => sum_note("Colour", resolved.color_total(), resolved.size),
                "Mana curve" => {
                    sum_note("Curve", resolved.curve.iter().sum(), resolved.size.saturating_sub(resolved.colors[7]))
                }
                _ => None,
            };
            let rows: Vec<AnyElement> = section
                .rows
                .into_iter()
                .enumerate()
                .map(|(r, row)| self.render_goal_row(s * 100 + r, row, cx))
                .collect();
            sections.push(self.render_goal_section(section.title, section.help, rows, note, cx));
        }

        let preset_id = resolved.preset.id.clone();
        div()
            .id("goals-page")
            .size_full()
            .overflow_y_scroll()
            .bg(colors.editor_background)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .max_w(pt(760.))
                    .mx_auto()
                    .px_8()
                    .py_6()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(div().text_xl().text_color(colors.text).child(format!("Goals · {name}")))
                            .child(
                                Button::new("goals-reset-all")
                                    .label("Reset All to Base")
                                    .ghost()
                                    .small()
                                    .disabled(!custom)
                                    .tooltip("Take out every goal of your own: the base's numbers at its own size")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.edit_goal(GoalEdit::Preset(preset_id.clone()), cx)
                                    })),
                            ),
                    )
                    .child(div().pt_1().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(
                        format!(
                            "The set page (set.toml) counts your cards against these goals. Changes save to \
                         goals.toml as you make them. Blue numbers are your own, set over the base; ↺ puts the base back. \
                         Type a number or use − / + ({} by 10).",
                            crate::keys::label("shift")
                        ),
                    ))
                    .when_some(self.error.clone(), |el, error| {
                        el.child(
                            div()
                                .mt_3()
                                .px_3()
                                .py_1p5()
                                .rounded(pt(4.))
                                .bg(colors.error.opacity(0.15))
                                .text_size(theme::TEXT_UI_SM_SIZE)
                                .text_color(colors.text)
                                .child(format!(
                                    "goals.toml doesn't parse ({error}): these are the last goals that did; fix it \
                                     in TOML ({}) to change them here.",
                                    crate::keys::label("secondary-e")
                                )),
                        )
                    })
                    .children(sections)
                    .child(div().h(pt(40.))),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{all_goals, fields};
    use card::targets_edit::Goal;

    #[test]
    fn the_page_has_a_field_for_every_goal() {
        let titles: Vec<&str> = fields().iter().map(|s| s.title).collect();
        assert_eq!(
            titles,
            ["Rarity", "Colours", "Card types", "Mana curve", "Creatures at common", "Common curve by colour"]
        );
        let goals = all_goals();
        // Size, 4 rarities, 8 colours, 8 types, 8 mana values, creatures,
        // 5 colours × 7 mana values.
        assert_eq!(goals.len(), 1 + 4 + 8 + 8 + 8 + 1 + 35);
        assert!(goals.contains(&Goal::Color(7)) && goals.contains(&Goal::CommonCurve(4, 6)));
        let colours = &fields()[1];
        assert_eq!(colours.rows[5].label, "Multicolor");
    }
}
