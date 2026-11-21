//! The Pick Order tab: `pickorder.toml` as a list (its "List" view; the
//! "Print preview" is [`super::pick_preview`], the TOML view the file). Each row is a card, small, with its name,
//! rarity and a count stepper; rows reorder by dragging or with the move
//! buttons. Above the list: the total, the print settings, Reset to
//! default, Limited default (asking first, in a bar), Remove missing / Add unlisted and Print…, and the print
//! order (Pick order / Print sheets, with Reshuffle for a new seed). Every change edits
//! the tab's text ([`card::pickorder::edit`], keeping comments) and so
//! saves itself as typing does.

use std::collections::HashMap;
use std::path::Path;

use card::pickorder::limited::{self, LimitedSummary};
use card::pickorder::{self, Entry, Paper, PickOrder, PrintOrder, PrintSettings, Warning};
use card::{Card, Rarity};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{CardCommand, CardTab};
use crate::theme;

const THUMB_WIDTH: Pixels = px(52.);

/// The list's state: the order as last parsed, its warnings and the cards.
pub(super) struct PickState {
    pub order: PickOrder,
    pub warnings: Vec<Warning>,
    /// The set's card files (names without `.toml`), by name.
    pub names: Vec<String>,
    /// Each card file that parses.
    pub cards: HashMap<String, Card>,
    /// The card back printed on back pages, when `backs` is on and the set
    /// has one ([`print::find_back`]).
    pub back: Option<std::path::PathBuf>,
}

impl PickState {
    /// `text` read against the set at `root`; `None` if it isn't TOML.
    pub fn read(root: &Path, text: &str) -> Result<PickState, String> {
        let (order, mut warnings) = PickOrder::parse(text)?;
        let names = pickorder::card_names(root);
        warnings.extend(order.check(&names));
        let cards = names
            .iter()
            .filter_map(|name| {
                let path = card::folders::cards_dir(root).join(format!("{name}.toml"));
                let card = Card::from_toml(&std::fs::read_to_string(path).ok()?).ok()?;
                Some((name.clone(), card))
            })
            .collect();
        let back = if order.print.backs { print::find_back(root) } else { None };
        Ok(PickState { order, warnings, names, cards, back })
    }

    /// Whether backs print on back pages, as in the PDF.
    pub fn duplex(&self) -> bool {
        self.back.is_some()
    }

    /// What each place on the front pages shows, by the PDF's rule
    /// ([`print::places::places`]): only items with copies and a card that
    /// reads, double-faced cards' backs behind or after their fronts.
    pub fn places(&self) -> Vec<print::places::Place> {
        let items: Vec<(u32, Option<&Card>)> =
            self.order.entries.iter().map(|entry| (entry.count, self.cards.get(&entry.card))).collect();
        let print = &self.order.print;
        print::places::places(&items, print, self.duplex())
    }

    /// What the PDF will print: copies, backs and pages.
    pub fn totals(&self) -> print::places::Totals {
        print::places::Totals::of(&self.places(), self.duplex())
    }

    fn missing(&self) -> usize {
        self.warnings.iter().filter(|w| matches!(w, Warning::Missing(_))).count()
    }

    fn unlisted(&self) -> Vec<String> {
        self.warnings
            .iter()
            .filter_map(|w| match w {
                Warning::Unlisted(card) => Some(card.clone()),
                _ => None,
            })
            .collect()
    }
}

/// A row being dragged, and what follows the pointer.
#[derive(Clone)]
struct DraggedRow {
    ix: usize,
    label: SharedString,
}

impl Render for DraggedRow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        div()
            .px_2()
            .py_1()
            .rounded(px(4.))
            .bg(colors.element_background)
            .border_1()
            .border_color(colors.border_focused)
            .text_size(theme::TEXT_UI_SIZE)
            .text_color(colors.text)
            .child(self.label.clone())
    }
}

fn rarity_label(rarity: Rarity) -> &'static str {
    match rarity {
        Rarity::Common => "Common",
        Rarity::Uncommon => "Uncommon",
        Rarity::Rare => "Rare",
        Rarity::Mythic => "Mythic",
        Rarity::Special => "Special",
    }
}

fn rarity_color(rarity: Rarity) -> Hsla {
    rgb(match rarity {
        Rarity::Common => 0x9a9a9a,
        Rarity::Uncommon => 0x9fb4c2,
        Rarity::Rare => 0xd4b25b,
        Rarity::Mythic => 0xe0612c,
        Rarity::Special => 0x8d5ab8,
    })
    .into()
}

