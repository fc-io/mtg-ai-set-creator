//! The overview's selection, worked as a deck's (`crate::deck_sections::select`):
//! clicks with Shift and `⌘` (Ctrl), a box dragged from an empty spot,
//! `⌘A`, Escape; and the arrows, which move it, with Shift stretch it.
//!
//! Only the rows in view are drawn, so a box is kept as rows and columns,
//! not places: it takes in the cards of rows it scrolled past as well.
use super::*;
use crate::deck_sections::ghost::{self, Look};
use crate::deck_sections::select::{TICK, scroll_speed};
use std::collections::HashSet;

/// A place among the rows: the list's item, how far down it, and where its
/// cards begin and end there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Spot {
    pub item: usize,
    pub y: Pixels,
    pub cards: (Pixels, Pixels),
}

/// The items of the rows between `a` and `b` whose cards a box from one to
/// the other touches.
pub(super) fn rows_touched(a: Spot, b: Spot) -> std::ops::Range<usize> {
    let (top, bottom) = if (a.item, a.y) <= (b.item, b.y) { (a, b) } else { (b, a) };
    let first = if top.y < top.cards.1 { top.item } else { top.item + 1 };
    let end = if bottom.y > bottom.cards.0 { bottom.item + 1 } else { bottom.item };
    first..end.max(first)
}

/// A press on an empty spot, and the box dragged from it.
struct Boxing {
    start: Spot,
    start_x: Pixels,
    /// The pointer, in the window.
    now: Point<Pixels>,
    base: HashSet<String>,
    adds: bool,
    moved: bool,
}

#[derive(Default)]
pub(super) struct Selection {
    keys: HashSet<String>,
    /// The selected keys, in the overview's order: what a drag carries.
    in_order: Rc<[String]>,
    /// Where a range starts, and the card it goes to: the last one clicked
    /// or moved to.
    anchor: Option<String>,
    lead: Option<String>,
    boxing: Option<Boxing>,
    scrolling: Option<Task<()>>,
    /// Each column's left and right edge in the window, as last drawn.
    pub columns: Rc<std::cell::RefCell<Vec<(Pixels, Pixels)>>>,
}

impl Selection {
    pub fn has(&self, key: &str) -> bool {
        self.keys.contains(key)
    }

    pub fn len(&self) -> usize {
        self.keys.len()
    }

    /// The selected cards' keys, in the overview's order.
    pub fn in_order(&self) -> Rc<[String]> {
        self.in_order.clone()
    }

    fn set(&mut self, keys: HashSet<String>, shown: &[String]) {
        self.keys = keys;
        self.keep(shown);
    }

    /// Only cards `shown` are selected: what the filter hides isn't.
    pub fn keep(&mut self, shown: &[String]) {
        self.in_order = shown.iter().filter(|key| self.keys.contains(*key)).cloned().collect();
        self.keys = self.in_order.iter().cloned().collect();
    }
}

impl FormatCards {
    fn index_of(&self, key: &Option<String>) -> Option<usize> {
        let key = key.as_ref()?;
        self.shown.iter().position(|shown| shown == key)
    }

    fn range_to(&self, ix: usize) -> HashSet<String> {
        let from = self.index_of(&self.selection.anchor).unwrap_or(ix);
        self.shown[from.min(ix)..=from.max(ix)].iter().cloned().collect()
    }

    /// A click on the card `key`.
    pub(crate) fn click(&mut self, key: &str, held: Modifiers, cx: &mut Context<Self>) {
        let Some(ix) = self.shown.iter().position(|shown| shown == key) else { return };
        let mut keys = if held.secondary() { self.selection.keys.clone() } else { HashSet::new() };
        if held.shift && self.index_of(&self.selection.anchor).is_some() {
            keys.extend(self.range_to(ix));
        } else {
            if !keys.remove(key) {
                keys.insert(key.to_owned());
            }
            self.selection.anchor = Some(key.to_owned());
        }
        self.selection.lead = Some(key.to_owned());
        self.selection.set(keys, &self.shown);
        cx.notify();
    }

