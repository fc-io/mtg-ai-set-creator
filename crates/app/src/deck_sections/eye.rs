//! Where a section is looked at from: each one's own pan and zoom, which
//! no file keeps ([`Eyes`]). A section's cards are drawn inside its frame
//! ([`frame`]), cut off at its edge: Space held, or the middle button, drags
//! them along, as in a drawing program; three buttons in a corner show all
//! the cards, or zoom about the middle; `⌘`-scroll (Ctrl) and a pinch zoom
//! about the pointer; a card dragged near an edge moves them on. A fourth
//! button makes the section fill the window ([`super::expand`]), where a
//! plain scroll moves them along too: there is no page to scroll.
//!
//! The section's zoom is multiplied with the app's (`crate::zoom`). Places
//! are in points at 100% of both; the frame is as large as the section is
//! at 100% of its own zoom, whatever it is zoomed to.
use super::expand::{self, Expanded};
use super::grid::Grid;
use super::{Drag, Sections, tip_now};
use crate::{theme, zoom::pt};
use card::deck_columns::{Sort, Spread};
use gpui_kit::assets::IconName;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::rc::Rc;

/// The steps of a section's zoom, by its buttons; a scroll and a pinch go
/// between them. Only Show All goes below, for a card far away.
const LEVELS: [f32; 16] = [0.25, 0.33, 0.5, 0.67, 0.75, 0.8, 0.9, 1., 1.1, 1.25, 1.5, 1.75, 2., 2.5, 3., 4.];
const LEAST: f32 = LEVELS[0];
const MOST: f32 = LEVELS[LEVELS.len() - 1];
pub(super) const LEAST_FIT: f32 = 0.01;
/// How far past the outermost cards a section pans, and how much of them it
/// leaves in sight at least, in points on the screen.
const PAST: f32 = 120.;
/// Around the cards when all are shown.
pub(super) const AROUND: f32 = 12.;
/// How much a point of `⌘`-scroll zooms.
const PER_POINT: f32 = 0.004;

/// A rectangle in a section's points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Area {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Area {
    /// Around both.
    pub fn with(self, other: Area) -> Area {
        Area {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }
}

/// One section's pan and zoom: a place is drawn at itself and the pan,
/// times the zoom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Eye {
    pub pan: (f32, f32),
    pub zoom: f32,
}

impl Default for Eye {
    fn default() -> Self {
        Self { pan: (0., 0.), zoom: 1. }
    }
}

/// A frame as drawn: its size in points at 100% of the section's zoom, and
/// what is in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Frame {
    pub size: (f32, f32),
    /// Around the cards.
    pub cards: Area,
    /// Around the cards and the places to drop on beside them.
    pub reach: Area,
    /// They are columns, not placed freely.
    pub columns: bool,
}

impl Frame {
    /// How much of a side the eye sees, in points.
    fn sees(&self, zoom: f32) -> (f32, f32) {
        (self.size.0 / zoom, self.size.1 / zoom)
    }

    /// `eye` no farther from the cards than a little past them, and never
    /// so far that none of them shows.
    fn within(&self, eye: Eye) -> Eye {
        let (sees, past) = (self.sees(eye.zoom), PAST / eye.zoom);
        let side = |pan: f32, sees: f32, cards: (f32, f32), reach: (f32, f32)| {
            let least = (reach.0 - past).min(cards.0 + past - sees).min(0.);
            let most = (reach.1 + past - sees).max(cards.1 - past).max(0.);
            (-pan).clamp(least, most)
        };
        let (cards, reach) = (self.cards, self.reach);
        let left = side(eye.pan.0, sees.0, (cards.left, cards.right), (reach.left, reach.right));
        let top = side(eye.pan.1, sees.1, (cards.top, cards.bottom), (reach.top, reach.bottom));
        Eye { pan: (-left, -top), ..eye }
    }

    /// `eye` zoomed to `zoom`, what is `at` (in the frame's points) staying
    /// there.
    fn zoomed(&self, eye: Eye, zoom: f32, at: (f32, f32)) -> Eye {
        let pan = |pan: f32, at: f32| at / zoom - (at / eye.zoom - pan);
        self.within(Eye { pan: (pan(eye.pan.0, at.0), pan(eye.pan.1, at.1)), zoom })
    }

    /// Where every card shows: the normal view if it does there, moved if
    /// that is enough, else smaller.
    pub(super) fn all(&self) -> Eye {
        let Area { left, top, right, bottom } = self.cards;
        if left >= 0. && top >= 0. && right <= self.size.0 + 0.5 && bottom <= self.size.1 + 0.5 {
            return Eye::default();
        }
        let (wide, tall) = (right - left + 2. * AROUND, bottom - top + 2. * AROUND);
        let zoom = (self.size.0 / wide).min(self.size.1 / tall).clamp(LEAST_FIT, 1.);
        let sees = self.sees(zoom);
        let pan = |low: f32, high: f32, sees: f32| match zoom < 1. {
            // Around their middle.
            true => sees / 2. - (low + high) / 2.,
            false => -(0f32.max(high + AROUND - sees).min(low - AROUND)),
        };
        Eye { pan: (pan(left, right, sees.0), pan(top, bottom, sees.1)), zoom }
    }