impl CardTab {
    pub fn is_pick_order(&self) -> bool {
        self.path.file_name().is_some_and(|name| name == pickorder::FILE)
    }

    /// Reads the list again from `text` and the card files; a text that
    /// isn't TOML keeps the last list.
    pub(super) fn parse_pick_order(&mut self, text: &str) {
        let root = self.path.parent().unwrap_or(Path::new(".")).to_path_buf();
        match PickState::read(&root, text) {
            Ok(state) => {
                self.pick = Some(state);
                self.parse_error = None;
            }
            Err(err) => self.parse_error = Some(err),
        }
    }

    /// Changes the list's items, writing the change into the text.
    pub(super) fn edit_pick(
        &mut self,
        change: impl FnOnce(&mut Vec<Entry>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = self.text(cx);
        match pickorder::edit(&text, change) {
            Ok(new) if new != text => self.set_text(&new, window, cx),
            Ok(_) => {}
            Err(err) => self.parse_error = Some(err),
        }
    }

    fn set_print(&mut self, change: impl FnOnce(&mut PrintSettings), window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = &self.pick else { return };
        let mut print = state.order.print.clone();
        change(&mut print);
        let text = self.text(cx);
        match pickorder::set_print(&text, &print) {
            Ok(new) if new != text => self.set_text(&new, window, cx),
            Ok(_) => {}
            Err(err) => self.parse_error = Some(err),
        }
    }

    /// Changes the whole text at once (one save, one undo step).
    fn change_text(
        &mut self,
        change: impl FnOnce(&str) -> Result<String, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = self.text(cx);
        match change(&text) {
            Ok(new) if new != text => self.set_text(&new, window, cx),
            Ok(_) => cx.notify(),
            Err(err) => self.parse_error = Some(err),
        }
    }

    /// `[print] order`, with a new seed when given (Reshuffle, Limited default).
    fn set_print_order(&mut self, order: PrintOrder, seed: Option<u64>, window: &mut Window, cx: &mut Context<Self>) {
        self.change_text(|text| pickorder::set_print_order(text, order, seed), window, cx);
    }

    fn move_entry(&mut self, from: usize, to: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.edit_pick(
            |entries| {
                if from < entries.len() && from != to {
                    let entry = entries.remove(from);
                    entries.insert(to.min(entries.len()), entry);
                }
            },
            window,
            cx,
        );
    }

    pub(super) fn change_count(&mut self, ix: usize, delta: i64, window: &mut Window, cx: &mut Context<Self>) {
        self.edit_pick(
            |entries| {
                if let Some(entry) = entries.get_mut(ix) {
                    entry.count = (entry.count as i64 + delta).clamp(0, pickorder::MAX_COUNT as i64) as u32;
                }
            },
            window,
            cx,
        );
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

    fn render_limited_confirm(&self, summary: LimitedSummary, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let action = |id: &'static str, label: &'static str, primary: bool| {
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
                .child(label)
        };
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
                let places = print::places::places(&items, &sheets, state.duplex());
                (state.totals().line(), print::places::Totals::of(&places, state.duplex()).line())
            })
            .unwrap_or_default();
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_3()
            .px_3()
            .py_2()
            .rounded(px(6.))
            .border_1()
            .border_color(colors.border_focused)
            .bg(colors.element_background)
            .text_size(theme::TEXT_UI_SM_SIZE)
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
                        "Copies: mythic {} · rare {} · uncommon {} · common {} · special {} · basic land {} \
                         ([limited] in the file). Mythics first, then rares, uncommons, commons, each by \
                         colour (WUBRG, multicolour, colourless, lands) and name. Comments on cards that stay are kept. \
                         Printing switches to print sheets (rarity runs striped by colour) with a new seed.",
                        counts.mythic, counts.rare, counts.uncommon, counts.common, counts.special, counts.basic_land
                    ))),
            )
            .child(action("limited-apply", "Replace list", true).on_click(cx.listener(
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
            .child(action("limited-cancel", "Cancel", false).on_click(cx.listener(|this, _, _, cx| {
                this.limited_confirm = None;
                cx.notify();
            })))
    }

    pub(super) fn render_pick_order(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let Some(state) = &self.pick else {
            return div()
                .p_6()
                .text_color(colors.text_muted)
                .child("pickorder.toml doesn't parse yet; switch to TOML in the toolbar to fix it.")
                .into_any_element();
        };
        let header = self.render_pick_header(state, cx);
        let rows: Vec<AnyElement> = state
            .order
            .entries
            .iter()
            .enumerate()
            .map(|(ix, entry)| self.render_pick_row(state, ix, entry, window, cx))
            .collect();
        div()
            .id("pick-order")
            .size_full()
            .overflow_y_scroll()
            .bg(colors.editor_background)
            .child(header)
            .child(div().flex().flex_col().px_4().pb_6().children(rows))
            .into_any_element()
    }

    pub(super) fn render_pick_header(&self, state: &PickState, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let print = state.order.print.clone();
        // Counted as the PDF prints: backs, back pages and all.
        let totals = state.totals();
        let button = |id: &'static str, label: String| {
            div()
                .id(id)
                .px_2()
                .py_0p5()
                .rounded(px(4.))
                .border_1()
                .border_color(colors.border)
                .bg(colors.element_background)
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(colors.text)
                .hover(|el| el.bg(colors.ghost_element_hover))
                .cursor_pointer()
                .child(label)
        };
        // A row of choices, the current one selected.
        let choice = |id: &'static str, label: String, selected: bool| {
            div()
                .id(id)
                .px_2()
                .py(px(1.))
                .rounded(px(4.))
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(if selected { colors.text } else { colors.text_muted })
                .when(selected, |el| el.bg(colors.ghost_element_selected))
                .when(!selected, |el| el.hover(|el| el.bg(colors.ghost_element_hover)))
                .cursor_pointer()
                .child(label)
        };
        let group = |label: &'static str| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(2.))
                .child(div().mr_1().text_color(colors.text_placeholder).child(label))
        };
        let papers = Paper::ALL.iter().fold(group("Paper"), |el, &paper| {
            let id = if paper == Paper::A4 { "paper-a4" } else { "paper-letter" };
            el.child(
                choice(id, paper.label().into(), print.paper == paper)
                    .on_click(cx.listener(move |this, _, window, cx| this.set_print(|p| p.paper = paper, window, cx))),
            )
        });
        let bleeds =
            [("bleed-0", 0.), ("bleed-1", 1.), ("bleed-3", 3.)].into_iter().fold(group("Bleed"), |el, (id, mm)| {
                el.child(
                    choice(id, format!("{mm} mm"), print.bleed_mm == mm).on_click(
                        cx.listener(move |this, _, window, cx| this.set_print(|p| p.bleed_mm = mm, window, cx)),
                    ),
                )
            });
        let gaps = [("gap-0", 0.), ("gap-2", 2.), ("gap-4", 4.)].into_iter().fold(group("Gap"), |el, (id, mm)| {
            el.child(
                choice(id, format!("{mm} mm"), print.gap_mm == mm)
                    .on_click(cx.listener(move |this, _, window, cx| this.set_print(|p| p.gap_mm = mm, window, cx))),
            )
        });
        let orders = [("order-pick", PrintOrder::Pick), ("order-sheets", PrintOrder::Sheets)].into_iter().fold(
            group("Print order"),
            |el, (id, order)| {
                let tip = match order {
                    PrintOrder::Pick => "Print the list's order, each card's copies together",
                    PrintOrder::Packs => "Print Play Booster packs, counts ignored",
                    PrintOrder::Sheets => {
                        "Print like booster print sheets: rares and mythics, uncommons, then commons, each run \
                         striped by colour with copies spread apart, shuffled by the seed (docs/print-sheets.md)"
                    }
                };
                el.child(
                    choice(id, order.label().into(), print.order == order)
                        .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            // A first switch to sheets gets a seed of its own.
                            let seed = this.pick.as_ref().map_or(0, |s| s.order.print.seed);
                            let fresh = (order == PrintOrder::Sheets && seed == 0).then(pickorder::sheets::fresh_seed);
                            this.set_print_order(order, fresh, window, cx)
                        })),
                )
            },
        );
        let orders = orders.when(print.order == PrintOrder::Sheets, |el| {
            el.child(
                choice("order-reshuffle", format!("Reshuffle (seed {})", print.seed), false)
                    .tooltip(|window, cx| {
                        Tooltip::new("A new seed: another print-sheet order, same cards and counts").build(window, cx)
                    })
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.set_print_order(PrintOrder::Sheets, Some(pickorder::sheets::fresh_seed()), window, cx)
                    })),
            )
        });
        let toggle = |id: &'static str, label: &'static str, on: bool| {
            choice(id, format!("{} {label}", if on { "☑" } else { "☐" }), on)
        };
        let unlisted = state.unlisted();
        let missing = state.missing();
        let other: Vec<String> =
            state.warnings.iter().filter(|w| !matches!(w, Warning::Unlisted(_))).map(ToString::to_string).collect();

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
                    .items_center()
                    .gap_2()
                    .child(div().text_size(px(18.)).font_weight(FontWeight::SEMIBOLD).child("Pick Order"))
                    .child(
                        div()
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .text_color(colors.text_muted)
                            .child(format!(
                                "{} cards · {} · {}{}",
                                state.order.entries.len(),
                                totals.line(),
                                print.paper.label(),
                                if print.backs && !state.duplex() { " · no back.png, so no back pages" } else { "" }
                            )),
                    )
                    .child(div().flex_1())
                    .when(!unlisted.is_empty(), |el| {
                        el.child(button("pick-add-unlisted", format!("Add unlisted ({})", unlisted.len())).on_click(
                            cx.listener(move |this, _, window, cx| {
                                let new = unlisted.clone();
                                this.edit_pick(
                                    |entries| entries.extend(new.into_iter().map(|c| Entry::new(c, pickorder::DEFAULT_COUNT))),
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
                        button("pick-reset", "Reset to default (4× by name)".into())
                            .tooltip(|window, cx| {
                                Tooltip::new("Every card in the card folder, 4 copies each, by file name, printed in that order").build(window, cx)
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                let names = this.pick.as_ref().map(|s| s.names.clone()).unwrap_or_default();
                                this.change_text(
                                    |text| {
                                        let text = pickorder::edit(text, |entries| *entries = PickOrder::default_for(&names).entries)?;
                                        pickorder::set_print_order(&text, PrintOrder::Pick, None)
                                    },
                                    window,
                                    cx,
                                )
                            })),
                    )
                    .child(
                        button("pick-limited", format!("Limited default ({})", state.order.limited.label()))
                            .tooltip(|window, cx| {
                                Tooltip::new(
                                    "Rares and mythics once, uncommons and commons several times ([limited] in the file), \
                                     mythics first, then rares, uncommons, commons; basic lands 0; printed in print sheets",
                                )
                                .build(window, cx)
                            })
                            .on_click(cx.listener(|this, _, _, cx| this.propose_limited(cx))),
                    )
                    .child(
                        button("pick-print", "Print…".into())
                            .border_color(colors.border_focused)
                            .tooltip(|window, cx| Tooltip::new("Write the print PDF and open it (⌘P)").build(window, cx))
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(CardCommand::Print))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_4()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .child(orders)
                    .child(papers)
                    .child(bleeds)
                    .child(gaps)
                    .child(toggle("crop-marks", "Crop marks", print.crop_marks).on_click(cx.listener(
                        |this, _, window, cx| this.set_print(|p| p.crop_marks = !p.crop_marks, window, cx),
                    )))
                    .child(
                        toggle("backs", "Card backs", print.backs)
                            .tooltip(|window, cx| {
                                Tooltip::new("A page of backs (back.png) after each page, mirrored for duplex")
                                    .build(window, cx)
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.set_print(|p| p.backs = !p.backs, window, cx)
                            })),
                    ),
            )
            .when_some(self.limited_confirm.clone(), |el, summary| el.child(self.render_limited_confirm(summary, cx)))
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

    fn render_pick_row(
        &self,
        state: &PickState,
        ix: usize,
        entry: &Entry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = theme::colors(cx);
        let card = state.cards.get(&entry.card);
        let exists = state.names.contains(&entry.card);
        let (set, root) = {
            let project = self.project.read(cx);
            (project.set.clone(), project.root.clone())
        };
        let thumb = match card {
            Some(card) => {
                crate::card_image::view(card, &set, &root, THUMB_WIDTH, format!("pick:{}", entry.card), window, cx)
            }
            None => div()
                .w(THUMB_WIDTH)
                .h(THUMB_WIDTH * (88. / 63.))
                .rounded(px(3.))
                .bg(colors.element_background)
                .into_any_element(),
        };
        // A double-faced card's back, as the PDF prints it.
        let back = card.filter(|card| card.sides() > 1).map(|card| {
            let slot = format!("pick-back:{}", entry.card);
            crate::card_image::view_side(card, &set, &root, THUMB_WIDTH, 1, slot, window, cx)
        });
        let name: SharedString = card.map_or(entry.card.clone(), |c| c.name.clone()).into();
        let detail = match card {
            Some(card) if card.sides() > 1 => format!(
                "{} · back: {}, {}",
                card.type_line.clone().unwrap_or_default(),
                card::face_edit::label(card, 1),
                if state.duplex() {
                    "printed behind its front"
                } else {
                    "printed as a card of its own after each copy"
                }
            ),
            Some(card) => card.type_line.clone().unwrap_or_default(),
            None if exists => "Invalid TOML — skipped when printing".into(),
            None => {
                format!("No file {}/{}.toml — skipped when printing", card::folders::cards_dir_name(&root), entry.card)
            }
        };
        let last = state.order.entries.len().saturating_sub(1);
        let small = |id: (&'static str, usize), label: &'static str, tooltip: &'static str, enabled: bool| {
            div()
                .id(id)
                .w(px(22.))
                .h(px(22.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.))
                .text_size(theme::TEXT_UI_SIZE)
                .text_color(if enabled { colors.text_muted } else { colors.text_placeholder.opacity(0.4) })
                .when(enabled, |el| {
                    el.hover(|el| el.bg(colors.ghost_element_hover).text_color(colors.text)).cursor_pointer()
                })
                .tooltip(move |window, cx| Tooltip::new(tooltip).build(window, cx))
                .child(label)
        };
        let moves = div()
            .flex()
            .flex_row()
            .gap(px(2.))
            .child(
                small(("pick-top", ix), "⇑", "Move to top", ix > 0)
                    .on_click(cx.listener(move |this, _, window, cx| this.move_entry(ix, 0, window, cx))),
            )
            .child(small(("pick-up", ix), "↑", "Move up", ix > 0).on_click(
                cx.listener(move |this, _, window, cx| this.move_entry(ix, ix.saturating_sub(1), window, cx)),
            ))
            .child(
                small(("pick-down", ix), "↓", "Move down", ix < last)
                    .on_click(cx.listener(move |this, _, window, cx| this.move_entry(ix, ix + 1, window, cx))),
            )
            .child(
                small(("pick-bottom", ix), "⇓", "Move to bottom", ix < last)
                    .on_click(cx.listener(move |this, _, window, cx| this.move_entry(ix, last, window, cx))),
            );
        let stepper = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .child(
                small(("pick-less", ix), "−", "One copy fewer", entry.count > 0)
                    .on_click(cx.listener(move |this, _, window, cx| this.change_count(ix, -1, window, cx))),
            )
            .child(
                div()
                    .w(px(30.))
                    .flex()
                    .justify_center()
                    .text_size(theme::TEXT_UI_SIZE)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if entry.count == 0 { colors.text_placeholder } else { colors.text })
                    .child(format!("{}×", entry.count)),
            )
            .child(
                small(("pick-more", ix), "+", "One copy more", entry.count < pickorder::MAX_COUNT)
                    .on_click(cx.listener(move |this, _, window, cx| this.change_count(ix, 1, window, cx))),
            );
        let dragged = DraggedRow { ix, label: name.clone() };
        div()
            .id(("pick-row", ix))
            .flex()
            .flex_row()
            .items_center()
            .gap_3()
            .px_2()
            .py_1()
            .border_t_2()
            .border_b_2()
            .border_color(transparent_black())
            .rounded(px(4.))
            .hover(|el| el.bg(colors.ghost_element_hover))
            .on_drag(dragged, |row, _, _, cx| cx.new(|_| row.clone()))
            // The line shows where the row lands: below this one when
            // dragged down, above it when dragged up.
            .drag_over::<DraggedRow>(move |style, row, _, _| {
                let line = colors.border_focused;
                if row.ix < ix {
                    style.border_b_2().border_color(line).border_t_0()
                } else {
                    style.border_t_2().border_color(line).border_b_0()
                }
            })
            .on_drop(cx.listener(move |this, row: &DraggedRow, window, cx| this.move_entry(row.ix, ix, window, cx)))
            .child(div().w(px(14.)).text_color(colors.text_placeholder).cursor_grab().child("⠿"))
            .child(
                div()
                    .w(px(28.))
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(colors.text_placeholder)
                    .child(format!("{}", ix + 1)),
            )
            .child(div().flex_none().flex().flex_row().gap_1().child(thumb).children(back))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_size(theme::TEXT_UI_SIZE)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(if card.is_some() { colors.text } else { colors.error })
                                    .child(name),
                            )
                            .when_some(card.map(|c| c.rarity()), |el, rarity| {
                                el.child(div().size(px(8.)).rounded_full().bg(rarity_color(rarity))).child(
                                    div()
                                        .text_size(theme::TEXT_UI_SM_SIZE)
                                        .text_color(colors.text_muted)
                                        .child(rarity_label(rarity)),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .text_color(if card.is_some() { colors.text_muted } else { colors.error })
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .child(detail),
                    ),
            )
            .child(stepper)
            .child(moves)
            .into_any_element()
    }
}
