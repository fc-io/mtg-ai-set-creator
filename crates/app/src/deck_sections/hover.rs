//! The card under the pointer, large, beside the pointer: for a deck
//! builder whose sidebar, which shows it otherwise, is hidden. Only the
//! card's image, clearly larger than the card pointed at, and turned to
//! be read if it lies on its side; it takes no clicks and no hovers.
use card::faces::{CardLayout, SplitKind};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// Between the pointer and the card, and the card and the window's edge.
const GAP: f32 = 18.;
const MARGIN: f32 = 8.;
/// A card's height by its width.
const TALL: f32 = 1039. / 744.;
/// Between the two sides of a double-faced card.
const BETWEEN: f32 = 6.;
/// How wide the card is: this many times the one pointed at, and at least
/// so many points at 100%, which reads well.
const LARGER: f32 = 1.6;
const READABLE: f32 = 300.;
/// One not this much larger than the card pointed at isn't shown.
const WORTH: f32 = 1.15;

/// How wide the card is by the one pointed at, `drawn` wide.
fn wanted(drawn: f32, zoom: f32) -> f32 {
    (drawn * LARGER).max(READABLE * zoom)
}

/// Whether side `side` of `card` is printed on its side: a split card and
/// a Room, a battle's front.
pub(crate) fn lies(card: &card::Card, side: usize) -> bool {
    match card.card_layout() {
        CardLayout::Split => card.split_kind() != SplitKind::Aftermath,
        CardLayout::Battle => side == 0,
        _ => false,
    }
}

/// Where the card goes, how wide an upright side of it is, and whether its
/// sides lie one under the other.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Beside {
    at: Point<Pixels>,
    each: f32,
    under: bool,
}

/// Where a card, `wanted` wide or less, goes in a `window` with the pointer
/// `at`: right of it, or left of it where only that has the room; all of
/// it in the window and never under the pointer. `lying` says of each side
/// whether it is turned a quarter.
fn beside(at: Point<Pixels>, wanted: f32, lying: &[bool], window: Size<Pixels>) -> Beside {
    let (x, y) = (f32::from(at.x), f32::from(at.y));
    let (across, down) = (f32::from(window.width), f32::from(window.height) - 2. * MARGIN);
    let (right, left) = (across - x - GAP - MARGIN, x - GAP - MARGIN);
    let between = BETWEEN * lying.len().saturating_sub(1) as f32;
    // By the width of an upright side.
    let boxes = lying.iter().map(|&lying| if lying { (TALL, 1.) } else { (1., TALL) });
    let sum = boxes.clone().fold((0., 0.), |sum, one| (sum.0 + one.0, sum.1 + one.1));
    let most = boxes.fold((0f32, 0f32), |most, one| (most.0.max(one.0), most.1.max(one.1)));
    // Beside each other, or one under the other.
    let ways = [(false, sum.0, between, most.1, 0.), (true, most.0, 0., sum.1, between)];
    let fits = ways.map(|(under, wide, more_wide, tall, more_tall)| {
        let to_right = right >= wanted * wide + more_wide || right >= left;
        let room = if to_right { right } else { left };
        let each = wanted.min((room - more_wide) / wide).min((down - more_tall) / tall).floor().max(1.);
        let (width, height) = (each * wide + more_wide, each * tall + more_tall);
        let left = if to_right { x + GAP } else { x - GAP - width };
        let top = (y - height / 2.).min(MARGIN + down - height).max(MARGIN);
        Beside { at: point(px(left), px(top)), each, under }
    });
    if fits[1].each > fits[0].each { fits[1] } else { fits[0] }
}

