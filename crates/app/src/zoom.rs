//! The window's zoom: one level, shared by every tab of every window, that
//! scales what the tabs show (text, spacing, thumbnails and card images)
//! while the docks, the tab bars and the status bar stay as they are, as
//! a buffer font size does in Zed. `⌘+`, `⌘−` step through [`LEVELS`] and
//! `⌘0` goes back to 100%; the level is kept in `settings.toml`
//! (`[ui] zoom`, a percentage) so the next launch starts with it.
//!
//! A pane draws its tab inside [`zoomed`], which sets the rem size to
//! `16 × zoom` for everything below it: sizes given in rems (GPUI's
//! `text_sm`, `p_2`, `gap_3`, the theme's text sizes) scale by themselves.
//! A size given in pixels doesn't; views multiply those by [`get`]
//! ([`scaled`]), which card images need anyway so that they are drawn at
//! the size they show and stay sharp.

use std::panic::Location;

use gpui_kit::*;

use crate::settings::{self, Key};

/// The zoom steps, in percent: those of a web browser.
pub const LEVELS: [u32; 13] = [50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300];
pub const MIN: u32 = LEVELS[0];
pub const MAX: u32 = LEVELS[LEVELS.len() - 1];
/// The rem size at 100%: Zed's UI font size.
pub const BASE_REM: Pixels = crate::theme::UI_FONT_SIZE;

/// A step of the zoom: `⌘+`, `⌘−`, `⌘0` and the buttons that do the same.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    In,
    Out,
    Reset,
}

/// The zoom in percent, as the app uses it.
struct Zoom(u32);

impl Global for Zoom {}

/// `percent` within [`MIN`]..=[`MAX`].
pub fn clamp(percent: u32) -> u32 {
    percent.clamp(MIN, MAX)
}

/// The level after `step` from `percent`: the next of [`LEVELS`] up or
/// down (from between two levels, the nearer one that way).
pub fn stepped(percent: u32, step: Step) -> u32 {
    let percent = clamp(percent);
    match step {
        Step::Reset => 100,
        Step::In => LEVELS.iter().copied().find(|&level| level > percent).unwrap_or(MAX),
        Step::Out => LEVELS.iter().rev().copied().find(|&level| level < percent).unwrap_or(MIN),
    }
}

/// The zoom as a label, `"150%"`.
pub fn label(percent: u32) -> String {
    format!("{percent}%")
}

/// The zoom in percent.
pub fn percent(cx: &App) -> u32 {
    cx.try_global::<Zoom>().map_or(100, |zoom| zoom.0)
}

/// The zoom factor, 1.0 at 100%.
pub fn get(cx: &App) -> f32 {
    percent(cx) as f32 / 100.
}

/// A length of `points` at 100% that zooms: in rems, so inside [`zoomed`]
/// it is `points × zoom` pixels.
pub const fn pt(points: f32) -> Rems {
    rems(points / 16.)
}

/// `size` (a size at 100%) at the zoom.
pub fn scaled(size: Pixels, cx: &App) -> Pixels {
    size * get(cx)
}

/// The settings' zoom, clamped.
fn from_settings() -> u32 {
    clamp(settings::get_u32(Key::Zoom))
}

/// Reads the zoom from the settings, and follows them: an edit to
/// `settings.toml` zooms every window.
pub fn init(cx: &mut App) {
    cx.set_global(Zoom(from_settings()));
    cx.observe_global::<settings::watch::SettingsChanged>(|cx| {
        let percent = from_settings();
        if self::percent(cx) != percent {
            cx.set_global(Zoom(percent));
            cx.refresh_windows();
        }
    })
    .detach();
}

/// Sets the zoom in every window and keeps it in the settings (100%, the
/// default, leaves the file without it).
pub fn set(percent: u32, cx: &mut App) {
    let percent = clamp(percent);
    if self::percent(cx) == percent {
        return;
    }
    cx.set_global(Zoom(percent));
    let value = percent.to_string();
    if let Err(err) = settings::set(Key::Zoom, (percent != 100).then_some(value.as_str())) {
        if !cfg!(test) {
            eprintln!("mtg-ai-set-creator: couldn't keep the zoom in settings.toml: {err}");
        }
    }
    cx.refresh_windows();
}

