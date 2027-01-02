//! Cards' scrolling content as a GPUI `list`: the heading as the first
//! item, the filter bar the second, then one item per row of cards
//! ([`FIRST_ROW`] on). Only the
//! items in view (and a screen's worth around them) are laid out and
//! drawn, so a set of hundreds of cards scrolls as quickly as a small one.
//! How many cards fit in a row follows the list's width.

use crate::zoom::pt;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::path::PathBuf;
use std::sync::Arc;

use super::{CARD_WIDTH, CardsView, lint_badge};
use crate::set_overview::OverviewEvent;
use crate::theme;

/// The padding around a card (`p_1`) and the gap between cards (`gap_3`).
const CARD_PADDING: Pixels = px(4.);
const GAP: Pixels = px(12.);
/// The grid's padding left and right (`px_6`).
const SIDE: Pixels = px(24.);
/// How far past the screen the list draws its rows, both ways.
pub(crate) const OVERDRAW: Pixels = px(600.);
/// Rows past those drawn whose cards are made ahead, in the way the grid
/// scrolls ([`crate::card_image::ahead`]).
const AHEAD_ROWS: usize = 3;

/// Makes `list` `len` items long without moving its scroll position. The
/// rows are numbered from the top, so the items at the end are added or
/// taken away, and every row is measured again in place (a row's cards may
/// have changed, or the "no cards" line become cards). Splicing all the
/// rows instead, as this did, put the scroll position back to the first
/// row whenever any card file changed (GPUI moves a scroll position inside
/// a spliced range to its start), which made the overview jump after
/// edits in other tabs.
pub(crate) fn resize_rows(list: &ListState, len: usize) {
    let old = list.item_count();
    if len > old {
        list.splice(old..old, len - old);
    } else if len < old {
        list.splice(len..old, 0);
    }
    if len > 1 {
        list.remeasure_items(1..len);
    }
}

/// The list item of the first row of cards, after the header and the
/// filter row.
pub(super) const FIRST_ROW: usize = 2;

/// How small a card may get so one more fits in a row, and how big it
/// may grow to fill the row, as parts of [`CARD_WIDTH`].
const MIN_SCALE: f32 = 0.85;
const MAX_SCALE: f32 = 1.3;

/// How many cards fit across `width`: as many as fit at [`MIN_SCALE`],
/// so a row doesn't leave most of a card's width empty at its end.
pub(crate) fn columns_for(width: Pixels) -> usize {
    let cell = CARD_WIDTH * MIN_SCALE + CARD_PADDING * 2.;
    let usable = width - SIDE * 2. + GAP;
    ((usable / (cell + GAP)).floor() as usize).max(1)
}

/// A card's width in rows of [`columns_for`] across `width`: the row's
/// width shared out (whole pixels, at most [`MAX_SCALE`]), or less when
/// one card doesn't fit (a narrow pane), down to a thumbnail.
pub(crate) fn card_width_for(width: Pixels) -> Pixels {
    if width <= px(0.) {
        return CARD_WIDTH;
    }
    let columns = columns_for(width) as f32;
    let shared = (width - SIDE * 2. + GAP) / columns - GAP - CARD_PADDING * 2.;
    px(f32::from(shared).floor()).min(CARD_WIDTH * MAX_SCALE).max(px(48.))
}

/// The rows of cards (numbered from the first) past those `list` draws, in
/// the way it scrolled, once its top item changed from the one in `before`
/// (kept there with the way it scrolled), or, still on that row, once it
/// stops after a fling ([`crate::card_image::ahead_again`]): what a grid
/// makes ahead ([`crate::card_image::ahead`]). The `rows` rows of cards are
/// the list's items from `first_row`, of cards `card_width` wide.
pub(crate) fn rows_ahead(
    list: &ListState,
    before: &mut Option<(usize, bool)>,
    (first_row, rows): (usize, usize),
    card_width: Pixels,
    cx: &App,
) -> Option<std::ops::Range<usize>> {
    let top = list.logical_scroll_top().item_ix;
    let down = match *before {
        Some((last, _)) if last != top => top > last,
        Some((_, down)) if crate::card_image::ahead_again(cx) => down,
        Some(_) => return None,
        None => {
            *before = Some((top, true));
            return None;
        }
    };
    *before = Some((top, down));
    let row = crate::card_image::height_for(card_width) + crate::zoom::scaled(CARD_PADDING * 2. + GAP, cx);
    let beyond = |height: Pixels| (height / row).ceil().max(0.) as usize;
    let first = top.saturating_sub(first_row);
    Some(if down {
        let from = first + beyond(list.viewport_bounds().size.height + OVERDRAW);
        from.min(rows)..(from + AHEAD_ROWS).min(rows)
    } else {
        let to = first.saturating_sub(beyond(OVERDRAW));
        to.saturating_sub(AHEAD_ROWS)..to
    })
}

