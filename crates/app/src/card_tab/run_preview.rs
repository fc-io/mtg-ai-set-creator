//! The print run and booster tabs' Preview: the generated print as Print… lays it out
//! (`print::layout`: nine to a page, row by row, in order, each copy with
//! the art it prints; `print::places` for double-faced cards' backs),
//! page by page without the paper, bleed or crop marks. Boosters run on
//! from page to page as in the PDF: each one's first card carries a
//! "Booster 3" label, consecutive boosters alternate a faint tint, and a
//! line marks where one ends mid-page; the page label names the boosters
//! on it. With back pages (`backs` and a `back.png`) each page is followed
//! by its back page, mirrored as it prints. Size: [`super::sheet_zoom`]
//! (a page across the pane by default, cards at least 240 pt); pages sit
//! as many to a row as fit, and the pages scroll both ways under the
//! header.
//!
//! A click opens the card; a right-click offers Replace with…, art
//! versions, Foil and Remove ([`super::run_list::copy_menu`]); dragging a
//! card onto another moves it before or after that one, between boosters
//! too, and onto a "Booster 3" label to that booster's end
//! ([`super::run_drag`]). Every change is a hand edit of the generated
//! print.

use crate::zoom::pt;
use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use print::layout::{self, COLUMNS, PER_PAGE};

use super::run_drag::{DraggedCopy, DropAt, Rank};
use super::run_list::{copy_menu, marks, tag};
use super::run_state::RunState;
use super::{CardCommand, CardTab};
use crate::theme;

/// The least space between cards (more when `[print] gap_mm` is wider).
const MIN_GAP: Pixels = px(8.);
/// The space left and right of the pages (`px_6`).
const SIDE: Pixels = px(24.);
/// Between pages side by side.
const PAGE_GAP: Pixels = px(48.);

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
    /// The place under the pointer.
    pub hover: Option<usize>,
}

/// `Page 2 of 38 · A4 · boosters 2–3`.
pub fn page_label(number: usize, pages: usize, paper: &str, groups: Option<(usize, usize)>, what: &str) -> String {
    let groups = match groups {
        Some((first, last)) if first == last => format!(" · booster {}", first + 1),
        Some((first, last)) => format!(" · boosters {}–{}", first + 1, last + 1),
        None => String::new(),
    };
    format!("Page {number} of {pages} · {paper}{groups}{what}")
}

