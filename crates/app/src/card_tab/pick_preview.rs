//! The Pick Order tab's "Print preview": the cards as Print… lays them
//! out (`print::layout`: nine to a page, row by row, each item `count`
//! times in the print order, `card::pickorder::sheets::sequence`, its
//! copies cycling through its printed art versions as in the
//! PDF: `card::art_versions::art_for_copy`), page by page on the app's background, without the paper, bleed
//! or crop marks. Double-faced cards' backs are placed by the PDF's rule
//! (`print::places`): with back pages (`backs` and a `back.png`) each page
//! is followed by its back page, mirrored as it prints, the backs behind
//! their fronts and the card back behind the rest; without them each
//! copy's back follows it as a card of its own. In the pick order, dragging a card moves its item, every copy with it,
//! before or after the item it is dropped on (print sheets don't drag); a click opens the card's
//! tab; hovering shows its name and count with − and +. Changes go
//! through the same text edits as the List ([`CardTab::edit_pick`]).

use card::pickorder::{self, Entry, PrintOrder};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use print::layout::{self, COLUMNS, PER_PAGE};

use super::pick_order::PickState;
use super::{CardCommand, CardTab};
use crate::theme;

/// A card's width at 100%.
pub const BASE_WIDTH: Pixels = px(150.);
/// The least space between cards (more when `[print] gap_mm` is wider).
const MIN_GAP: Pixels = px(6.);
/// The space left and right of the pages (`px_6`).
const SIDE: Pixels = px(24.);

/// The widest card a page of [`COLUMNS`] fits in `room` across, with
/// gaps `gap_mm` wide on a 63 mm card (at least [`MIN_GAP`]).
pub fn fit_width(room: Pixels, gap_mm: f32) -> Pixels {
    let across = room - SIDE * 2.;
    let columns = COLUMNS as f32;
    let gaps = (COLUMNS - 1) as f32;
    let width = across / (columns + gaps * gap_mm / layout::CARD_W);
    let width = if width * (gap_mm / layout::CARD_W) < MIN_GAP { (across - MIN_GAP * gaps) / columns } else { width };
    width.max(px(24.))
}