impl CardsView {
    /// The list's items: the header, the filter row, then the rows (or
    /// one for "no cards").
    fn list_len(&self) -> usize {
        FIRST_ROW + self.shown.len().div_ceil(self.columns.max(1)).max(1)
    }

    /// Tells the list how many items there are now; to the filter row
    /// over the cards when the filter changed (the header is a screen
    /// tall), else
    /// keeping the scroll position ([`resize_rows`]).
    pub(super) fn sync_list(&mut self, to_cards: bool) {
        let len = self.list_len();
        if to_cards {
            self.list.reset(len);
            self.list.scroll_to(ListOffset { item_ix: FIRST_ROW - 1, offset_in_item: px(0.) });
        } else {
            resize_rows(&self.list, len);
        }
    }

    /// Changes the cards per row, keeping the first card in view at the
    /// top: a row's index means other cards with another row length.
    pub(super) fn set_columns(&mut self, columns: usize) {
        let top = self.list.logical_scroll_top();
        let old = self.columns.max(1);
        self.columns = columns;
        self.sync_list(false);
        if top.item_ix >= FIRST_ROW && old != columns.max(1) {
            let first_card = (top.item_ix - FIRST_ROW) * old;
            let item_ix = (FIRST_ROW + first_card / columns.max(1)).min(self.list_len().saturating_sub(1));
            self.list.scroll_to(ListOffset { item_ix, offset_in_item: px(0.) });
        }
    }
    /// Once the grid scrolled to another row: makes the cards of the
    /// [`AHEAD_ROWS`] rows past those the list draws, in the way it
    /// scrolled, so they're there when they come into view.
    fn look_ahead(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let columns = self.columns.max(1);
        let rows = (FIRST_ROW, self.shown.len().div_ceil(columns));
        let Some(ahead) = rows_ahead(&self.list, &mut self.ahead_top, rows, self.card_width, cx) else {
            return;
        };
        let cards: Vec<_> = {
            let set_cards = self.set_cards.read(cx);
            ahead
                .flat_map(|row| row * columns..((row + 1) * columns).min(self.shown.len()))
                .filter_map(|ix| set_cards.get(&self.shown[ix]))
                .map(|cached| (cached.card.clone(), self.set.clone(), self.root.to_path_buf()))
                .collect()
        };
        crate::card_image::ahead(cards, self.card_width, window.scale_factor(), cx);
    }

