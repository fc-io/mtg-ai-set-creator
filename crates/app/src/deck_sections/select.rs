//! Cards selected in a builder's sections, several at once and across
//! sections ([`Selecting`]): a click selects a copy, `⌘`-click (Ctrl) adds
//! or takes one, `⇧`-click the copies from the last one clicked, in reading
//! order; a drag from an empty spot selects what its box touches, scrolling
//! near the edges; a click on an empty spot, or Escape, selects none.
//!
//! Which copies are selected follows what is done to them: moved together
//! they stay selected; any other change of the cards ends the selection.
use super::under::{self, Under};
use super::{OneCopy, Sections, done};
use crate::{theme, zoom::pt};
use gpui_kit::*;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::rc::Rc;
use std::time::Duration;

/// How far the pointer goes before a press on an empty spot is a box.
const SLACK: f32 = 4.;
/// How near the top or bottom edge a box scrolls, in points at 100%, and
/// how far each time at most.
const EDGE: f32 = 40.;
const SCROLL: f32 = 24.;
/// Between two scrolls of a box held near an edge.
pub(crate) const TICK: Duration = Duration::from_millis(16);

/// How far a pointer at `y` near the edge of `top` to `bottom` scrolls each
/// [`TICK`] (up: negative): faster the nearer, and past, the edge.
pub(crate) fn scroll_speed(y: f32, (top, bottom): (f32, f32), zoom: f32) -> f32 {
    let edge = EDGE * zoom;
    let into = |depth: f32| (depth / edge).clamp(0., 1.) * SCROLL * zoom;
    if y < top + edge { -into(top + edge - y) } else { into(y - (bottom - edge)) }
}

/// Where the sections and their cards were last drawn, from the top left
/// of what scrolls. One for each time the view is drawn: a deck may show
/// in two panes.
pub(crate) struct Drawn<P, S> {
    /// What shows of each in its section's frame, and how wide it is; a
    /// later one lies over an earlier.
    tiles: Vec<(Bounds<Pixels>, f32, OneCopy<P, S>)>,
    /// Cards outside the sections ([`super::under::loose`]).
    pub(super) loose: Vec<(Bounds<Pixels>, S, usize)>,
    /// The − and + of the card under the pointer.
    pub(super) steps: Option<(Hitbox, OneCopy<P, S>)>,
    sections: Vec<(P, Bounds<Pixels>)>,
    headers: Vec<Bounds<Pixels>>,
}

impl<P, S> Default for Drawn<P, S> {
    fn default() -> Self {
        Self { tiles: Vec::new(), loose: Vec::new(), steps: None, sections: Vec::new(), headers: Vec::new() }
    }
}

impl<P: Copy + PartialEq, S: Clone + PartialEq> Drawn<P, S> {
    /// The card at `at`, if the pointer is on what scrolls (`within`) or
    /// on the − and + of one, which `on` says of a hitbox.
    pub(super) fn under(&self, at: Point<Pixels>, within: bool, on: impl Fn(&Hitbox) -> bool) -> Option<Under<P, S>> {
        let tile = |(_, width, (part, slot, nth)): &(Bounds<Pixels>, f32, OneCopy<P, S>)| Under {
            part: Some(*part),
            slot: slot.clone(),
            nth: *nth,
            width: *width,
        };
        if let Some((_, copy)) = self.steps.as_ref().filter(|(hitbox, _)| on(hitbox)) {
            return self.tiles.iter().find(|(.., other)| other == copy).map(tile);
        }
        if !within {
            return None;
        }
        let loose = self.loose.iter().rev().find(|(bounds, ..)| bounds.contains(&at));
        let loose = loose.map(|(bounds, slot, nth)| Under {
            part: None,
            slot: slot.clone(),
            nth: *nth,
            width: f32::from(bounds.size.width),
        });
        loose.or_else(|| self.tiles.iter().rev().find(|(bounds, ..)| bounds.contains(&at)).map(tile))
    }
}

impl<P, S> Drawn<P, S> {
    /// Whether nothing lies at `at`, a place among or below the sections.
    fn is_empty_at(&self, at: Point<Pixels>) -> bool {
        self.sections.iter().any(|(_, b)| at.y >= b.top())
            && !self.tiles.iter().map(|(b, ..)| b).chain(&self.headers).any(|b| b.contains(&at))
    }

