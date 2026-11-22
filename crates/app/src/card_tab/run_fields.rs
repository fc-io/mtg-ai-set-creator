//! The Print Run tab header's number fields: boosters, sealed players and
//! boosters each, playset and proxies copies, pool counts, typed in
//! (`− [n] +`, as the set overview's goal size): Enter or leaving the
//! field applies a valid number, Esc or a bad one puts the run's back
//! (with a note). Which fields a recipe has and the parsing are data
//! ([`fields`], [`parse_count`]), tested without a window.

use std::collections::HashMap;

use card::print_run::{Kind, MAX_BOOSTERS, Recipe, copy_line::MAX_COUNT};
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

/// The number fields for `recipe`'s kind.
pub(super) fn fields(recipe: &Recipe) -> Vec<Field> {
    let field = |id, before, after, value, min, max, action| Field { id, before, after, value, min, max, action };
    match recipe.kind {
        Kind::Sealed => vec![
            field("run-players", "", "players ×", recipe.sealed.players, 1, MAX_COUNT, RunAction::Players),
            field("run-per-player", "", "boosters each", recipe.sealed.boosters, 1, MAX_COUNT, RunAction::PerPlayer),
        ],
        kind if kind.boosters() => {
            vec![field("run-boosters", "", "boosters", recipe.booster.count, 1, MAX_BOOSTERS, RunAction::Boosters)]
        }
        Kind::Playset => vec![
            field("run-copies", "", "× each", recipe.playset.copies, 1, MAX_COUNT, RunAction::Copies),
            field("run-playset-lands", "", "× basic lands", recipe.playset.basic_lands, 0, MAX_COUNT, |n| {
                RunAction::PlaysetLands(n)
            }),
        ],
        Kind::Pool => {
            let c = &recipe.pool.counts;
            vec![
                field("run-pool-mythic", "M", "", c.mythic, 0, MAX_COUNT, |n| RunAction::PoolCount("mythic", n)),
                field("run-pool-rare", "R", "", c.rare, 0, MAX_COUNT, |n| RunAction::PoolCount("rare", n)),
                field("run-pool-uncommon", "U", "", c.uncommon, 0, MAX_COUNT, |n| RunAction::PoolCount("uncommon", n)),
                field("run-pool-common", "C", "", c.common, 0, MAX_COUNT, |n| RunAction::PoolCount("common", n)),
                field("run-pool-special", "S", "", c.special, 0, MAX_COUNT, |n| RunAction::PoolCount("special", n)),
                field("run-pool-lands", "Lands", "", c.basic_land, 0, MAX_COUNT, |n| {
                    RunAction::PoolCount("basic_land", n)
                }),
            ]
        }
        _ if recipe.proxies.all > 0 => {
            vec![field("run-proxies-all", "", "of every card", recipe.proxies.all, 1, MAX_COUNT, RunAction::ProxiesAll)]
        }
        _ => Vec::new(),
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
            if !state.focus_handle(cx).is_focused(window) && state.value() != value.as_str() {
                input.update(cx, |input, cx| input.set_value(value, window, cx));
            }
        }
    }

    /// Enter or leaving field `id`: a valid, changed number edits the
    /// recipe; a bad one puts the run's back, with a note.
    fn commit_run_field(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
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
                .w(px(14.))
                .h(px(16.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(3.))
                .text_color(colors.text_placeholder)
                .hover(|el| el.bg(colors.ghost_element_hover).text_color(colors.text))
                .cursor_pointer()
                .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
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
                        .w(px(if field.max > 99 { 44. } else { 36. }))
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
    fn each_kind_has_its_number_fields() {
        assert_eq!(ids("kind = \"play-booster\""), ["run-boosters"]);
        assert_eq!(ids("kind = \"sealed\""), ["run-players", "run-per-player"]);
        assert_eq!(ids("kind = \"playset\""), ["run-copies", "run-playset-lands"]);
        assert_eq!(ids("kind = \"pool\"").len(), 6);
        assert!(ids("kind = \"proxies\"").is_empty(), "the list has no count");
        assert_eq!(ids("kind = \"proxies\"\n[proxies]\nall = 2\n"), ["run-proxies-all"]);
        let recipe = Run::parse("kind = \"sealed\"\n[sealed]\nplayers = 32\nboosters = 6\n").unwrap().0.recipe;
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
