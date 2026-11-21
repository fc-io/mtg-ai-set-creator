//! The preview's zoom, shared by every card tab: at 100% a card is
//! [`BASE_WIDTH`] wide, about a real card's size on a screen. It changes
//! neither the set overview's cards nor exported images.
//!
//! At or below 100% the card is no larger than fits its pane ([`shown`]):
//! a narrow pane shows it smaller, as "Fit 74%", rather than cutting it
//! off. Zooming past 100% makes it larger than the pane, which scrolls.

use gpui_kit::*;

/// A card's width at 100%.
pub const BASE_WIDTH: Pixels = px(360.);
pub const MIN: f32 = 0.4;
pub const MAX: f32 = 3.0;
const STEP: f32 = 0.1;
/// The space round the preview's card, each side.
pub const PADDING: Pixels = px(32.);
/// A card's height over its width (63 × 88 mm).
pub const ASPECT: f32 = 88. / 63.;
/// The smallest card a fit shrinks to.
const MIN_FIT: Pixels = px(48.);

/// The zoom factor, 1.0 at 100%.
pub struct PreviewZoom(pub f32);

impl Global for PreviewZoom {}

/// The current zoom factor.
pub fn get(cx: &App) -> f32 {
    cx.try_global::<PreviewZoom>().map_or(1., |zoom| zoom.0)
}

pub fn set(factor: f32, cx: &mut App) {
    cx.set_global(PreviewZoom(clamp(factor)));
}

/// The zoom as a percentage label, `"110%"`.
pub fn label(factor: f32) -> String {
    format!("{}%", (factor * 100.).round() as i32)
}

pub fn zoomed_in(factor: f32) -> f32 {
    clamp(step(factor, 1.))
}

pub fn zoomed_out(factor: f32) -> f32 {
    clamp(step(factor, -1.))
}

/// The next multiple of [`STEP`] in `direction`, so 105% goes to 110%.
fn step(factor: f32, direction: f32) -> f32 {
    let steps = factor / STEP;
    let next = if direction > 0. { (steps + 0.01).floor() + 1. } else { (steps - 0.01).ceil() - 1. };
    next * STEP
}

pub fn clamp(factor: f32) -> f32 {
    ((factor * 100.).round() / 100.).clamp(MIN, MAX)
}

/// The widest card (its upright width) that fits `room` with [`PADDING`]
/// round it, turned `turns` quarters.
pub fn fit_width(room: Size<Pixels>, turns: u8) -> Pixels {
    let wide = room.width - PADDING * 2.;
    let tall = room.height - PADDING * 2.;
    // On its side, the card's width runs down the pane.
    let (wide, tall) = if super::rotation::sideways(turns) { (tall, wide) } else { (wide, tall) };
    wide.min(tall / ASPECT).max(MIN_FIT)
}

/// How wide something `base` wide at 100% is shown at `factor` when no
/// more than `fit` fits: `factor` × `base`, but at or below 100% no wider
/// than `fit`. `None` when it isn't measured yet. The second value says
/// whether the fit made it smaller.
pub fn shown(base: Pixels, factor: f32, fit: Option<Pixels>) -> (Pixels, bool) {
    let width = base * factor;
    match fit {
        Some(fit) if factor <= 1. && fit < width => (fit, true),
        _ => (width, false),
    }
}

/// A step of the zoom: the toolbar's buttons and `⌘+`, `⌘−`, `⌘0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    In,
    Out,
    Reset,
}

/// The zoom after `step` from `factor`, when the pane shows `shown` (the
/// factor the fit made it, else `factor`): zooming out goes below what
/// shows; zooming in from a fit goes past 100%, to a larger card than the
/// pane, as zooming in from 100% would.
pub fn stepped(step: Step, factor: f32, shown: f32) -> f32 {
    match step {
        Step::Reset => 1.,
        Step::Out => zoomed_out(shown.min(factor)),
        Step::In if shown < factor - 0.005 => zoomed_in(factor.max(1.)),
        Step::In => zoomed_in(factor),
    }
}

#[cfg(test)]
mod tests {
    use super::{ASPECT, BASE_WIDTH, MAX, MIN, MIN_FIT, Step, fit_width, label, shown, stepped, zoomed_in, zoomed_out};
    use gpui_kit::{px, size};

    #[test]
    fn steps_are_ten_percent_and_clamped() {
        assert_eq!(label(zoomed_in(1.)), "110%");
        assert_eq!(label(zoomed_out(1.)), "90%");
        assert_eq!(label(zoomed_in(1.05)), "110%");
        assert_eq!(label(zoomed_out(1.05)), "100%");
        assert_eq!(zoomed_out(MIN), MIN);
        assert_eq!(zoomed_in(MAX), MAX);
        let mut factor = 1.;
        for _ in 0..30 {
            factor = zoomed_out(factor);
        }
        assert_eq!(label(factor), "40%");
    }

    #[test]
    fn a_wide_pane_shows_the_zoom_as_it_is() {
        let fit = fit_width(size(px(1200.), px(900.)), 0);
        assert_eq!(shown(BASE_WIDTH, 1., Some(fit)), (px(360.), false));
        assert_eq!(shown(BASE_WIDTH, 0.5, Some(fit)), (px(180.), false));
        assert_eq!(shown(BASE_WIDTH, 1., None), (px(360.), false));
    }

    #[test]
    fn a_narrow_pane_fits_the_card() {
        // 330 wide: 330 − 64 = 266 wide, which 900 tall leaves room for.
        let fit = fit_width(size(px(330.), px(900.)), 0);
        assert_eq!(fit, px(266.));
        let (width, fitted) = shown(BASE_WIDTH, 1., Some(fit));
        assert_eq!((width, fitted), (px(266.), true));
        assert_eq!(label(width / BASE_WIDTH), "74%");
        // Below what fits, the zoom is as set.
        assert_eq!(shown(BASE_WIDTH, 0.5, Some(fit)), (px(180.), false));
        // Past 100% it is larger than the pane, which scrolls.
        assert_eq!(shown(BASE_WIDTH, 1.5, Some(fit)), (px(540.), false));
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

    #[test]
    fn steps_start_from_what_shows() {
        // Fit at 74%: out goes below it, in goes past 100%.
        assert_eq!(label(stepped(Step::Out, 1., 0.74)), "70%");
        assert_eq!(label(stepped(Step::In, 1., 0.74)), "110%");
        assert_eq!(label(stepped(Step::In, 0.8, 0.74)), "110%");
        // Not fitted: the usual steps.
        assert_eq!(label(stepped(Step::In, 0.6, 0.6)), "70%");
        assert_eq!(label(stepped(Step::Out, 1.2, 1.2)), "110%");
        assert_eq!(stepped(Step::Reset, 0.4, 0.4), 1.);
    }
}
