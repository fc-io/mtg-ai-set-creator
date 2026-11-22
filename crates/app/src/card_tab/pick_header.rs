//! The Pick Order tab's header, shared by its List and Print preview: the
//! totals, three dropdowns ([`super::pick_menu`]: Defaults, Print order,
//! Print setup), Add unlisted / Remove missing when they apply, and Print…;
//! below them the bars that ask before Limited default or Play Booster
//! packs, and the file's warnings.

use card::Card;
use card::pickorder::limited::{self, LimitedSummary};
use card::pickorder::packs::{self, PACK_SIZE};
use card::pickorder::{self, Entry, PrintOrder, PrintSettings, Warning};
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::pick_menu::{self, Effect, PickAction, Row};
use super::pick_order::PickState;
use super::{CardCommand, CardTab};
use crate::{dropdown, theme};

/// Pack counts offered in the packs bar: a sealed pool, a draft pod of 8.
const PACK_PRESETS: [u32; 4] = [6, 12, 24, 36];

impl CardTab {
    /// Runs a header menu entry: edits the text, or shows the bar that
    /// asks first.
    pub(super) fn run_pick_action(&mut self, action: PickAction, window: &mut Window, cx: &mut Context<Self>) {
        let names = self.pick.as_ref().map(|s| s.names.clone()).unwrap_or_default();
        let text = self.text(cx);
        match pick_menu::apply(action, &text, &names, pickorder::sheets::fresh_seed) {
            Ok(Effect::Text(new)) if new != text => self.set_text(&new, window, cx),
            Ok(Effect::Text(_)) => cx.notify(),
            Ok(Effect::ConfirmLimited) => {
                self.packs_confirm = None;
                self.propose_limited(cx);
            }
            Ok(Effect::ConfirmPacks) => {
                self.limited_confirm = None;
                self.packs_confirm = Some(self.pick.as_ref().map_or(packs::DEFAULT_PACKS, |s| s.order.print.packs));
                cx.notify();
            }
            Err(err) => self.parse_error = Some(err),
        }
    }

    /// "Limited default": works out the new list and asks before
    /// replacing the old one.
    fn propose_limited(&mut self, cx: &mut Context<Self>) {
        let Some(state) = &self.pick else { return };
        let cards: Vec<(String, Option<Card>)> =
            state.names.iter().map(|name| (name.clone(), state.cards.get(name).cloned())).collect();
        match limited::plan(&self.text(cx), &cards) {
            Ok(summary) => self.limited_confirm = Some(summary),
            Err(err) => self.parse_error = Some(err),
        }
        cx.notify();
    }

