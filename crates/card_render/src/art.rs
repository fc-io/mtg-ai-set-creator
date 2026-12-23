//! Images: a card's art cover-fitted into its window, the placeholder for
//! missing art, and conversions between `image` and tiny-skia.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use image::{RgbaImage, imageops::FilterType};
use resvg::tiny_skia::Pixmap;

/// Loads the image at `path`, in the format of its content whatever its
/// extension says ([`card::image_file::open`]).
pub fn load(path: &Path) -> anyhow::Result<RgbaImage> {
    Ok(card::image_file::open(path)?.into_rgba8())
}

/// `image` scaled to cover `w` × `h` and cropped to it, centered.
pub fn cover(image: &RgbaImage, w: u32, h: u32) -> RgbaImage {
    let (iw, ih) = (image.width().max(1) as f32, image.height().max(1) as f32);
    let k = (w as f32 / iw).max(h as f32 / ih);
    let (sw, sh) = (((iw * k).round() as u32).max(w), ((ih * k).round() as u32).max(h));
    let scaled = image::imageops::resize(image, sw, sh, FilterType::CatmullRom);
    image::imageops::crop_imm(&scaled, (sw - w) / 2, (sh - h) / 2, w, h).to_image()
}

/// The art at `path` cover-fitted to `w` × `h` as a pixmap (`soft`:
/// drawn small and stretched back, a blur), or `None` if it doesn't load.
/// The last few are kept by file (its size and modification time too, so
/// an image overwritten is read again), size and softness: a card being
/// edited is drawn again on every keystroke with the same art, and a
/// devoid card draws its art twice.
pub(crate) fn fitted(path: &Path, w: u32, h: u32, soft: bool) -> Option<Arc<Pixmap>> {
    type Key = (PathBuf, u64, Option<SystemTime>, u32, u32, bool);
    static KEPT: Mutex<Vec<(Key, Arc<Pixmap>)>> = Mutex::new(Vec::new());
    /// About two cards' art at scale 2 each side of a double-faced card.
    const BUDGET: usize = 64 << 20;
    let meta = std::fs::metadata(path).ok()?;
    let key = (path.to_path_buf(), meta.len(), meta.modified().ok(), w, h, soft);
    let lock = || KEPT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    {
        let mut kept = lock();
        if let Some(at) = kept.iter().position(|(seen, _)| *seen == key) {
            let entry = kept.remove(at);
            let pix = entry.1.clone();
            kept.push(entry);
            return Some(pix);
        }
    }
    let image = load(path).ok()?;
    let fitted = if soft {
        let small = cover(&image, (w / 12).max(1), (h / 12).max(1));
        image::imageops::resize(&small, w, h, FilterType::Triangle)
    } else {
        cover(&image, w, h)
    };
    let pix = Arc::new(to_pixmap(&fitted));
    let mut kept = lock();
    kept.retain(|(seen, _)| seen.0 != key.0 || (seen.3, seen.4, seen.5) != (w, h, soft));
    kept.push((key, pix.clone()));
    while kept.len() > 1 && kept.iter().map(|(_, pix)| pix.data().len()).sum::<usize>() > BUDGET {
        kept.remove(0);
    }
    Some(pix)
}

/// An image as a premultiplied pixmap.
pub fn to_pixmap(image: &RgbaImage) -> Pixmap {
    let mut pixmap = Pixmap::new(image.width(), image.height()).expect("images have a size");
    for (dst, src) in pixmap.data_mut().as_chunks_mut::<4>().0.iter_mut().zip(image.pixels()) {
        let a = src[3] as u32;
        let pre = |c: u8| ((c as u32 * a + 127) / 255) as u8;
        dst.copy_from_slice(&[pre(src[0]), pre(src[1]), pre(src[2]), src[3]]);
    }
    pixmap
}

/// A pixmap as a straight-alpha image.
pub fn to_image(pixmap: &Pixmap) -> RgbaImage {
    let mut image = RgbaImage::new(pixmap.width(), pixmap.height());
    for (dst, src) in image.pixels_mut().zip(pixmap.pixels()) {
        let c = src.demultiply();
        *dst = image::Rgba([c.red(), c.green(), c.blue(), c.alpha()]);
    }
    image
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_fills_and_crops_the_middle() {
        // A wide image: red left third, green middle, blue right.
        let wide = RgbaImage::from_fn(300, 100, |x, _| match x / 100 {
            0 => image::Rgba([255, 0, 0, 255]),
            1 => image::Rgba([0, 255, 0, 255]),
            _ => image::Rgba([0, 0, 255, 255]),
        });
        let fitted = cover(&wide, 50, 100);
        assert_eq!(fitted.dimensions(), (50, 100));
        assert!(fitted.pixels().all(|p| p[1] > 200 && p[0] < 50));
    }

    #[test]
    fn pixmap_round_trip() {
        let image = RgbaImage::from_fn(4, 4, |x, y| image::Rgba([x as u8 * 60, y as u8 * 60, 9, 255]));
        assert_eq!(to_image(&to_pixmap(&image)), image);
    }
}
