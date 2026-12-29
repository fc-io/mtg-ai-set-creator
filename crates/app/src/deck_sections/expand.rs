//! A section that fills the window ([`Expanded`]): the button beside its
//! zoom buttons, or a key for the section last clicked in, puts everything
//! but the window's title bar away and gives the room to one section, with
//! the deck's name above it. The button again, or Escape, goes back.
//!
//! It is the same section, drawn by the same code: `columns` and `free`
//! only ask how high they are ([`Expanded::height`]). It has a pan and a
//! zoom of its own meanwhile, which start with every card in sight, so the
//! page's are as they were afterwards. No file and no undo step knows of it.
//!
//! The view draws itself so ([`page`]); the window around it leaves its own
//! bars out while [`Eyes::expanded`] says so
//! (`workspace/constructed/expand.rs`). While a card is dragged the other
//! sections are drop spots along the lower edge. The section gives them that
//! strip and is cut off above it, so a card held there still moves it on to
//! what the strip took.
use super::eye::{AROUND, Eye, Eyes, Frame, LEAST_FIT};
use super::{At, Drag, Sections, done, menu_open, tip};
use crate::{theme, zoom::pt};
use gpui_kit::assets::IconName;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::cell::Cell;
use std::hash::Hash;
use std::rc::Rc;

actions!(deck_sections, [ExpandDeckArea, ZoomDeckAreaOut, ZoomDeckAreaIn]);

/// The strip of drop spots, with the gap over it, in points at 100%.
const SPOTS: f32 = 40.;
/// The room for the cards before it was drawn once: then it is measured.
const GUESS: f32 = 600.;

/// The section that fills the window.
pub(crate) struct Expanded<P> {
    pub part: P,
    /// Where it is looked at from.
    pub(super) eye: Cell<Eye>,
    /// Every card is to be brought into sight.
    fitting: Cell<bool>,
    /// The eye that did, and in how much room: a window made larger or
    /// smaller does it again, until it is panned or zoomed.
    fitted: Cell<Option<(Eye, (f32, f32))>>,
    /// The room for the cards, in pixels, as drawn last.
    room: Rc<Cell<Option<f32>>>,
}

impl<P> Expanded<P> {
    fn new(part: P) -> Self {
        Self {
            part,
            eye: Default::default(),
            fitting: Cell::new(true),
            fitted: Default::default(),
            room: Default::default(),
        }
    }

    pub(super) fn fit_again(&self) {
        self.fitting.set(true);
    }

    /// How high its frame is, in pixels: less while the drop spots show.
    pub(super) fn height(&self, zoom: f32, cx: &App) -> f32 {
        let spots = if cx.has_active_drag() { SPOTS * zoom } else { 0. };
        (self.room.get().unwrap_or(GUESS) - spots).max(80.)
    }

    /// Where every card shows, over where the drop spots come, never larger
    /// than at 100%. It is looked at from there if it should be.
    pub(super) fn fit(&self, frame: &Frame, dragging: bool) -> Eye {
        let spots = if dragging { 0. } else { SPOTS };
        let size = (frame.size.0, frame.size.1 - spots);
        let all = if frame.columns { corner(frame, size) } else { Frame { size, ..*frame }.all() };
        let resized = self.fitted.get().is_some_and(|(eye, room)| eye == self.eye.get() && room != size);
        if self.fitting.take() || resized {
            self.eye.set(all);
            self.fitted.set(Some((all, size)));
        }
        all
    }
}

/// Every card of columns in sight, from the upper left corner (of the cards,
/// if empty columns or rows before them leave too little room): the grid
/// takes what is left.
fn corner(frame: &Frame, size: (f32, f32)) -> Eye {
    let cards = frame.cards;
    let fits = |room: f32, low: f32, high: f32| match high <= room + 0.5 {
        true => (0., 1.),
        false => (-low, room / (high - low + AROUND)),
    };
    let (across, down) = (fits(size.0, cards.left, cards.right), fits(size.1, cards.top, cards.bottom));
    Eye { pan: (across.0, down.0), zoom: across.1.min(down.1).clamp(LEAST_FIT, 1.) }
}