    /// Whether `at` is in the pane this was drawn in.
    fn is_beside(&self, at: Point<Pixels>) -> bool {
        self.sections.iter().any(|(_, b)| at.x >= b.left() - px(40.) && at.x <= b.right() + px(40.))
    }
}

type Seen<P, S> = Rc<RefCell<Drawn<P, S>>>;

/// A press on an empty spot, and the box dragged from it.
struct Boxing<P, S> {
    /// Where it began, as [`Drawn`] has places.
    start: Point<Pixels>,
    /// The pointer, in the window.
    now: Point<Pixels>,
    /// What was selected and stays (Shift or `⌘` held).
    base: HashSet<OneCopy<P, S>>,
    adds: bool,
    /// The pointer went far enough for a box.
    moved: bool,
    seen: Seen<P, S>,
}

/// A builder's selection.
pub(crate) struct Selecting<P, S> {
    copies: HashSet<OneCopy<P, S>>,
    /// Where a `⇧`-click's range starts.
    anchor: Option<OneCopy<P, S>>,
    /// The section in focus: the last one clicked.
    pub(crate) focus: Option<P>,
    boxing: Option<Boxing<P, S>>,
    scrolling: Option<Task<()>>,
    seen: Seen<P, S>,
}

impl<P, S> Default for Selecting<P, S> {
    fn default() -> Self {
        Self {
            copies: HashSet::new(),
            anchor: None,
            focus: None,
            boxing: None,
            scrolling: None,
            seen: Default::default(),
        }
    }
}

impl<P: Copy + Eq + Hash, S: Clone + Eq + Hash> Selecting<P, S> {
    pub fn len(&self) -> usize {
        self.copies.len()
    }

    pub fn is_empty(&self) -> bool {
        self.copies.is_empty()
    }

    pub fn has(&self, part: P, slot: &S, nth: usize) -> bool {
        !self.copies.is_empty() && self.copies.contains(&(part, slot.clone(), nth))
    }

    /// Where what is drawn now is noted.
    pub(super) fn seen(&self) -> Seen<P, S> {
        self.seen.clone()
    }

    /// Selects none.
    pub fn clear(&mut self) {
        self.copies.clear();
        self.anchor = None;
        self.boxing = None;
        self.scrolling = None;
    }

    /// Selects `copies` and no others.
    pub fn set(&mut self, copies: Vec<OneCopy<P, S>>) {
        self.clear();
        self.anchor = copies.first().cloned();
        self.focus = copies.first().map(|copy| copy.0).or(self.focus);
        self.copies = copies.into_iter().collect();
    }

    /// Copy `nth` of `slot` in `part` went, or (`more`) one came under it:
    /// the others are told apart by their number, so theirs follow.
    /// Copies of `part` that count as others now ([`card::decks::Moved`]).
    pub fn recounted(&mut self, part: P, moved: &[(S, usize, usize)]) {
        let now: HashMap<(&S, usize), usize> = moved.iter().map(|(slot, was, is)| ((slot, *was), *is)).collect();
        let copy = |(own, slot, nth): OneCopy<P, S>| {
            let is = now.get(&(&slot, nth)).copied().filter(|_| own == part).unwrap_or(nth);
            (own, slot, is)
        };
        self.copies = std::mem::take(&mut self.copies).into_iter().map(copy).collect();
        self.anchor = self.anchor.take().map(copy);
    }

    pub fn stepped(&mut self, part: P, slot: &S, nth: usize, more: bool) {
        let follow = |(p, s, n): OneCopy<P, S>| match (p == part && s == *slot, more) {
            (true, false) if n == nth => None,
            (true, false) if n > nth => Some((p, s, n - 1)),
            (true, true) if n > nth => Some((p, s, n + 1)),
            _ => Some((p, s, n)),
        };
        self.copies = std::mem::take(&mut self.copies).into_iter().filter_map(follow).collect();
        self.anchor = self.anchor.take().and_then(follow);
    }