/// What the preview remembers between frames.
#[derive(Default)]
pub(super) struct SheetState {
    /// The slot under the pointer.
    pub hover: Option<usize>,
    /// Where a dragged card would land: the item it goes before, and the
    /// slot and side the line is drawn on.
    pub drop: Option<DropAt>,
    /// The item being dragged, dimmed.
    pub dragging: Option<usize>,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct DropAt {
    before: usize,
    slot: usize,
    right: bool,
}

/// A card being dragged: its item, and what follows the pointer.
#[derive(Clone)]
struct DraggedCard {
    item: usize,
    label: SharedString,
}

impl Render for DraggedCard {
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

/// Each place's item, in print order ([`PickState::places`], the PDF's
/// rule): a double-faced card's back printed apart takes its item too.
fn printed_slots(state: &PickState) -> Vec<usize> {
    state.places().iter().map(|place| place.item).collect()
}

impl CardTab {
    pub(super) fn render_pick_preview(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let Some(state) = &self.pick else {
            return div()
                .p_6()
                .text_color(colors.text_muted)
                .child("pickorder.toml doesn't parse yet; switch to TOML in the toolbar to fix it.")
                .into_any_element();
        };
        let places = state.places();
        let slots: Vec<usize> = places.iter().map(|place| place.item).collect();
        let duplex = state.duplex();
        let print = &state.order.print;
        // Print sheets and packs are generated: their cards don't drag.
        let sheets = print.order != PrintOrder::Pick;
        let (width, _) = self.sheet_width();
        let height = width * (layout::CARD_H / layout::CARD_W);
        let gap = (width * (print.gap_mm / layout::CARD_W)).max(MIN_GAP);
        let pages = layout::pages(&slots);
        let page_count = print::places::page_count(places.len(), duplex);
        let paper = print.paper.label();
        // A drag that ended outside the preview leaves no line behind.
        let drop = if cx.has_active_drag() { self.sheet.drop } else { None };
        let line = drop.map(|d| (d.slot, d.right));

        let empty = || {
            div()
                .w(width)
                .h(height)
                .rounded(width * 0.05)
                .border_1()
                .border_color(colors.border_variant.opacity(0.5))
                .into_any_element()
        };
        let packs_mode = print.order == PrintOrder::Packs;
        let page_label = |number: usize, what: &str, page: usize| {
            // In packs, which packs the page holds, as the PDF's footer says.
            let packs = match print::places::groups_on_page(&places, page) {
                Some((first, last)) if first == last => format!(" · pack {}", first + 1),
                Some((first, last)) => format!(" · packs {}–{}", first + 1, last + 1),
                None => String::new(),
            };
            div()
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(colors.text_placeholder)
                .child(format!("Page {number} of {page_count} · {paper}{packs}{what}"))
        };
        let page_views: Vec<AnyElement> = pages
            .iter()
            .enumerate()
            .flat_map(|(page, page_slots)| {
                let rows = (0..layout::ROWS).map(|row| {
                    div().flex().flex_row().gap(gap).children((0..COLUMNS).map(|column| {
                        let cell = row * COLUMNS + column;
                        let slot = page * PER_PAGE + cell;
                        match page_slots.get(cell) {
                            Some(_) => self.render_slot(
                                state,
                                slot,
                                places[slot],
                                // The first card of a pack carries its label.
                                places[slot]
                                    .group
                                    .filter(|_| slot == 0 || places[slot - 1].group != places[slot].group),
                                width,
                                height,
                                gap,
                                line,
                                sheets,
                                window,
                                cx,
                            ),
                            None => empty(),
                        }
                    }))
                });
                let number = if duplex { page * 2 + 1 } else { page + 1 };
                let front = div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .gap(gap)
                    .child(page_label(number, if duplex { " · fronts" } else { "" }, page))
                    .children(rows)
                    .into_any_element();
                // The back page: each place's back mirrored left to right,
                // as it prints for duplex flipped on the long edge.
                let back = duplex.then(|| {
                    let rows = (0..layout::ROWS).map(|row| {
                        div().flex().flex_row().gap(gap).children((0..COLUMNS).map(|column| {
                            let cell = row * COLUMNS + (COLUMNS - 1 - column);
                            let slot = page * PER_PAGE + cell;
                            match page_slots.get(cell) {
                                Some(_) => self.render_back(state, slot, places[slot], width, height, window, cx),
                                None => empty(),
                            }
                        }))
                    });
                    div()
                        .flex()
                        .flex_col()
                        .flex_none()
                        .gap(gap)
                        .child(page_label(number + 1, " · backs, mirrored", page))
                        .children(rows)
                        .into_any_element()
                });
                std::iter::once(front).chain(back)
            })
            .collect();

        let not_printed =
            state.order.entries.len() - slots.iter().copied().collect::<std::collections::HashSet<_>>().len();
        let header = self.render_pick_header(state, cx);
        div()
            .id("pick-preview")
            .size_full()
            .overflow_y_scroll()
            .bg(colors.editor_background)
            // The drop lands where the line is, even between cards.
            .on_drop(cx.listener(|this, card: &DraggedCard, window, cx| {
                this.sheet.dragging = None;
                if let Some(drop) = this.sheet.drop.take() {
                    this.edit_pick(|entries| _ = pickorder::move_before(entries, card.item, drop.before), window, cx);
                }
                cx.notify();
            }))
            .child(header)
            .child(div().px_4().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(format!(
                "{1}{0}{2}",
                if duplex {
                    " Each page is followed by its back page as it prints: double-faced cards' backs behind \
                     their fronts, the card back behind the rest."
                        .to_string()
                } else if places.iter().any(|place| place.side > 0) {
                    " Double-faced cards' backs follow each copy as cards of their own (no back pages: turn on \
                     Backs and add a back.png to print them behind)."
                        .to_string()
                } else {
                    String::new()
                },
                if packs_mode {
                    format!(
                        "As printed, without paper or bleed: {} Play Booster packs of 14, seed {}, one after \
                         another, each labelled where it starts (pages of 9 don't line up with packs; the PDF's \
                         footer names the packs on each page). Counts are ignored; Reshuffle for other packs. \
                         Click a card to open it.",
                        print.packs, print.seed
                    )
                } else if sheets {
                    format!(
                        "As printed, without paper or bleed: print sheets, seed {} (rares and mythics, uncommons, \
                                 then commons, striped by colour). The order is generated, so cards don't drag; \
                                 switch to Pick order to arrange them. Click a card to open it.",
                        print.seed
                    )
                } else {
                    "As printed, without paper or bleed. Drag a card to move it (all its copies); click to open it."
                        .into()
                },
                if not_printed > 0 && !packs_mode {
                    format!(
                        " {not_printed} listed card{} not printed (0 copies or no card).",
                        if not_printed == 1 { "" } else { "s" }
                    )
                } else {
                    String::new()
                }
            )))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .justify_center()
                    .gap_x_12()
                    .gap_y_8()
                    .px_6()
                    .pt_4()
                    .pb_8()
                    .when(page_views.is_empty(), |el| {
                        el.child(
                            div().text_color(colors.text_muted).child("Nothing to print: every card has 0 copies."),
                        )
                    })
                    .children(page_views),
            )
            .into_any_element()
    }

