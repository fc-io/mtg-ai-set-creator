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

/// The resolved art in a template's art window. Embedded art never has
/// a path, so it cannot collide with a file of the set's.
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Source {
    File(PathBuf),
    Basic(usize),
}

/// The art cover-fitted to `w` × `h` as a pixmap (`soft`:
/// drawn small and stretched back, a blur), or `None` if it doesn't load.
/// The last few are kept by file (its size and modification time too, so
/// an image overwritten is read again), size and softness: a card being
/// edited is drawn again on every keystroke with the same art, and a
/// devoid card draws its art twice.
pub(crate) fn fitted(source: &Source, w: u32, h: u32, soft: bool) -> Option<Arc<Pixmap>> {
    type Key = (Source, u64, Option<SystemTime>, u32, u32, bool);
    static KEPT: Mutex<Vec<(Key, Arc<Pixmap>)>> = Mutex::new(Vec::new());
    /// About two cards' art at scale 2 each side of a double-faced card.
    const BUDGET: usize = 64 << 20;
    let (len, modified) = match source {
        Source::File(path) => {
            let meta = std::fs::metadata(path).ok()?;
            (meta.len(), meta.modified().ok())
        }
        Source::Basic(_) => (0, None),
    };
    let key = (source.clone(), len, modified, w, h, soft);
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
    let image = match source {
        Source::File(path) => load(path).ok()?,
        Source::Basic(index) => image::load_from_memory(crate::basic_lands::ART[*index]).ok()?.into_rgba8(),
    };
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

    /// A 16×8 JPEG, its left half red and its right half blue, with the
    /// EXIF orientation `value` (a phone's photo has one).
    fn jpeg_turned(value: u8) -> Vec<u8> {
        let picture = image::RgbImage::from_fn(16, 8, |x, _| match x < 8 {
            true => image::Rgb([255, 0, 0]),
            false => image::Rgb([0, 0, 255]),
        });
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 100).encode_image(&picture).unwrap();
        let mut exif = b"Exif\0\0MM\0\x2a\0\0\0\x08\0\x01".to_vec();
        exif.extend_from_slice(&[0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, value, 0, 0, 0, 0, 0, 0]);
        let mut out = jpeg[..2].to_vec();
        out.extend_from_slice(&[0xFF, 0xE1]);
        out.extend_from_slice(&u16::try_from(exif.len() + 2).unwrap().to_be_bytes());
        out.extend_from_slice(&exif);
        out.extend_from_slice(&jpeg[2..]);
        out
    }

    /// A phone's photo is drawn on the card upright, as the art strip and
    /// Finder show it: its EXIF orientation applied (6: turned a quarter
    /// right; 2: mirrored), and its size the one it shows at. It was drawn
    /// as stored, on its side.
    #[test]
    fn art_is_drawn_the_way_its_exif_orientation_says() {
        let dir = tempfile::tempdir().unwrap();
        let red = |pixel: &image::Rgba<u8>| pixel[0] > 200 && pixel[2] < 60;
        let blue = |pixel: &image::Rgba<u8>| pixel[2] > 200 && pixel[0] < 60;

        let turned = dir.path().join("turned.jpg");
        std::fs::write(&turned, jpeg_turned(6)).unwrap();
        let art = load(&turned).unwrap();
        assert_eq!(art.dimensions(), (8, 16), "upright");
        assert!(red(art.get_pixel(4, 3)) && blue(art.get_pixel(4, 12)), "the left half on top");
        assert_eq!(card::image_file::dimensions(&turned).unwrap(), (8, 16));

        let mirrored = dir.path().join("mirrored.jpg");
        std::fs::write(&mirrored, jpeg_turned(2)).unwrap();
        let art = load(&mirrored).unwrap();
        assert_eq!(art.dimensions(), (16, 8));
        assert!(blue(art.get_pixel(3, 4)) && red(art.get_pixel(12, 4)), "mirrored");
        assert_eq!(card::image_file::dimensions(&mirrored).unwrap(), (16, 8));
    }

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
