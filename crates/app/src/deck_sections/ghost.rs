//! What follows the pointer while dragging: the card itself, or of several
//! a small stack of the first with how many there are.
//!
//! Where a dragged card is held ([`Grab`]) is one record that the ghost is
//! drawn by and a drop in a free section placed by, so that the card lands
//! where the ghost was. Over a free section the ghost is as wide as the
//! cards there ([`over_free`]).
use super::Sections;
use crate::{theme, zoom::pt};
use gpui_kit::*;
use std::path::PathBuf;

/// A card as it is drawn, with its set's settings and folder.
pub(crate) type Look = (card::Card, card::SetMeta, PathBuf);

/// Where the pointer took a dragged card.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Grab {
    /// From the top left of the element dragged: GPUI draws the ghost that
    /// far from the pointer.
    pub offset: Point<Pixels>,
    /// From the card's top left, of a card this `width`.
    pub at: Point<Pixels>,
    pub width: f32,
}

impl Grab {
    /// `offset` into an element that is the card, `width` wide.
    pub fn card(offset: Point<Pixels>, width: f32) -> Self {
        Self { offset, at: offset, width }
    }

    /// How far the pointer is from the top left of the card drawn `width`
    /// wide: at the same spot of the card.
    pub fn held(&self, width: f32) -> Point<Pixels> {
        if self.width > 0. { self.at * (width / self.width) } else { self.at }
    }

    /// How far the card, drawn `width` wide, is moved from where GPUI draws
    /// the ghost.
    fn shift(&self, width: f32) -> Point<Pixels> {
        self.offset - self.held(width)
    }

    /// Where the top left of the ghost `width` wide is drawn now, on the
    /// screen's own pixels as GPUI puts it there.
    pub fn lies(&self, width: f32, window: &Window) -> Point<Pixels> {
        let element = window.pixel_snap_point(window.mouse_position() - self.offset);
        element + window.pixel_snap_point(self.shift(width))
    }
}

/// How wide the cards are of the free section under the pointer, as its
/// field notes while a drag is drawn: the ghost, drawn after all else,
/// takes it.
#[derive(Default)]
struct OverFree(Option<f32>);

impl Global for OverFree {}

/// The pointer drags over a free section, whose cards are `width` wide.
pub(super) fn over_free(width: f32, cx: &mut App) {
    cx.default_global::<OverFree>().0 = Some(width);
}

/// The width a ghost is drawn in now, `usual` but over a free section, and
/// how far it is moved.
pub(crate) fn placed(grab: &Grab, usual: f32, cx: &mut App) -> (f32, Point<Pixels>) {
    let width = cx.default_global::<OverFree>().0.take().unwrap_or(usual);
    (width, grab.shift(width))
}

/// The most cards a stack shows.
pub(crate) const STACK: usize = 3;
/// How wide each is, in points at 100%.
const STACK_WIDTH: f32 = 90.;

pub(crate) struct Ghost {
    /// The first [`STACK`] of the cards.
    cards: Vec<Look>,
    count: usize,
    grab: Grab,
    /// Its look: the card at this share of its width, and held where it
    /// was grabbed (else to the pointer's lower right).
    scale: f32,
    at_grab: bool,
}

impl Ghost {
    /// `count` dragged cards, the first of them `cards`, held as `grab`
    /// has it.
    pub(super) fn new<V: Sections>(cards: Vec<Look>, count: usize, grab: Grab) -> Self {
        Self { cards, count, grab, scale: V::LOOK.ghost_scale, at_grab: !V::LOOK.ghost_below }
    }
}

/// A little below the pointer's right, so the line or column the card
/// would land in stays in sight.
pub(crate) fn below_right(offset: Point<Pixels>) -> Point<Pixels> {
    point(offset.x + px(14.), offset.y + px(14.))
}

impl Render for Ghost {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (mut width, mut shift) = placed(&self.grab, self.grab.width * self.scale, cx);
        if !self.at_grab {
            shift = below_right(self.grab.offset);
            if self.count > 1 {
                width = f32::from(crate::zoom::scaled(px(STACK_WIDTH), cx));
            }
        }
        let shown = match self.cards.as_slice() {
            [] if self.count < 2 => div(),
            [card, ..] if self.count < 2 => {
                let image =
                    crate::card_image::play::view(&card.0, &card.1, &card.2, px(width), "deck-drag", window, cx);
                div().opacity(0.85).shadow_lg().child(image)
            }
            cards => stack(cards, self.count, px(width), window, cx),
        };
        // The card itself, the first of a stack, for tests.
        div().child(shown.debug_selector(|| "deck-ghost".into()).relative().left(shift.x).top(shift.y))
    }
}

/// `count` cards as a small stack, the first of them on top, with their
/// number, each `width` wide. The first is at its top left.
pub(crate) fn stack(cards: &[Look], count: usize, width: Pixels, window: &mut Window, cx: &mut App) -> Div {
    let c = theme::colors(cx);
    let step = px(6.);
    let behind = STACK.min(count) - 1;
    let mut all =
        div().relative().w(width + step * behind as f32).h(crate::card_image::height_for(width) + step * behind as f32);
    for i in (0..=behind).rev() {
        let place = div().absolute().left(step * i as f32).top(step * i as f32).shadow_md().rounded(px(5.));
        all = all.child(match cards.get(i) {
            Some((card, meta, root)) => place.child(crate::card_image::play::view(
                card,
                meta,
                root,
                width,
                format!("deck-drag-{i}"),
                window,
                cx,
            )),
            // One that can't be drawn.
            None => place
                .w(width)
                .h(crate::card_image::height_for(width))
                .bg(c.element_background)
                .border_1()
                .border_color(c.border),
        });
    }
    let number = div()
        .debug_selector(move || format!("dragging {count}"))
        .absolute()
        .top(px(-8.))
        .left(px(-8.))
        .min_w(pt(22.))
        .px_1p5()
        .rounded_full()
        .bg(c.text_accent)
        .text_color(c.editor_background)
        .text_size(theme::TEXT_UI_SIZE)
        .font_weight(FontWeight::BOLD)
        .text_center()
        .child(count.to_string());
    all.child(number)
}