    pub(super) fn render_pick_header(&self, state: &PickState, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let print = state.order.print.clone();
        // Counted as the PDF prints: backs, back pages and all.
        let totals = state.totals();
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
                            this.update(cx, |this, cx| this.run_pick_action(action, window, cx)).ok();
                        }))
                    }
                })
            })
        };
        let button = |id: &'static str, label: String| Button::new(id).label(label).outline().small();
        let unlisted = state.unlisted();
        let missing = state.missing();
        let other: Vec<String> =
            state.warnings.iter().filter(|w| !matches!(w, Warning::Unlisted(_))).map(ToString::to_string).collect();
        // The setup in a few words, beside its menu.
        let mut setup = vec![print.paper.label().to_string()];
        if print.bleed_mm > 0. {
            setup.push(format!("{} mm bleed", print.bleed_mm));
        }
        if print.gap_mm > 0. {
            setup.push(format!("{} mm gap", print.gap_mm));
        }
        if print.crop_marks {
            setup.push("crop marks".into());
        }
        if print.backs {
            setup.push(if state.duplex() { "backs".into() } else { "no back.png, so no back pages".into() });
        }

        div()
            .flex()
            .flex_col()
            .gap_2()
            .px_4()
            .pt_4()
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
                    .child(div().text_size(px(18.)).font_weight(FontWeight::SEMIBOLD).child("Pick Order"))
                    .child(
                        div().min_w_0().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(format!(
                            "{} cards · {}",
                            state.order.entries.len(),
                            totals.line()
                        )),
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
                    .child(menu(
                        "pick-defaults",
                        "Defaults".into(),
                        pick_menu::defaults_menu(&state.order.limited.label()),
                    ))
                    .child(menu(
                        "pick-order-menu",
                        format!("Print order: {}", print.order.label()),
                        pick_menu::order_menu(&print),
                    ))
                    .child(menu("pick-setup-menu", "Print setup".into(), pick_menu::setup_menu(&print)))
                    .child(div().text_color(colors.text_placeholder).child(setup.join(" · ")))
                    .child(div().flex_1())
                    .when(!unlisted.is_empty(), |el| {
                        el.child(button("pick-add-unlisted", format!("Add unlisted ({})", unlisted.len())).on_click(
                            cx.listener(move |this, _, window, cx| {
                                let new = unlisted.clone();
                                this.edit_pick(
                                    |entries| {
                                        entries.extend(new.into_iter().map(|c| Entry::new(c, pickorder::DEFAULT_COUNT)))
                                    },
                                    window,
                                    cx,
                                )
                            }),
                        ))
                    })
                    .when(missing > 0, |el| {
                        el.child(button("pick-remove-missing", format!("Remove missing ({missing})")).on_click(
                            cx.listener(|this, _, window, cx| {
                                let names = this.pick.as_ref().map(|s| s.names.clone()).unwrap_or_default();
                                this.edit_pick(|entries| entries.retain(|e| names.contains(&e.card)), window, cx)
                            }),
                        ))
                    })
                    .child(
                        Button::new("pick-print")
                            .label("Print…")
                            .primary()
                            .small()
                            .tooltip("Write the print PDF and open it (⌘P)")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(CardCommand::Print))),
                    ),
            )
            .when_some(self.limited_confirm.clone(), |el, summary| el.child(self.render_limited_confirm(summary, cx)))
            .when_some(self.packs_confirm, |el, packs| el.child(self.render_packs_confirm(state, packs, cx)))
            .when(!other.is_empty(), |el| {
                el.child(
                    div()
                        .flex()
                        .flex_col()
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(colors.error)
                        .children(other.into_iter().take(8).map(|line| div().child(format!("⚠ {line}")))),
                )
            })
    }

    fn render_limited_confirm(&self, summary: LimitedSummary, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let counts = summary.counts;
        // Both lists counted as the PDF prints them (the new one's order
        // doesn't change its counts).
        let (now, new) = self
            .pick
            .as_ref()
            .map(|state| {
                let items: Vec<(u32, Option<&Card>)> =
                    summary.entries.iter().map(|entry| (entry.count, state.cards.get(&entry.card))).collect();
                let sheets = PrintSettings { order: PrintOrder::Sheets, ..PrintSettings::default() };
                let places = print::places::legacy_places(&items, &sheets, state.duplex());
                (state.totals().line(), print::places::Totals::of(&places, state.duplex()).line())
            })
            .unwrap_or_default();
        confirm_bar(cx)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .child(
                        div()
                            .text_color(colors.text)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("Replace the list with the limited default ({})?", counts.label())),
                    )
                    .child(div().text_color(colors.text).child(format!(
                        "{} cards ({} printed) · {new} (now {now})",
                        summary.cards, summary.printed
                    )))
                    .child(div().text_color(colors.text_muted).child(format!(
                        "Copies of each card: mythic {} · rare {} · uncommon {} · common {} · special {} · basic land {} \
                         ([limited] in the file), a cube-style pool shaped like Play Booster collation. Mythics \
                         first, then rares, uncommons, commons, each by colour (WUBRG, multicolour, colourless, \
                         lands) and name. Comments on cards that stay are kept. Printing switches to print sheets \
                         (rarity runs striped by colour) with a new seed.",
                        counts.mythic, counts.rare, counts.uncommon, counts.common, counts.special, counts.basic_land
                    ))),
            )
            .child(bar_button("limited-apply", "Replace list", true, cx).on_click(cx.listener(
                move |this, _, window, cx| {
                    this.limited_confirm = None;
                    // The list, and print sheets from a new seed.
                    this.change_text(
                        |text| {
                            let text = limited::apply(text, &summary)?;
                            pickorder::set_print_order(&text, PrintOrder::Sheets, Some(pickorder::sheets::fresh_seed()))
                        },
                        window,
                        cx,
                    );
                },
            )))
            .child(bar_button("limited-cancel", "Cancel", false, cx).on_click(cx.listener(|this, _, _, cx| {
                this.limited_confirm = None;
                cx.notify();
            })))
    }

    /// A click that sets the packs bar's count to `n`.
    fn set_packs(n: u32, cx: &mut Context<Self>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        cx.listener(move |this, _, _, cx| {
            this.packs_confirm = Some(n.clamp(1, packs::MAX_PACKS));
            cx.notify();
        })
    }

    /// "Play Booster packs…": how many packs, what they come to, and the
    /// slots, before switching the print order to packs.
    fn render_packs_confirm(&self, state: &PickState, packs: u32, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let current = &state.order.print;
        // The current seed if already in packs (only the count changes),
        // else any seed for the preview: the counts don't depend on it.
        let preview = PrintSettings { order: PrintOrder::Packs, packs, seed: current.seed.max(1), ..current.clone() };
        let items: Vec<(u32, Option<&Card>)> =
            state.order.entries.iter().map(|entry| (entry.count, state.cards.get(&entry.card))).collect();
        let places = print::places::legacy_places(&items, &preview, state.duplex());
        let new = print::places::Totals::of(&places, state.duplex()).line();
        let keep_seed = current.order == PrintOrder::Packs && current.seed != 0;
        let presets: Vec<_> = PACK_PRESETS
            .iter()
            .map(|&n| {
                bar_button(("packs-preset", n as usize), &format!("{n}"), n == packs, cx)
                    .on_click(Self::set_packs(n, cx))
            })
            .collect();
        confirm_bar(cx)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .child(
                        div()
                            .text_color(colors.text)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("Print {packs} Play Booster packs of {PACK_SIZE}?")),
                    )
                    .child(div().text_color(colors.text).child(format!("{new} (now {})", state.totals().line())))
                    .child(div().text_color(colors.text_muted).child(
                        "Each pack: 1 rare or mythic (a mythic M ÷ (2R + M) of the time, 1 in 7 at 60 R / 20 M), \
                         3 uncommons, 6 commons, 1 common or (1.5%) a special card, 1 basic land (else a common \
                         land), 2 wildcards of any rarity (the last would be the foil). No card twice in a pack. \
                         The list's counts are ignored and kept; every listed card but tokens is in the pool. \
                         Packs print one after another, labelled in the Print preview and the PDF's footer.",
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .child(
                        bar_button("packs-less", "−", false, cx).on_click(Self::set_packs(packs.saturating_sub(1), cx)),
                    )
                    .child(
                        div()
                            .min_w(px(28.))
                            .flex()
                            .justify_center()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("{packs}")),
                    )
                    .child(bar_button("packs-more", "+", false, cx).on_click(Self::set_packs(packs + 1, cx)))
                    .children(presets),
            )
            .child(bar_button("packs-apply", "Print as packs", true, cx).on_click(cx.listener(
                move |this, _, window, cx| {
                    this.packs_confirm = None;
                    let seed = (!keep_seed).then(pickorder::sheets::fresh_seed);
                    this.change_text(
                        |text| pickorder::set_print_run(text, PrintOrder::Packs, seed, Some(packs)),
                        window,
                        cx,
                    );
                },
            )))
            .child(bar_button("packs-cancel", "Cancel", false, cx).on_click(cx.listener(|this, _, _, cx| {
                this.packs_confirm = None;
                cx.notify();
            })))
    }
}

/// The frame of a bar that asks before a change.
fn confirm_bar(cx: &App) -> Div {
    let colors = theme::colors(cx);
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_3()
        .px_3()
        .py_2()
        .rounded(px(6.))
        .border_1()
        .border_color(colors.border_focused)
        .bg(colors.element_background)
        .text_size(theme::TEXT_UI_SM_SIZE)
}

/// A bar's button; `primary` (or the current choice) outlined in the
/// accent.
fn bar_button(id: impl Into<ElementId>, label: &str, primary: bool, cx: &App) -> Stateful<Div> {
    let colors = theme::colors(cx);
    div()
        .id(id)
        .px_2()
        .py_0p5()
        .rounded(px(4.))
        .border_1()
        .border_color(if primary { colors.border_focused } else { colors.border })
        .bg(colors.element_background)
        .text_color(colors.text)
        .hover(|el| el.bg(colors.ghost_element_hover))
        .cursor_pointer()
        .flex_none()
        .child(label.to_string())
}