    /// Whether some card is wholly out of what the eye sees, `eye` being
    /// normal or not.
    fn hides(&self, eye: Eye) -> bool {
        let sees = self.sees(eye.zoom);
        let out = |low: f32, high: f32, pan: f32, sees: f32| low < -pan - AROUND || high > sees - pan + AROUND;
        out(self.cards.left, self.cards.right, eye.pan.0, sees.0)
            || out(self.cards.top, self.cards.bottom, eye.pan.1, sees.1)
    }

    /// `eye` moved on by `by` points, no farther than there are places to
    /// drop on.
    fn carried(&self, eye: Eye, by: (f32, f32)) -> Eye {
        let sees = self.sees(eye.zoom);
        let side = |pan: f32, by: f32, sees: f32, low: f32, high: f32| {
            // Nowhere from the normal view if there is nothing past it.
            let least = if low < 0. { low - AROUND } else { 0. };
            let most = if high > sees { high + AROUND - sees } else { 0. };
            let left = -pan;
            // One already past that stays, but goes no farther.
            -(left + by).clamp(least.min(left), most.max(left))
        };
        let pan = (
            side(eye.pan.0, by.0, sees.0, self.reach.left, self.reach.right),
            side(eye.pan.1, by.1, sees.1, self.reach.top, self.reach.bottom),
        );
        Eye { pan, ..eye }
    }
}

/// The next step of the buttons from `zoom`.
fn stepped(zoom: f32, closer: bool) -> f32 {
    let next = match closer {
        true => LEVELS.into_iter().find(|&level| level > zoom * 1.01),
        false => LEVELS.into_iter().rev().find(|&level| level < zoom * 0.99),
    };
    next.unwrap_or(zoom)
}

/// Being dragged along: by which button, from where last.
pub(super) struct Panning<P> {
    part: P,
    button: MouseButton,
    last: Point<Pixels>,
}

/// A card dragged near a section's edge.
pub(super) struct Carrying<P> {
    part: P,
    frame: Frame,
    bounds: Bounds<Pixels>,
    at: Point<Pixels>,
}

/// How wide the cards of columns were drawn, in what room.
#[derive(Clone, Copy)]
struct CardWidth {
    room: (f32, f32),
    width: f32,
    /// They stay so until the room, a sort or a layout is another.
    held: bool,
}

/// A builder's sections' pans and zooms, and what the pointer and Space do
/// to them.
pub(crate) struct Eyes<P> {
    of: RefCell<HashMap<P, Eye>>,
    /// Each section's columns and rows as last drawn, and how many were put
    /// before them since.
    grids: RefCell<HashMap<P, (Rc<Grid>, Frame)>>,
    before: RefCell<HashMap<P, (i32, i32)>>,
    /// Sections a card was just dropped in: another sort then, they are
    /// still looked at from where they were.
    landed: HashSet<P>,
    /// How wide the cards of columns are, in the page and filling the window.
    widths: RefCell<[Option<CardWidth>; 2]>,
    /// How each section was sorted and laid out when last drawn.
    sorts: HashMap<P, (Sort, Spread)>,
    /// The hitboxes of the frames drawn last; of one gone since, none is
    /// under the pointer.
    drawn: Rc<RefCell<Vec<Hitbox>>>,
    /// Space is held, and drags along.
    pub(super) held: bool,
    /// What had the focus before.
    focused: Option<FocusHandle>,
    pub(super) panning: Option<Panning<P>>,
    pub(super) carrying: Option<Carrying<P>>,
    moving: Option<Task<()>>,
    /// The section that fills the window ([`super::expand`]).
    pub(super) expanded: Option<Expanded<P>>,
    /// What stands for the page's scroll meanwhile: nothing scrolls.
    pub(super) still: ScrollHandle,
    /// How high each free section is, in points, and for how many cards.
    heights: RefCell<HashMap<P, (f32, usize)>>,
    /// A card was dropped on a free section: it stays as high as it is.
    dropped: Cell<Option<P>>,
    subscriptions: Vec<Subscription>,
}

impl<P> Default for Eyes<P> {
    fn default() -> Self {
        Self {
            of: Default::default(),
            grids: Default::default(),
            before: Default::default(),
            landed: HashSet::new(),
            widths: Default::default(),
            sorts: HashMap::new(),
            drawn: Default::default(),
            held: false,
            focused: None,
            panning: None,
            carrying: None,
            moving: None,
            expanded: None,
            still: ScrollHandle::new(),
            heights: Default::default(),
            dropped: Cell::new(None),
            subscriptions: Vec::new(),
        }
    }
}

