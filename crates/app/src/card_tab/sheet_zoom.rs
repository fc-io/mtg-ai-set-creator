//! The print run and booster tabs' Preview zoom: **Fit** by default (a
//! page as wide as the pane, but never a card narrower than [`READABLE`]),
//! or a factor of [`BASE_WIDTH`] (100%). `⌘+`, `⌘−` step from what shows;
//! `⌘0` and the toolbar's Fit go back to Fit. Each tab keeps its own, and
//! a file's zoom is remembered while the app runs ([`remember`],
//! [`recall`]), so a tab reopened shows the pages as it did.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gpui_kit::*;

/// A card's width at 100%: readable text on the card.
pub const BASE_WIDTH: Pixels = px(240.);
/// The narrowest card Fit shows; a narrower pane scrolls sideways.
pub const READABLE: Pixels = px(240.);
pub const MIN: f32 = 0.25;
pub const MAX: f32 = 3.0;
const STEP: f32 = 0.1;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum SheetZoom {
    /// A page across the pane, at least [`READABLE`] a card.
    #[default]
    Fit,
    /// This many times [`BASE_WIDTH`].
    Factor(f32),
}

impl SheetZoom {
    /// A card's width, given the widest that fits a page across the pane
    /// (`None` before the pane is measured).
    pub fn width(self, fit: Option<Pixels>) -> Pixels {
        match self {
            SheetZoom::Fit => fit.unwrap_or(BASE_WIDTH).max(READABLE),
            SheetZoom::Factor(f) => BASE_WIDTH * f,
        }
    }

    /// The toolbar's label: `Fit 112%`, `150%`.
    pub fn label(self, fit: Option<Pixels>) -> String {
        let percent = (self.width(fit) / BASE_WIDTH * 100.).round() as i32;
        match self {
            SheetZoom::Fit => format!("Fit {percent}%"),
            SheetZoom::Factor(_) => format!("{percent}%"),
        }
    }

    /// After `step`: in and out from what shows, in 10% steps; reset to Fit.
    pub fn stepped(self, step: super::zoom::Step, fit: Option<Pixels>) -> SheetZoom {
        let shown = self.width(fit) / BASE_WIDTH;
        let steps = shown / STEP;
        let next = match step {
            super::zoom::Step::Reset => return SheetZoom::Fit,
            super::zoom::Step::In => (steps + 0.01).floor() + 1.,
            super::zoom::Step::Out => (steps - 0.01).ceil() - 1.,
        };
        SheetZoom::Factor(((next * STEP * 100.).round() / 100.).clamp(MIN, MAX))
    }
}

/// How many pages fit side by side in `room` across, each `page` wide
/// with `gap` between: at least one.
pub fn pages_across(room: Pixels, page: Pixels, gap: Pixels) -> usize {
    if page <= px(0.) {
        return 1;
    }
    (((room + gap) / (page + gap)).floor() as usize).max(1)
}

/// Each file's zoom while the app runs.
#[derive(Default)]
struct Zooms(HashMap<PathBuf, SheetZoom>);

impl Global for Zooms {}

pub fn remember(path: &Path, zoom: SheetZoom, cx: &mut App) {
    if !cx.has_global::<Zooms>() {
        cx.set_global(Zooms::default());
    }
    cx.global_mut::<Zooms>().0.insert(path.to_path_buf(), zoom);
}

pub fn recall(path: &Path, cx: &App) -> SheetZoom {
    cx.try_global::<Zooms>().and_then(|z| z.0.get(path).copied()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::super::zoom::Step;
    use super::{BASE_WIDTH, READABLE, SheetZoom, pages_across};
    use gpui_kit::px;

    #[test]
    fn fit_fills_the_pane_but_stays_readable() {
        // A wide pane: a page across it.
        assert_eq!(SheetZoom::Fit.width(Some(px(330.))), px(330.));
        // A narrow one: never smaller than readable (the pane scrolls).
        assert_eq!(SheetZoom::Fit.width(Some(px(120.))), READABLE);
        assert_eq!(SheetZoom::Fit.width(None), BASE_WIDTH);
        assert_eq!(SheetZoom::Fit.label(Some(px(360.))), "Fit 150%");
        assert_eq!(SheetZoom::Factor(2.).width(Some(px(120.))), px(480.));
    }

    #[test]
    fn steps_start_from_what_shows_and_reset_to_fit() {
        let fit = Some(px(300.)); // 125%
        assert_eq!(SheetZoom::Fit.stepped(Step::In, fit), SheetZoom::Factor(1.3));
        assert_eq!(SheetZoom::Fit.stepped(Step::Out, fit), SheetZoom::Factor(1.2));
        assert_eq!(SheetZoom::Factor(3.).stepped(Step::In, fit), SheetZoom::Factor(3.));
        assert_eq!(SheetZoom::Factor(0.25).stepped(Step::Out, fit), SheetZoom::Factor(0.25));
        assert_eq!(SheetZoom::Factor(2.).stepped(Step::Reset, fit), SheetZoom::Fit);
        let mut zoom = SheetZoom::Factor(1.);
        for _ in 0..5 {
            zoom = zoom.stepped(Step::In, fit);
        }
        assert_eq!(zoom.label(fit), "150%");
    }

    #[test]
    fn pages_wrap_to_the_room() {
        assert_eq!(pages_across(px(800.), px(300.), px(48.)), 2);
        assert_eq!(pages_across(px(200.), px(300.), px(48.)), 1);
        assert_eq!(pages_across(px(2000.), px(300.), px(48.)), 5);
    }
}
