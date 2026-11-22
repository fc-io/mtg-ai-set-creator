//! The Print Run tab's header, shared by its List and Preview: the run's
//! name and totals; the kind as a compact dropdown, its numbers as fields
//! ([`super::run_fields`]) and its other choices as dropdowns
//! ([`super::run_menu`]), Reshuffle, Print setup, Generate/Regenerate and
//! Print…; below them the warnings strip (out of date, edited, missing
//! cards, short boosters, unused cards collapsed, bad values).

use card::print_run::Warning;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::run_fields;
use super::run_menu::{self, Row, RunAction};
use super::run_state::{CardPick, RunState};
use super::{CardCommand, CardTab};
use crate::{dropdown, theme};

impl CardTab {
    /// Runs a dropdown entry: a recipe edit.
    pub(super) fn run_action(&mut self, action: RunAction, window: &mut Window, cx: &mut Context<Self>) {
        self.change_text(|text| run_menu::apply(action, text, card::print_run::sheets::fresh_seed), window, cx);
    }

    pub(super) fn render_run_header(&self, state: &RunState, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let recipe = &state.run.recipe;
        let this = cx.entity().downgrade();
        let menu = |id: &'static str, label: String, rows: Vec<Row>| {
            let this = this.clone();
            Button::new(id).label(label).outline().small().dropdown_caret(true).dropdown_menu(move |menu, _, _| {
                rows.iter().fold(menu, |menu, row| match row {
                    Row::Label(label) => menu.item(PopupMenuItem::label(*label)),
                    Row::Separator => menu.item(PopupMenuItem::separator()),
                    Row::Item { label, checked, action } => {
                        let (this, action) = (this.clone(), *action);
                        menu.item(dropdown::choice(label.clone(), *checked).on_click(move |_, window, cx| {
                            this.update(cx, |this, cx| this.run_action(action, window, cx)).ok();
                        }))
                    }
                })
            })
        };
        let generated = state.run.generated.is_some();
        let stale = state.run.out_of_date();
        let print = &state.run.print;
        let mut setup = vec![format!("{} dpi", print.quality.dpi()), print.paper.label().to_string()];
        if print.bleed_mm > 0. {
            setup.push(format!("{} mm bleed", print.bleed_mm));
        }
        if print.gap_mm > 0. {
            setup.push(format!("{} mm gap", print.gap_mm));
        }
        let split = if recipe.kind.boosters() { print.split_every } else { print.split_pages };
        if split > 0 {
            setup.push(format!("a PDF per {split} {}", if recipe.kind.boosters() { "boosters" } else { "pages" }));
        }
        if print.backs {
            setup.push(if state.duplex() { "backs".into() } else { "no back.png".into() });
        }
        let name = if recipe.name.is_empty() { self.title().to_string() } else { recipe.name.clone() };
        let totals = if generated { state.totals().line() } else { "not generated yet".into() };
        // The kind, the kind's numbers as fields, then its other choices.
        let mut dropdowns: Vec<_> =
            run_menu::menus(recipe).into_iter().map(|m| menu(m.id, m.label, m.rows).into_any_element()).collect();
        let fields: Vec<_> =
            run_fields::fields(recipe).into_iter().filter_map(|f| self.render_run_field(f, cx)).collect();
        dropdowns.splice(1..1, fields);
        div()
            .flex()
            .flex_col()
            .gap_2()
            .px_4()
            .pt_3()
            .pb_3()
            .mb_2()
            .border_b_1()
            .border_color(colors.border_variant)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_baseline()
                    .gap_x_2()
                    .child(div().text_size(px(18.)).font_weight(FontWeight::SEMIBOLD).child(name))
                    .child(
                        div().min_w_0().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(totals),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .children(dropdowns)
                    .when(recipe.kind.boosters() || recipe.pool.order == card::print_run::Order::Sheets, |el| {
                        el.child(menu(
                            "run-seed",
                            format!("Seed {}", recipe.seed),
                            vec![Row::Item {
                                label: "Reshuffle (a new seed)".into(),
                                checked: false,
                                action: RunAction::Reshuffle,
                            }],
                        ))
                    })
                    .child(menu("run-setup", "Print setup".into(), run_menu::setup_menu(print, recipe.kind.boosters())))
                    .child(div().text_color(colors.text_placeholder).child(setup.join(" · ")))
                    .child(div().flex_1())
                    .child({
                        let button = Button::new("run-generate")
                            .label(if generated { "Regenerate" } else { "Generate" })
                            .small()
                            .tooltip("Make the generated print afresh from the recipe and seed")
                            .on_click(cx.listener(|this, _, window, cx| this.generate(window, cx)));
                        if stale || !generated { button.primary() } else { button.outline() }
                    })
                    .child(
                        Button::new("run-print")
                            .label("Print…")
                            .when(generated && !stale, |b| b.primary())
                            .when(!generated || stale, |b| b.outline())
                            .small()
                            .tooltip("Write this run's PDF and open it (⌘P)")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(CardCommand::Print))),
                    ),
            )
            .child(self.render_warnings(state, cx))
    }

    /// The warnings strip: each warning a line, with its fix where there
    /// is one; unused cards in a booster run collapsed to one line.
    fn render_warnings(&self, state: &RunState, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let line = |text: String, color: Hsla| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(color)
                .child(text)
        };
        let small = |id: &'static str, label: &str| Button::new(id).label(label.to_string()).outline().xsmall();
        let mut lines: Vec<AnyElement> = Vec::new();
        for warning in &state.warnings {
            let el: AnyElement = match warning {
                Warning::NotGenerated => line(
                    "Not generated yet: Generate makes the print from the recipe and seed.".into(),
                    colors.text_muted,
                )
                .into_any_element(),
                Warning::OutOfDate => {
                    line("⚠ Out of date: the run changed after this print was generated.".into(), warning_color())
                        .child(
                            small("warn-regenerate", "Regenerate")
                                .on_click(cx.listener(|this, _, window, cx| this.generate(window, cx))),
                        )
                        .into_any_element()
                }
                Warning::Edited => line(
                    "✎ Edited by hand since it was generated; Regenerate would discard the edits.".into(),
                    colors.text_muted,
                )
                .into_any_element(),
                Warning::Missing(_) => line(format!("⚠ {warning}"), colors.error)
                    .child(
                        small("warn-remove-missing", "Remove missing")
                            .on_click(cx.listener(|this, _, window, cx| this.remove_missing(window, cx))),
                    )
                    .into_any_element(),
                Warning::Unused { cards, note: true } => {
                    let open = self.unused_open;
                    let text = if open {
                        format!("▾ {warning}")
                    } else {
                        format!(
                            "▸ {} card{} not in any booster (a draft can't hold every card)",
                            cards.len(),
                            if cards.len() == 1 { "" } else { "s" }
                        )
                    };
                    line(text, colors.text_placeholder)
                        .id("warn-unused")
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.unused_open = !this.unused_open;
                            cx.notify();
                        }))
                        .into_any_element()
                }
                Warning::Unused { .. } | Warning::Short(_) => {
                    line(format!("⚠ {warning}"), warning_color()).into_any_element()
                }
                Warning::Problem(_) => line(format!("⚠ {warning}"), colors.error).into_any_element(),
            };
            lines.push(el);
        }
        for note in &self.run_notes {
            lines.push(line(format!("ⓘ {note}"), colors.text_muted).into_any_element());
        }
        // Adding a card to a booster needs a booster to add to.
        let groups = state.run.generated.as_ref().map_or(0, |g| g.groups.len());
        if groups > 0 {
            lines.push(
                line(
                    "Right-click a card to replace it, change its art or remove it; drag to move it.".into(),
                    colors.text_placeholder,
                )
                .child(small("run-add-card", "Add a card…").on_click(cx.listener(move |this, _, _, cx| {
                    cx.emit(CardCommand::PickCard(CardPick::Add(this.add_target.min(groups - 1))));
                })))
                .into_any_element(),
            );
        }
        div().flex().flex_col().gap_1().children(lines)
    }
}

/// One Dark's warning yellow, for warnings that don't stop printing.
fn warning_color() -> Hsla {
    rgb(0xdec184).into()
}