impl<P: Copy + Eq + Hash> Eyes<P> {
    pub fn of(&self, part: P) -> Eye {
        if let Some(expanded) = self.filling(part) {
            return expanded.eye.get();
        }
        self.of.borrow().get(&part).copied().unwrap_or_default()
    }

    pub fn set(&mut self, part: P, eye: Eye) {
        if let Some(expanded) = self.filling(part) {
            return expanded.eye.set(eye);
        }
        self.of.borrow_mut().insert(part, eye);
    }

    /// A card was dropped in `part`'s columns, or that was undone:
    /// `columns` and `rows` more come before the others now. The view
    /// follows as it is drawn next, and the cards stay as large as they are.
    pub fn landed(&mut self, part: P, columns: i32, rows: i32) {
        let mut before = self.before.borrow_mut();
        let all = before.entry(part).or_default();
        *all = (all.0 + columns, all.1 + rows);
        self.landed.insert(part);
        self.widths.borrow_mut().iter_mut().flatten().for_each(|width| width.held = true);
    }

    /// `part` is drawn on `grid` in `frame` now: what was in sight stays where
    /// it was.
    pub(super) fn follow(&self, part: P, grid: &Rc<Grid>, frame: Frame) {
        let was = self.grids.borrow_mut().insert(part, (grid.clone(), frame));
        let Some((columns, rows)) = self.before.borrow_mut().remove(&part) else { return };
        let (was, seen_in) = was.unwrap_or_else(|| (grid.clone(), frame));
        // The first row there was is now that far down; or the one so far
        // down is the first.
        let down = if rows < 0 { -was.row(-rows).0 } else { grid.row(rows).0 };
        // From where it was seen, which is never past the cards.
        let by = |eye: Eye| {
            let eye = seen_in.within(eye);
            Eye { pan: (eye.pan.0 - grid.left(columns), eye.pan.1 - down), ..eye }
        };
        match self.filling(part) {
            Some(expanded) => expanded.eye.set(by(expanded.eye.get())),
            None => {
                let eye = self.of(part);
                self.of.borrow_mut().insert(part, by(eye));
            }
        }
    }

    /// How wide the cards of columns are, `room` being what they have and the
    /// app's zoom: what `fits`, but after a drop as wide as they were.
    pub fn card_width(&self, room: (f32, f32), fits: impl FnOnce() -> f32) -> f32 {
        let own = &mut self.widths.borrow_mut()[usize::from(self.expanded.is_some())];
        match own {
            Some(own) if own.held && own.room == room => own.width,
            _ => {
                let width = fits();
                *own = Some(CardWidth { room, width, held: false });
                width
            }
        }
    }

    /// Back to the normal view of every section: another deck is open.
    pub fn reset(&mut self) {
        self.collapse();
        self.of.borrow_mut().clear();
        self.sorts.clear();
        self.grids.borrow_mut().clear();
        self.before.borrow_mut().clear();
        self.landed.clear();
        *self.widths.borrow_mut() = Default::default();
        self.heights.borrow_mut().clear();
    }

    /// `part` is sorted by `sort` and laid out on `spread` now: otherwise
    /// than before, whoever changed it, it is seen as at first. Not a free
    /// one now arranged by hand: its cards lie where they lay. Nor columns a
    /// card was dropped in ([`Self::landed`]).
    pub fn laid_out(&mut self, part: P, sort: Sort, spread: Spread) {
        let now = (sort, spread);
        let before = self.sorts.insert(part, now);
        if self.landed.remove(&part) && before.is_some_and(|before| before.1 == spread) {
            return;
        }
        if before.is_some_and(|before| before != now && (before.1, now) != (Spread::Free, (Sort::Custom, Spread::Free)))
        {
            self.of.borrow_mut().remove(&part);
            self.widths.borrow_mut().iter_mut().flatten().for_each(|width| width.held = false);
            if let Some(expanded) = self.filling(part) {
                expanded.fit_again();
            }
            self.heights.borrow_mut().remove(&part);
        }
    }

    /// Whether the pointer moves the view, not the cards.
    pub fn is_held(&self) -> bool {
        self.held || self.panning.is_some()
    }

    /// The sorted free section `part` is as high as its cards need: they lie
    /// otherwise in a window of another width.
    pub fn height_sorted(&self, part: P, needed: f32, cards: usize) -> f32 {
        self.heights.borrow_mut().insert(part, (needed, cards));
        needed
    }

    /// How high the free section `part` is, `needed` for its `cards` cards.
    /// It never shrinks while it shows, and a card dropped partly under its
    /// edge is cut off there; it grows for cards that come otherwise.
    pub fn height(&self, part: P, needed: f32, cards: usize) -> f32 {
        let dropped = self.dropped.get().is_some_and(|there| there == part);
        let mut heights = self.heights.borrow_mut();
        let (height, had) = heights.entry(part).or_insert((needed, cards));
        if *had != cards {
            if !dropped {
                *height = height.max(needed);
            }
            *had = cards;
        }
        if dropped {
            self.dropped.set(None);
        }
        *height
    }

