//! The pictures of a split card's halves, which Scryfall has side by side in
//! one image: each cut out for its half, upright as the app draws it, not
//! scaled or changed ([`Art::seam`](card::magic_set::Art)). An adventure's
//! and a flip card's one picture is for the whole card, and stays whole.

use anyhow::{Context as _, Result, ensure};
use image::{DynamicImage, GenericImageView as _, ImageFormat};

/// The largest image cut, either way.
const MAX_SIDE: u32 = 8192;

fn read(bytes: &[u8]) -> Result<DynamicImage> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    (limits.max_image_width, limits.max_image_height) = (Some(MAX_SIDE), Some(MAX_SIDE));
    reader.limits(limits);
    reader.decode().context("the art doesn't read as an image")
}

fn cut(image: &DynamicImage, second: bool, seam: u32) -> Result<Vec<u8>> {
    let (width, height) = image.dimensions();
    let at = (u64::from(width) * u64::from(seam) / 1024) as u32;
    ensure!(at > 0 && at < width, "the art is too narrow for two halves");
    let half = if second { image.crop_imm(at, 0, width - at, height) } else { image.crop_imm(0, 0, at, height) };
    // Lossless: it was compressed once already.
    let mut out = std::io::Cursor::new(Vec::new());
    half.write_to(&mut out, ImageFormat::Png)?;
    Ok(out.into_inner())
}

/// The half of the image `bytes` left of `seam` (of 1024), or right of it.
pub fn half(bytes: &[u8], second: bool, seam: u32) -> Result<Vec<u8>> {
    cut(&read(bytes)?, second, seam)
}

/// Both halves of an image that has two pictures side by side; `None` for
/// one that is of a single picture's shape.
pub fn both(bytes: &[u8], seam: u32) -> Result<Option<[Vec<u8>; 2]>> {
    let image = read(bytes)?;
    // Two landscape pictures: 808 by 280, 1024 by 231. One is 626 by 457.
    if u64::from(image.width()) * 2 < u64::from(image.height()) * 5 {
        return Ok(None);
    }
    Ok(Some([cut(&image, false, seam)?, cut(&image, true, seam)?]))
}