impl<P: Copy + Eq + Hash> Eyes<P> {
    /// The section that fills the window.
    pub fn expanded(&self) -> Option<P> {
        self.expanded.as_ref().map(|expanded| expanded.part)
    }

    /// The same, if it is `part`.
    pub(super) fn filling(&self, part: P) -> Option<&Expanded<P>> {
        self.expanded.as_ref().filter(|expanded| expanded.part == part)
    }

    pub fn expand(&mut self, part: P) {
        (self.panning, self.carrying) = (None, None);
        self.expanded = Some(Expanded::new(part));
    }

    /// Back to the page, as it was; whether a section filled the window.
    pub fn collapse(&mut self) -> bool {
        let was = self.expanded.take().is_some();
        if was {
            (self.panning, self.carrying) = (None, None);
        }
        was
    }
}

/// Makes `part` fill the window, or goes back if it does.
pub(crate) fn toggle<V: Sections>(v: &mut V, part: V::Part, window: &mut Window, cx: &mut Context<V>) {
    match v.eyes().expanded() == Some(part) {
        true => {
            v.eyes_mut().collapse();
        }
        false => v.eyes_mut().expand(part),
    }
    // What had the keys may be out of sight now, but the section's own field.
    if !v.types_in(part, window, cx) {
        v.keys().clone().focus(window, cx);
    }
    cx.notify();
}

/// The key: the section last clicked in, the main deck before any is; or
/// back.
pub(crate) fn toggle_focused<V: Sections>(v: &mut V, window: &mut Window, cx: &mut Context<V>) {
    toggle(v, v.active_area(), window, cx);
}

/// Use the same centered steps as the buttons of the area on screen.
pub(crate) fn zoom_focused<V: Sections>(v: &mut V, closer: bool, cx: &mut Context<V>) {
    let part = v.active_area();
    let frame = v.eyes().frames.borrow().get(&part).copied();
    if let Some(frame) = frame {
        let eye = frame.step(v.eyes().of(part), closer);
        v.eyes_mut().set(part, eye);
        cx.notify();
    }
}

/// Escape while a section fills the window (an open menu took it before):
/// a drag ends, else none is selected, else it goes back. Whether one does.
pub(crate) fn escape<V: Sections>(v: &mut V, window: &mut Window, cx: &mut Context<V>) -> bool {
    if v.eyes().expanded().is_none() {
        return false;
    }
    let dragged = cx.stop_active_drag(window) | v.selecting_mut().stop_boxing() | v.eyes().is_held();
    if v.eyes().is_held() {
        let eyes = v.eyes_mut();
        (eyes.held, eyes.panning) = (false, None);
        eyes.settle(window, cx);
    }
    if !dragged {
        match v.selecting().is_empty() {
            true => {
                v.eyes_mut().collapse();
            }
            false => v.selecting_mut().clear(),
        }
    }
    cx.notify();
    true
}

/// The button beside the zoom's.
pub(super) fn button<V: Sections>(v: &V, part: V::Part, cx: &mut Context<V>) -> impl IntoElement + use<V> {
    let id = SharedString::from(format!("{}-expand", V::part_id(part)));
    let key = crate::keys::label("secondary-shift-enter");
    let (icon, text) = match v.eyes().expanded() == Some(part) {
        true => (IconName::Minimize2, format!("Back to normal ({key} or Esc)")),
        false => (IconName::Maximize2, format!("Fill the window ({key})")),
    };
    let icon = svg().path(icon.path()).flex_none().size(pt(14.)).text_color(theme::colors(cx).text);
    let press = cx.listener(move |v, _, window, cx| toggle(v, part, window, cx));
    let button = Button::new(id.clone()).ghost().xsmall().child(icon).on_click(press);
    div().id((id, 0usize)).child(button).tooltip(tip(text)).test_support()
}