    /// A card is about to be dropped on the free section `part`.
    pub fn dropping(&self, part: P) {
        if self.filling(part).is_some() {
            // Back in the page it is as high as its cards need.
            if let Some((_, had)) = self.heights.borrow_mut().get_mut(&part) {
                *had = usize::MAX;
            }
            return;
        }
        self.dropped.set(Some(part));
    }

    /// Gives the focus back once neither Space nor a button moves the view:
    /// Space may be let go first.
    pub(super) fn settle(&mut self, window: &mut Window, cx: &mut App) {
        if !self.is_held()
            && let Some(focused) = self.focused.take()
        {
            focused.focus(window, cx);
        }
    }
}

/// Listens for Space, wherever the focus is: over a section it holds the
/// view, unless something is being typed or a menu is open.
fn listen<V: Sections>(v: &mut V, window: &mut Window, cx: &mut Context<V>) {
    if !v.eyes().subscriptions.is_empty() {
        return;
    }
    let (this, here) = (cx.weak_entity(), window.window_handle());
    let space = cx.intercept_keystrokes(move |event, window, cx| {
        let keys = &event.keystroke;
        if keys.key != "space" || window.window_handle() != here {
            return;
        }
        let Some(view) = this.upgrade() else { return };
        let taken = {
            let eyes = view.read(cx).eyes();
            let over = || eyes.drawn.borrow().iter().any(|hitbox| hitbox.should_handle_scroll(window));
            let typing = || window.context_stack().iter().any(|on| on.contains("Input") || on.contains("PopupMenu"));
            eyes.held || (!keys.modifiers.modified() && !typing() && !cx.has_active_drag() && over())
        };
        if !taken {
            return;
        }
        cx.stop_propagation();
        view.update(cx, |v, cx| {
            if v.eyes().held {
                return;
            }
            // Its release comes to what has the focus.
            let focus = v.keys().clone();
            let before = window.focused(cx).filter(|before| *before != focus);
            focus.focus(window, cx);
            let eyes = v.eyes_mut();
            (eyes.held, eyes.focused) = (true, before);
            cx.notify();
        });
    });
    let gone = |v: &mut V, cx: &mut Context<V>| {
        if v.eyes().is_held() {
            let eyes = v.eyes_mut();
            (eyes.held, eyes.panning, eyes.focused) = (false, None, None);
            cx.notify();
        }
    };
    let focus = v.keys().clone();
    let out = cx.on_focus_out(&focus, window, move |v, _, _, cx| gone(v, cx));
    let window_left = cx.observe_window_activation(window, move |v, window, cx| {
        if !window.is_window_active() {
            gone(v, cx);
        }
    });
    v.eyes_mut().subscriptions = vec![space, out, window_left];
}