    /// A right-click on `key`: one that isn't selected is, alone.
    pub(super) fn select_for_menu(&mut self, key: &str, cx: &mut Context<Self>) {
        if !self.selection.has(key) {
            self.click(key, Modifiers::default(), cx);
        }
    }

    pub(super) fn select_all(&mut self, cx: &mut Context<Self>) {
        self.selection.set(self.shown.iter().cloned().collect(), &self.shown);
        cx.notify();
    }

    /// `⌘C`: to paste into a deck, or as a deck list.
    pub(super) fn copy_selected(&mut self, cx: &mut Context<Self>) {
        let cards: Vec<_> =
            self.selection.in_order.iter().map(|key| (Part::Main, card::decks::Slot::Card(key.clone()))).collect();
        if !cards.is_empty() {
            let metas = self.data.looks.iter().map(|(code, (_, meta))| (code.clone(), meta.clone())).collect();
            cx.write_to_clipboard(crate::deck_view::clipboard::item(&cards, &self.data.pool.cards, &metas));
        }
    }

    /// Opens the card `key` in an editor of its set.
    pub(super) fn open_card(&mut self, key: &str, cx: &mut Context<Self>) {
        if let Some(file) = self.card_file(key) {
            cx.emit(OverviewEvent::Open(file));
        }
    }

