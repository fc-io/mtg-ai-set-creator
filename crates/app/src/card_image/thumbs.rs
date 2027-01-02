//! Grid-size copies kept on disk, so a big format's cards scrolled back to,
//! or seen again in a later run, show without being drawn again: each copy
//! at most [`MAX_WIDTH`] wide, at its exact size on screen, in
//! `~/Library/Caches/mtg-ai-set-creator/thumbnails/` as
//! `<cache key>-<width>.thumb`. A Sample Set card's full render is about
//! 1 MB on disk and its thumbnail about 90 KB, so the folder holds some
//! 24,000 cards within [`BUDGET`] where the renders' holds about 1,000.
//!
//! A file is the colors as a JPEG (quality [`QUALITY`]) and the
//! transparency (the card's rounded corners) as a grayscale PNG; each is
//! read in a millisecond or two. Reading one marks it used (once an hour
//! at most), and the least recently used go first once the folder is past
//! its budget: at the start and whenever another sixteenth of it was
//! written.

use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};

use image::{ImageEncoder as _, RgbaImage};

/// The widest copy kept as a thumbnail: a grid's or a deck's card, not a
/// card's own tab.
pub const MAX_WIDTH: u32 = 512;
/// The thumbnails kept on disk.
pub const BUDGET: u64 = 2 << 30;
/// JPEG quality: text at grid size stays as sharp as the copy drawn.
const QUALITY: u8 = 90;
const MAGIC: &[u8; 8] = b"MTGTHMB1";
const EXT: &str = "thumb";

/// Where thumbnails are kept, if the system has a cache folder.
pub fn dir() -> Option<PathBuf> {
    dirs::cache_dir().map(|dir| dir.join("mtg-ai-set-creator").join("thumbnails"))
}

fn path(dir: &Path, key: &blake3::Hash, width: u32) -> PathBuf {
    dir.join(format!("{}-{width}.{EXT}", key.to_hex()))
}

/// Whether a copy `width` wide is kept as a thumbnail.
pub fn kept(width: u32) -> bool {
    width <= MAX_WIDTH
}

/// The thumbnail of the render `key` at `width` × `height`, if there is
/// one of that size; marked as used if it wasn't within [`MARK_EVERY`] (a
/// write for every read would slow the reads that come fastest, a grid
/// scrolled back through).
pub fn load(dir: &Path, key: &blake3::Hash, width: u32, height: u32) -> Option<RgbaImage> {
    let path = path(dir, key, width);
    let mut file = std::fs::File::open(&path).ok()?;
    let modified = file.metadata().and_then(|meta| meta.modified()).ok();
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    let image = decode(&bytes).filter(|image| image.dimensions() == (width, height))?;
    let stale = modified.is_none_or(|at| at.elapsed().is_ok_and(|age| age > MARK_EVERY));
    if stale && let Ok(file) = std::fs::File::options().append(true).open(&path) {
        let _ = file.set_modified(std::time::SystemTime::now());
    }
    Some(image)
}

/// How often a thumbnail read is marked as used, at most.
const MARK_EVERY: std::time::Duration = std::time::Duration::from_secs(3600);

/// Whether the render `key` has a thumbnail `width` wide.
pub fn has(dir: &Path, key: &blake3::Hash, width: u32) -> bool {
    path(dir, key, width).is_file()
}

/// Saves `image` as the thumbnail of the render `key`, through a temporary
/// file so a reader never sees half of it; prunes the folder once another
/// sixteenth of its budget was written.
pub fn save(dir: &Path, key: &blake3::Hash, image: &RgbaImage) -> anyhow::Result<()> {
    std::fs::create_dir_all(dir)?;
    let bytes = encode(image)?;
    let path = path(dir, key, image.width());
    let tmp = path.with_extension(format!("{EXT}.tmp"));
    std::fs::File::create(&tmp)?.write_all(&bytes)?;
    std::fs::rename(&tmp, &path)?;
    PRUNER.wrote(dir, bytes.len() as u64, BUDGET);
    Ok(())
}