/// `el`, the view, letting go of the sections when Space is.
pub(crate) fn holding<V: Sections>(
    v: &mut V,
    el: Stateful<Div>,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Stateful<Div> {
    listen(v, window, cx);
    el.capture_key_up(cx.listener(|v, event: &KeyUpEvent, window, cx| {
        if event.keystroke.key == "space" && v.eyes().held {
            // One being dragged along is until the button is up.
            v.eyes_mut().held = false;
            v.eyes_mut().settle(window, cx);
            cx.stop_propagation();
            cx.notify();
        }
    }))
}

/// What a frame's drawing goes by: its place, and how its points are drawn.
#[derive(Clone)]
pub(crate) struct Seen {
    pub eye: Eye,
    pub frame: Frame,
    /// Pixels to a point.
    pub scale: f32,
    /// The frame in the window, once it is placed.
    pub bounds: Rc<Cell<Bounds<Pixels>>>,
    /// Where the find button shows every card from.
    all: Eye,
}

impl Seen {
    /// Looks at `frame`, in which a card at 100% of the section's zoom is
    /// `width` pixels wide: the zoom is one that makes it whole pixels, so
    /// that it is sharp.
    pub fn new<V: Sections>(v: &V, part: V::Part, frame: Frame, width: f32, cx: &App) -> Self {
        let all = v.eyes().filling(part).map_or_else(
            || {
                let all = frame.all();
                // Rounded down: up, the outermost card could be out of it.
                Eye { zoom: (width * all.zoom + 0.01).floor().max(1.) / width, ..all }
            },
            |expanded| expanded.fit(&frame, cx.has_active_drag()),
        );
        let eye = v.eyes().of(part);
        let zoom = (width * eye.zoom).round().max(1.) / width;
        let eye = frame.within(Eye { zoom, ..eye });
        Self { eye, frame, scale: zoom * crate::zoom::get(cx), bounds: Default::default(), all }
    }

    /// Where a place is drawn in the frame.
    pub fn at(&self, x: f32, y: f32) -> (Pixels, Pixels) {
        (px((x + self.eye.pan.0) * self.scale), px((y + self.eye.pan.1) * self.scale))
    }

    /// The place drawn at `at` in the window.
    pub fn point(&self, at: Point<Pixels>) -> (f32, f32) {
        let at = at - self.bounds.get().origin;
        let place = |at: Pixels, pan: f32| f32::from(at) / self.scale - pan;
        (place(at.x, self.eye.pan.0), place(at.y, self.eye.pan.1))
    }

    /// What the frame shows.
    pub fn area(&self) -> Area {
        let (pan, sees) = (self.eye.pan, self.frame.sees(self.eye.zoom));
        Area { left: -pan.0, top: -pan.1, right: sees.0 - pan.0, bottom: sees.1 - pan.1 }
    }

    /// Whether any of `area` is in the frame.
    pub fn shows(&self, area: Area) -> bool {
        let sees = self.frame.sees(self.eye.zoom);
        area.right + self.eye.pan.0 > 0.
            && area.bottom + self.eye.pan.1 > 0.
            && area.left + self.eye.pan.0 < sees.0
            && area.top + self.eye.pan.1 < sees.1
    }
}

/// `el` with its texts and sizes drawn at `zoom`, the app's and a section's;
/// it fills what it is in.
pub(crate) fn scaled(el: Div, zoom: f32, cx: &App) -> AnyElement {
    match (zoom - crate::zoom::get(cx)).abs() < 0.001 {
        true => el.into_any_element(),
        false => crate::zoom::zoomed(el, zoom).into_any_element(),
    }
}

/// A child that is drawn over the others, but cut off at the frame as they
/// are; what GPUI defers isn't.
pub(crate) struct Over(Option<AnyElement>);

pub(crate) fn over(child: impl IntoElement) -> Over {
    Over(Some(child.into_any_element()))
}

impl IntoElement for Over {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for Over {
    type RequestLayoutState = ();
    type PrepaintState = ();
    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }
    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let child = self.0.as_mut().expect("laid out once");
        (child.request_layout(window, cx), ())
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        _: &mut App,
    ) {
        let (offset, mask) = (window.element_offset(), window.content_mask());
        if let Some(child) = self.0.take() {
            window.defer_draw(child, offset, 0, Some(mask));
        }
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
    }
}

/// Sets the eye of `part`, from what `change` makes of it as drawn.
fn look<V: Sections>(v: &mut V, part: V::Part, seen: &Seen, change: impl FnOnce(Eye) -> Eye, cx: &mut Context<V>) {
    let eye = change(seen.eye);
    v.eyes_mut().set(part, eye);
    cx.notify();
}

/// What takes the presses that move the view, before the cards do: painted
/// with the frame.
fn watch<V: Sections>(this: WeakEntity<V>, part: V::Part, seen: &Seen, hitbox: Hitbox, window: &mut Window, cx: &App) {
    let Some(view) = this.upgrade() else { return };
    let over = hitbox.should_handle_scroll(window);
    let eyes = view.read(cx).eyes();
    if eyes.panning.is_some() {
        window.set_window_cursor_style(CursorStyle::ClosedHand);
    } else if eyes.held && over {
        window.set_window_cursor_style(CursorStyle::OpenHand);
    }
    let down = this.clone();
    window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
        if phase != DispatchPhase::Capture || !hitbox.should_handle_scroll(window) {
            return;
        }
        let taken = down.update(cx, |v, cx| {
            let grabs = e.button == MouseButton::Middle || (e.button == MouseButton::Left && v.eyes().held);
            if grabs {
                v.eyes_mut().panning = Some(Panning { part, button: e.button, last: e.position });
                cx.notify();
            }
            grabs
        });
        if taken.unwrap_or(false) {
            cx.stop_propagation();
        }
    });
    let (moved, seen) = (this.clone(), seen.clone());
    window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
        if phase != DispatchPhase::Capture {
            return;
        }
        let taken = moved.update(cx, |v, cx| {
            let Some(panning) = v.eyes_mut().panning.as_mut().filter(|panning| panning.part == part) else {
                return false;
            };
            if e.pressed_button != Some(panning.button) {
                // Let go outside the window.
                v.eyes_mut().panning = None;
                v.eyes_mut().settle(window, cx);
                cx.notify();
                return false;
            }
            let by = e.position - std::mem::replace(&mut panning.last, e.position);
            pan_by(v, part, &seen, by, cx);
            true
        });
        if taken.unwrap_or(false) {
            cx.stop_propagation();
        }
    });
    window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture {
            this.update(cx, |v, cx| {
                if v.eyes().panning.as_ref().is_some_and(|panning| panning.button == e.button) {
                    v.eyes_mut().panning = None;
                    v.eyes_mut().settle(window, cx);
                    cx.notify();
                }
            })
            .ok();
        }
    });
}