    fn render_item(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        if ix == 0 {
            let width = self.list_width;
            return self
                .render_heading(cx)
                .map(|el| if width > px(0.) { el.w(width) } else { el.w_full() })
                .into_any_element();
        }
        if ix == FIRST_ROW - 1 {
            let width = self.list_width;
            let (shown, total) = self.counts(cx);
            return crate::filter_bar::render("cards-filter", &self.filters, shown, total, cx)
                .map(|el| if width > px(0.) { el.w(width) } else { el.w_full() })
                .into_any_element();
        }
        let columns = self.columns.max(1);
        let start = (ix - FIRST_ROW) * columns;
        let end = (start + columns).min(self.shown.len());
        if start >= end {
            let (loaded, empty) = {
                let set_cards = self.set_cards.read(cx);
                (set_cards.loaded(), set_cards.is_empty())
            };
            let message = if !loaded {
                "Reading cards…".to_string()
            } else if empty {
                format!("No cards yet — {} makes one.", crate::keys::label("secondary-n"))
            } else {
                "No card matches the filter.".to_string()
            };
            return div().px_6().py_4().text_color(colors.text_placeholder).child(message).into_any_element();
        }
        let (set, root) = (self.set.clone(), self.root.clone());
        // The row's cards (shared, not copied), their lint count and worst
        // lint, so drawing them can borrow the window.
        type Row = (usize, PathBuf, Arc<card::Card>, usize, Option<card::lint::Severity>);
        let row: Vec<Row> = {
            let set_cards = self.set_cards.read(cx);
            (start..end)
                .filter_map(|card_ix| {
                    let path = self.shown[card_ix].clone();
                    let cached = set_cards.get(&path)?;
                    let worst = cached.lints.first().map(|lint| lint.severity);
                    Some((card_ix, path, cached.card.clone(), cached.lints.len(), worst))
                })
                .collect()
        };
        let last = end == self.shown.len();
        let card_width = self.card_width;
        let names = crate::card_names::locale(&set);
        let cards: Vec<AnyElement> = row
            .into_iter()
            .map(|(card_ix, path, card, lints, worst)| {
                let slot = format!("cards:{}", path.display());
                let image = crate::card_image::grid_view(&card, &set, &root, card_width, slot, window, cx);
                let flagged = card.is_flagged();
                div()
                    .id(("cards-card", card_ix))
                    .relative()
                    .p_1()
                    .rounded(pt(10.))
                    .hover(|el| el.bg(colors.ghost_element_hover))
                    .cursor_pointer()
                    .on_hover({
                        // Make the card tab's image before the click.
                        let (card, set, root) = (card.clone(), set.clone(), root.clone());
                        move |hovered, window, cx| {
                            if *hovered {
                                let width = crate::zoom::scaled(crate::card_tab::zoom::BASE_WIDTH, cx);
                                crate::card_image::prefetch(&card, &set, &root, width, 0, window.scale_factor(), cx);
                            }
                        }
                    })
                    .on_click({
                        let path = path.clone();
                        cx.listener(move |_, _, _, cx| cx.emit(OverviewEvent::Open(path.clone())))
                    })
                    .child(image)
                    .children(lint_badge(lints, worst, &colors))
                    .children(super::flags::flag_badge(&card, card_ix, &colors))
                    .children(faces_badge(&card, names, card_ix, &colors))
                    .map(|el| self.card_menu(el, path, flagged, cx))
                    .into_any_element()
            })
            .collect();
        let (gap, side) = (crate::zoom::scaled(GAP, cx), crate::zoom::scaled(SIDE, cx));
        div()
            .flex()
            .flex_row()
            .items_start()
            .gap(gap)
            .px(side)
            .pt(if ix == FIRST_ROW { gap } else { px(0.) })
            .pb(if last { side } else { gap })
            .children(cards)
            .into_any_element()
    }
}

impl Render for CardsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        // The width the list had last frame; before the first, a guess.
        let mut width = self.list.viewport_bounds().size.width;
        if width <= px(0.) {
            width = window.viewport_size().width * 0.55;
        }
        // The grid's sizes are at 100%: lay it out in a pane as many
        // times narrower as it is zoomed, then zoom the card.
        let zoom = crate::zoom::get(cx);
        let columns = columns_for(width / zoom);
        self.list_width = self.list.viewport_bounds().size.width;
        // Measured, not a guess: a card shrinks only in a pane known to be narrow.
        let card_width = card_width_for(self.list.viewport_bounds().size.width / zoom) * zoom;
        if card_width != self.card_width {
            self.card_width = card_width;
            self.list.remeasure();
        }
        if columns != self.columns {
            self.set_columns(columns);
        }
        // The heading and the filter row change height as they wrap:
        // measure them again each frame.
        self.list.remeasure_items(0..FIRST_ROW);
        self.look_ahead(window, cx);
        // One page, as the Set overview: the heading and the filter row
        // are the list's first items and scroll away with the cards.
        div()
            .on_children_prepainted(crate::ui::redraw_at_new_width(self.list_width, cx))
            .id("cards-view")
            .size_full()
            .bg(colors.editor_background)
            .child(
                list(self.list.clone(), cx.processor(|this, ix, window, cx| this.render_item(ix, window, cx)))
                    .size_full(),
            )
    }
}