impl CardTab {
    pub(super) fn render_run_preview(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let Some(state) = &self.run else {
            return div().p_6().text_color(colors.text_muted).child(self.run_missing_note()).into_any_element();
        };
        let places = state.places();
        // Once for every card drawn: the cards' images borrow them.
        let (set, root) = {
            let project = self.project.read(cx);
            (project.set.clone(), project.root.clone())
        };
        let set_and_root = (&set, root.as_path());
        let duplex = state.duplex();
        let print = &state.run.print;
        let width = self.sheet_width(cx);
        let height = width * (layout::CARD_H / layout::CARD_W);
        let zoom = crate::zoom::get(cx);
        let gap = (width * (print.gap_mm / layout::CARD_W)).max(MIN_GAP * zoom);
        let page_count = print::places::page_count(places.len(), duplex);
        let paper = print.paper.label();
        let drop = self.drag.drop_at(cx);
        // A drop on a booster's label: marked where the copy would go.
        let end = match drop {
            Some(DropAt::End(group)) => state.end_marker(group),
            _ => None,
        };
        let empty = || div().w(width).h(height).flex_none().into_any_element();
        let label = |number: usize, what: &str, page: usize| {
            div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(page_label(
                number,
                page_count,
                paper,
                print::places::groups_on_page(&places, page),
                what,
            ))
        };
        let pages = places.len().div_ceil(PER_PAGE);
        let page_views: Vec<AnyElement> = (0..pages)
            .flat_map(|page| {
                let rows = (0..layout::ROWS).map(|row| {
                    div().flex().flex_row().children((0..COLUMNS).map(|column| {
                        let slot = page * PER_PAGE + row * COLUMNS + column;
                        let cell = match places.get(slot) {
                            Some(&place) => self.render_slot(
                                state,
                                set_and_root,
                                &places,
                                slot,
                                place,
                                (width, height, gap),
                                (drop, end),
                                window,
                                cx,
                            ),
                            None => empty(),
                        };
                        // The cell's tint runs into the gaps, so a booster
                        // reads as one band.
                        let group = places.get(slot).and_then(|p| p.group);
                        div()
                            .flex_none()
                            .p(gap / 2.)
                            .when(group.is_some_and(|g| g % 2 == 1), |el| el.bg(colors.text_accent.opacity(0.07)))
                            .child(cell)
                    }))
                });
                let number = if duplex { page * 2 + 1 } else { page + 1 };
                let front = div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .gap_1()
                    .child(label(number, if duplex { " · fronts" } else { "" }, page))
                    .child(div().flex().flex_col().children(rows))
                    .into_any_element();
                let back = duplex.then(|| {
                    let rows = (0..layout::ROWS).map(|row| {
                        div().flex().flex_row().children((0..COLUMNS).map(|column| {
                            let slot = page * PER_PAGE + row * COLUMNS + (COLUMNS - 1 - column);
                            let cell = match places.get(slot) {
                                Some(&place) => {
                                    self.render_back(state, set_and_root, slot, place, width, height, window, cx)
                                }
                                None => empty(),
                            };
                            div().flex_none().p(gap / 2.).child(cell)
                        }))
                    });
                    div()
                        .flex()
                        .flex_col()
                        .flex_none()
                        .gap_1()
                        .child(label(number + 1, " · backs, mirrored", page))
                        .child(div().flex().flex_col().children(rows))
                        .into_any_element()
                });
                std::iter::once(front).chain(back)
            })
            .collect();
        let header = self.render_run_header(state, cx);
        let generated = state.run.generated.is_some();
        // As many pages to a row as fit across; a page wider than the pane scrolls sideways.
        let page_width = width * COLUMNS as f32 + gap * COLUMNS as f32;
        let room = self.body().map_or(page_width, |room| room.width - SIDE * zoom * 2.);
        let across = super::sheet_zoom::pages_across(room, page_width, PAGE_GAP * zoom);
        let mut page_views = page_views.into_iter().peekable();
        let mut rows: Vec<AnyElement> = Vec::new();
        while page_views.peek().is_some() {
            let row: Vec<AnyElement> = page_views.by_ref().take(across).collect();
            rows.push(div().flex().flex_row().flex_none().gap(PAGE_GAP * zoom).children(row).into_any_element());
        }
        let pages = div()
            .id("run-preview-pages")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .items_start()
            .overflow_scroll()
            .track_scroll(&self.drag.preview_scroll)
            .on_drag_move(cx.listener(|this, event: &DragMoveEvent<DraggedCopy>, window, cx| {
                this.drag_in_view(event, this.drag.preview_scroll.clone(), window, cx)
            }))
            .child(
                div()
                    .flex_none()
                    .min_w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_y_8()
                    .px(SIDE * zoom)
                    .pt_2()
                    .pb_8()
                    .when(rows.is_empty(), |el| {
                        el.child(div().text_color(colors.text_muted).child(if generated {
                            "Nothing to print: the generated print has no cards."
                        } else {
                            "Nothing generated yet: Generate makes the print from the recipe."
                        }))
                    })
                    .children(rows),
            );
        div()
            .id("run-preview")
            .size_full()
            .flex()
            .flex_col()
            .bg(colors.editor_background)
            .on_drop(cx.listener(|this, dragged: &DraggedCopy, window, cx| this.drop_copy(dragged, window, cx)))
            .child(div().id("run-preview-header").flex_none().max_h(pt(320.)).overflow_y_scroll().child(header))
            .child(pages)
            .into_any_element()
    }

