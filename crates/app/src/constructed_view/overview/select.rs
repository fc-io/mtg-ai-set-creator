//! The overview's selection, worked as a deck's (`crate::deck_sections::select`):
//! clicks with Shift and `⌘` (Ctrl), a box dragged from an empty spot,
//! `⌘A`, Escape; and the arrows, which move it, with Shift stretch it.
//!
//! Only the rows in view are drawn, so a box is kept as rows and columns,
//! not places: it takes in the cards of rows it scrolled past as well.
//!
//! A pool may have a hundred thousand cards: a click, an arrow or a box
//! moved over another card works on the cards selected and the places it
//! names (`Shown::place`), never on every card shown.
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
    /// The places the box took in when last moved; none before.
    covered: Option<Vec<usize>>,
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

    fn set(&mut self, keys: HashSet<String>, shown: &Shown) {
        self.keys = keys;
        self.keep(shown);
    }

    fn clear(&mut self) {
        self.keys.clear();
        self.in_order = Rc::default();
    }

    /// Every card shown.
    fn all(&mut self, shown: &Shown) {
        self.in_order = shown.keys().map(str::to_owned).collect();
        self.keys = self.in_order.iter().cloned().collect();
    }

    /// Only cards `shown` are selected: what the filter hides isn't.
    pub fn keep(&mut self, shown: &Shown) {
        let mut placed: Vec<(usize, &String)> =
            self.keys.iter().filter_map(|key| Some((shown.place(key)?, key))).collect();
        placed.sort_unstable();
        let in_order: Rc<[String]> = placed.into_iter().map(|(_, key)| key.clone()).collect();
        if in_order.len() != self.keys.len() {
            self.keys = in_order.iter().cloned().collect();
        }
        self.in_order = in_order;
    }
}

impl FormatCards {
    fn index_of(&self, key: &Option<String>) -> Option<usize> {
        self.shown.place(key.as_ref()?)
    }

    fn range_to(&self, ix: usize) -> HashSet<String> {
        let from = self.index_of(&self.selection.anchor).unwrap_or(ix);
        (from.min(ix)..=from.max(ix)).map(|place| self.shown.key(place).to_owned()).collect()
    }

    /// A click on the card `key`.
    pub(crate) fn click(&mut self, key: &str, held: Modifiers, cx: &mut Context<Self>) {
        let Some(ix) = self.shown.place(key) else { return };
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
        self.selection.all(&self.shown);
        cx.notify();
    }