/// "⇋" at the bottom right of a card with a back side (the grid shows
/// its front), the back's name as `names` lists it in its tooltip.
fn faces_badge(
    card: &card::Card,
    names: &card::lang::Locale,
    ix: usize,
    colors: &theme::ThemeColors,
) -> Option<Stateful<Div>> {
    let back = card.face(1).filter(|_| card.sides() > 1).map(|face| names.name(&face).to_string());
    let tip: SharedString = match back {
        Some(name) if !name.is_empty() => format!("Double-faced: the back is {name}").into(),
        _ if card.sides() > 1 => "Double-faced".into(),
        _ => return None,
    };
    Some(
        div()
            .id(("cards-faces", ix))
            .absolute()
            .bottom(pt(-2.))
            .right(pt(-2.))
            .size(pt(20.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(colors.panel_background)
            .border_1()
            .border_color(colors.border)
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(colors.text)
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .child("⇋"),
    )
}

#[cfg(test)]
mod tests {
    use super::{CARD_PADDING, CARD_WIDTH, GAP, SIDE, card_width_for, columns_for, px, resize_rows};
    use gpui_kit::{ListAlignment, ListOffset, ListState};

    #[test]
    fn the_scroll_position_survives_reloads() {
        // The header, the filter row and 19 rows, scrolled into the 11th row.
        let list = ListState::new(21, ListAlignment::Top, px(600.));
        list.scroll_to(ListOffset { item_ix: 12, offset_in_item: px(40.) });
        let top = |list: &ListState| {
            let top = list.logical_scroll_top();
            (top.item_ix, top.offset_in_item)
        };
        let at = (12, px(40.));
        // A card file changed: the same rows, read again.
        resize_rows(&list, 21);
        assert_eq!(top(&list), at);
        // A card made or archived: a row more or less at the end.
        resize_rows(&list, 22);
        assert_eq!(top(&list), at);
        resize_rows(&list, 20);
        assert_eq!(top(&list), at);
        assert_eq!(list.item_count(), 20);
        // What it used to do: splice every row, back to the first.
        list.splice(1..20, 19);
        assert_eq!(list.logical_scroll_top().item_ix, 1);
    }

    #[test]
    fn columns_fit_the_width() {
        // 24 + 157.6 (176 × 0.85, padded) + 24: one card; each more needs 169.6.
        assert_eq!(columns_for(px(100.)), 1);
        assert_eq!(columns_for(px(375.)), 1);
        assert_eq!(columns_for(px(376.)), 2);
        assert_eq!(columns_for(px(1000.)), padded(1000.));
    }

    #[test]
    fn cards_grow_to_fill_the_row_instead_of_leaving_a_gap() {
        // At 100%: the old fixed 176 left up to 195 px empty at a row's end.
        for width in (400..2400).step_by(7) {
            let width = px(width as f32);
            let (columns, card) = (columns_for(width) as f32, card_width_for(width));
            assert!(card >= CARD_WIDTH * 0.85 - px(1.) && card <= CARD_WIDTH * 1.3, "{width:?}: {card:?}");
            let left = width - SIDE * 2. - (card + CARD_PADDING * 2.) * columns - GAP * (columns - 1.);
            // Only a card grown to its most (one or two in a row) leaves a little.
            let most = left < px(columns + 1.) || (card == CARD_WIDTH * 1.3 && left < px(20.));
            assert!(left >= px(0.) && most, "{width:?}: {left:?} left over");
        }
    }

    #[test]
    fn one_card_shrinks_to_a_narrow_pane() {
        assert_eq!(card_width_for(px(232.)), px(176.));
        assert_eq!(card_width_for(px(200.)), px(144.));
        assert_eq!(card_width_for(px(60.)), px(48.));
        assert_eq!(card_width_for(px(0.)), CARD_WIDTH);
        // Alone in a wide-ish pane it grows, but only so far.
        assert_eq!(card_width_for(px(370.)), CARD_WIDTH * 1.3);
    }

    fn padded(width: f32) -> usize {
        ((width - 48. + 12.) / (176. * 0.85 + 8. + 12.)).floor() as usize
    }
}
