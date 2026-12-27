//! Which card is under the pointer ([`Pointed`]): what has − and +, what
//! Delete takes, what the popup beside the pointer shows ([`super::hover`])
//! and what a sidebar shows last.
//!
//! It is read from what was drawn, after each frame as after each move of
//! the pointer, never kept from enter and leave events: a deck changes
//! under a still pointer (the agent, undo, a sync, a scroll), and a card
//! that went sends no event.
use super::{Drawn, OneCopy, Sections, menu_open};
use gpui_kit::*;
use std::cell::RefCell;
use std::rc::Rc;

/// The card the pointer is on: copy `nth` of `slot` in a section, or
/// (`part` is `None`) one drawn elsewhere in the view, a hand's or a pack's.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Under<P, S> {
    pub part: Option<P>,
    pub slot: S,
    pub nth: usize,
    /// How wide it is drawn.
    pub width: f32,
}

/// What the panes that draw the view (a deck may show in two) found under
/// the pointer, until it is taken in.
struct Found<P, S> {
    card: Option<Under<P, S>>,
    /// It will be taken in once this frame or event is over.
    asked: bool,
    /// The pointer left the window.
    away: bool,
}

pub(crate) struct Pointed<P, S> {
    now: Option<Under<P, S>>,
    found: Rc<RefCell<Found<P, S>>>,
}

impl<P, S> Default for Pointed<P, S> {
    fn default() -> Self {
        Self { now: None, found: Rc::new(RefCell::new(Found { card: None, asked: false, away: false })) }
    }
}

impl<P: Copy + PartialEq, S: Clone + PartialEq> Pointed<P, S> {
    pub fn now(&self) -> Option<&Under<P, S>> {
        self.now.as_ref()
    }

    /// The copy of a section under the pointer.
    pub fn copy(&self) -> Option<OneCopy<P, S>> {
        self.now.as_ref().and_then(|under| Some((under.part?, under.slot.clone(), under.nth)))
    }

    pub fn is_on(&self, part: P, slot: &S, nth: usize) -> bool {
        self.now.as_ref().is_some_and(|now| now.part == Some(part) && now.nth == nth && now.slot == *slot)
    }
}

type Seen<V> = Rc<RefCell<Drawn<<V as Sections>::Part, <V as Sections>::Slot>>>;

/// Looks for the card under the pointer in one pane's drawing, `area` being
/// the hitbox of what scrolls there. It is taken in when the frame or the
/// event is over, and all panes were asked.
fn look<V: Sections>(this: &WeakEntity<V>, seen: &Seen<V>, area: &Hitbox, window: &mut Window, cx: &mut App) {
    let Some(view) = this.upgrade() else { return };
    let (card, found) = {
        let v = view.read(cx);
        let at = window.mouse_position() - v.scrolled().offset();
        // Not where a menu, a dialog or anything else lies over it.
        let on = |hitbox: &Hitbox| hitbox.should_handle_scroll(window);
        (seen.borrow().under(at, on(area), on), v.pointed().found.clone())
    };
    let mut found = found.borrow_mut();
    found.card = card.or(found.card.take());
    if std::mem::replace(&mut found.asked, true) {
        return;
    }
    let this = this.clone();
    window.defer(cx, move |window, cx| {
        this.update(cx, |v, cx| {
            let busy = cx.has_active_drag() || menu_open(window);
            let busy = busy || v.selecting().is_boxing() || v.eyes().is_held();
            let mut found = v.pointed().found.borrow_mut();
            found.asked = false;
            let now = found.card.take().filter(|_| !busy && !found.away);
            drop(found);
            if v.pointed().now == now {
                return;
            }
            if let Some(under) = &now {
                v.pointed_at(under);
            }
            v.pointed_mut().now = now;
            cx.notify();
        })
        .ok();
    });
}

/// Keeps [`Pointed`] true for one pane's drawing: painted with it, after
/// its cards.
pub(super) fn watch<V: Sections>(this: WeakEntity<V>, seen: Seen<V>, area: Hitbox, window: &mut Window, cx: &mut App) {
    look(&this, &seen, &area, window, cx);
    let (moved, moved_seen, moved_area) = (this.clone(), seen.clone(), area.clone());
    window.on_mouse_event(move |_: &MouseMoveEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture {
            away(&moved, false, cx);
            look(&moved, &moved_seen, &moved_area, window, cx);
        }
    });
    window.on_mouse_event(move |_: &MouseExitEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture {
            away(&this, true, cx);
            look(&this, &seen, &area, window, cx);
        }
    });
}

fn away<V: Sections>(this: &WeakEntity<V>, away: bool, cx: &App) {
    if let Some(view) = this.upgrade() {
        view.read(cx).pointed().found.borrow_mut().away = away;
    }
}

/// A child of a card drawn outside the sections, as big as the card, that
/// notes where it is: copy `nth` of `slot` there.
pub(crate) fn loose<V: Sections>(v: &V, slot: V::Slot, nth: usize) -> impl IntoElement {
    let (seen, scroll) = (v.selecting().seen(), v.scrolled().clone());
    let note = move |bounds: Bounds<Pixels>, _: &mut Window, _: &mut App| {
        seen.borrow_mut().loose.push((bounds - scroll.offset(), slot, nth));
    };
    canvas(note, |_, _, _, _| {}).absolute().top_0().left_0().size_full()
}

/// A child of the − and + of `copy`, which hang over the cards below it:
/// the pointer on them is on that card.
pub(super) fn steps<V: Sections>(v: &V, copy: OneCopy<V::Part, V::Slot>) -> impl IntoElement {
    let seen = v.selecting().seen();
    let note = move |bounds: Bounds<Pixels>, window: &mut Window, _: &mut App| {
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        seen.borrow_mut().steps = Some((hitbox, copy));
    };
    canvas(note, |_, _, _, _| {}).absolute().top_0().left_0().size_full()
}
