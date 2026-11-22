//! The print run and booster tabs' header, shared by their List and
//! Preview: the file's name and totals; its choices as compact dropdowns
//! (a run's template and order; a booster file's type, count, which runs
//! feed each slot, extras: [`super::run_menu`]) and its numbers as fields
//! ([`super::run_fields`]), Reshuffle, Print setup, Size runs (boosters),
//! Generate/Regenerate and Print…; below them the warnings strip (out of
//! date, a run changed since the boosters were collated, edited, missing
//! cards, shortfalls, leftovers, short boosters, bad values) and, for a
//! run, the booster files that use it.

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
        let menu = |id: SharedString, label: String, rows: Vec<Row>| {
            let this = this.clone();
            Button::new(id).label(label).outline().small().dropdown_caret(true).dropdown_menu(move |menu, _, _| {
                rows.iter().fold(menu, |menu, row| match row {
                    Row::Label(label) => menu.item(PopupMenuItem::label(label.clone())),
                    Row::Separator => menu.item(PopupMenuItem::separator()),
                    Row::Item { label, checked, action } => {
                        let (this, action) = (this.clone(), action.clone());
                        menu.item(dropdown::choice(label.clone(), *checked).on_click(move |_, window, cx| {
                            this.update(cx, |this, cx| this.run_action(action.clone(), window, cx)).ok();
                        }))
                    }
                })
            })
        };
        let generated = state.run.generated.is_some();
        let stale = state.warnings.iter().any(Warning::stale);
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
        let totals_extra = if recipe.kind.boosters() {
            String::new()
        } else {
            let copies = state.run.generated.as_ref().map_or(0, |g| g.copies());
            format!(" · {copies} physical cards")
        };
        if print.backs {
            setup.push(if state.duplex() { "backs".into() } else { "no back.png".into() });
        }
        let name = if recipe.name.is_empty() { self.title().to_string() } else { recipe.name.clone() };
        let totals = if generated { state.totals().line() + &totals_extra } else { "not generated yet".into() };
        // The kind, the kind's numbers as fields, then its other choices.
        let mut dropdowns: Vec<_> = run_menu::menus(recipe, &state.runs)
            .into_iter()
            .map(|m| menu(m.id.into(), m.label, m.rows).into_any_element())
            .collect();
        let fields: Vec<_> =
            run_fields::fields(recipe).into_iter().filter_map(|f| self.render_run_field(f, cx)).collect();
        // A run's numbers after its template; a booster file's after its type and count.
        let at = if recipe.kind.boosters() { 2 } else { 1 };
        dropdowns.splice(at.min(dropdowns.len())..at.min(dropdowns.len()), fields);
        let boosters = recipe.kind.boosters();
        let size_for = recipe.booster_count().or(state.run.generated.as_ref().map(|g| g.groups.len() as u32));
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
                    .when(boosters || recipe.sheet.order == card::print_run::Order::Sheets, |el| {
                        el.child(menu(
                            "run-seed".into(),
                            format!("Seed {}", recipe.seed),
                            vec![Row::Item {
                                label: "Reshuffle (a new seed)".into(),
                                checked: false,
                                action: RunAction::Reshuffle,
                            }],
                        ))
                    })
                    .child(menu("run-setup".into(), "Print setup".into(), run_menu::setup_menu(print, boosters)))
                    .child(div().text_color(colors.text_placeholder).child(setup.join(" · ")))
                    .child(div().flex_1())
                    .when_some(size_for.filter(|n| *n > 0 && boosters), |el, n| {
                        el.child(
                            Button::new("run-size")
                                .label(format!("Size runs for {n}"))
                                .outline()
                                .small()
                                .tooltip("Make or change the print runs so they fill exactly these boosters (real sheet ratios), then collate them")
                                .on_click(cx.listener(move |this, _, window, cx| this.ask_size_runs(n, window, cx))),
                        )
                    })
                    .child({
                        let button = Button::new("run-generate")
                            .label(if generated { "Regenerate" } else { "Generate" })
                            .small()
                            .tooltip(if boosters {
                                "Collate the boosters afresh from the print runs"
                            } else {
                                "Make the run's copies afresh from its sheet and seed"
                            })
                            .on_click(cx.listener(|this, _, window, cx| this.generate(window, cx)));
                        if stale || !generated { button.primary() } else { button.outline() }
                    })
                    .child(
                        Button::new("run-print")
                            .label("Print…")
                            .when(generated && !stale, |b| b.primary())
                            .when(!generated || stale, |b| b.outline())
                            .small()
                            .tooltip(if boosters {
                                "Write the boosters' PDF, in booster order (⌘P)"
                            } else {
                                "Write this run's PDF, in sheet order (⌘P)"
                            })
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
                    line("⚠ Out of date: the recipe changed after this print was generated.".into(), warning_color())
                        .child(
                            small("warn-regenerate", "Regenerate")
                                .on_click(cx.listener(|this, _, window, cx| this.generate(window, cx))),
                        )
                        .into_any_element()
                }
                Warning::RunChanged { run, .. } => {
                    let id = SharedString::from(format!("warn-run-{run}"));
                    let open = state_path(self, run);
                    line(format!("⚠ {warning}"), warning_color())
                        .child(
                            Button::new(id)
                                .label("Regenerate")
                                .outline()
                                .xsmall()
                                .on_click(cx.listener(|this, _, window, cx| this.generate(window, cx))),
                        )
                        .child(
                            Button::new(SharedString::from(format!("warn-open-{run}")))
                                .label("Open run")
                                .ghost()
                                .xsmall()
                                .on_click(cx.listener(move |_, _, _, cx| cx.emit(CardCommand::Open(open.clone())))),
                        )
                        .into_any_element()
                }
                Warning::RunMissing { .. } | Warning::Shortfall { .. } | Warning::NotFromRuns(_) => {
                    line(format!("⚠ {warning}"), warning_color()).into_any_element()
                }
                Warning::Leftover { .. } => line(format!("ⓘ {warning}"), colors.text_muted).into_any_element(),
                Warning::Unprinted(_) => line(format!("⚠ {warning}"), warning_color()).into_any_element(),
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
                Warning::Short(_) => line(format!("⚠ {warning}"), warning_color()).into_any_element(),
                Warning::Problem(_) => line(format!("⚠ {warning}"), colors.error).into_any_element(),
            };
            lines.push(el);
        }
        for note in &self.run_notes {
            lines.push(line(format!("ⓘ {note}"), colors.text_muted).into_any_element());
        }
        if !state.run.recipe.kind.boosters() {
            let root = self.run_root();
            let mut used = line(
                if state.used_by.is_empty() {
                    "Used by no booster file: it prints on its own (Print… in sheet order).".into()
                } else {
                    "Used by:".into()
                },
                colors.text_muted,
            );
            for (ix, (stem, title)) in state.used_by.iter().enumerate() {
                let path = card::print_run::path(&root, card::print_run::Folder::Boosters, stem);
                used = used.child(
                    Button::new(("run-used-by", ix))
                        .label(format!("{title} (boosters/{stem}.toml)"))
                        .ghost()
                        .xsmall()
                        .on_click(cx.listener(move |_, _, _, cx| cx.emit(CardCommand::Open(path.clone())))),
                );
            }
            lines.push(used.into_any_element());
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

/// The path of print run `run` of the tab's set.
fn state_path(tab: &CardTab, run: &str) -> std::path::PathBuf {
    card::print_run::run_path(&tab.run_root(), run)
}

/// One Dark's warning yellow, for warnings that don't stop printing.
fn warning_color() -> Hsla {
    rgb(0xdec184).into()
}
