//! The configuration page's number fields: a run's sheets, total and
//! copies per rarity on a sheet; boosters, or sealed players and boosters
//! each, the extras per booster and custom slots' counts; typed in
//! (`− [n] +`, as the set overview's goal size): Enter or leaving the
//! field applies a valid number, Esc or a bad one puts the run's back
//! (with a note). Which fields a recipe has and the parsing are data
//! ([`fields`], [`parse_count`]), tested without a window.

use crate::zoom::pt;
use std::collections::HashMap;

use card::print_run::boosters::{self, Slot};
use card::print_run::{BoosterCount, MAX_BOOSTERS, MAX_SHEETS, Recipe, copy_line::MAX_COUNT};
use gpui_kit::component::Sizable as _;
use gpui_kit::component::input::{Escape, Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::CardTab;
use super::run_menu::RunAction;
use crate::theme;

/// Shift-click on − or + steps this much.
const BIG_STEP: u32 = 10;

/// One number field: its id, the words beside it, the run's value, the
/// numbers it takes and what setting one does.
#[derive(Clone, Copy, Debug)]
pub(super) struct Field {
    pub id: &'static str,
    /// Before the field (`M`), and after it (`boosters`).
    pub before: &'static str,
    pub after: &'static str,
    pub value: u32,
    pub min: u32,
    pub max: u32,
    pub action: fn(u32) -> RunAction,
}

/// The largest `total` a run's field takes.
const MAX_TOTAL: u32 = 99_999;

/// The number fields for `recipe`.
pub(super) fn fields(recipe: &Recipe) -> Vec<Field> {
    let field = |id, before, after, value, min, max, action| Field { id, before, after, value, min, max, action };
    if !recipe.kind.boosters() {
        let sheet = &recipe.sheet;
        let c = &sheet.copies;
        return vec![
            field("run-sheets", "", "sheets ×", sheet.sheets, 1, MAX_SHEETS, RunAction::Sheets),
            field("run-copies-mythic", "M", "", c.mythic, 0, MAX_COUNT, |n| RunAction::Copies("mythic", n)),
            field("run-copies-rare", "R", "", c.rare, 0, MAX_COUNT, |n| RunAction::Copies("rare", n)),
            field("run-copies-uncommon", "U", "", c.uncommon, 0, MAX_COUNT, |n| RunAction::Copies("uncommon", n)),
            field("run-copies-common", "C", "", c.common, 0, MAX_COUNT, |n| RunAction::Copies("common", n)),
            field("run-copies-special", "S", "", c.special, 0, MAX_COUNT, |n| RunAction::Copies("special", n)),
            field("run-copies-lands", "Lands", "", c.basic_land, 0, MAX_COUNT, |n| RunAction::Copies("basic_land", n)),
            field("run-total", "stop at", "copies (0: whole sheets)", sheet.total, 0, MAX_TOTAL, RunAction::Total),
        ];
    }
    let mut fields = match (recipe.sealed, recipe.booster.count) {
        (Some(sealed), _) => vec![
            field("run-players", "", "players ×", sealed.players, 1, MAX_COUNT, RunAction::Players),
            field("run-per-player", "", "boosters each", sealed.boosters, 1, MAX_COUNT, RunAction::PerPlayer),
        ],
        (None, BoosterCount::Count(n)) => {
            vec![field("run-boosters", "", "boosters", n, 1, MAX_BOOSTERS, RunAction::Boosters)]
        }
        (None, BoosterCount::Fill) => Vec::new(),
    };
    let e = &recipe.extras;
    fields.push(field("run-extra-lands", "", "per booster", e.basic_lands, 0, MAX_COUNT, RunAction::ExtraLands));
    fields.push(field("run-extra-proxies", "", "per booster", e.proxies, 0, MAX_COUNT, RunAction::ExtraProxies));
    if !recipe.booster.slots.is_empty() {
        let counts = boosters::slot_counts(&recipe.booster.slots);
        for (ix, key) in Slot::KEYS.into_iter().enumerate() {
            let n = counts.iter().find(|(s, _)| s.key() == key).map_or(0, |(_, n)| *n as u32);
            fields.push(field(SLOT_FIELDS[ix], "", "per booster", n, 0, MAX_SLOT, slot_action(ix)));
        }
    }
    fields
}

/// The custom slots' field ids, in [`Slot::KEYS`] order.
pub(super) const SLOT_FIELDS: [&str; 9] = [
    "run-slot-rare",
    "run-slot-mythic",
    "run-slot-uncommon",
    "run-slot-common",
    "run-slot-guest",
    "run-slot-special",
    "run-slot-land",
    "run-slot-wildcard",
    "run-slot-foil",
];

/// The most of one slot a custom booster takes (as `slots` reads it).
const MAX_SLOT: u32 = 30;

/// What setting the count of custom slot `ix` (of [`Slot::KEYS`]) does.
fn slot_action(ix: usize) -> fn(u32) -> RunAction {
    match ix {
        0 => |n| RunAction::SlotCount("rare", n),
        1 => |n| RunAction::SlotCount("mythic", n),
        2 => |n| RunAction::SlotCount("uncommon", n),
        3 => |n| RunAction::SlotCount("common", n),
        4 => |n| RunAction::SlotCount("guest", n),
        5 => |n| RunAction::SlotCount("special", n),
        6 => |n| RunAction::SlotCount("land", n),
        7 => |n| RunAction::SlotCount("wildcard", n),
        _ => |n| RunAction::SlotCount("foil", n),
    }
}

/// The number typed in a field taking `min..=max`, or why it doesn't do.
pub(super) fn parse_count(text: &str, min: u32, max: u32) -> Result<u32, String> {
    text.trim()
        .parse::<u32>()
        .ok()
        .filter(|n| (min..=max).contains(n))
        .ok_or_else(|| format!("A whole number from {min} to {max}"))
}

/// The fields' inputs, made as a recipe first needs them, and the note
/// under a field whose typing didn't do.
#[derive(Default)]
pub(super) struct FieldInputs {
    inputs: HashMap<&'static str, (Entity<InputState>, Subscription)>,
    pub note: Option<(&'static str, String)>,
}

impl CardTab {
    /// The run's field (by id) as the recipe has it now.
    fn run_field(&self, id: &str) -> Option<Field> {
        fields(&self.run.as_ref()?.run.recipe).into_iter().find(|f| f.id == id)
    }

    /// Makes the inputs the recipe's fields need, and shows the run's
    /// numbers in those not being typed in (the file changed, or − / +).
    pub(super) fn sync_run_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = &self.run else { return };
        // A field just changed shows its new number until the read is back.
        let fresh = self.run_fresh();
        for field in fields(&state.run.recipe) {
            let id = field.id;
            let value = field.value.to_string();
            if !self.run_inputs.inputs.contains_key(id) {
                let input = cx.new(|cx| InputState::new(window, cx).default_value(value.clone()));
                let sub =
                    cx.subscribe_in(&input, window, move |this: &mut Self, input, event: &InputEvent, window, cx| {
                        match event {
                            InputEvent::PressEnter { .. } | InputEvent::Blur => this.commit_run_field(id, window, cx),
                            // Typing again clears the note (putting the number back doesn't).
                            InputEvent::Change
                                if this.run_inputs.note.as_ref().is_some_and(|(n, _)| *n == id)
                                    && this
                                        .run_field(id)
                                        .is_some_and(|f| input.read(cx).value() != f.value.to_string().as_str()) =>
                            {
                                this.run_inputs.note = None;
                                cx.notify();
                            }
                            _ => {}
                        }
                    });
                self.run_inputs.inputs.insert(id, (input, sub));
                continue;
            }
            let input = &self.run_inputs.inputs[id].0;
            let state = input.read(cx);
            if fresh && !state.focus_handle(cx).is_focused(window) && state.value() != value.as_str() {
                input.update(cx, |input, cx| input.set_value(value, window, cx));
            }
        }
    }

    /// Enter or leaving field `id`: a valid, changed number edits the
    /// recipe; a bad one puts the run's back, with a note.
    fn commit_run_field(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        self.current_run(cx);
        let (Some(field), Some((input, _))) = (self.run_field(id), self.run_inputs.inputs.get(id)) else { return };
        let text = input.read(cx).value().to_string();
        match parse_count(&text, field.min, field.max) {
            Ok(n) if n != field.value => self.run_action((field.action)(n), window, cx),
            Ok(_) => {}
            Err(note) => {
                self.run_inputs.note = Some((id, note));
                self.revert_run_field(id, window, cx);
            }
        }
    }

    /// Puts the run's number back in field `id`.
    fn revert_run_field(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(field), Some((input, _))) = (self.run_field(id), self.run_inputs.inputs.get(id)) else { return };
        let value = field.value.to_string();
        input.clone().update(cx, |input, cx| input.set_value(value, window, cx));
        cx.notify();
    }

    /// `before − [n] + after`, and the note when the typing didn't do.
    pub(super) fn render_run_field(&self, field: Field, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (input, _) = self.run_inputs.inputs.get(field.id)?;
        let colors = theme::colors(cx);
        let id = field.id;
        let step = |label: &'static str, up: bool| {
            div()
                .id(SharedString::from(format!("{id}-{label}")))
                .w(pt(14.))
                .h(pt(16.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(pt(3.))
                .text_color(colors.text_placeholder)
                .hover(|el| el.bg(colors.ghost_element_hover).text_color(colors.text))
                .cursor_pointer()
                .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                    // From the number now, if a click before is still being read.
                    this.current_run(cx);
                    let Some(field) = this.run_field(id) else { return };
                    let by = if event.modifiers().shift { BIG_STEP } else { 1 };
                    let new = if up { field.value.saturating_add(by) } else { field.value.saturating_sub(by) };
                    let new = new.clamp(field.min, field.max);
                    if new != field.value {
                        this.run_inputs.note = None;
                        this.run_action((field.action)(new), window, cx);
                    }
                }))
                .child(label)
        };
        let note = self.run_inputs.note.as_ref().filter(|(n, _)| *n == id).map(|(_, note)| note.clone());
        Some(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_0p5()
                .when(!field.before.is_empty(), |el| {
                    el.child(div().pr_0p5().text_color(colors.text_muted).child(field.before))
                })
                .child(step("−", false))
                .child(
                    div()
                        .w(pt(if field.max > 999 {
                            56.
                        } else if field.max > 99 {
                            44.
                        } else {
                            36.
                        }))
                        .on_action(cx.listener(move |this, _: &Escape, window, cx| {
                            this.run_inputs.note = None;
                            this.revert_run_field(id, window, cx);
                            window.blur(cx);
                        }))
                        .child(Input::new(input).xsmall()),
                )
                .child(step("+", true))
                .when(!field.after.is_empty(), |el| {
                    el.child(div().pl_0p5().text_color(colors.text_muted).child(field.after))
                })
                .when_some(note, |el, note| el.child(div().pl_1().text_color(colors.error).child(note)))
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: GPUI's prelude has a `test` macro of its own.
    use super::{RunAction, fields, parse_count};
    use card::print_run::Run;

    fn ids(text: &str) -> Vec<&'static str> {
        fields(&Run::parse(text).unwrap().0.recipe).iter().map(|f| f.id).collect()
    }

    #[test]
    fn each_file_has_its_number_fields() {
        let extras = ["run-extra-lands", "run-extra-proxies"];
        assert_eq!(ids("kind = \"draft-booster\""), [&["run-boosters"][..], &extras].concat());
        assert_eq!(ids("kind = \"play-booster\"\n[booster]\ncount = \"fill\"\n"), extras);
        assert_eq!(
            ids("kind = \"play-booster\"\n[sealed]\nplayers = 4\n"),
            [&["run-players", "run-per-player"][..], &extras].concat()
        );
        // Custom slots: a field per slot, 0 for those the booster hasn't.
        let custom = Run::parse("kind = \"draft-booster\"\n[booster]\nslots = [\"rare\", \"common 10\"]\n").unwrap().0;
        let f = fields(&custom.recipe);
        assert_eq!(f.len(), 1 + 2 + 9);
        let count = |id| f.iter().find(|f| f.id == id).unwrap().value;
        assert_eq!((count("run-slot-rare"), count("run-slot-common"), count("run-slot-land")), (1, 10, 0));
        assert_eq!((f[3].action)(4), RunAction::SlotCount("rare", 4));
        assert_eq!(ids("kind = \"print-run\"").len(), 8);
        let recipe = Run::parse("kind = \"play-booster\"\n[sealed]\nplayers = 32\nboosters = 6\n").unwrap().0.recipe;
        let f = fields(&recipe);
        assert_eq!((f[0].value, f[1].value), (32, 6));
        assert_eq!((f[0].action)(40), RunAction::Players(40));
    }

    #[test]
    fn counts_are_whole_numbers_in_range() {
        assert_eq!(parse_count(" 192 ", 1, 999), Ok(192));
        assert_eq!(parse_count("1", 1, 999), Ok(1));
        assert_eq!(parse_count("999", 1, 999), Ok(999));
        assert_eq!(parse_count("0", 0, 999), Ok(0));
        for bad in ["0", "1000", "-3", "2.5", "", "twelve"] {
            assert_eq!(parse_count(bad, 1, 999), Err("A whole number from 1 to 999".into()), "{bad:?}");
        }
    }
}
