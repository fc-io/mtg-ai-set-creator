//! The overview's goals: the "Goals based on" dropdown (a preset: another
//! set's card counts used as targets) and the size as typed, both on the
//! Goals page ([`super::goals_page`]), and the card types panel. Each
//! change is a [`GoalEdit`] the workspace writes into `set.toml`
//! (`card::targets_edit`), changing only the lines it names.

use crate::zoom::pt;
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
use crate::{dropdown, theme};

/// A goal on the overview, read-only (the Goals page changes it); your
/// own goals, set over the base, in blue.
pub(super) fn goal_value(goal: u32, explicit: bool, colors: &theme::ThemeColors) -> Div {
    div()
        .min_w(pt(22.))
        .text_size(theme::TEXT_UI_SM_SIZE)
        .text_color(if explicit { colors.border_focused } else { colors.text_muted })
        .when(explicit, |el| el.font_weight(FontWeight::SEMIBOLD))
        .child(goal.to_string())
}

/// The sizes the size field takes.
pub(super) const SIZES: std::ops::RangeInclusive<u32> = 1..=1000;

/// What typing `text` into the size field asks for, with the set at
/// `size`: nothing when it is the same; the preset's own size, when the
/// set names a preset, removes `size`; any other size is written.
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
            .max_w(pt(220.))
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(hex(OVER))
            .child(format!("{what} goals add up to {sum}, not {size}"))
    })
}

/// How the types are counted, short, with the whole rule as its tooltip
/// (`card::stats::TYPE_RULE`): the types overlap, so they never get a
/// "goals add up to" note.
pub(super) fn type_rule_note(colors: &theme::ThemeColors) -> Stateful<Div> {
    div()
        .id("card-types-rule")
        .max_w(pt(220.))
        .text_size(theme::TEXT_UI_SM_SIZE)
        .text_color(colors.text_placeholder)
        .child("Once per type: an artifact creature is in both ⓘ")
        .tooltip(|window, cx| gpui_kit::component::tooltip::Tooltip::new(card::stats::TYPE_RULE).build(window, cx))
}

impl SetOverview {
    /// Asks the workspace to write `edit`, against the goals as they are.
    pub(super) fn edit_goal(&mut self, edit: GoalEdit, cx: &mut Context<Self>) {
        cx.emit(OverviewEvent::Goals(edit, Box::new(self.report.targets.clone())));
    }

    /// "Goals based on": the presets, and Custom.
    pub(super) fn render_preset_dropdown(&self, cx: &mut Context<Self>) -> impl IntoElement {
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
        dropdown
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
                    .child(div().w(pt(80.)).text_color(colors.text_muted).child(kind.label()))
                    .child(div().w(pt(22.)).flex().justify_end().child(actual.to_string()))
                    .child(div().text_color(colors.text_placeholder).child("/"))
                    .child(goal_value(goal, targets.explicit_type(ix), &colors))
                    .child(mark(actual, goal))
            })
            .collect();
        stat_block("CARD TYPES", &colors).children(rows).child(type_rule_note(&colors))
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