/// A drag of a card moved over the section `part`: near an edge it moves
/// the section on, as long as it is there.
pub(crate) fn carry<V: Sections, T: 'static>(
    el: Stateful<Div>,
    part: V::Part,
    frame: Frame,
    cx: &mut Context<V>,
) -> Stateful<Div> {
    el.on_drag_move::<T>(cx.listener(move |v, e: &DragMoveEvent<T>, _, cx| {
        let (at, bounds) = (e.event.position, e.bounds);
        if !bounds.contains(&at) {
            if v.eyes().carrying.as_ref().is_some_and(|carrying| carrying.part == part) {
                v.eyes_mut().carrying = None;
            }
            return;
        }
        v.eyes_mut().carrying = Some(Carrying { part, frame, bounds, at });
        if carried(v, cx).is_none() || v.eyes().moving.is_some() {
            return;
        }
        v.eyes_mut().moving = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(super::select::TICK).await;
                let more = this.update(cx, |v, cx| {
                    let next = carried(v, cx).filter(|_| cx.has_active_drag());
                    match next {
                        Some((part, eye)) => {
                            v.eyes_mut().set(part, eye);
                            cx.notify();
                        }
                        None => v.eyes_mut().moving = None,
                    }
                    next.is_some()
                });
                if !more.unwrap_or(false) {
                    break;
                }
            }
        }));
    }))
}

/// Where a card held near an edge moves its section next; nowhere when it
/// isn't near one, or there is no more that way.
fn carried<V: Sections>(v: &V, cx: &App) -> Option<(V::Part, Eye)> {
    let Carrying { part, frame, bounds, at } = v.eyes().carrying.as_ref()?;
    let z = crate::zoom::get(cx);
    let speed = |at: Pixels, low: Pixels, high: Pixels| {
        super::select::scroll_speed(f32::from(at), (f32::from(low), f32::from(high)), z)
    };
    let eye = v.eyes().of(*part);
    let by = (speed(at.x, bounds.left(), bounds.right()), speed(at.y, bounds.top(), bounds.bottom()));
    let next = frame.carried(eye, (by.0 / (z * eye.zoom), by.1 / (z * eye.zoom)));
    (next != eye).then_some((*part, next))
}

/// The frame of the section `part`, `high` pixels: `content`, its places
/// drawn by `seen`, cut off at its edge.
pub(crate) fn frame<V: Sections>(
    v: &V,
    part: V::Part,
    seen: &Seen,
    content: impl IntoElement,
    high: f32,
    cx: &mut Context<V>,
) -> AnyElement {
    let pid = V::part_id(part);
    let id = SharedString::from(format!("{pid}-frame"));
    let (this, drawn, placed) = (cx.weak_entity(), v.eyes().drawn.clone(), seen.bounds.clone());
    let paint = seen.clone();
    let watcher = canvas(
        move |bounds, window, _| {
            placed.set(bounds);
            let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
            let mut drawn = drawn.borrow_mut();
            // A deck may show in several panes.
            if drawn.len() > 40 {
                drawn.drain(..20);
            }
            drawn.push(hitbox.clone());
            hitbox
        },
        move |_, hitbox, window, cx| watch(this, part, &paint, hitbox, window, cx),
    );
    let el = div()
        .id(id.clone())
        .group(id.clone())
        .relative()
        .w_full()
        .h(px(high))
        .overflow_hidden()
        // First, so that where the frame is is known to what is in it.
        .child(watcher.absolute().top_0().left_0().size_full())
        .child(content);
    let scroll = seen.clone();
    let el = el.on_scroll_wheel(cx.listener(move |v, e: &ScrollWheelEvent, window, cx| {
        let by = e.delta.pixel_delta(window.line_height());
        if !e.modifiers.secondary() {
            // In the page it scrolls the page.
            if v.eyes().filling(part).is_some() {
                cx.stop_propagation();
                pan_by(v, part, &scroll, turned(by, e.modifiers.shift), cx);
            }
            return;
        }
        cx.stop_propagation();
        let by = f32::from(by.y);
        zoom_at(v, part, &scroll, (by * PER_POINT).exp(), e.position, cx);
    }));
    let pinch = seen.clone();
    let el = el.on_pinch(cx.listener(move |v, e: &PinchEvent, _, cx| {
        cx.stop_propagation();
        zoom_at(v, part, &pinch, (1. + e.delta).max(0.1), e.position, cx);
    }));
    let el = V::carries(el, part, seen.frame, cx);
    el.when(!cx.has_active_drag(), |el| el.child(buttons(v, part, id, seen, cx))).test_support().into_any_element()
}

/// Moves the section along by `by` on the screen, a little past its cards
/// at the most.
fn pan_by<V: Sections>(v: &mut V, part: V::Part, seen: &Seen, by: Point<Pixels>, cx: &mut Context<V>) {
    // From where it is by now: several come between two frames.
    let eye = v.eyes().of(part);
    let pan = (eye.pan.0 + f32::from(by.x) / seen.scale, eye.pan.1 + f32::from(by.y) / seen.scale);
    v.eyes_mut().set(part, seen.frame.within(Eye { pan, ..eye }));
    cx.notify();
}