static PRUNER: super::store::Pruner = super::store::Pruner::new();

/// `image` as a thumbnail file: [`MAGIC`], its size, the JPEG of its
/// colors, and the PNG of its transparency if any pixel isn't opaque.
fn encode(image: &RgbaImage) -> anyhow::Result<Vec<u8>> {
    let (w, h) = image.dimensions();
    let rgb: Vec<u8> = image.pixels().flat_map(|pixel| [pixel[0], pixel[1], pixel[2]]).collect();
    let mut jpeg = Vec::with_capacity(64 << 10);
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, QUALITY).write_image(
        &rgb,
        w,
        h,
        image::ExtendedColorType::Rgb8,
    )?;
    let alpha: Vec<u8> = image.pixels().map(|pixel| pixel[3]).collect();
    let mut mask = Vec::new();
    if alpha.iter().any(|a| *a != 255) {
        image::codecs::png::PngEncoder::new_with_quality(
            &mut mask,
            image::codecs::png::CompressionType::Fast,
            image::codecs::png::FilterType::Sub,
        )
        .write_image(&alpha, w, h, image::ExtendedColorType::L8)?;
    }
    let mut out = Vec::with_capacity(MAGIC.len() + 12 + jpeg.len() + mask.len());
    out.extend_from_slice(MAGIC);
    for n in [w, h, jpeg.len() as u32] {
        out.extend_from_slice(&n.to_le_bytes());
    }
    out.extend_from_slice(&jpeg);
    out.extend_from_slice(&mask);
    Ok(out)
}

