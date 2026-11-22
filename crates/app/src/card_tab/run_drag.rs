//! Dragging a copy to move it, in the print run and booster tabs' List
//! ([`super::run_list`]) and Preview ([`super::run_preview`]): a card
//! dropped on another goes before it (its left half) or after it (its
//! right half), between boosters too; dropped on a booster's heading
//! (the List's row heading, the Preview's "Booster 3" label) it goes to
//! that booster's end, before its extras. A bar shows where it would go,
//! a small card and its name follow the pointer, and the view scrolls
//! when the pointer nears its edge. Every move is a hand edit of the
//! generated print ([`CardTab::move_copy`], [`CardTab::move_copy_to_end`]),
//! so History keeps the version before it.
//!
//! Positions and bounds are window pixels, as GPUI gives them after the
//! zoom, so the halves and edges hold at every zoom.

use std::path::PathBuf;
use std::time::Duration;

use card::{Card, SetMeta};
use gpui_kit::*;

use super::CardTab;
use crate::theme;

/// How near an edge of the view (window pixels) the pointer scrolls it.
pub const EDGE: Pixels = px(48.);
/// The most a view scrolls a frame, with the pointer at its very edge.
pub const MAX_SPEED: Pixels = px(24.);
/// The ghost card's width at 100%.
const GHOST_WIDTH: Pixels = px(56.);

/// Where a dragged copy would land.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropAt {
    /// Just before this copy (an index into the plan's copies).
    Before(usize),
    /// Just after this copy.
    After(usize),
    /// At the end of this group, before its extras.
    End(usize),
}

impl DropAt {
    /// The drop on a card: before or after copy `copy` by the half of
    /// `bounds` that `position` is in.
    pub fn on_card(copy: usize, bounds: Bounds<Pixels>, position: Point<Pixels>) -> DropAt {
        if position.x > bounds.center().x { DropAt::After(copy) } else { DropAt::Before(copy) }
    }
}

/// What drops count most where they overlap: a booster's label over the
/// card it sits on, a card over the row around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank {
    Row,
    Card,
    Heading,
}

/// A place a copy could be dropped, as last seen under the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub at: DropAt,
    pub bounds: Bounds<Pixels>,
    pub rank: Rank,
}

/// The target after the pointer moved to `position` over `candidate`
/// (whose bounds hold `position`): it wins unless `current` still holds
/// the pointer and ranks higher. The views offer each target under the
/// pointer in no set order, so this mustn't depend on it.
pub fn offer(current: Option<Target>, candidate: Target, position: Point<Pixels>) -> Target {
    match current {
        Some(current) if current.bounds.contains(&position) && current.rank > candidate.rank => current,
        _ => candidate,
    }
}

/// How fast a view of `bounds` scrolls with the pointer at `position`
/// (window pixels a frame, positive down and right): faster nearer an
/// edge, nothing outside [`EDGE`] of it.
pub fn edge_speed(bounds: Bounds<Pixels>, position: Point<Pixels>) -> Point<Pixels> {
    let axis = |at: Pixels, start: Pixels, end: Pixels| {
        let edge = EDGE.min((end - start) / 4.);
        if edge <= px(0.) || at < start || at > end {
            px(0.)
        } else if at < start + edge {
            -MAX_SPEED * ((start + edge - at) / edge)
        } else if at > end - edge {
            MAX_SPEED * ((at - (end - edge)) / edge)
        } else {
            px(0.)
        }
    };
    point(axis(position.x, bounds.left(), bounds.right()), axis(position.y, bounds.top(), bounds.bottom()))
}

/// `offset` scrolled by `speed`, kept within the content (GPUI's offsets
/// run from 0 to `-max` as a view scrolls down).
pub fn scrolled(offset: Point<Pixels>, max: Point<Pixels>, speed: Point<Pixels>) -> Point<Pixels> {
    point((offset.x - speed.x).clamp(-max.x, px(0.)), (offset.y - speed.y).clamp(-max.y, px(0.)))
}

/// What a drag remembers between frames.
#[derive(Default)]
pub(super) struct DragState {
    /// Where the dragged copy would land.
    pub target: Option<Target>,
    /// The copy being dragged, dimmed.
    pub dragging: Option<usize>,
    /// How fast the view under the pointer scrolls, and whether a timer
    /// is scrolling it.
    speed: Point<Pixels>,
    scrolling: bool,
    /// The List's and the Preview's scroll positions.
    pub list_scroll: ScrollHandle,
    pub preview_scroll: ScrollHandle,
}

