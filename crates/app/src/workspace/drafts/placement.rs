//! Per-set, machine-local simulator geometry. Only keep ordinary window
//! bounds. Never reopen full screen, minimized or on a disconnected display.

use std::path::Path;

use gpui_kit::*;
use serde::{Deserialize, Serialize};

const FILE: &str = "draft-window.toml";
const MIN: Size<Pixels> = size(px(800.), px(520.));
const DEFAULT: Size<Pixels> = size(px(1440.), px(900.));

#[derive(Debug, Deserialize, Serialize)]
pub(super) struct Placement {
    display: Option<String>,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

impl Placement {
    pub(super) fn capture(window: &Window, cx: &App) -> Option<Self> {
        let WindowBounds::Windowed(bounds) = window.window_bounds() else { return None };
        if window.is_fullscreen() || window.is_maximized() {
            return None;
        }
        // With a native macOS titlebar, bounds include the title but
        // WindowOptions takes the content size. Don't grow on every open.
        let size = if cfg!(target_os = "macos") { window.viewport_size() } else { bounds.size };
        if size.width <= px(0.) || size.height <= px(0.) {
            return None;
        }
        Some(Self {
            display: window.display(cx).and_then(|d| d.uuid().ok()).map(|id| id.to_string()),
            x: bounds.origin.x.as_f32().round() as i32,
            y: bounds.origin.y.as_f32().round() as i32,
            width: size.width.as_f32().round() as u32,
            height: size.height.as_f32().round() as u32,
        })
    }

    fn load(root: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(root.join(card::history::APP_DIR).join(FILE)).ok()?;
        toml::from_str(&text).ok()
    }

    pub(super) fn save(&self, root: &Path) {
        let path = root.join(card::history::APP_DIR).join(FILE);
        if let Ok(text) = toml::to_string(self) {
            card::project::atomic_write(&path, &text).ok();
        }
    }
}

/// Fit even a stale or corrupt placement into the visible work area.
fn fit(saved: Option<&Placement>, area: Bounds<Pixels>) -> Bounds<Pixels> {
    let desired = saved.map_or(DEFAULT, |p| size(px(p.width as f32), px(p.height as f32)));
    let width = desired.width.max(MIN.width).min(area.size.width);
    let height = desired.height.max(MIN.height).min(area.size.height);
    let left = area.origin.x;
    let top = area.origin.y;
    let right = left + (area.size.width - width);
    let bottom = top + (area.size.height - height);
    let origin = match saved {
        Some(p) => point(px(p.x as f32).clamp(left, right), px(p.y as f32).clamp(top, bottom)),
        None => point((left + right) / 2., (top + bottom) / 2.),
    };
    Bounds::new(origin, size(width, height))
}

pub(super) fn options(root: &Path, name: &str, window: &Window, cx: &App) -> WindowOptions {
    let mut saved = Placement::load(root);
    let mut display = None;
    if let Some(id) = saved.as_ref().and_then(|p| p.display.as_ref()) {
        display = cx.displays().into_iter().find(|d| d.uuid().is_ok_and(|uuid| uuid.to_string() == *id));
        if display.is_none() {
            saved = None;
        }
    }
    let display = display.or_else(|| window.display(cx)).or_else(|| cx.primary_display());
    let mut area = display.as_ref().map(|d| d.visible_bounds()).unwrap_or(Bounds::new(Point::default(), DEFAULT));
    // Leave room for the native titlebar and window frame.
    area.size.height = (area.size.height - px(36.)).max(px(1.));
    let bounds = fit(saved.as_ref(), area);
    WindowOptions {
        display_id: display.map(|d| d.id()),
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(MIN.min(&bounds.size)),
        titlebar: Some(TitlebarOptions {
            title: Some(format!("Draft Simulator — {name}").into()),
            appears_transparent: false,
            traffic_light_position: None,
        }),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::{Bounds, Placement, fit, point, px, size};

    #[test]
    fn bounds_on_a_smaller_display_are_reachable_even_with_bad_geometry() {
        let bad = Placement { display: None, x: i32::MAX, y: i32::MIN, width: 0, height: u32::MAX };
        let area = Bounds::new(point(px(-1200.), px(24.)), size(px(1200.), px(720.)));
        assert_eq!(fit(Some(&bad), area), Bounds::new(point(px(-800.), px(24.)), size(px(800.), px(720.))));
        let small = Bounds::new(point(px(0.), px(25.)), size(px(600.), px(420.)));
        assert_eq!(fit(Some(&bad), small), small);
        assert_eq!(fit(None, small), small);
    }
}