/// A thumbnail file's image, if it is whole.
fn decode(bytes: &[u8]) -> Option<RgbaImage> {
    let rest = bytes.strip_prefix(MAGIC)?;
    let number = |at: usize| Some(u32::from_le_bytes(rest.get(at..at + 4)?.try_into().ok()?));
    let (w, h, jpeg_len) = (number(0)?, number(4)?, number(8)? as usize);
    let jpeg = rest.get(12..12 + jpeg_len)?;
    let mask = &rest[12 + jpeg_len..];
    let rgb = image::load_from_memory_with_format(jpeg, image::ImageFormat::Jpeg).ok()?.into_rgb8();
    if rgb.dimensions() != (w, h) {
        return None;
    }
    let alpha = if mask.is_empty() {
        None
    } else {
        let alpha = image::load_from_memory_with_format(mask, image::ImageFormat::Png).ok()?.into_luma8();
        if alpha.dimensions() != (w, h) {
            return None;
        }
        Some(alpha)
    };
    let mut out = RgbaImage::new(w, h);
    for (ix, (pixel, color)) in out.pixels_mut().zip(rgb.pixels()).enumerate() {
        let a = alpha.as_ref().map_or(255, |alpha| alpha.as_raw()[ix]);
        *pixel = image::Rgba([color[0], color[1], color[2], a]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A card-like image: rounded clear corners, a dark border, a light
    /// text box with dark strokes, and noisy "art".
    fn card_like(w: u32, h: u32) -> RgbaImage {
        let mut seed = 0x9e37_79b9_u32;
        RgbaImage::from_fn(w, h, |x, y| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let r = w / 20;
            let corner = |cx: u32, cy: u32| {
                let (dx, dy) = (x as i64 - cx as i64, y as i64 - cy as i64);
                dx * dx + dy * dy > (r * r) as i64
            };
            let outside = (x < r && y < r && corner(r, r))
                || (x >= w - r && y < r && corner(w - r, r))
                || (x < r && y >= h - r && corner(r, h - r))
                || (x >= w - r && y >= h - r && corner(w - r, h - r));
            if outside {
                image::Rgba([0, 0, 0, 0])
            } else if x < 10 || y < 10 || x >= w - 10 || y >= h - 10 {
                image::Rgba([12, 10, 8, 255])
            } else if y > h / 2 {
                let stroke = (x / 3 + y / 7) % 5 == 0;
                if stroke { image::Rgba([20, 20, 20, 255]) } else { image::Rgba([235, 228, 210, 255]) }
            } else {
                let [a, b, c, _] = seed.to_le_bytes();
                image::Rgba([a / 2 + 60, b / 3 + 40, c / 4 + 30, 255])
            }
        })
    }

    #[test]
    fn a_thumbnail_comes_back_close_with_its_corners_exact() {
        let dir = tempfile::tempdir().unwrap();
        let key = blake3::hash(b"card");
        let image = card_like(352, 491);
        save(dir.path(), &key, &image).unwrap();
        let loaded = load(dir.path(), &key, 352, 491).expect("saved");
        assert_eq!(loaded.dimensions(), (352, 491));
        // The transparency exactly, the colors within JPEG's error.
        let mut worst = 0;
        let mut total: u64 = 0;
        for (a, b) in image.pixels().zip(loaded.pixels()) {
            assert_eq!(a[3], b[3]);
            if a[3] == 255 {
                for c in 0..3 {
                    let d = (a[c] as i32 - b[c] as i32).unsigned_abs();
                    worst = worst.max(d);
                    total += d as u64;
                }
            }
        }
        let mean = total as f64 / (352. * 491. * 3.);
        assert!(mean < 6., "mean error {mean}, worst {worst}");
        let size = std::fs::metadata(path(dir.path(), &key, 352)).unwrap().len();
        assert!(size < 352 * 491 * 4 / 4, "{size} bytes");
        assert!(load(dir.path(), &key, 300, 419).is_none(), "another width");
        assert!(load(dir.path(), &blake3::hash(b"other"), 352, 491).is_none());
    }

    #[test]
    fn an_opaque_image_needs_no_mask_and_a_damaged_file_is_not_loaded() {
        let dir = tempfile::tempdir().unwrap();
        let key = blake3::hash(b"opaque");
        let image = RgbaImage::from_pixel(40, 56, image::Rgba([200, 100, 50, 255]));
        save(dir.path(), &key, &image).unwrap();
        let loaded = load(dir.path(), &key, 40, 56).unwrap();
        assert!(loaded.pixels().all(|p| p[3] == 255));
        let file = path(dir.path(), &key, 40);
        let bytes = std::fs::read(&file).unwrap();
        std::fs::write(&file, &bytes[..bytes.len() / 2]).unwrap();
        assert!(load(dir.path(), &key, 40, 56).is_none());
        std::fs::write(&file, b"not a thumbnail").unwrap();
        assert!(load(dir.path(), &key, 40, 56).is_none());
    }

    /// Reading a thumbnail marks it used (once an hour at most): past the
    /// budget, the one read stays and the one left alone goes.
    #[test]
    fn the_least_recently_used_go_first() {
        let dir = tempfile::tempdir().unwrap();
        let image = card_like(100, 140);
        let (old, new) = (blake3::hash(b"old"), blake3::hash(b"new"));
        save(dir.path(), &old, &image).unwrap();
        save(dir.path(), &new, &image).unwrap();
        let hours_ago = std::time::SystemTime::now() - MARK_EVERY * 2;
        let old_file = path(dir.path(), &old, 100);
        std::fs::File::options().append(true).open(&old_file).unwrap().set_modified(hours_ago).unwrap();
        let new_file = path(dir.path(), &new, 100);
        let written = std::fs::metadata(&new_file).unwrap().modified().unwrap();
        assert!(load(dir.path(), &new, 100, 140).is_some());
        assert_eq!(std::fs::metadata(&new_file).unwrap().modified().unwrap(), written, "used within the hour");
        std::fs::File::options().append(true).open(&new_file).unwrap().set_modified(hours_ago).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        assert!(load(dir.path(), &old, 100, 140).is_some(), "read: used just now");
        let one = std::fs::metadata(path(dir.path(), &old, 100)).unwrap().len();
        super::super::store::prune_disk(dir.path(), one);
        assert!(load(dir.path(), &old, 100, 140).is_some());
        assert!(load(dir.path(), &new, 100, 140).is_none());
    }
}