    /// Drops the box being dragged; whether there was one.
    pub(super) fn stop_boxing(&mut self) -> bool {
        self.scrolling = None;
        self.boxing.take().is_some_and(|boxing| boxing.moved)
    }

    /// Whether a box is being dragged: the cards under the pointer then
    /// don't show as pointed at.
    pub fn is_boxing(&self) -> bool {
        self.boxing.as_ref().is_some_and(|boxing| boxing.moved)
    }
}

/// The view is about to be drawn (in a pane of its own): what is drawn
/// is noted anew.
pub(crate) fn new_pass<V: Sections>(v: &mut V) {
    v.selecting_mut().seen = Default::default();
}

/// The selected copies, in reading order, section by section.
pub(crate) fn group<V: Sections>(v: &V) -> Vec<OneCopy<V::Part, V::Slot>> {
    let copies = &v.selecting().copies;
    if copies.is_empty() {
        return Vec::new();
    }
    V::PARTS.iter().flat_map(|part| v.copies_shown(*part)).filter(|copy| copies.contains(copy)).collect()
}

/// A click on `copy`.
pub(super) fn click<V: Sections>(v: &mut V, copy: OneCopy<V::Part, V::Slot>, held: Modifiers, cx: &mut Context<V>) {
    let range = held.shift.then(|| range(v, &copy)).flatten();
    let selecting = v.selecting_mut();
    selecting.focus = Some(copy.0);
    match range {
        Some(range) => {
            if !held.secondary() {
                selecting.copies.clear();
            }
            selecting.copies.extend(range);
        }
        None => {
            if !held.secondary() && !held.shift {
                selecting.copies.clear();
            }
            if !(held.secondary() && selecting.copies.remove(&copy)) {
                selecting.copies.insert(copy.clone());
            }
            selecting.anchor = Some(copy);
        }
    }
    cx.notify();
}

/// The copies from the last one clicked to `copy`; none when that one is
/// in another section, or gone.
fn range<V: Sections>(v: &V, copy: &OneCopy<V::Part, V::Slot>) -> Option<Vec<OneCopy<V::Part, V::Slot>>> {
    let anchor = v.selecting().anchor.as_ref().filter(|anchor| anchor.0 == copy.0)?;
    let shown = v.copies_shown(copy.0);
    let at = |copy| shown.iter().position(|other| other == copy);
    let (a, b) = (at(anchor)?, at(copy)?);
    Some(shown[a.min(b)..=a.max(b)].to_vec())
}

/// A right-click on `copy`: one that isn't selected is, alone.
pub(crate) fn for_menu<V: Sections>(v: &mut V, copy: OneCopy<V::Part, V::Slot>, cx: &mut Context<V>) {
    if !v.selecting().has(copy.0, &copy.1, copy.2) {
        v.selecting_mut().set(vec![copy]);
    }
    cx.notify();
}

/// `⌘A`: all of the section in focus, the main deck before any is.
pub(crate) fn select_all<V: Sections>(v: &mut V, cx: &mut Context<V>) {
    let part = v.selecting().focus.unwrap_or(V::PARTS[0]);
    let all = v.copies_shown(part);
    v.selecting_mut().set(all);
    cx.notify();
}

/// `⌘D`: one copy more of each card selected, or with none selected of the
/// one under the pointer. The new ones are selected, for the next `⌘D`.
pub(crate) fn duplicate<V: Sections>(v: &mut V, cx: &mut Context<V>) {
    let mut copies = group(v);
    if copies.is_empty() {
        copies.extend(v.pointed().copy());
    }
    if copies.is_empty() {
        return;
    }
    v.acting();
    let result = v.duplicate(&copies, cx);
    done(v, result, cx);
}

/// Select All Copies: those of `slot` in the section.
pub(crate) fn select_copies<V: Sections>(v: &mut V, part: V::Part, slot: &V::Slot, cx: &mut Context<V>) {
    let all = v.copies_shown(part).into_iter().filter(|copy| copy.1 == *slot).collect();
    v.selecting_mut().set(all);
    cx.notify();
}

/// Select Column: the `len` copies from the `start`th of the section.
pub(super) fn select_column<V: Sections>(v: &mut V, part: V::Part, (start, len): (usize, usize), cx: &mut Context<V>) {
    let all = v.copies_shown(part).into_iter().skip(start).take(len).collect();
    v.selecting_mut().set(all);
    cx.notify();
}