    /// What prints behind `place` on a back page: its card's back side,
    /// or the card back. A click opens the card.
    #[allow(clippy::too_many_arguments)]
    fn render_back(
        &self,
        state: &PickState,
        slot: usize,
        place: print::places::Place,
        width: Pixels,
        height: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let entry: &Entry = &state.order.entries[place.item];
        let Some(card) = state.cards.get(&entry.card) else {
            return div().w(width).h(height).into_any_element();
        };
        let (set, root) = {
            let project = self.project.read(cx);
            (project.set.clone(), project.root.clone())
        };
        let image = match (place.back, &state.back) {
            (Some(side), _) => {
                let arts = print::places::side_arts(&root, card);
                let art = arts.get(side).and_then(|arts| card::art_versions::art_for_copy(arts, place.copy));
                let art = art.map(str::to_string);
                let slot = format!("sheet-back:{slot}");
                crate::card_image::view_side_with_art(card, &set, &root, width, art, side, slot, window, cx)
            }
            (None, Some(back)) => crate::live_image::file_img(back.clone(), cx)
                .w(width)
                .h(height)
                .rounded(crate::card_image::corner_radius(width))
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
            (None, None) => div().w(width).h(height).into_any_element(),
        };
        let path = card::folders::cards_dir(&root).join(format!("{}.toml", entry.card));
        div()
            .id(("sheet-back", slot))
            .flex_none()
            .w(width)
            .h(height)
            .cursor_pointer()
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(CardCommand::Open(path.clone()))))
            .child(image)
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn render_slot(
        &self,
        state: &PickState,
        slot: usize,
        place: print::places::Place,
        pack_start: Option<usize>,
        width: Pixels,
        height: Pixels,
        gap: Pixels,
        line: Option<(usize, bool)>,
        sheets: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = theme::colors(cx);
        let item = place.item;
        let entry: &Entry = &state.order.entries[item];
        let Some(card) = state.cards.get(&entry.card) else {
            return div().w(width).h(height).into_any_element();
        };
        let (set, root) = {
            let project = self.project.read(cx);
            (project.set.clone(), project.root.clone())
        };
        // Copies cycle through each side's printed art, as in the PDF.
        let arts = print::places::side_arts(&root, card);
        let art = arts.get(place.side).and_then(|arts| card::art_versions::art_for_copy(arts, place.copy));
        let art = art.map(str::to_string);
        let slot_id = format!("sheet:{slot}");
        let image =
            crate::card_image::view_side_with_art(card, &set, &root, width, art, place.side, slot_id, window, cx);
        let name: SharedString = card.name.clone().into();
        let count = entry.count;
        let dragging = cx.has_active_drag();
        let hovered = self.sheet.hover == Some(slot) && !dragging;
        let path = card::folders::cards_dir(&root).join(format!("{}.toml", entry.card));
        let bar = |right: bool| {
            div()
                .absolute()
                .top(px(-4.))
                .bottom(px(-4.))
                .w(px(4.))
                .rounded(px(2.))
                .bg(colors.border_focused)
                .when(right, |el| el.right(-(gap / 2.) - px(2.)))
                .when(!right, |el| el.left(-(gap / 2.) - px(2.)))
        };
        // A small label astride a card's top edge, clear of its name: its
        // pack (left), or "Foil" (right).
        let tag = |label: String, right: bool| {
            div()
                .absolute()
                .top(px(-9.))
                .when(right, |el| el.right(px(8.)))
                .when(!right, |el| el.left(px(8.)))
                .px_1p5()
                .rounded(px(4.))
                .bg(colors.editor_background.opacity(0.85))
                .border_1()
                .border_color(if right { colors.border } else { colors.border_focused })
                .text_size(theme::TEXT_UI_SM_SIZE)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text)
                .child(label)
        };
        let button = |id: (&'static str, usize), label: &'static str, enabled: bool| {
            div()
                .id(id)
                .w(px(22.))
                .h(px(22.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.))
                .bg(colors.element_background)
                .text_size(theme::TEXT_UI_SIZE)
                .text_color(if enabled { colors.text } else { colors.text_placeholder })
                .when(enabled, |el| el.hover(|el| el.bg(colors.ghost_element_hover)).cursor_pointer())
                .child(label)
        };
        div()
            .id(("sheet-slot", slot))
            .relative()
            .flex_none()
            .w(width)
            .h(height)
            .cursor_pointer()
            .when(dragging && self.sheet.dragging == Some(item), |el| el.opacity(0.35))
            .child(image)
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                let hover = if *over {
                    Some(slot)
                } else if this.sheet.hover == Some(slot) {
                    None
                } else {
                    this.sheet.hover
                };
                if hover != this.sheet.hover {
                    this.sheet.hover = hover;
                    cx.notify();
                }
            }))
            // Print sheets are generated from the counts and seed: nothing to drag.
            .when(!sheets, |el| {
                el.on_drag(DraggedCard { item, label: format!("{name}  ×{count}").into() }, |card, _, _, cx| {
                    cx.new(|_| card.clone())
                })
                .on_drag_move(cx.listener(move |this, event: &DragMoveEvent<DraggedCard>, _, cx| {
                    this.sheet.dragging = Some(event.drag(cx).item);
                    let position = event.event.position;
                    if !event.bounds.contains(&position) {
                        return;
                    }
                    let right = position.x > event.bounds.center().x;
                    this.set_drop(slot, right, cx);
                }))
            })
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(CardCommand::Open(path.clone()))))
            .when_some(pack_start, |el, pack| el.child(tag(format!("Pack {}", pack + 1), false)))
            .when(place.foil, |el| el.child(tag("Foil".into(), true)))
            .when(line == Some((slot, false)), |el| el.child(bar(false)))
            .when(line == Some((slot, true)), |el| el.child(bar(true)))
            .when(hovered, |el| {
                el.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .p_1()
                        .rounded_b(width * 0.05)
                        .bg(colors.editor_background.opacity(0.9))
                        .child(
                            div()
                                .truncate()
                                .text_size(theme::TEXT_UI_SM_SIZE)
                                .text_color(colors.text)
                                .child(name.clone()),
                        )
                        .when_some(place.group, |el, pack| {
                            el.child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(
                                format!("Pack {}{}", pack + 1, if place.foil { " · foil wildcard" } else { "" }),
                            ))
                        })
                        .when(place.group.is_none(), |el| {
                            el.child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_center()
                                    .gap_1()
                                    .child(button(("sheet-less", slot), "−", count > 0).on_click(cx.listener(
                                        move |this, _, window, cx| {
                                            cx.stop_propagation();
                                            this.change_count(item, -1, window, cx);
                                        },
                                    )))
                                    .child(
                                        div()
                                            .min_w(px(28.))
                                            .flex()
                                            .justify_center()
                                            .text_size(theme::TEXT_UI_SM_SIZE)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(colors.text)
                                            .child(format!("×{count}")),
                                    )
                                    .child(button(("sheet-more", slot), "+", count < pickorder::MAX_COUNT).on_click(
                                        cx.listener(move |this, _, window, cx| {
                                            cx.stop_propagation();
                                            this.change_count(item, 1, window, cx);
                                        }),
                                    )),
                            )
                        }),
                )
            })
            .into_any_element()
    }

    /// Puts the drop line on `slot`'s left or right; it is drawn at the
    /// start or end of the slot's item, where the card would land.
    fn set_drop(&mut self, slot: usize, right: bool, cx: &mut Context<Self>) {
        let Some(state) = &self.pick else { return };
        let slots = printed_slots(state);
        let Some(before) = layout::drop_before(&slots, slot, right) else { return };
        let item = slots[slot];
        let line_slot =
            if right { slots.iter().rposition(|&s| s == item) } else { slots.iter().position(|&s| s == item) }
                .unwrap_or(slot);
        let drop = Some(DropAt { before, slot: line_slot, right });
        if self.sheet.drop != drop {
            self.sheet.drop = drop;
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{BASE_WIDTH, fit_width};
    use gpui_kit::px;

    #[test]
    fn pages_fit_a_narrow_pane() {
        // No gap: 6 pt between cards; 400 − 48 − 12 = 340 for three.
        let width = fit_width(px(400.), 0.);
        assert!((f32::from(width) - 340. / 3.).abs() < 0.01);
        // A 6.3 mm gap is a tenth of a card: 3.2 cards across 352.
        let width = fit_width(px(400.), 6.3);
        assert!((f32::from(width) - 110.).abs() < 0.01);
        // A wide pane fits more than 100% (which the zoom caps).
        assert!(fit_width(px(1200.), 0.) > BASE_WIDTH);
    }
}
