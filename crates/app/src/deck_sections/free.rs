//! A free section ([`Sort::Free`](card::deck_columns::Sort::Free)): each
//! card where it was put, whole; a card dropped anywhere on it lands
//! there.
use super::{At, Drag, Grab, Nth, Place, Sections, done, ghost, select, tile};
use crate::{theme, ui::note, zoom::pt};
use gpui_kit::*;
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

/// A free section as drawn once (a deck may show in two panes): what turns
/// the pointer's place into its cards' places.
#[derive(Clone)]
pub(crate) struct Field {
    /// Where its points begin, in the window.
    origin: Rc<Cell<Point<Pixels>>>,
    /// Pixels to a point of its.
    scale: f32,
    /// How wide its cards are drawn.
    width: f32,
}

impl Field {
    /// Where a card held as `grab` has it lies, let go here: where its
    /// ghost is. To the tenth of a point, as files have it.
    pub fn place(&self, grab: &Grab, window: &Window) -> (f32, f32) {
        let at = grab.lies(self.width, window) - self.origin.get();
        let point = |at: Pixels| (f32::from(at) / self.scale * 10.).round() / 10.;
        (point(at.x), point(at.y))
    }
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
    let drawn = Field { origin: Default::default(), scale: z, width };
    let origin = drawn.origin.clone();
    let note_field = canvas(
        move |bounds, window, cx| {
            origin.set(bounds.origin);
            let shown = bounds.intersect(&window.content_mask().bounds);
            if cx.has_active_drag() && shown.contains(&window.mouse_position()) {
                ghost::over_free(width, cx);
            }
        },
        |_, _, _, _| {},
    );
    field = field.child(note_field.absolute().size_full());
    copies.push(None);
    if places.is_empty() {
        field = field.child(div().p_3().child(note("Drop cards anywhere here", cx)));
        copies.push(None);
    }
    let mut nth = Nth(HashMap::new());
    for (slot, x, y) in places {
        // A card dropped on another lands over it.
        let place = Place { at: At::Free(drawn.clone()), nth: nth.next(slot), strip: None };
        copies.push(Some((part, slot.clone(), place.nth)));
        let tile = tile(v, part, slot, place, width, window, cx);
        field = field.child(div().absolute().left(px(x * z)).top(px(y * z)).child(tile));
    }
    let at = At::Free(drawn.clone());
    let field = select::note_tiles(v, field, copies)
        .id(SharedString::from(format!("{pid}-free")))
        .drag_over::<Drag<V::Slot, V::Part>>(move |s, _, _, _| s.bg(c.ghost_element_hover))
        .on_drop(cx.listener(move |v, drag: &Drag<V::Slot, V::Part>, window, cx| {
            let result = v.drop_drag(drag, part, &at, window, cx);
            cx.stop_propagation();
            done(v, result, cx);
        }));
    V::more_drops(field, part, At::Free(drawn), cx).test_support().into_any_element()
}