/// Notes where the cards of a column or a free section are drawn, `copies`
/// being its children: a card, or something else; what of them shows in
/// `frame`.
pub(super) fn note_tiles<V: Sections>(
    v: &V,
    el: Div,
    copies: Vec<Option<OneCopy<V::Part, V::Slot>>>,
    frame: Rc<Cell<Bounds<Pixels>>>,
) -> Div {
    let (seen, scroll) = (v.selecting().seen.clone(), v.scroll().clone());
    el.on_children_prepainted(move |bounds, _, _| {
        let offset = scroll.offset();
        let shows = |b: Bounds<Pixels>| Some(b.intersect(&frame.get())).filter(|b| !b.is_empty());
        let tiles = bounds.into_iter().zip(&copies);
        let tiles = tiles.filter_map(|(b, copy)| Some((shows(b)? - offset, f32::from(b.size.width), copy.clone()?)));
        seen.borrow_mut().tiles.extend(tiles);
    })
}

/// Notes where a section and its top row, its first child, are drawn.
pub(super) fn note_section<V: Sections>(v: &V, el: Div, part: V::Part) -> Div {
    let (seen, scroll) = (v.selecting().seen.clone(), v.scroll().clone());
    el.on_children_prepainted(move |bounds, _, _| {
        let offset = scroll.offset();
        let Some(whole) = bounds.iter().copied().reduce(|a, b| a.union(&b)) else { return };
        let mut seen = seen.borrow_mut();
        seen.headers.extend(bounds.first().map(|b| *b - offset));
        seen.sections.push((part, whole - offset));
    })
}

/// The box in the window, `offset` being how far the sections are scrolled.
fn in_window<P, S>(boxing: &Boxing<P, S>, offset: Point<Pixels>) -> Bounds<Pixels> {
    corners(boxing.start + offset, boxing.now)
}

fn corners(a: Point<Pixels>, b: Point<Pixels>) -> Bounds<Pixels> {
    Bounds::from_corners(point(a.x.min(b.x), a.y.min(b.y)), point(a.x.max(b.x), a.y.max(b.y)))
}

/// `el`, what scrolls the sections (`content`), taking presses on their
/// empty spots:
/// a click there selects none, a drag draws a box.
pub(crate) fn surface<V: Sections>(
    v: &V,
    el: Stateful<Div>,
    content: impl IntoElement,
    cx: &mut Context<V>,
) -> Stateful<Div> {
    let seen = v.selecting().seen.clone();
    let this = cx.entity().downgrade();
    let accent = theme::colors(cx).text_accent;
    // The pointer is followed outside the view too, and whatever is under it.
    // Under everything drawn here: what lies over the cards and takes the
    // pointer from them (a section's buttons, a menu) takes it from this.
    let area = Rc::new(RefCell::new(None));
    let beneath = {
        let area = area.clone();
        let place = move |_: Bounds<Pixels>, window: &mut Window, _: &mut App| {
            let shown = window.content_mask().bounds;
            *area.borrow_mut() = Some(window.insert_hitbox(shown, HitboxBehavior::Normal));
        };
        canvas(place, |_, _, _, _| {}).absolute().size_0()
    };
    let follow = canvas(|_, _, _| (), {
        let seen = seen.clone();
        move |_, _, window, cx| {
            let Some(view) = this.upgrade() else { return };
            if let Some(area) = area.borrow_mut().take() {
                under::watch(this.clone(), seen.clone(), area, window, cx);
            }
            let drawn = {
                let v = view.read(cx);
                let boxing = v.selecting().boxing.as_ref();
                let boxing = boxing.filter(|boxing| boxing.moved && seen.borrow().is_beside(boxing.start));
                boxing.map(|boxing| in_window(boxing, v.scroll().offset()))
            };
            if let Some(bounds) = drawn {
                let look = quad(bounds, px(2.), accent.opacity(0.2), px(1.), accent, BorderStyle::Solid);
                window.paint_quad(look);
            }
            let (moving, moved_in) = (this.clone(), seen.clone());
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture {
                    let held = e.pressed_button == Some(MouseButton::Left);
                    moving.update(cx, |v, cx| pointer_moved(v, e.position, held, &moved_in, cx)).ok();
                }
            });
            let (this, seen) = (this.clone(), seen.clone());
            window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture && e.button == MouseButton::Left {
                    this.update(cx, |v, cx| let_go(v, &seen, cx)).ok();
                }
            });
        }
    })
    .absolute()
    .size_0();
    el.on_mouse_down(
        MouseButton::Left,
        cx.listener(move |v, e: &MouseDownEvent, _, cx| {
            let start = e.position - v.scroll().offset();
            if !seen.borrow().is_empty_at(start) {
                return;
            }
            let adds = e.modifiers.shift || e.modifiers.secondary();
            let within = seen.borrow().sections.iter().find(|(_, b)| b.contains(&start)).map(|(part, _)| *part);
            let selecting = v.selecting_mut();
            selecting.focus = within.or(selecting.focus);
            let base = if adds { selecting.copies.clone() } else { HashSet::new() };
            selecting.boxing = Some(Boxing { start, now: e.position, base, adds, moved: false, seen: seen.clone() });
            cx.notify();
        }),
    )
    .child(beneath)
    .child(content)
    .child(follow)
}