    /// What prints behind `place` on a back page: its card's back side,
    /// or the card back. A click opens the card.
    #[allow(clippy::too_many_arguments)]
    fn render_back(
        &self,
        state: &RunState,
        (set, root): (&card::SetMeta, &std::path::Path),
        slot: usize,
        place: print::places::Place,
        width: Pixels,
        height: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let plan_card = &state.plan.cards[place.item];
        let image = match (place.back, &state.plan.back) {
            (Some(side), _) => {
                let art = state.plan.copies[place.copy].arts.get(side).cloned().flatten();
                let id = format!("run-back:{slot}");
                crate::card_image::view_side_with_art(&plan_card.card, set, root, width, art, side, id, window, cx)
            }
            (None, Some(back)) => crate::live_image::file_img(back.clone(), cx)
                .w(width)
                .h(height)
                .rounded(crate::card_image::corner_radius(width))
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
            (None, None) => div().w(width).h(height).into_any_element(),
        };
        let path = plan_card.path.clone();
        div()
            .id(("run-back", slot))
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
        state: &RunState,
        (set, root): (&card::SetMeta, &std::path::Path),
        places: &[print::places::Place],
        slot: usize,
        place: print::places::Place,
        (width, height, gap): (Pixels, Pixels, Pixels),
        (drop, end): (Option<DropAt>, Option<(usize, bool)>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = theme::colors(cx);
        let copy = &state.plan.copies[place.copy];
        let plan_card = &state.plan.cards[place.item];
        let art = copy.arts.get(place.side).cloned().flatten();
        let id = format!("run-sheet:{slot}");
        let image =
            crate::card_image::view_side_with_art(&plan_card.card, set, root, width, art, place.side, id, window, cx);
        let name: SharedString = plan_card.card.name.clone().into();
        let dragging = cx.has_active_drag();
        let hovered = self.sheet.hover == Some(slot) && !dragging;
        let path = plan_card.path.clone();
        // The first card of a booster: its label, and a line where it
        // starts mid-page (beside it, or above it at a row's start).
        let starts = place.group.is_some() && (slot == 0 || places[slot - 1].group != place.group);
        let label = starts.then(|| state.plan.groups[place.group.expect("a booster")].clone());
        let mid_page = starts && !slot.is_multiple_of(PER_PAGE);
        let divider_left = mid_page && !slot.is_multiple_of(COLUMNS);
        let divider_top = mid_page && slot.is_multiple_of(COLUMNS);
        let bar = |right: bool| {
            div()
                .absolute()
                .top(pt(-4.))
                .bottom(pt(-4.))
                .w(pt(4.))
                .rounded(pt(2.))
                .bg(colors.border_focused)
                .when(right, |el| el.right(-(gap / 2.) - px(2.)))
                .when(!right, |el| el.left(-(gap / 2.) - px(2.)))
        };
        let copy_ix = place.copy;
        let this = cx.entity().downgrade();
        div()
            .id(("run-slot", slot))
            .relative()
            .flex_none()
            .w(width)
            .h(height)
            .cursor_pointer()
            .when(dragging && self.drag.dragging == Some(copy_ix), |el| el.opacity(0.35))
            .child(image)
            .when(divider_left, |el| {
                el.child(
                    div()
                        .absolute()
                        .top(-(gap / 2.))
                        .bottom(-(gap / 2.))
                        .left(-(gap / 2.) - px(1.))
                        .w(pt(2.))
                        .bg(colors.text_muted.opacity(0.7)),
                )
            })
            .when(divider_top, |el| {
                el.child(
                    div()
                        .absolute()
                        .left(-(gap / 2.))
                        .right(-(gap / 2.))
                        .top(-(gap / 2.) - px(1.))
                        .h(pt(2.))
                        .bg(colors.text_muted.opacity(0.7)),
                )
            })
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
            .on_drag(DraggedCopy::new(copy_ix, cx), |dragged, offset, _, cx| dragged.ghost(offset, cx))
            .on_drag_move(cx.listener(move |this, event: &DragMoveEvent<DraggedCopy>, _, cx| {
                this.drag_over(event, |bounds, at| DropAt::on_card(copy_ix, bounds, at), Rank::Card, cx)
            }))
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(CardCommand::Open(path.clone()))))
            .context_menu(move |menu, _, cx| {
                let Some(tab) = this.upgrade() else { return menu };
                match &tab.read(cx).run {
                    Some(state) => copy_menu(menu, this.clone(), state, copy_ix),
                    None => menu,
                }
            })
            .when_some(label.zip(place.group), |el, (label, group)| {
                let target = drop == Some(DropAt::End(group));
                el.child(
                    tag(label, false, cx)
                        .id(("run-slot-booster", slot))
                        .when(target, |el| el.bg(colors.border_focused).text_color(colors.editor_background))
                        .on_drag_move(cx.listener(move |this, event: &DragMoveEvent<DraggedCopy>, _, cx| {
                            this.drag_over(event, |_, _| DropAt::End(group), Rank::Heading, cx)
                        })),
                )
            })
            .when_some(marks(copy.foil, copy.extra), |el, marks| el.child(tag(marks, true, cx)))
            .when(drop == Some(DropAt::Before(copy_ix)) || end == Some((copy_ix, false)), |el| el.child(bar(false)))
            .when(drop == Some(DropAt::After(copy_ix)) || end == Some((copy_ix, true)), |el| el.child(bar(true)))
            .when(hovered, |el| {
                el.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .p_1()
                        .rounded_b(width * 0.05)
                        .bg(colors.editor_background.opacity(0.9))
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(colors.text)
                        .truncate()
                        .child(match place.group {
                            Some(g) => format!("{name} · {}", state.plan.groups[g]),
                            None => name.to_string(),
                        }),
                )
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::super::sheet_zoom::BASE_WIDTH;
    use super::{fit_width, page_label};
    use gpui_kit::px;

    #[test]
    fn pages_fit_a_narrow_pane() {
        // No gap: 8 pt between cards; 400 − 48 − 16 = 336 for three.
        let width = fit_width(px(400.), 0.);
        assert!((f32::from(width) - 336. / 3.).abs() < 0.01);
        // A wide pane fits more than 100%.
        assert!(fit_width(px(1200.), 0.) > BASE_WIDTH);
    }

    #[test]
    fn page_labels_name_their_boosters() {
        assert_eq!(page_label(2, 38, "A4", Some((1, 2)), ""), "Page 2 of 38 · A4 · boosters 2–3");
        assert_eq!(
            page_label(1, 1, "US Letter", Some((0, 0)), " · fronts"),
            "Page 1 of 1 · US Letter · booster 1 · fronts"
        );
        assert_eq!(page_label(3, 4, "A4", None, ""), "Page 3 of 4 · A4");
    }
}
