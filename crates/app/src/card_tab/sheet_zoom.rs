//! The size of the print run and booster tabs' Preview: a page as wide as
//! the pane (but never a card narrower than [`READABLE`]), times the
//! window's zoom ([`crate::zoom`]), so at 100% a page fills the pane and
//! zoomed out several pages sit side by side.

use gpui_kit::*;

/// A card's width before the pane is measured.
pub const BASE_WIDTH: Pixels = px(240.);
/// The narrowest card a page across the pane shows at 100%; a narrower
/// pane scrolls sideways.
pub const READABLE: Pixels = px(240.);

/// A card's width at `zoom`, given the widest that fits a page across the
/// pane (`None` before the pane is measured).
pub fn card_width(fit: Option<Pixels>, zoom: f32) -> Pixels {
    fit.unwrap_or(BASE_WIDTH).max(READABLE) * zoom
}

/// How many pages fit side by side in `room` across, each `page` wide
/// with `gap` between: at least one.
pub fn pages_across(room: Pixels, page: Pixels, gap: Pixels) -> usize {
    if page <= px(0.) {
        return 1;
    }
    (((room + gap) / (page + gap)).floor() as usize).max(1)
}

#[cfg(test)]
mod tests {
    use super::{BASE_WIDTH, READABLE, card_width, pages_across};
    use gpui_kit::px;

    #[test]
    fn a_page_fills_the_pane_times_the_zoom() {
        // A wide pane: a page across it.
        assert_eq!(card_width(Some(px(330.)), 1.), px(330.));
        assert_eq!(card_width(Some(px(330.)), 1.5), px(495.));
        assert_eq!(card_width(Some(px(330.)), 0.5), px(165.));
        // A narrow one: never smaller than readable at 100% (the pane scrolls).
        assert_eq!(card_width(Some(px(120.)), 1.), READABLE);
        assert_eq!(card_width(None, 1.), BASE_WIDTH);
    }

    #[test]
    fn pages_wrap_to_the_room() {
        assert_eq!(pages_across(px(800.), px(300.), px(48.)), 2);
        assert_eq!(pages_across(px(200.), px(300.), px(48.)), 1);
        assert_eq!(pages_across(px(2000.), px(300.), px(48.)), 5);
    }
}