impl DragState {
    /// Where a drop would land now, while a drag is on.
    pub fn drop_at(&self, cx: &App) -> Option<DropAt> {
        if cx.has_active_drag() { self.target.map(|t| t.at) } else { None }
    }
}

/// A copy being dragged, from the tab `tab`.
#[derive(Clone)]
pub(super) struct DraggedCopy {
    pub copy: usize,
    tab: WeakEntity<CardTab>,
}

/// What follows the pointer: a small card and its name, drawn at the
/// pointer wherever on the card the drag began.
pub(super) struct Ghost {
    label: SharedString,
    card: Option<(Card, SetMeta, PathBuf, Option<String>)>,
    /// Where the pointer was on the card, which GPUI keeps the ghost at.
    offset: Point<Pixels>,
}

impl DraggedCopy {
    pub fn new(copy: usize, cx: &Context<CardTab>) -> DraggedCopy {
        DraggedCopy { copy, tab: cx.entity().downgrade() }
    }

    /// The ghost, for GPUI's `on_drag`.
    pub fn ghost(&self, offset: Point<Pixels>, cx: &mut App) -> Entity<Ghost> {
        let mut ghost = Ghost { label: SharedString::default(), card: None, offset };
        if let Some(tab) = self.tab.upgrade() {
            let tab = tab.read(cx);
            if let Some(state) = &tab.run
                && let Some(c) = state.plan.copies.get(self.copy)
            {
                let plan_card = &state.plan.cards[c.card];
                let project = tab.project.read(cx);
                ghost.label = match state.plan.groups.get(c.group) {
                    Some(group) if state.plan.boosters => format!("{} · {group}", plan_card.card.name),
                    _ => plan_card.card.name.clone(),
                }
                .into();
                let art = c.arts.first().cloned().flatten();
                ghost.card = Some((plan_card.card.clone(), project.set.clone(), project.root.clone(), art));
            }
        }
        cx.new(|_| ghost)
    }
}

impl Render for Ghost {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let zoom = crate::zoom::get(cx);
        let width = GHOST_WIDTH * zoom;
        let image = self.card.as_ref().map(|(card, set, root, art)| {
            crate::card_image::view_side_with_art(card, set, root, width, art.clone(), 0, "run-drag-ghost", window, cx)
        });
        // Drawn from the window's corner less the grab offset: pad by it
        // so the card sits just below and right of the pointer.
        div().pl(self.offset.x + px(8.)).pt(self.offset.y + px(8.)).child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.) * zoom)
                .p(px(4.) * zoom)
                .rounded(px(6.) * zoom)
                .bg(colors.panel_background.opacity(0.95))
                .border_1()
                .border_color(colors.border_focused)
                .shadow_md()
                .opacity(0.92)
                .children(image)
                .child(
                    div()
                        .pr(px(4.) * zoom)
                        .text_size(theme::TEXT_UI_SIZE * zoom)
                        .text_color(colors.text)
                        .whitespace_nowrap()
                        .child(self.label.clone()),
                ),
        )
    }
}

impl CardTab {
    /// The pointer moved over a drop target `at` with `bounds`, during a
    /// drag: it's the target if it holds the pointer and outranks what
    /// else does.
    pub(super) fn drag_over(
        &mut self,
        event: &DragMoveEvent<DraggedCopy>,
        at: impl FnOnce(Bounds<Pixels>, Point<Pixels>) -> DropAt,
        rank: Rank,
        cx: &mut Context<Self>,
    ) {
        let position = event.event.position;
        if !event.bounds.contains(&position) {
            return;
        }
        let dragging = Some(event.drag(cx).copy);
        if self.drag.dragging != dragging {
            self.drag.dragging = dragging;
            self.drag.target = None;
        }
        let target = Some(offer(
            self.drag.target,
            Target { at: at(event.bounds, position), bounds: event.bounds, rank },
            position,
        ));
        if self.drag.target != target {
            self.drag.target = target;
            cx.notify();
        }
    }