/// A wheel's `by`, across with `⇧` (macOS turns it itself).
fn turned(by: Point<Pixels>, shift: bool) -> Point<Pixels> {
    if shift && by.x == px(0.) { point(by.y, px(0.)) } else { by }
}

/// Zooms by `factor` about the pointer, `at` in the window.
fn zoom_at<V: Sections>(v: &mut V, part: V::Part, seen: &Seen, factor: f32, at: Point<Pixels>, cx: &mut Context<V>) {
    // From what it is by now: several come between two frames.
    let eye = v.eyes().of(part);
    let zoom = (eye.zoom * factor).clamp(LEAST.min(eye.zoom), MOST);
    let (at, z) = (at - seen.bounds.get().origin, crate::zoom::get(cx));
    let next = seen.frame.zoomed(eye, zoom, (f32::from(at.x) / z, f32::from(at.y) / z));
    look(v, part, seen, |_| next, cx);
}

/// Show all, − and +, and the one that fills the window, in the frame's lower right corner: clear with the
/// pointer in the section, or when some card is out of sight.
fn buttons<V: Sections>(v: &V, part: V::Part, group: SharedString, seen: &Seen, cx: &mut Context<V>) -> AnyElement {
    let c = theme::colors(cx);
    let pid = V::part_id(part);
    let hides = seen.frame.hides(seen.eye);
    let clear = hides || seen.eye != Eye::default();
    let all = seen.all;
    let same = |a: Eye, b: Eye| {
        let near = |a: f32, b: f32, by: f32| (a - b).abs() < by;
        near(a.zoom, b.zoom, 0.02) && near(a.pan.0, b.pan.0, 2. / a.zoom) && near(a.pan.1, b.pan.1, 2. / a.zoom)
    };
    // All shown already: back to 100%.
    let to = if same(seen.eye, all) { Eye::default() } else { all };
    let button = |name: &'static str, icon: IconName, text: &'static str, change: Rc<dyn Fn(Eye) -> Eye>| {
        let id = SharedString::from(format!("{pid}-{name}"));
        let (path, seen) = (icon.path(), seen.clone());
        let color = if name == "find" && hides { c.text_accent } else { c.text };
        let icon = svg().path(path).flex_none().size(pt(14.)).text_color(color);
        let press = cx.listener(move |v, _, _, cx| look(v, part, &seen, |eye| change(eye), cx));
        let button = Button::new(id.clone()).ghost().xsmall().child(icon).on_click(press);
        let this = cx.weak_entity();
        let tip = tip_now(move |cx| {
            let zoom = this.upgrade().map_or(1., |v| v.read(cx).eyes().of(part).zoom);
            format!("{text} (now {}%)", (zoom * 100.).round().max(1.)).into()
        });
        div().id((id, 0usize)).child(button).tooltip(tip).test_support()
    };
    let middle = (seen.frame.size.0 / 2., seen.frame.size.1 / 2.);
    let step = |closer: bool| {
        let frame = seen.frame;
        Rc::new(move |eye: Eye| frame.zoomed(eye, stepped(eye.zoom, closer), middle)) as Rc<dyn Fn(Eye) -> Eye>
    };
    div()
        .id(SharedString::from(format!("{pid}-view")))
        .absolute()
        .right(pt(6.))
        .bottom(pt(6.))
        .flex()
        .items_center()
        .rounded(pt(5.))
        .border_1()
        .border_color(c.border)
        .bg(c.panel_background)
        .occlude()
        .opacity(if clear { 0.9 } else { 0.4 })
        .group_hover(group, |el| el.opacity(1.))
        // Not a box's start, nor a card's.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(button("find", IconName::LocateFixed, "Show all cards, or go back to 100%", Rc::new(move |_| to)))
        .child(button("out", IconName::Minus, "Zoom out", step(false)))
        .child(button("in", IconName::Plus, "Zoom in", step(true)))
        .child(expand::button(v, part, cx))
        .test_support()
        .into_any_element()
}

/// The drags of a builder's own cards, near a section's edge.
pub(crate) fn carry_cards<V: Sections>(
    el: Stateful<Div>,
    part: V::Part,
    frame: Frame,
    cx: &mut Context<V>,
) -> Stateful<Div> {
    carry::<V, Drag<V::Slot, V::Part>>(el, part, frame, cx)
}

#[cfg(test)]
mod tests {
    // Not `super::*`: its `gpui_kit::*` would make `#[test]` gpui's own.
    use super::{AROUND, Area, Eye, Eyes, Frame, PAST, stepped};

    fn frame(cards: Area) -> Frame {
        Frame { size: (1000., 400.), cards, reach: cards, columns: true }
    }

    fn area(left: f32, top: f32, right: f32, bottom: f32) -> Area {
        Area { left, top, right, bottom }
    }

