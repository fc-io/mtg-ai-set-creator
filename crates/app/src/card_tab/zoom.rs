//! The card preview's size: [`BASE_WIDTH`] (about a real card's size on
//! a screen), or less in a pane too narrow or short for it ([`fit_width`]),
//! times the window's zoom ([`crate::zoom`]). At 100% the card is never
//! larger than its pane; zoomed in, it can be, and the pane scrolls.

use gpui_kit::*;

/// A card's width at 100% in a pane with room for it.
pub const BASE_WIDTH: Pixels = px(360.);
/// The space round the preview's card, each side.
pub const PADDING: Pixels = px(32.);
/// A card's height over its width (63 × 88 mm).
pub const ASPECT: f32 = 88. / 63.;
/// The smallest card a fit shrinks to.
const MIN_FIT: Pixels = px(48.);

/// The widest card (its upright width) that fits `room` with [`PADDING`]
/// round it, turned `turns` quarters.
pub fn fit_width(room: Size<Pixels>, turns: u8) -> Pixels {
    let wide = room.width - PADDING * 2.;
    let tall = room.height - PADDING * 2.;
    // On its side, the card's width runs down the pane.
    let (wide, tall) = if super::rotation::sideways(turns) { (tall, wide) } else { (wide, tall) };
    wide.min(tall / ASPECT).max(MIN_FIT)
}

/// How wide something `base` wide at 100% is shown at `zoom` when no more
/// than `fit` fits (`None` when it isn't measured yet): the fit, up to
/// `base`, times the zoom.
pub fn shown(base: Pixels, zoom: f32, fit: Option<Pixels>) -> Pixels {
    fit.map_or(base, |fit| base.min(fit)) * zoom
}

#[cfg(test)]
mod tests {
    use super::{ASPECT, BASE_WIDTH, MIN_FIT, fit_width, shown};
    use gpui_kit::{px, size};

    #[test]
    fn a_wide_pane_shows_the_base_width_times_the_zoom() {
        let fit = fit_width(size(px(1200.), px(900.)), 0);
        assert_eq!(shown(BASE_WIDTH, 1., Some(fit)), px(360.));
        assert_eq!(shown(BASE_WIDTH, 0.5, Some(fit)), px(180.));
        assert_eq!(shown(BASE_WIDTH, 1.5, Some(fit)), px(540.));
        assert_eq!(shown(BASE_WIDTH, 1., None), px(360.));
    }

    #[test]
    fn a_narrow_pane_fits_the_card_then_zooms() {
        // 330 wide: 330 − 64 = 266 wide, which 900 tall leaves room for.
        let fit = fit_width(size(px(330.), px(900.)), 0);
        assert_eq!(fit, px(266.));
        assert_eq!(shown(BASE_WIDTH, 1., Some(fit)), px(266.));
        assert_eq!(shown(BASE_WIDTH, 0.5, Some(fit)), px(133.));
        // Zoomed in, larger than the pane, which scrolls.
        assert_eq!(shown(BASE_WIDTH, 1.5, Some(fit)), px(399.));
    }

    #[test]
    fn a_short_pane_fits_the_card_s_height() {
        // 400 tall: 336 for the card's height, 336 × 63 / 88 wide.
        let fit = fit_width(size(px(1000.), px(400.)), 0);
        assert!((f32::from(fit) - 336. / ASPECT).abs() < 0.01);
        // On its side the card's width is what has to fit 336.
        assert_eq!(fit_width(size(px(1000.), px(400.)), 1), px(336.));
        assert_eq!(fit_width(size(px(1000.), px(400.)), 2), fit);
    }

    #[test]
    fn a_tiny_pane_keeps_a_card_to_see() {
        assert_eq!(fit_width(size(px(40.), px(40.)), 0), MIN_FIT);
    }
}
