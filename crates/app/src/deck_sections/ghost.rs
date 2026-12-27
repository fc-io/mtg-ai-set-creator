//! What follows the pointer while dragging: the card itself, or of several
//! a small stack of the first with how many there are.
use super::Sections;
use crate::{theme, zoom::pt};
use gpui_kit::*;
use std::path::PathBuf;

/// A card as it is drawn, with its set's settings and folder.
pub(crate) type Look = (card::Card, card::SetMeta, PathBuf);

/// The most cards a stack shows.
pub(crate) const STACK: usize = 3;
/// How wide each is, in points at 100%.
const STACK_WIDTH: f32 = 90.;

pub(crate) struct Ghost {
    /// The first [`STACK`] of the cards.
    cards: Vec<Look>,
    count: usize,
    width: f32,
    /// How far the card is moved from where the dragged element was.
    shift: Point<Pixels>,
}

impl Ghost {
    /// `count` dragged cards, the first of them `cards`, grabbed at
    /// `offset` of a card `width` wide.
    pub(super) fn of_cards<V: Sections>(cards: Vec<Look>, count: usize, width: f32, offset: Point<Pixels>) -> Self {
        let shift = if V::LOOK.ghost_at_grab || count > 1 { below_right(offset) } else { Point::default() };
        Self { cards, count, width: width * V::LOOK.ghost_scale, shift }
    }

    /// The land of an icon grabbed at `offset`: below the pointer's right
    /// as a grabbed card, or held by its middle top, as [`Sections::free_point`]
    /// places it.
    pub(super) fn from_icon<V: Sections>(card: Option<Look>, width: f32, offset: Point<Pixels>, z: f32) -> Self {
        let width = width * V::LOOK.ghost_scale;
        let held = point(offset.x - px(width / 2.), offset.y - px(12. * z));
        let shift = if V::LOOK.ghost_at_grab { below_right(offset) } else { held };
        Self { cards: card.into_iter().collect(), count: 1, width, shift }
    }
}

/// A little below the pointer's right, so the line or column the card
/// would land in stays in sight.
pub(crate) fn below_right(offset: Point<Pixels>) -> Point<Pixels> {
    point(offset.x + px(14.), offset.y + px(14.))
}

impl Render for Ghost {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = match self.cards.as_slice() {
            [] if self.count < 2 => div(),
            [card, ..] if self.count < 2 => {
                let image = crate::card_image::view(&card.0, &card.1, &card.2, px(self.width), "deck-drag", window, cx);
                div().opacity(0.85).shadow_lg().child(image)
            }
            cards => stack(cards, self.count, window, cx),
        };
        div().child(shown.relative().left(self.shift.x).top(self.shift.y))
    }
}

/// `count` cards as a small stack, the first of them on top, with their
/// number.
pub(crate) fn stack(cards: &[Look], count: usize, window: &mut Window, cx: &mut App) -> Div {
    let c = theme::colors(cx);
    let width = crate::zoom::scaled(px(STACK_WIDTH), cx);
    let step = px(6.);
    let behind = STACK.min(count) - 1;
    let mut all =
        div().relative().w(width + step * behind as f32).h(crate::card_image::height_for(width) + step * behind as f32);
    for i in (0..=behind).rev() {
        let place = div().absolute().left(step * i as f32).top(step * i as f32).shadow_md().rounded(px(5.));
        all = all.child(match cards.get(i) {
            Some((card, meta, root)) => {
                place.child(crate::card_image::view(card, meta, root, width, format!("deck-drag-{i}"), window, cx))
            }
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