    /// The pointer moved during a drag, over the scrolling view `handle`
    /// (with `event.bounds` its visible part): forgets a target it left,
    /// and scrolls when it nears an edge.
    pub(super) fn drag_in_view(
        &mut self,
        event: &DragMoveEvent<DraggedCopy>,
        handle: ScrollHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let position = event.event.position;
        if self.drag.target.is_some_and(|t| !t.bounds.contains(&position)) {
            self.drag.target = None;
            cx.notify();
        }
        self.drag.speed = edge_speed(event.bounds, position);
        if self.drag.speed == Point::default() || self.drag.scrolling {
            return;
        }
        self.drag.scrolling = true;
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(16)).await;
                let more = this
                    .update(cx, |this, cx| {
                        let speed = this.drag.speed;
                        if !cx.has_active_drag() || speed == Point::default() {
                            this.drag.scrolling = false;
                            return false;
                        }
                        let offset = handle.offset();
                        let next = scrolled(offset, handle.max_offset(), speed);
                        if next != offset {
                            handle.set_offset(next);
                            // The cards moved under the pointer: the next
                            // move finds what it's over now.
                            this.drag.target = None;
                            cx.notify();
                        }
                        true
                    })
                    .unwrap_or(false);
                if !more {
                    break;
                }
            }
        })
        .detach();
    }

    /// A copy was dropped: moves it where the target says.
    pub(super) fn drop_copy(&mut self, dragged: &DraggedCopy, window: &mut Window, cx: &mut Context<Self>) {
        let target = self.drag.target.take().map(|t| t.at);
        self.drag.dragging = None;
        self.drag.speed = Point::default();
        match target {
            Some(DropAt::Before(to)) => self.move_copy(dragged.copy, to, false, window, cx),
            Some(DropAt::After(to)) => self.move_copy(dragged.copy, to, true, window, cx),
            Some(DropAt::End(group)) => self.move_copy_to_end(dragged.copy, group, window, cx),
            None => {}
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{DropAt, EDGE, MAX_SPEED, Rank, Target, edge_speed, offer, scrolled};
    use gpui_kit::{Bounds, Pixels, Point, point, px, size};

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
    }

    #[test]
    fn a_drop_on_a_card_goes_by_its_half_at_any_zoom() {
        for zoom in [0.5, 1., 1.5, 3.] {
            // A 52 pt thumbnail at (100, 40), as GPUI lays it out zoomed.
            let card = rect(100. * zoom, 40. * zoom, 52. * zoom, 73. * zoom);
            let at = |x: f32| DropAt::on_card(7, card, point(px(x * zoom), px(60. * zoom)));
            assert_eq!(at(101.), DropAt::Before(7), "{zoom}");
            assert_eq!(at(125.), DropAt::Before(7), "{zoom}");
            assert_eq!(at(127.), DropAt::After(7), "{zoom}");
            assert_eq!(at(151.), DropAt::After(7), "{zoom}");
        }
    }

    #[test]
    fn headings_outrank_cards_and_cards_rows() {
        let row = Target { at: DropAt::End(1), bounds: rect(0., 0., 500., 100.), rank: Rank::Row };
        let card = Target { at: DropAt::Before(3), bounds: rect(10., 10., 50., 70.), rank: Rank::Card };
        let label = Target { at: DropAt::End(0), bounds: rect(12., 2., 40., 16.), rank: Rank::Heading };
        let p = point(px(20.), px(12.));
        // Offered in either order, the label wins where all three hold.
        assert_eq!(offer(Some(offer(Some(row), card, p)), label, p), label);
        assert_eq!(offer(Some(offer(Some(label), card, p)), row, p), label);
        // Off the label, on the card: the card, even if the row comes last.
        let p = point(px(20.), px(40.));
        assert_eq!(offer(Some(offer(Some(label), card, p)), row, p), card);
        // Off the card: the row.
        let p = point(px(200.), px(40.));
        assert_eq!(offer(Some(card), row, p), row);
    }

    #[test]
    fn the_view_scrolls_near_its_edges() {
        let view = rect(0., 100., 800., 600.);
        assert_eq!(edge_speed(view, point(px(400.), px(400.))), Point::default());
        let top = edge_speed(view, point(px(400.), px(100.)));
        assert_eq!(top, point(px(0.), -MAX_SPEED));
        let near_bottom = edge_speed(view, point(px(400.), px(700.) - EDGE / 2.));
        assert_eq!(near_bottom.y, MAX_SPEED / 2.);
        assert!(edge_speed(view, point(px(790.), px(400.))).x > px(0.));
        // Outside the view: nothing.
        assert_eq!(edge_speed(view, point(px(400.), px(50.))), Point::default());
        // Scrolling stays within the content.
        let max = point(px(0.), px(1000.));
        assert_eq!(scrolled(point(px(0.), px(-10.)), max, point(px(0.), px(-24.))), point(px(0.), px(0.)));
        assert_eq!(scrolled(point(px(0.), px(-990.)), max, point(px(0.), px(24.))), point(px(0.), px(-1000.)));
        assert_eq!(scrolled(point(px(0.), px(-500.)), max, point(px(0.), px(24.))), point(px(0.), px(-524.)));
    }
}
