//! Renders cards to PNG at print size, with the preview's drawing
//! ([`card_preview::render_card`]): a hidden window shows one card at a
//! time, its frame is rendered offscreen and cropped to the card. Images
//! go to `<set>/export/images/<card>.png` (`card::cockatrice::image_path`).

use std::path::{Path, PathBuf};
use std::time::Duration;

use card::{Card, SetMeta, cockatrice};
use gpui_kit::*;

use crate::card_preview;

/// The size of an exported card image, about 300 dpi at 63 × 88 mm.
pub const IMAGE_WIDTH: u32 = 744;
pub const IMAGE_HEIGHT: u32 = 1039;

/// The window's content: one card, filling it.
struct CardImage {
    card: Card,
    set: SetMeta,
    root: PathBuf,
    width: Pixels,
}

impl Render for CardImage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(hsla(0., 0., 0., 1.))
            .child(card_preview::render_card(
                &self.card,
                &self.set,
                &self.root,
                self.width,
                cx,
            ))
    }
}

/// Renders every card of the set at `root` to `export/images/` and
/// rewrites the Cockatrice database so it points at them. Returns the
/// images written.
pub fn render_set(root: PathBuf, cx: &mut App) -> Task<anyhow::Result<Vec<PathBuf>>> {
    let (cards, errors) = cockatrice::load_cards(&root);
    for (path, err) in &errors {
        eprintln!("render: skipped {}: {err}", path.display());
    }
    let task = render_cards(root.clone(), cards, cx);
    cx.spawn(async move |_| {
        let written = task.await?;
        cockatrice::export(&root, None)?;
        Ok(written)
    })
}

/// Renders `cards` of the set at `root` to `export/images/`, as
/// [`render_set`] does, and returns the images written.
pub fn render_cards(
    root: PathBuf,
    cards: Vec<Card>,
    cx: &mut App,
) -> Task<anyhow::Result<Vec<PathBuf>>> {
    cx.spawn(async move |cx| {
        let set = card::project::load_set(&root)?;
        // Guess a Retina screen; the card is sized to the real scale below.
        let size = size(
            px(IMAGE_WIDTH as f32 / 2.),
            px(IMAGE_HEIGHT as f32 / 2.),
        );
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: point(px(0.), px(0.)),
                size,
            })),
            titlebar: None,
            focus: false,
            show: false,
            kind: WindowKind::PopUp,
            is_resizable: false,
            ..Default::default()
        };
        let first = cards.first().cloned().unwrap_or_else(|| Card::named(""));
        let window = cx.update(|cx| {
            cx.open_window(options, |_, cx| {
                cx.new(|_| CardImage {
                    card: first,
                    set: set.clone(),
                    root: root.clone(),
                    width: size.width,
                })
            })
        })?;

        let mut written = Vec::new();
        for card in cards {
            let path = cockatrice::image_path(&root, &card);
            let (width, scale) = window.update(cx, |view, window, cx| {
                // The card fills the window at whatever its scale is.
                let scale = window.scale_factor();
                let viewport = window.viewport_size();
                let width = px(IMAGE_WIDTH as f32 / scale)
                    .min(viewport.width)
                    .min(viewport.height * card_preview::ASPECT);
                view.card = card.clone();
                view.width = width;
                cx.notify();
                (width, scale)
            })?;
            let any: AnyWindowHandle = window.into();
            let draw = |cx: &mut AsyncApp| {
                cx.update_window(any, |_, window, cx| {
                    window.refresh();
                    window.draw(cx).clear(cx);
                })
            };
            draw(cx)?;
            // Images (the art, the frame's texture) load in the background;
            // draw again once they have.
            cx.background_executor()
                .timer(Duration::from_millis(300))
                .await;
            draw(cx)?;
            let image = cx.update_window(any, |_, window, _| window.render_to_image())??;
            let w = (f32::from(width) * scale).round() as u32;
            let h = (f32::from(width / card_preview::ASPECT) * scale).round() as u32;
            let image = (image, w, h);
            save(&path, image)?;
            eprintln!("render: wrote {}", path.display());
            written.push(path);
        }
        cx.update_window(window.into(), |_, window, _| window.remove_window()).ok();
        Ok(written)
    })
}

/// Crops the card out of the frame and scales it to the print size.
fn save(path: &Path, (image, w, h): (image::RgbaImage, u32, u32)) -> anyhow::Result<()> {
    let w = w.min(image.width());
    let h = h.min(image.height());
    let card = image::imageops::crop_imm(&image, 0, 0, w, h).to_image();
    let card = if (w, h) == (IMAGE_WIDTH, IMAGE_HEIGHT) {
        card
    } else {
        image::imageops::resize(
            &card,
            IMAGE_WIDTH,
            IMAGE_HEIGHT,
            image::imageops::FilterType::Lanczos3,
        )
    };
    let mut card = card;
    round_corners(&mut card, IMAGE_WIDTH as f32 * card_preview::CORNER_RADIUS);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    card.save(path)?;
    Ok(())
}

/// Makes what lies outside the card's rounded corners transparent, rather
/// than the window's background, with antialiased edges.
fn round_corners(image: &mut image::RgbaImage, radius: f32) {
    let (width, height) = (image.width() as f32, image.height() as f32);
    let reach = radius.ceil() as u32;
    for y in (0..reach).chain(image.height().saturating_sub(reach)..image.height()) {
        for x in (0..reach).chain(image.width().saturating_sub(reach)..image.width()) {
            // The pixel's centre, measured from the nearest corner's circle.
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let cx = px.clamp(radius, width - radius);
            let cy = py.clamp(radius, height - radius);
            let distance = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
            let coverage = (radius + 0.5 - distance).clamp(0., 1.);
            if coverage < 1. {
                let pixel = image.get_pixel_mut(x, y);
                pixel[3] = (pixel[3] as f32 * coverage).round() as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::round_corners;

    #[test]
    fn corners_are_transparent_and_the_rest_is_kept() {
        let mut image = image::RgbaImage::from_pixel(100, 140, image::Rgba([0, 0, 0, 255]));
        round_corners(&mut image, 10.);
        for (x, y) in [(0, 0), (99, 0), (0, 139), (99, 139)] {
            assert_eq!(image.get_pixel(x, y)[3], 0, "corner {x},{y}");
        }
        for (x, y) in [(50, 0), (0, 70), (10, 10), (50, 70), (89, 129)] {
            assert_eq!(image.get_pixel(x, y)[3], 255, "inside {x},{y}");
        }
    }
}