    /// `⌘C`: to paste into a deck, or as a deck list.
    pub(super) fn copy_selected(&mut self, cx: &mut Context<Self>) {
        let cards: Vec<_> =
            self.selection.in_order.iter().map(|key| (Part::Main, card::decks::Slot::Card(key.clone()))).collect();
        if !cards.is_empty() {
            // The sets of the cards copied, not every set of the format.
            let codes: std::collections::BTreeSet<&str> =
                self.selection.in_order.iter().filter_map(|key| Some(key.split_once(':')?.0)).collect();
            let metas =
                codes.into_iter().filter_map(|code| Some((code.to_owned(), (*self.data.looks.get(code)?.1).clone())));
            let metas = metas.collect();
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
            "escape" if self.selection.len() > 0 => self.selection.clear(),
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
        self.selection.lead = Some(self.shown.key(ix).to_owned());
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
            Some((self.data.pool.get(key)?.clone(), (*meta).clone(), root))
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
        let covered = None;
        self.selection.boxing = Some(Boxing { start, start_x: now.x, now, base, covered, adds, moved: false });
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

    /// Selects the cards the box touches, with those it adds to; nothing
    /// to do while it touches the same ones.
    fn take_in(&mut self, cx: &App) {
        let Some((start, x, now)) = self.selection.boxing.as_ref().map(|b| (b.start, b.start_x, b.now)) else {
            return;
        };
        let view = self.list.viewport_bounds();
        let Some(end) = self.spot(now.y.clamp(view.top(), view.bottom()), cx) else { return };
        let (left, right) = (x.min(now.x), x.max(now.x));
        let across = self.columns.max(1);
        let mut covered = Vec::new();
        for (column, (a, b)) in self.selection.columns.borrow().iter().enumerate() {
            if *a > right || *b < left {
                continue;
            }
            let cards = rows_touched(start, end).map(|item| (item.max(FIRST_ROW) - FIRST_ROW) * across + column);
            covered.extend(cards.filter(|&ix| ix < self.shown.len()));
        }
        let Some(boxing) = self.selection.boxing.as_mut().filter(|b| b.covered.as_ref() != Some(&covered)) else {
            return;
        };
        let mut keys = boxing.base.clone();
        keys.extend(covered.iter().map(|&ix| self.shown.key(ix).to_owned()));
        boxing.covered = Some(covered);
        self.selection.set(keys, &self.shown);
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
                self.selection.clear();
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
    use super::{Selection, Shown, Spot, rows_touched};
    use gpui_kit::px;
    use std::collections::HashSet;
    use std::rc::Rc;

    /// How long the selection's steps take among a Legacy-sized
    /// collection's cards (the shared fixture's, 98,400), as they were and
    /// as they are: `cargo test --release -p app --bin mtg-ai-set-creator
    /// time_selecting -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn time_selecting_among_a_big_pool() {
        use card::filter_index::FilterIndex;
        use std::sync::Arc;
        let spec = card::fixtures::Spec::legacy();
        let codes: Vec<String> = (0..spec.sets).map(|set| spec.code(set)).collect();
        let cards = (0..spec.sets).flat_map(|set| (0..spec.cards).map(move |n| (set, n)));
        let cards = cards.map(|(set, n)| (format!("{}:c{n}", spec.code(set)), spec.card(set, n))).collect();
        let index = Arc::new(FilterIndex::new(Arc::new(card::play::Pool::of(cards)), &codes, &codes));
        let rows = index.filter(&Default::default(), &|_| true, None, &|| false).unwrap();
        let shown = Shown::new(index, rows);
        // What the overview kept before: every key, as a Vec.
        let keys: Vec<String> = shown.keys().map(str::to_owned).collect();
        let time = |what: &str, mut step: Box<dyn FnMut() -> usize + '_>| {
            let runs = 20;
            let started = std::time::Instant::now();
            let mut n = 0;
            for _ in 0..runs {
                n = step();
            }
            println!("{what}: {:.3} ms ({n})", started.elapsed().as_secs_f64() * 1000. / f64::from(runs));
        };
        let middle = keys[keys.len() / 2].clone();
        let old_keep = |selected: &HashSet<String>| -> Rc<[String]> {
            keys.iter().filter(|key| selected.contains(*key)).cloned().collect()
        };
        time(
            "before, a click",
            Box::new(|| {
                let at = keys.iter().position(|key| *key == middle).unwrap();
                old_keep(&HashSet::from([keys[at].clone()])).len()
            }),
        );
        time(
            "after, a click",
            Box::new(|| {
                let mut selection = Selection::default();
                let at = shown.place(&middle).unwrap();
                selection.set(HashSet::from([shown.key(at).to_owned()]), &shown);
                selection.len()
            }),
        );
        time(
            "before, an arrow with 20 selected (Shift)",
            Box::new(|| {
                let lead = keys.iter().position(|key| *key == middle).unwrap();
                old_keep(&keys[lead - 20..=lead].iter().cloned().collect()).len()
            }),
        );
        time(
            "after, an arrow with 20 selected (Shift)",
            Box::new(|| {
                let mut selection = Selection::default();
                let lead = shown.place(&middle).unwrap();
                selection.set((lead - 20..=lead).map(|place| shown.key(place).to_owned()).collect(), &shown);
                selection.len()
            }),
        );
        let base: HashSet<String> = keys.iter().take(200).cloned().collect();
        let covered: Vec<usize> = (0..30).map(|n| keys.len() / 2 + n).collect();
        time(
            "before, a box moved, adding to 200 selected",
            Box::new(|| {
                let mut selected = base.clone();
                selected.extend(covered.iter().map(|&ix| keys[ix].clone()));
                old_keep(&selected).len()
            }),
        );
        time(
            "after, a box moved over the same cards",
            Box::new(|| {
                let last = Some(covered.clone());
                usize::from(last.as_ref() != Some(&covered))
            }),
        );
        time(
            "after, a box moved onto another card, adding to 200 selected",
            Box::new(|| {
                let mut selection = Selection::default();
                let mut selected = base.clone();
                selected.extend(covered.iter().map(|&ix| shown.key(ix).to_owned()));
                selection.set(selected, &shown);
                selection.len()
            }),
        );
        time("before, ⌘A", Box::new(|| old_keep(&keys.iter().cloned().collect()).len()));
        time(
            "after, ⌘A",
            Box::new(|| {
                let mut selection = Selection::default();
                selection.all(&shown);
                selection.len()
            }),
        );
    }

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