/// The section's cards in the room there is, measured for the next frame,
/// and the drop spots while a card is dragged.
pub(super) fn body<V: Sections>(v: &V, part: V::Part, body: AnyElement, cx: &mut Context<V>) -> AnyElement {
    let Some(expanded) = v.eyes().filling(part) else { return body };
    let (this, room) = (cx.weak_entity(), expanded.room.clone());
    let measure = move |bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
        let high = f32::from(bounds.size.height);
        if room.replace(Some(high)) != Some(high) {
            let this = this.clone();
            window.defer(cx, move |_, cx| {
                this.update(cx, |_, cx| cx.notify()).ok();
            });
        }
    };
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .overflow_hidden()
        .child(canvas(measure, |_, _, _, _| {}).absolute().top_0().left_0().size_full())
        .child(div().absolute().top_0().left_0().w_full().child(body))
        .when(cx.has_active_drag(), |el| el.child(spots(v, part, cx)))
        .into_any_element()
}

/// The other sections, to drop on: a card goes where a drop on the section
/// itself puts it.
fn spots<V: Sections>(v: &V, part: V::Part, cx: &mut Context<V>) -> Div {
    let c = theme::colors(cx);
    let mut strip = div().absolute().left_0().right_0().bottom_0().h(pt(SPOTS - 6.)).flex().gap(pt(8.));
    for &to in V::PARTS.iter().filter(|&&to| to != part) {
        let spot = div()
            .id(SharedString::from(format!("{}-spot", V::part_id(to))))
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .whitespace_nowrap()
            .rounded(pt(5.))
            .border_1()
            .border_dashed()
            .border_color(c.text_muted)
            .bg(c.element_background)
            .text_color(c.text)
            .child(v.title(to))
            .drag_over::<Drag<V::Slot, V::Part>>(move |s, _, _, _| {
                s.bg(c.ghost_element_selected).border_color(c.text_accent)
            })
            .on_drop(cx.listener(move |v, drag: &Drag<V::Slot, V::Part>, window, cx| {
                let result = v.drop_drag(drag, to, &At::Section, window, cx);
                done(v, result, cx);
            }));
        strip = strip.child(V::more_drops(spot, to, At::Section, cx).test_support());
    }
    strip
}

/// The view with nothing but `section`: the deck's `name` and what it is
/// `of` above it, with what the window's hidden bars would say (`true`: a
/// problem), then `lines`, the view's own notices.
pub(crate) fn page<V: Sections>(
    v: &V,
    (name, of): (String, String),
    said: Option<(String, bool)>,
    lines: Option<AnyElement>,
    section: impl IntoElement,
    cx: &mut Context<V>,
) -> Stateful<Div> {
    let c = theme::colors(cx);
    let said = said.filter(|said| !said.0.is_empty()).map(|(text, wrong)| {
        div()
            .debug_selector(|| "expanded-said".into())
            // Whole, on as many lines as it takes.
            .flex_1()
            .min_w_0()
            .text_right()
            .text_color(if wrong { c.error } else { c.text })
            .child(text)
    });
    // A long name leaves room for what is said.
    let short = || div().flex_none().max_w(relative(0.3)).overflow_hidden().whitespace_nowrap().text_ellipsis();
    let title = div()
        .debug_selector(|| "expanded-title".into())
        .flex()
        .flex_none()
        .items_start()
        .gap(pt(8.))
        .px(pt(16.))
        .pt(pt(8.))
        .text_size(theme::TEXT_UI_SM_SIZE)
        .text_color(c.text_muted)
        .child(short().text_color(c.text).font_weight(FontWeight::SEMIBOLD).child(name))
        .when(!of.is_empty(), |el| el.child(short().child(of)))
        .children(said);
    let section = div().flex().flex_col().flex_1().min_h_0().px(pt(16.)).pt(pt(6.)).pb(pt(12.)).child(section);
    let content = div().flex().flex_col().size_full().child(title).children(lines).child(section);
    let el = div().id("deck-expanded").debug_selector(|| "deck-expanded".into()).size_full().min_h_0();
    super::select::surface(v, el, content, cx)
}

