//! A free section ([`Spread::Free`](card::deck_columns::Spread::Free)): each
//! card where it was put, whole; a card dropped anywhere on it lands
//! there. One partly outside is cut off at the section's edge, and panning
//! shows the rest.
use super::columns::empty_height;
use super::eye::{Area, Frame, Seen, frame};
use super::{At, Drag, Grab, Nth, Place, Sections, done, ghost, select, tile};
use crate::{theme, ui::note, zoom::pt};
use gpui_kit::*;
use std::collections::HashMap;

/// A free section as drawn once (a deck may show in two panes): what turns
/// the pointer's place into its cards' places.
#[derive(Clone)]
pub(crate) struct Field {
    seen: Seen,
    /// How wide its cards are drawn.
    width: f32,
}

impl Field {
    /// Where a card held as `grab` has it lies, let go here: where its
    /// ghost is. To the tenth of a point, as files have it.
    pub fn place(&self, grab: &Grab, window: &Window) -> (f32, f32) {
        let at = grab.lies(self.width, window) - self.seen.bounds.get().origin;
        let pan = self.seen.eye.pan;
        let point = |at: Pixels, pan: f32| ((f32::from(at) / self.seen.scale - pan) * 10.).round() / 10.;
        (point(at.x, pan.0), point(at.y, pan.1))
    }
}

/// A free section's field, in `room`: `places` are its cards and where each
/// sits, in points from its top left at 100%; `sorted`: its sort put them
/// there, for this width. `page` is how wide the cards of columns are: an
/// empty section is as high as it is in columns.
pub(crate) fn free<V: Sections>(
    v: &V,
    places: &[(V::Slot, f32, f32)],
    part: V::Part,
    ((room, width, page), sorted): ((f32, f32, f32), bool),
    window: &mut Window,
    cx: &mut Context<V>,
) -> AnyElement {
    let c = theme::colors(cx);
    let z = crate::zoom::get(cx);
    let pid = V::part_id(part);
    let card = (width / z, f32::from(crate::card_image::height_for(px(width))) / z);
    let whole = |x: f32, y: f32| Area { left: x, top: y, right: x + card.0, bottom: y + card.1 };
    let cards = places.iter().map(|(_, x, y)| whole(*x, *y)).reduce(Area::with).unwrap_or_default();
    let height = match v.eyes().filling(part) {
        Some(expanded) => expanded.height(z, cx) / z,
        None if places.is_empty() => {
            // What is dropped on it has the room of a whole card.
            v.eyes().height_sorted(part, card.1 + 24., 0);
            empty_height(f32::from(crate::card_image::height_for(px(page))), part == V::PARTS[0]) / z
        }
        None if sorted => v.eyes().height_sorted(part, cards.bottom.max(card.1) + 24., places.len()),
        None => v.eyes().height(part, cards.bottom.max(card.1) + 24., places.len()),
    };
    let seen = Seen::new(v, part, Frame { size: (room / z, height), cards, reach: cards, columns: false }, width, cx);
    let width = width * seen.eye.zoom;
    let drawn = Field { seen: seen.clone(), width };
    let bounds = seen.bounds.clone();
    let note_field = canvas(
        move |_, window, cx| {
            let shown = bounds.get().intersect(&window.content_mask().bounds);
            if cx.has_active_drag() && shown.contains(&window.mouse_position()) {
                ghost::over_free(width, cx);
            }
        },
        |_, _, _, _| {},
    );
    let mut field = div().absolute().top_0().left_0().size_full();
    field = field.rounded(pt(5.)).border_1().border_color(c.border_variant).child(note_field.absolute());
    // What each child is, to know where the cards are drawn.
    let mut copies = vec![None];
    if places.is_empty() {
        field = field.child(div().p_3().child(note("Drop cards anywhere here", cx)));
        copies.push(None);
    }
    let mut nth = Nth(HashMap::new());
    for (slot, x, y) in places {
        let nth = nth.next(slot);
        if !seen.shows(whole(*x, *y)) {
            continue;
        }
        // A card dropped on another lands over it.
        let place = Place { at: At::Free(drawn.clone()), nth, strip: None, zoom: seen.scale };
        copies.push(Some((part, slot.clone(), place.nth)));
        let tile = tile(v, part, slot, place, width, window, cx);
        // Inside the field's border, which is drawn over the frame's edge.
        let (left, top) = seen.at(*x, *y);
        field = field.child(div().absolute().left(left - px(1.)).top(top - px(1.)).child(tile));
    }
    let at = At::Free(drawn.clone());
    let field = select::note_tiles(v, field, copies, seen.bounds.clone())
        .id(SharedString::from(format!("{pid}-free")))
        .drag_over::<Drag<V::Slot, V::Part>>(move |s, _, _, _| s.bg(c.ghost_element_hover))
        .on_drop(cx.listener(move |v, drag: &Drag<V::Slot, V::Part>, window, cx| {
            let result = v.drop_drag(drag, part, &at, window, cx);
            cx.stop_propagation();
            done(v, result, cx);
        }));
    let field = V::more_drops(field, part, At::Free(drawn), cx).test_support();
    frame(v, part, &seen, field, height * z, cx)
}
