//! An image file's real format, read from its first bytes rather than
//! trusted from its extension: a JPEG copied to `serra_angel-2.png` is
//! still a JPEG. Every image of the set is opened through [`open`], and a
//! copy is named with [`real_extension`].

use std::io::Read as _;
use std::path::Path;

use image::ImageFormat;

/// The format of the image `bytes` hold, if they start like one.
pub fn sniff(bytes: &[u8]) -> Option<ImageFormat> {
    image::guess_format(bytes).ok()
}

/// The format of the image file at `path`, from its first bytes.
pub fn sniff_file(path: &Path) -> Option<ImageFormat> {
    let mut head = Vec::with_capacity(64);
    std::fs::File::open(path).ok()?.take(64).read_to_end(&mut head).ok()?;
    sniff(&head)
}

/// The usual extension of `format`: `png`, `jpg`, `webp`, `gif`.
pub fn extension_of(format: ImageFormat) -> &'static str {
    format.extensions_str().first().copied().unwrap_or("png")
}

/// The extension the image `bytes` should have, if they are an image.
pub fn real_extension(bytes: &[u8]) -> Option<&'static str> {
    sniff(bytes).map(extension_of)
}

/// The extension the image file at `path` should have, if it is an image.
pub fn real_file_extension(path: &Path) -> Option<&'static str> {
    sniff_file(path).map(extension_of)
}

/// Whether `ext` is one of `format`'s extensions (`jpg` and `jpeg` are
/// both JPEG), ignoring case.
pub fn extension_fits(ext: &str, format: ImageFormat) -> bool {
    format.extensions_str().iter().any(|known| known.eq_ignore_ascii_case(ext))
}

/// `rel` with its extension replaced by the one its content `ext` calls
/// for, unless it already fits: `card art/divination-2.png`, a JPEG, is
/// `card art/divination-2.jpg`.
pub fn with_extension(rel: &str, ext: &str) -> String {
    let path = Path::new(rel);
    let current = path.extension().and_then(|ext| ext.to_str()).unwrap_or("");
    if ImageFormat::from_extension(ext).is_some_and(|format| extension_fits(current, format)) {
        return rel.to_string();
    }
    match rel.rsplit_once('.') {
        Some((stem, old)) if !old.contains('/') && !stem.is_empty() && !stem.ends_with('/') => {
            format!("{stem}.{ext}")
        }
        _ => format!("{rel}.{ext}"),
    }
}

/// `rel` named for the image `bytes` hold ([`with_extension`]); unchanged
/// when they aren't an image.
pub fn named_for(rel: &str, bytes: &[u8]) -> String {
    match real_extension(bytes) {
        Some(ext) => with_extension(rel, ext),
        None => rel.to_string(),
    }
}

/// The image file at `path` decoded in the format of its content, whatever
/// its extension says, and turned as its EXIF orientation says: a phone's
/// photo upright, as the app's image views and Finder show it.
pub fn open(path: &Path) -> image::ImageResult<image::DynamicImage> {
    let mut decoder = image::ImageReader::open(path)?.with_guessed_format()?.into_decoder()?;
    let orientation = orientation(&mut decoder);
    let mut image = image::DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    Ok(image)
}

/// The width and height the image file at `path` shows at ([`open`]): as
/// stored, swapped when its EXIF orientation turns it a quarter.
pub fn dimensions(path: &Path) -> image::ImageResult<(u32, u32)> {
    use image::metadata::Orientation::{Rotate90, Rotate90FlipH, Rotate270, Rotate270FlipH};
    let mut decoder = image::ImageReader::open(path)?.with_guessed_format()?.into_decoder()?;
    let (w, h) = image::ImageDecoder::dimensions(&decoder);
    Ok(match orientation(&mut decoder) {
        Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH => (h, w),
        _ => (w, h),
    })
}

/// A decoder's EXIF orientation; none when it has none or it can't be read.
fn orientation(decoder: &mut impl image::ImageDecoder) -> image::metadata::Orientation {
    decoder.orientation().unwrap_or(image::metadata::Orientation::NoTransforms)
}

#[cfg(test)]
mod tests {
    use super::*;

    const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10, b'J', b'F', b'I', b'F', 0];
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

    #[test]
    fn sniffs_the_content_not_the_name() {
        assert_eq!(sniff(JPEG), Some(ImageFormat::Jpeg));
        assert_eq!(real_extension(JPEG), Some("jpg"));
        assert_eq!(real_extension(PNG), Some("png"));
        assert_eq!(real_extension(b"hello"), None);
    }

    #[test]
    fn renames_only_a_wrong_extension() {
        assert_eq!(named_for("art/divination-2.png", JPEG), "art/divination-2.jpg");
        assert_eq!(named_for("art/divination-2.jpeg", JPEG), "art/divination-2.jpeg");
        assert_eq!(named_for("art/divination-2.JPG", JPEG), "art/divination-2.JPG");
        assert_eq!(named_for("art/divination-2.png", PNG), "art/divination-2.png");
        assert_eq!(named_for("art/notes.png", b"hello"), "art/notes.png");
        assert_eq!(with_extension("art.v2/divination", "jpg"), "art.v2/divination.jpg");
    }

    #[test]
    fn opens_a_png_named_jpg() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("red.jpg");
        let mut bytes = Vec::new();
        image::RgbaImage::from_pixel(3, 2, image::Rgba([255, 0, 0, 255]))
            .write_to(&mut std::io::Cursor::new(&mut bytes), ImageFormat::Png)
            .unwrap();
        std::fs::write(&path, &bytes).unwrap();
        assert!(image::open(&path).is_err(), "trusting the extension fails");
        assert_eq!(sniff_file(&path), Some(ImageFormat::Png));
        assert_eq!(open(&path).unwrap().into_rgba8().dimensions(), (3, 2));
    }
}