/// Whether the key may act: not under an open menu.
pub(crate) fn free_to(window: &Window) -> bool {
    !menu_open(window)
}

#[cfg(test)]
mod tests {
    // Not `super::*`: its `gpui_kit::*` would make `#[test]` gpui's own.
    use super::super::eye::{Area, Eye, Eyes, Frame};
    use super::{Expanded, SPOTS};

    fn frame(size: (f32, f32), right: f32, bottom: f32, columns: bool) -> Frame {
        let cards = Area { left: 0., top: 0., right, bottom };
        Frame { size, cards, reach: cards, columns }
    }

    #[test]
    fn every_card_shows_over_the_drop_spots_and_never_larger_than_at_100() {
        for columns in [true, false] {
            for (right, bottom) in [(300., 200.), (900., 2000.), (6000., 300.), (6000., 9000.), (1000., 600.)] {
                let expanded = Expanded::new(0u8);
                let eye = expanded.fit(&frame((1000., 600.), right, bottom, columns), false);
                assert!(eye.zoom <= 1. && expanded.eye.get() == eye);
                let shows = |low: f32, high: f32, pan: f32, room: f32| {
                    (low + pan) * eye.zoom >= -0.5 && (high + pan) * eye.zoom <= room + 0.5
                };
                assert!(shows(0., right, eye.pan.0, 1000.), "{right} {bottom}: {eye:?}");
                assert!(shows(0., bottom, eye.pan.1, 600. - SPOTS), "{right} {bottom}: {eye:?}");
            }
        }
    }

    #[test]
    fn a_window_resized_shows_them_all_again_until_it_is_panned() {
        let expanded = Expanded::new(0u8);
        let at = |size| frame(size, 2000., 500., true);
        let first = expanded.fit(&at((1000., 600.)), false);
        // Dragging takes the strip of the spots, and changes nothing.
        expanded.fit(&at((1000., 600. - SPOTS)), true);
        assert_eq!(expanded.eye.get(), first);
        let larger = expanded.fit(&at((1500., 600.)), false);
        assert!(expanded.eye.get() == larger && larger.zoom > first.zoom);
        let mine = Eye { pan: (-50., 0.), zoom: 1. };
        expanded.eye.set(mine);
        expanded.fit(&at((1200., 600.)), false);
        assert_eq!(expanded.eye.get(), mine);
    }

    #[test]
    fn the_pages_own_view_comes_back() {
        let mut eyes = Eyes::<u8>::default();
        let (page, other) = (Eye { pan: (-9., 4.), zoom: 0.8 }, Eye { pan: (1., 1.), zoom: 2. });
        eyes.set(0, page);
        eyes.expand(0);
        assert_eq!(eyes.of(0), Eye::default());
        eyes.set(0, other);
        assert_eq!((eyes.of(0), eyes.of(1)), (other, Eye::default()));
        assert!(eyes.collapse() && !eyes.collapse());
        assert_eq!(eyes.of(0), page);
        // Another deck: neither.
        eyes.expand(0);
        eyes.reset();
        assert_eq!((eyes.expanded(), eyes.of(0)), (None, Eye::default()));
    }

    #[test]
    fn a_free_section_filled_grows_for_what_was_dropped_there() {
        let mut eyes = Eyes::<u8>::default();
        assert_eq!(eyes.height(0, 300., 5), 300.);
        eyes.expand(0);
        eyes.collapse();
        assert_eq!(eyes.height(0, 500., 5), 300., "nothing was dropped: as it was");
        eyes.expand(0);
        eyes.dropping(0);
        eyes.collapse();
        assert_eq!(eyes.height(0, 800., 5), 800.);
    }
}