    pub(super) fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (keys, held) = (&event.keystroke.key, event.keystroke.modifiers);
        // The search box has its own.
        if !self.keys.is_focused(window) || held.secondary() || held.control || held.alt {
            return;
        }
        let across = self.columns.max(1);
        match keys.as_str() {
            "escape" if self.selection.len() > 0 => self.selection.set(HashSet::new(), &[]),
            "enter" => {
                let lead = self.selection.lead.clone().filter(|key| self.selection.has(key));
                let Some(key) = lead.or_else(|| self.selection.in_order.first().cloned()) else { return };
                self.open_card(&key, cx);
            }
            "left" => self.step(|ix, _| ix.saturating_sub(1), held.shift),
            "right" => self.step(|ix, last| (ix + 1).min(last), held.shift),
            "up" => self.step(|ix, _| ix.checked_sub(across).unwrap_or(ix), held.shift),
            "down" => self
                .step(|ix, last| if ix / across == last / across { ix } else { (ix + across).min(last) }, held.shift),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// Moves the selection from the card last selected to the one `to` says
    /// (of its place and the last one's); `stretch`: up to it.
    fn step(&mut self, to: impl Fn(usize, usize) -> usize, stretch: bool) {
        let Some(last) = self.shown.len().checked_sub(1) else { return };
        let ix = self.index_of(&self.selection.lead).map_or(0, |ix| to(ix, last));
        self.selection.lead = Some(self.shown[ix].clone());
        if !stretch || self.selection.anchor.is_none() {
            self.selection.anchor = self.selection.lead.clone();
        }
        let keys = self.range_to(ix);
        self.selection.set(keys, &self.shown);
        self.list.scroll_to_reveal_item(FIRST_ROW + ix / self.columns.max(1));
    }

    /// What a drag of the card `key` shows: it, and the next few.
    pub(super) fn drag_looks(&self, key: &str, keys: &[String]) -> Vec<Look> {
        let others = keys.iter().map(String::as_str).filter(|other| *other != key);
        let look = |key: &str| {
            let (root, meta) = self.data.looks.get(key.split_once(':')?.0).cloned().unwrap_or_default();
            Some((self.data.pool.get(key)?.clone(), meta, root))
        };
        std::iter::once(key).chain(others).take(ghost::STACK).filter_map(look).collect()
    }

    // ---- The box ----

    /// The place at `y` in the window, the nearest row's when no row is there.
    fn spot(&self, y: Pixels, cx: &App) -> Option<Spot> {
        let gap = crate::zoom::scaled(px(12.), cx);
        let last = FIRST_ROW + self.shown.len().div_ceil(self.columns.max(1)).max(1) - 1;
        let first = self.list.logical_scroll_top().item_ix.clamp(FIRST_ROW, last);
        let mut found = None;
        for item in first..=last {
            let Some(bounds) = self.list.bounds_for_item(item) else { break };
            let top = if item == FIRST_ROW { gap } else { px(0.) };
            let y = (y - bounds.top()).clamp(px(0.), bounds.size.height);
            found = Some(Spot { item, y, cards: (top, bounds.size.height - gap) });
            if y < bounds.size.height {
                break;
            }
        }
        found
    }

    /// Whether `at` is among or below the rows, on no card.
    fn is_empty_at(&self, at: Point<Pixels>, cx: &App) -> bool {
        let Some(top) = (match self.list.logical_scroll_top().item_ix {
            ix if ix >= FIRST_ROW => Some(self.list.viewport_bounds().top()),
            _ => self.list.bounds_for_item(FIRST_ROW).map(|b| b.top()),
        }) else {
            return false;
        };
        let Some(spot) = self.spot(at.y, cx).filter(|_| at.y >= top) else { return false };
        let below = self.list.bounds_for_item(spot.item).is_some_and(|b| at.y > b.bottom());
        let columns = self.selection.columns.borrow();
        let column = columns.iter().position(|(left, right)| at.x >= *left && at.x <= *right);
        let card = column.map(|column| (spot.item - FIRST_ROW) * self.columns.max(1) + column);
        let on_row = !below && spot.y >= spot.cards.0 && spot.y <= spot.cards.1;
        !(on_row && card.is_some_and(|ix| ix < self.shown.len()))
    }

    fn press(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        if !self.is_empty_at(event.position, cx) {
            return;
        }
        let Some(start) = self.spot(event.position.y, cx) else { return };
        let adds = event.modifiers.shift || event.modifiers.secondary();
        let base = if adds { self.selection.keys.clone() } else { HashSet::new() };
        let now = event.position;
        self.selection.boxing = Some(Boxing { start, start_x: now.x, now, base, adds, moved: false });
        cx.notify();
    }

    fn pointer_moved(&mut self, to: Point<Pixels>, held: bool, cx: &mut Context<Self>) {
        let Some(boxing) = &mut self.selection.boxing else { return };
        if !held {
            return self.let_go(cx);
        }
        let gone = to - boxing.now;
        boxing.moved |= gone.x.abs().max(gone.y.abs()) > px(4.);
        if !boxing.moved {
            return;
        }
        boxing.now = to;
        self.take_in(cx);
        self.scroll_at_edge(cx);
        cx.notify();
    }

    /// Selects the cards the box touches, with those it adds to.
    fn take_in(&mut self, cx: &App) {
        let Some((start, x, now, base)) =
            self.selection.boxing.as_ref().map(|b| (b.start, b.start_x, b.now, b.base.clone()))
        else {
            return;
        };
        let view = self.list.viewport_bounds();
        let Some(end) = self.spot(now.y.clamp(view.top(), view.bottom()), cx) else { return };
        let (left, right) = (x.min(now.x), x.max(now.x));
        let across = self.columns.max(1);
        let mut keys = base;
        for (column, (a, b)) in self.selection.columns.borrow().iter().enumerate() {
            if *a > right || *b < left {
                continue;
            }
            let cards = rows_touched(start, end).map(|item| (item.max(FIRST_ROW) - FIRST_ROW) * across + column);
            keys.extend(cards.filter_map(|ix| self.shown.get(ix).cloned()));
        }
        if keys != self.selection.keys {
            self.selection.set(keys, &self.shown);
        }
    }

    fn box_speed(&self, cx: &App) -> f32 {
        let Some(boxing) = self.selection.boxing.as_ref().filter(|boxing| boxing.moved) else { return 0. };
        let view = self.list.viewport_bounds();
        scroll_speed(f32::from(boxing.now.y), (f32::from(view.top()), f32::from(view.bottom())), crate::zoom::get(cx))
    }

    /// Scrolls on while the box's pointer is near an edge, moving or not.
    fn scroll_at_edge(&mut self, cx: &mut Context<Self>) {
        if self.box_speed(cx) == 0. {
            self.selection.scrolling = None;
        } else if self.selection.scrolling.is_none() {
            self.selection.scrolling = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(TICK).await;
                    let Ok(true) = this.update(cx, |this, cx| {
                        let by = this.box_speed(cx);
                        if by != 0. {
                            // As the rows were drawn since the last scroll.
                            this.take_in(cx);
                            this.list.scroll_by(px(by));
                            cx.notify();
                        }
                        by != 0.
                    }) else {
                        break;
                    };
                }
            }));
        }
    }

    fn let_go(&mut self, cx: &mut Context<Self>) {
        self.selection.scrolling = None;
        if let Some(boxing) = self.selection.boxing.take() {
            if !boxing.moved && !boxing.adds {
                self.selection.set(HashSet::new(), &[]);
            }
            cx.notify();
        }
    }

    /// The box in the window; its start may be out of view.
    fn box_drawn(&self) -> Option<Bounds<Pixels>> {
        let boxing = self.selection.boxing.as_ref().filter(|boxing| boxing.moved)?;
        let view = self.list.viewport_bounds();
        let start = match self.list.bounds_for_item(boxing.start.item) {
            Some(bounds) => bounds.top() + boxing.start.y,
            None if boxing.start.item < self.list.logical_scroll_top().item_ix => view.top() - px(10.),
            None => view.bottom() + px(10.),
        };
        let (a, b) = (point(boxing.start_x, start), boxing.now);
        let (low, high) = (point(a.x.min(b.x), a.y.min(b.y)), point(a.x.max(b.x), a.y.max(b.y)));
        Some(Bounds::from_corners(low, high))
    }

    /// `el`, the overview, taking presses on its empty spots.
    pub(super) fn boxed(&self, el: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        let this = cx.entity().downgrade();
        let accent = theme::colors(cx).text_accent;
        let follow = canvas(
            |_, _, _| (),
            move |_, _, window, cx| {
                let Some(view) = this.upgrade() else { return };
                if let Some(bounds) = view.read(cx).box_drawn() {
                    let look = quad(bounds, px(2.), accent.opacity(0.2), px(1.), accent, BorderStyle::Solid);
                    window.paint_quad(look);
                }
                let moving = this.clone();
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        let held = e.pressed_button == Some(MouseButton::Left);
                        moving.update(cx, |this, cx| this.pointer_moved(e.position, held, cx)).ok();
                    }
                });
                let this = this.clone();
                window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture && e.button == MouseButton::Left {
                        this.update(cx, |this, cx| this.let_go(cx)).ok();
                    }
                });
            },
        );
        el.on_mouse_down(MouseButton::Left, cx.listener(|this, e: &MouseDownEvent, _, cx| this.press(e, cx)))
            .child(follow.absolute().size_0())
    }
}

#[cfg(test)]
mod tests {
    use super::{Spot, rows_touched};
    use gpui_kit::px;

    #[test]
    fn a_box_takes_the_rows_whose_cards_it_touches() {
        let at = |item: usize, y: f32| Spot { item, y: px(y), cards: (px(0.), px(100.)) };
        assert_eq!(rows_touched(at(2, 50.), at(2, 60.)), 2..3);
        assert_eq!(rows_touched(at(2, 50.), at(5, 60.)), 2..6);
        assert_eq!(rows_touched(at(5, 60.), at(2, 50.)), 2..6, "either way");
        // From the gap under a row, up to the top of another.
        assert_eq!(rows_touched(at(2, 105.), at(5, 0.)), 3..5);
        assert_eq!(rows_touched(at(2, 103.), at(2, 110.)), 3..3, "none");
    }
}
