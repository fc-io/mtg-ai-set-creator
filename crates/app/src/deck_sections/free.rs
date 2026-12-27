//! A free section ([`Sort::Free`](card::deck_columns::Sort::Free)): each
//! card where it was put, whole; a card dropped anywhere on it lands
//! there.
use super::{At, Drag, Nth, Place, Sections, done, select, tile};
use crate::{theme, ui::note, zoom::pt};
use gpui_kit::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// Where each free section's cards were last drawn, by section ID.
pub(crate) type FreeBounds = Rc<RefCell<HashMap<&'static str, Bounds<Pixels>>>>;

/// Where the pointer is in the free section `pid`, in points at 100%,
/// for a card `width` wide held by its middle top.
pub(super) fn point(bounds: Option<&FreeBounds>, pid: &str, width: f32, window: &Window, cx: &App) -> (f32, f32) {
    let z = crate::zoom::get(cx);
    let bounds = bounds.and_then(|bounds| bounds.borrow().get(pid).copied()).unwrap_or_default();
    let at = window.mouse_position() - bounds.origin;
    ((f32::from(at.x) - width / 2.) / z, (f32::from(at.y) - 12. * z) / z)
}

/// A free section's field: `places` are its cards and where each sits,
/// in points from its top left at 100%.
pub(crate) fn free<V: Sections>(
    v: &V,
    places: &[(V::Slot, f32, f32)],
    part: V::Part,
    width: f32,
    window: &mut Window,
    cx: &mut Context<V>,
) -> AnyElement {
    let c = theme::colors(cx);
    let z = crate::zoom::get(cx);
    let pid = V::part_id(part);
    let full = f32::from(crate::card_image::height_for(px(width)));
    let bottom = places.iter().map(|(_, _, y)| y * z + full).fold(full, f32::max);
    let mut field =
        div().relative().w_full().h(px(bottom + 24. * z)).rounded(pt(5.)).border_1().border_color(c.border_variant);
    // What each child is, to know where the cards are drawn.
    let mut copies = Vec::new();
    if let Some(bounds) = v.free_bounds().cloned() {
        field = field.child(
            canvas(
                move |b, _, _| {
                    bounds.borrow_mut().insert(pid, b);
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        );
        copies.push(None);
    }
    if places.is_empty() {
        field = field.child(div().p_3().child(note("Drop cards anywhere here", cx)));
        copies.push(None);
    }
    let mut nth = Nth(HashMap::new());
    for (slot, x, y) in places {
        // A card dropped on another lands over it.
        let place = Place { at: At::Free { width }, nth: nth.next(slot), strip: None };
        copies.push(Some((part, slot.clone(), place.nth)));
        let tile = tile(v, part, slot, place, width, window, cx);
        field = field.child(div().absolute().left(px(x * z)).top(px(y * z)).child(tile));
    }
    let field = select::note_tiles(v, field, copies)
        .id(SharedString::from(format!("{pid}-free")))
        .drag_over::<Drag<V::Slot, V::Part>>(move |s, _, _, _| s.bg(c.ghost_element_hover))
        .on_drop(cx.listener(move |v, drag: &Drag<V::Slot, V::Part>, window, cx| {
            let result = v.drop_drag(drag, part, At::Free { width }, window, cx);
            cx.stop_propagation();
            done(v, result, cx);
        }));
    V::more_drops(field, part, At::Free { width }, cx).test_support().into_any_element()
}