/// `card` beside the pointer, which is on one `drawn` wide; none if a
/// larger one has no room. `view` is drawn again as the pointer moves;
/// `slot` names it among the images.
pub(crate) fn popup<V: Render>(
    view: &WeakEntity<V>,
    (card, meta, root): (&card::Card, &card::SetMeta, &std::path::Path),
    drawn: f32,
    slot: &str,
    window: &mut Window,
    cx: &mut App,
) -> Option<Deferred> {
    if cx.has_active_drag() {
        return None;
    }
    let lying: Vec<bool> = (0..card.sides().clamp(1, 2)).map(|side| lies(card, side)).collect();
    let wanted = wanted(drawn, crate::zoom::get(cx));
    let place = beside(window.mouse_position(), wanted, &lying, window.viewport_size());
    if place.each < drawn * WORTH {
        return None;
    }
    let mut images = div().flex().items_start().gap(px(BETWEEN)).when(place.under, |el| el.flex_col());
    for (side, &lying) in lying.iter().enumerate() {
        let (width, slot) = (px(place.each), format!("{slot}-{side}"));
        let turns = u8::from(lying);
        images = images
            .child(crate::card_image::play::view_side_turned(card, meta, root, width, side, turns, slot, window, cx));
    }
    let view = view.clone();
    let follow = canvas(
        |_, _, _| (),
        move |_, _, window, _| {
            window.on_mouse_event(move |_: &MouseMoveEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture {
                    view.update(cx, |_, cx| cx.notify()).ok();
                }
            });
        },
    );
    let shown = images.debug_selector(|| "card-popup".into()).shadow_lg();
    Some(deferred(anchored().position(place.at).child(shown.child(follow.absolute().size_0()))))
}

#[cfg(test)]
mod tests {
    use super::{GAP, MARGIN, TALL, beside, wanted};
    use gpui_kit::{point, px, size};

    /// The card as (left, top, right, bottom), and an upright side's width.
    fn shown(x: f32, y: f32, wanted: f32, lying: &[bool]) -> ((f32, f32, f32, f32), f32) {
        let place = beside(point(px(x), px(y)), wanted, lying, size(px(1000.), px(700.)));
        let (left, top) = (f32::from(place.at.x), f32::from(place.at.y));
        let sides = lying.iter().map(|&lying| if lying { (TALL, 1.) } else { (1., TALL) });
        let (mut wide, mut tall) = (0f32, 0f32);
        for (i, (w, h)) in sides.enumerate() {
            let (w, h, gap) = (w * place.each, h * place.each, if i > 0 { 6. } else { 0. });
            (wide, tall) = if place.under { (wide.max(w), tall + h + gap) } else { (wide + w + gap, tall.max(h)) };
        }
        ((left, top, left + wide, top + tall), place.each)
    }

    #[test]
    fn the_card_is_whole_and_never_under_the_pointer() {
        for lying in [vec![false], vec![true], vec![false, false], vec![true, false]] {
            for x in (0..=1000).step_by(10) {
                for y in (0..=700).step_by(10) {
                    let (x, y) = (x as f32, y as f32);
                    let ((left, top, right, bottom), _) = shown(x, y, 300., &lying);
                    assert!(left >= MARGIN - 0.1 && right <= 1000. - MARGIN + 0.1, "{x} {y}: {left} {right}");
                    assert!(top >= MARGIN - 0.1 && bottom <= 700. - MARGIN + 0.1, "{x} {y}: {top} {bottom}");
                    assert!(left >= x + GAP - 0.1 || right <= x - GAP + 0.1, "{x} {y}: under the pointer");
                }
            }
        }
    }

    #[test]
    fn it_turns_to_the_left_near_the_right_edge_and_is_centered_on_the_pointer() {
        let ((left, top, _, bottom), each) = shown(300., 350., 300., &[false]);
        assert_eq!((left, each), (318., 300.));
        assert!(((top + bottom) / 2. - 350.).abs() < 1.);
        assert_eq!(shown(900., 350., 300., &[false]).0.2, 882.);
        // Two sides that would be small beside each other lie one under the other.
        let (_, each) = shown(560., 350., 300., &[false, false]);
        assert!(each > 240., "{each}");
    }

    #[test]
    fn it_is_larger_than_the_card_pointed_at_and_readable() {
        assert_eq!((wanted(100., 1.), wanted(165., 1.), wanted(250., 1.)), (300., 300., 400.));
        assert_eq!((wanted(330., 2.), wanted(40., 1.)), (600., 300.), "it follows the app's zoom");
    }
}
