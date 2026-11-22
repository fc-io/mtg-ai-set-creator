//! A card's image as printed: opaque, its rounded corners filled with the
//! card's border colour, and with `bleed` millimetres of its edge pixels
//! extended outward on every side; then JPEG.

use image::{Rgb, RgbImage, RgbaImage};

use crate::layout::CARD_W;

/// The colour of `card`'s border: a pixel half a millimetre in from the
/// middle of its left edge; black if that is transparent.
pub fn border_color(card: &RgbaImage) -> Rgb<u8> {
    let (w, h) = card.dimensions();
    let x = ((w as f32 / CARD_W) * 0.5).round() as u32;
    let p = card.get_pixel(x.min(w.saturating_sub(1)), h / 2);
    if p[3] < 128 { Rgb([0, 0, 0]) } else { Rgb([p[0], p[1], p[2]]) }
}

/// The card's image `bleed_mm` larger on every side: each pixel outside
/// the card repeats the nearest edge pixel, and transparent pixels (the
/// rounded corners) are filled with the border colour.
pub fn with_bleed(card: &RgbaImage, bleed_mm: f32) -> RgbImage {
    let (w, h) = card.dimensions();
    let px_per_mm = w as f32 / CARD_W;
    let b = (bleed_mm.max(0.) * px_per_mm).round() as i64;
    let fill = border_color(card);
    let (ow, oh) = (w as i64 + 2 * b, h as i64 + 2 * b);
    RgbImage::from_fn(ow as u32, oh as u32, |x, y| {
        let sx = (x as i64 - b).clamp(0, w as i64 - 1) as u32;
        let sy = (y as i64 - b).clamp(0, h as i64 - 1) as u32;
        let p = card.get_pixel(sx, sy);
        let a = p[3] as u32;
        let mix = |c: u8, f: u8| ((c as u32 * a + f as u32 * (255 - a) + 127) / 255) as u8;
        Rgb([mix(p[0], fill[0]), mix(p[1], fill[1]), mix(p[2], fill[2])])
    })
}

/// `image` scaled and cropped to fill a card of `w` × `h` pixels (for a
/// back of any size).
pub fn cover(image: &image::DynamicImage, w: u32, h: u32) -> RgbaImage {
    image.resize_to_fill(w, h, image::imageops::FilterType::Lanczos3).to_rgba8()
}

/// `image` as JPEG at `quality` (1–100; [`card::print_run::PrintSettings::jpeg`]).
pub fn jpeg(image: &RgbImage, quality: u8) -> anyhow::Result<Vec<u8>> {
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality).encode_image(image)?;
    Ok(out)
}

/// The size in pixels a card's image with `bleed_mm` has, for a card
/// `card_w` pixels wide.
pub fn size_with_bleed(card_w: u32, card_h: u32, bleed_mm: f32) -> (u32, u32) {
    let b = (bleed_mm.max(0.) * card_w as f32 / CARD_W).round() as u32;
    (card_w + 2 * b, card_h + 2 * b)
}

/// How many pixels a millimetre is in a card image `card_w` wide: 23.6
/// for 1488-pixel renders (600 dpi), 11.8 for 744 (300 dpi).
pub fn px_per_mm(card_w: u32) -> f32 {
    card_w as f32 / CARD_W
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    /// A 63 × 88 "card": blue border, a red centre, transparent corners.
    fn card() -> RgbaImage {
        let mut card = RgbaImage::from_fn(126, 176, |x, y| {
            if (10..116).contains(&x) && (10..166).contains(&y) {
                Rgba([200, 0, 0, 255])
            } else {
                Rgba([0, 0, 200, 255])
            }
        });
        for (x, y) in [(0, 0), (125, 0), (0, 175), (125, 175)] {
            card.put_pixel(x, y, Rgba([255, 255, 255, 0]));
        }
        card
    }

    #[test]
    fn corners_take_the_border_colour() {
        let card = card();
        assert_eq!(border_color(&card), Rgb([0, 0, 200]));
        let out = with_bleed(&card, 0.);
        assert_eq!(out.dimensions(), (126, 176));
        assert_eq!(*out.get_pixel(0, 0), Rgb([0, 0, 200]));
        assert_eq!(*out.get_pixel(63, 88), Rgb([200, 0, 0]));
    }

    #[test]
    fn bleed_extends_the_edges() {
        let card = card();
        // 2 px a millimetre: 3 mm is 6 px each side.
        let out = with_bleed(&card, 3.);
        assert_eq!(out.dimensions(), (138, 188));
        assert_eq!(size_with_bleed(126, 176, 3.), (138, 188));
        assert_eq!(*out.get_pixel(0, 94), Rgb([0, 0, 200]));
        assert_eq!(*out.get_pixel(69, 94), Rgb([200, 0, 0]));
        assert_eq!(px_per_mm(1488), 1488. / 63.);
        assert!(jpeg(&out, 85).unwrap().starts_with(&[0xff, 0xd8]));
    }
}