fn pointer_moved<V: Sections>(
    v: &mut V,
    to: Point<Pixels>,
    held: bool,
    seen: &Seen<V::Part, V::Slot>,
    cx: &mut Context<V>,
) {
    let offset = v.scroll().offset();
    let Some(boxing) = &mut v.selecting_mut().boxing else { return };
    if !seen.borrow().is_beside(boxing.start) {
        return;
    }
    if !held {
        // Let go outside the window.
        return let_go(v, seen, cx);
    }
    let gone = to - (boxing.start + offset);
    boxing.moved |= gone.x.abs().max(gone.y.abs()) > px(SLACK);
    if !boxing.moved {
        return;
    }
    (boxing.now, boxing.seen) = (to, seen.clone());
    take_in(v);
    scroll_at_edge(v, cx);
    cx.notify();
}

/// Selects what the box touches, with what it adds to.
fn take_in<V: Sections>(v: &mut V) {
    let offset = v.scroll().offset();
    let selecting = v.selecting_mut();
    let Some(boxing) = &selecting.boxing else { return };
    let area = corners(boxing.start, boxing.now - offset);
    let seen = boxing.seen.borrow();
    let touched = seen.tiles.iter().filter(|(b, ..)| b.intersects(&area)).map(|(.., copy)| copy);
    let copies: HashSet<_> = boxing.base.iter().chain(touched).cloned().collect();
    selecting.anchor = selecting.anchor.take().filter(|anchor| copies.contains(anchor));
    drop(seen);
    selecting.copies = copies;
}

/// How far the box's pointer scrolls now.
fn speed<V: Sections>(v: &V, cx: &App) -> f32 {
    let Some(boxing) = v.selecting().boxing.as_ref().filter(|boxing| boxing.moved) else { return 0. };
    if v.eyes().expanded().is_some() {
        return 0.;
    }
    let view = v.scroll().bounds();
    scroll_speed(f32::from(boxing.now.y), (f32::from(view.top()), f32::from(view.bottom())), crate::zoom::get(cx))
}

/// Scrolls on while the box's pointer is near an edge, moving or not.
fn scroll_at_edge<V: Sections>(v: &mut V, cx: &mut Context<V>) {
    if speed(v, cx) == 0. {
        v.selecting_mut().scrolling = None;
        return;
    }
    if v.selecting().scrolling.is_some() {
        return;
    }
    v.selecting_mut().scrolling = Some(cx.spawn(async move |this, cx| {
        loop {
            cx.background_executor().timer(TICK).await;
            let Ok(true) = this.update(cx, |v, cx| {
                let by = speed(v, cx);
                let scroll = v.scroll().clone();
                let was = scroll.offset();
                let y = (was.y - px(by)).clamp(-scroll.max_offset().y.max(px(0.)), px(0.));
                if by == 0. {
                    return false;
                }
                if y != was.y {
                    scroll.set_offset(point(was.x, y));
                    take_in(v);
                    cx.notify();
                }
                true
            }) else {
                break;
            };
        }
    }));
}