/// Zooms in, out or back to 100%.
pub fn step(step: Step, cx: &mut App) {
    set(stepped(percent(cx), step), cx);
}

/// `child`, with sizes in rems scaled by `factor`: text with no size of
/// its own is `1rem` (16 pt at 100%).
pub fn zoomed(child: impl IntoElement, factor: f32) -> Zoomed {
    Zoomed { child: div().size_full().text_size(rems(1.)).child(child).into_any_element(), rem: BASE_REM * factor }
}

/// An element that lays out, prepaints and paints its child with the rem
/// size set: GPUI resolves rems against the window's rem size at each of
/// those steps, so all three need it.
pub struct Zoomed {
    child: AnyElement,
    rem: Pixels,
}

impl IntoElement for Zoomed {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for Zoomed {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let child = &mut self.child;
        (window.with_rem_size(Some(self.rem), |window| child.request_layout(window, cx)), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let child = &mut self.child;
        window.with_rem_size(Some(self.rem), |window| {
            child.prepaint(window, cx);
        });
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        _: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let child = &mut self.child;
        window.with_rem_size(Some(self.rem), |window| child.paint(window, cx));
    }
}

#[cfg(test)]
mod tests {
    use super::{LEVELS, MAX, MIN, Step, clamp, label, stepped};

    #[test]
    fn steps_go_through_the_levels_and_stop_at_the_ends() {
        assert_eq!(stepped(100, Step::In), 110);
        assert_eq!(stepped(100, Step::Out), 90);
        assert_eq!(stepped(125, Step::In), 150);
        assert_eq!(stepped(MAX, Step::In), MAX);
        assert_eq!(stepped(MIN, Step::Out), MIN);
        assert_eq!(stepped(250, Step::Reset), 100);
        let mut percent = 100;
        for _ in 0..LEVELS.len() {
            percent = stepped(percent, Step::Out);
        }
        assert_eq!(label(percent), "50%");
    }

    #[test]
    fn a_level_between_steps_goes_to_the_nearer_one_that_way() {
        // From a hand-edited settings.toml.
        assert_eq!(stepped(140, Step::In), 150);
        assert_eq!(stepped(140, Step::Out), 125);
    }

    #[test]
    fn a_point_is_a_sixteenth_of_the_base_rem() {
        // Inside `zoomed`, a rem is `BASE_REM × zoom`.
        assert_eq!(super::BASE_REM, gpui_kit::px(16.));
        assert_eq!(super::pt(24.), gpui_kit::rems(1.5));
    }

    #[test]
    fn the_editor_font_follows_the_zoom() {
        use gpui_kit::{AbsoluteLength, px};
        let size =
            |factor: f32| AbsoluteLength::from(crate::theme::BUFFER_FONT_SIZE).to_pixels(super::BASE_REM * factor);
        assert_eq!(size(1.), px(14.));
        assert_eq!(size(1.5), px(21.));
        assert_eq!(size(0.5), px(7.));
    }

    #[test]
    fn the_zoom_is_kept_in_settings_toml() {
        use crate::settings::{Key, Settings, resolve_in};
        let text = Settings::edit("", Key::Zoom, Some("150")).unwrap();
        assert_eq!(text.trim(), "[ui]\nzoom = 150");
        let settings = Settings::parse(&text);
        assert_eq!(resolve_in(Key::Zoom, &settings, |_| None).value, "150");
        // Out of range in the file: written clamped.
        let text = Settings::edit("", Key::Zoom, Some("900")).unwrap();
        assert_eq!(Settings::parse(&text).get(Key::Zoom), Some("300"));
        // Back to 100%: the file holds only changed values.
        let text = Settings::edit(&text, Key::Zoom, None).unwrap();
        assert_eq!(text.trim(), "");
        assert_eq!(resolve_in(Key::Zoom, &Settings::parse(&text), |_| None).value, "100");
    }

    #[test]
    fn the_zoom_is_clamped() {
        assert_eq!(clamp(10), MIN);
        assert_eq!(clamp(1000), MAX);
        assert_eq!(clamp(130), 130);
        assert_eq!(stepped(1000, Step::Out), 250);
    }
}
