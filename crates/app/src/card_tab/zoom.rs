//! The preview's zoom, shared by every card tab: at 100% a card is
//! [`BASE_WIDTH`] wide, about a real card's size on a screen. It changes
//! neither the set overview's cards nor exported images.

use gpui_kit::*;

/// A card's width at 100%.
pub const BASE_WIDTH: Pixels = px(360.);
pub const MIN: f32 = 0.4;
pub const MAX: f32 = 3.0;
const STEP: f32 = 0.1;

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
    let next = if direction > 0. {
        (steps + 0.01).floor() + 1.
    } else {
        (steps - 0.01).ceil() - 1.
    };
    next * STEP
}

pub fn clamp(factor: f32) -> f32 {
    ((factor * 100.).round() / 100.).clamp(MIN, MAX)
}

#[cfg(test)]
mod tests {
    use super::{MAX, MIN, label, zoomed_in, zoomed_out};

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
}