    #[test]
    fn it_pans_a_little_past_the_cards_every_way() {
        // How the cards lie to the frame, panned as far as it goes: past
        // each of their edges, and some of them in sight.
        for cards in [area(0., 0., 2000., 400.), area(-300., -80., 500., 200.), area(0., 0., 50., 60.)] {
            let frame = frame(cards);
            for zoom in [0.3, 1., 3.] {
                for (x, y) in [(1e6, 1e6), (-1e6, -1e6), (1e6, -1e6)] {
                    let eye = frame.within(Eye { pan: (x, y), zoom });
                    let left = (cards.left + eye.pan.0) * zoom;
                    let right = (cards.right + eye.pan.0) * zoom;
                    // Cards smaller than that are at least where they were.
                    let least = PAST.min(cards.right * zoom) - 1.;
                    let edge = if x > 0. { left } else { right };
                    assert!((least..=1000. - PAST + 1.).contains(&edge), "{cards:?} {zoom}: {edge}");
                }
            }
        }
        // The normal view is always one.
        for cards in [area(0., 0., 0., 0.), area(0., 0., 300., 100.), area(-900., 0., -700., 90.)] {
            assert_eq!(frame(cards).within(Eye::default()), Eye::default());
        }
    }

    #[test]
    fn a_zoom_keeps_what_is_under_the_pointer() {
        let frame = frame(area(0., 0., 3000., 2000.));
        let eye = Eye { pan: (-200., -100.), zoom: 1. };
        let at = (400., 150.);
        let under = |eye: Eye| (at.0 / eye.zoom - eye.pan.0, at.1 / eye.zoom - eye.pan.1);
        for zoom in [0.5, 1.5, 4.] {
            let next = frame.zoomed(eye, zoom, at);
            let (was, now) = (under(eye), under(next));
            assert!((was.0 - now.0).abs() < 0.01 && (was.1 - now.1).abs() < 0.01, "{zoom}: {was:?} {now:?}");
        }
        assert_eq!(
            (stepped(1., true), stepped(1., false), stepped(4., true), stepped(0.25, false)),
            (1.1, 0.9, 4., 0.25)
        );
        assert_eq!((stepped(0.97, true), stepped(1.04, false), stepped(0.05, true)), (1., 1., 0.25));
    }

    #[test]
    fn all_cards_are_found_however_far() {
        let shows = |frame: Frame, eye: Eye| {
            let sees = frame.sees(eye.zoom);
            let c = frame.cards;
            c.left + eye.pan.0 >= -0.5
                && c.top + eye.pan.1 >= -0.5
                && c.right + eye.pan.0 <= sees.0 + 0.5
                && c.bottom + eye.pan.1 <= sees.1 + 0.5
        };
        for cards in [
            area(-90., 0., 500., 200.),
            area(0., 0., 5000., 300.),
            area(-20_000., -20_000., 20_000., 20_000.),
            area(600., 100., 1300., 390.),
        ] {
            let frame = frame(cards);
            let all = frame.all();
            assert!(shows(frame, all), "{cards:?}: {all:?}");
            assert!(!frame.hides(all) && frame.hides(Eye::default()), "{cards:?}");
            assert_eq!(frame.within(all), all, "a place it may be");
        }
        // All there: the normal view; and never larger than that.
        assert_eq!(frame(area(0., 0., 900., 400.)).all(), Eye::default());
        assert_eq!(frame(area(-90., 0., 500., 200.)).all().zoom, 1., "moved, not smaller");
    }

    #[test]
    fn a_card_at_the_edge_moves_on_only_where_there_is_more() {
        let wide = frame(area(0., 0., 1500., 400.));
        let eye = Eye::default();
        assert_eq!(wide.carried(eye, (20., 0.)).pan, (-20., 0.));
        assert_eq!(wide.carried(eye, (-20., 20.)), eye, "nothing is that way");
        let before = frame(area(-300., 0., 500., 400.));
        assert_eq!(before.carried(eye, (-1e6, 0.)).pan, (300. + AROUND, 0.));
        let end = wide.carried(eye, (1e6, 0.));
        assert_eq!(end.pan.0, -(500. + AROUND));
        assert_eq!(wide.carried(end, (20., 0.)), end);
        // One panned past the cards goes no farther, and doesn't jump back.
        let past = Eye { pan: (PAST, 0.), zoom: 1. };
        assert_eq!(wide.carried(past, (-20., 0.)), past);
    }

    #[test]
    fn a_free_section_stays_as_high_for_a_drop_and_grows_for_the_rest() {
        let eyes = Eyes::<u8>::default();
        assert_eq!(eyes.height(0, 300., 5), 300.);
        assert_eq!(eyes.height(0, 500., 5), 300., "one moved under the edge is cut off");
        eyes.dropping(0);
        assert_eq!(eyes.height(0, 500., 6), 300., "one dropped there from elsewhere too");
        assert_eq!(eyes.height(0, 600., 7), 600., "one added shows");
        assert_eq!(eyes.height(0, 200., 3), 600., "it doesn't shrink while it shows");
    }
}