/// The button went up: the box is done; a press that never became one was
/// a click on an empty spot.
fn let_go<V: Sections>(v: &mut V, seen: &Seen<V::Part, V::Slot>, cx: &mut Context<V>) {
    let selecting = v.selecting_mut();
    if selecting.boxing.as_ref().is_none_or(|boxing| !seen.borrow().is_beside(boxing.start)) {
        return;
    }
    selecting.scrolling = None;
    if let Some(boxing) = selecting.boxing.take()
        && !boxing.moved
        && !boxing.adds
    {
        selecting.clear();
    }
    cx.notify();
}

/// "7 cards selected", over the bottom of the view.
pub(crate) fn count_line<V: Sections>(v: &V, cx: &App) -> Option<Div> {
    line(v.selecting().len(), cx)
}

/// What a builder's hint says of selecting, with this platform's keys.
pub(crate) fn hint() -> String {
    let (shift, add) = (crate::keys::label("shift"), crate::keys::label("secondary"));
    format!(
        "Click a card to select it, with {shift} or {add} several, or drag a box around them · Hold Space and drag to \
         move around in a section"
    )
}

/// The line that `n` cards are selected; it takes no room and no clicks.
pub(crate) fn line(n: usize, cx: &App) -> Option<Div> {
    let c = theme::colors(cx);
    let text = crate::ui::count(n, "card selected", "cards selected");
    let pill = div()
        .debug_selector(|| "cards-selected".into())
        .px_2()
        .py_0p5()
        .rounded(pt(5.))
        .border_1()
        .border_color(c.text_accent)
        .bg(c.panel_background)
        .text_color(c.text)
        .text_size(theme::TEXT_UI_SM_SIZE)
        .shadow_md()
        .child(text);
    (n > 0).then(|| div().absolute().left_0().right_0().bottom(pt(10.)).flex().justify_center().child(pill))
}

/// The blue outline of a selected card, with a little of the blue over it:
/// more over one that is `covered`, of which only a strip shows.
pub(crate) fn outline(radius: Pixels, covered: bool, cx: &App) -> Div {
    let blue = theme::colors(cx).text_accent;
    let over = blue.opacity(if covered { 0.25 } else { 0.08 });
    div().absolute().inset_0().rounded(radius).border_2().border_color(blue).bg(over)
}

/// Does `act` for a menu item, its error shown in the view.
pub(crate) fn act<V: Sections>(
    this: &WeakEntity<V>,
    act: impl Fn(&mut V, &mut Context<V>) -> anyhow::Result<()> + 'static,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let this = this.clone();
    move |_, _, cx| {
        this.update(cx, |v, cx| {
            v.acting();
            let result = act(v, cx);
            done(v, result, cx);
        })
        .ok();
    }
}

#[cfg(test)]
mod tests {
    use super::{Selecting, scroll_speed};

    #[test]
    fn a_box_scrolls_near_the_edges_faster_the_nearer() {
        let at = |y: f32| scroll_speed(y, (100., 900.), 1.);
        assert_eq!((at(140.), at(500.), at(860.)), (0., 0., 0.));
        assert_eq!((at(120.), at(880.)), (-12., 12.));
        assert_eq!((at(20.), at(2000.)), (-24., 24.), "past the edge no faster than at it");
    }

    #[test]
    fn a_copy_more_or_less_leaves_the_same_cards_selected() {
        let mut selecting = Selecting::default();
        selecting.set(vec![(true, 'a', 0), (true, 'a', 3), (true, 'b', 3), (false, 'a', 3)]);
        selecting.stepped(true, &'a', 1, false);
        assert!(selecting.has(true, &'a', 0) && selecting.has(true, &'a', 2) && selecting.len() == 4);
        selecting.stepped(true, &'a', 2, false);
        assert!(!selecting.has(true, &'a', 2) && selecting.len() == 3);
        selecting.stepped(false, &'a', 0, true);
        assert!(selecting.has(false, &'a', 4) && selecting.has(true, &'b', 3));
    }
}
