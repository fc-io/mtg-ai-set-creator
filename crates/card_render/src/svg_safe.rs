//! A set's SVG shown on screen. The app's UI library draws an SVG with
//! usvg's own options, which read any image file it names: a full path
//! (`/dev/zero`, until memory runs out; a FIFO, for ever; a person's
//! file) or one relative to the app's working folder. So an SVG of a set's that names any file ([`names_files`]) is
//! drawn here instead, with the renderer's options (images only from the
//! SVG's own folder, regular files: [`crate::template`]), and shown as a
//! PNG ([`png`]); one that names none is shown as it is.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use resvg::tiny_skia::{Pixmap, Transform};

/// The longest side of an SVG drawn here, in pixels.
const MAX_SIDE: f32 = 2048.;

/// Keep only drawable vector content from a downloaded icon. The SVG we
/// save is written by usvg, not an arbitrary response from the network.
pub fn clean_icon(bytes: &[u8]) -> anyhow::Result<String> {
    anyhow::ensure!(
        bytes.len() <= 512 * 1024 && !bytes.starts_with(&[0x1f, 0x8b]),
        "Expected a small, uncompressed SVG"
    );
    let options = usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        ..Default::default()
    };
    let tree = usvg::Tree::from_data(bytes, &options)?;
    let mut tile = Pixmap::new(96, 96).unwrap();
    let scale = 96. / tree.size().width().max(tree.size().height());
    resvg::render(&tree, Transform::from_scale(scale, scale), &mut tile.as_mut());
    anyhow::ensure!(tile.pixels().iter().any(|pixel| pixel.alpha() > 0), "The SVG has no visible shapes");
    Ok(tree.to_string(&usvg::WriteOptions::default()))
}

/// Whether the SVG `bytes` names an image by a path rather than holding
/// it (a data URL); `None` when it isn't an SVG usvg reads. Nothing is
/// read: the names are only noted. (usvg itself ignores the names in a
/// nested SVG.)
pub fn names_files(bytes: &[u8]) -> Option<bool> {
    let named = AtomicBool::new(false);
    let options = usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: usvg::ImageHrefResolver::default_data_resolver(),
            resolve_string: Box::new(|_, _| {
                named.store(true, Ordering::Relaxed);
                None
            }),
        },
        ..Default::default()
    };
    usvg::Tree::from_data(bytes, &options).ok()?;
    Some(named.load(Ordering::Relaxed))
}

/// The SVG file at `path` drawn as a PNG at twice its own size (at most
/// [`MAX_SIDE`] on its longer side), its images only from its own folder;
/// `None` when it doesn't read.
pub fn png(path: &Path) -> Option<Vec<u8>> {
    png_of(&card::platform::read_regular(path).ok()?, path.parent())
}

/// [`png`] of the SVG `bytes`, its images only from `dir`.
pub fn png_of(bytes: &[u8], dir: Option<&Path>) -> Option<Vec<u8>> {
    let tree = usvg::Tree::from_data(bytes, &crate::template::svg_options(dir)).ok()?;
    let size = tree.size();
    let k = (2_f32).min(MAX_SIDE / size.width().max(size.height()));
    let (w, h) = ((size.width() * k).ceil().max(1.) as u32, (size.height() * k).ceil().max(1.) as u32);
    let mut pixmap = Pixmap::new(w, h)?;
    resvg::render(&tree, Transform::from_scale(k, k), &mut pixmap.as_mut());
    let image = crate::art::to_image(&pixmap);
    let mut out = std::io::Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An SVG with a green bar across its top half and an image over all
    /// of it, named `href`.
    fn svg(href: &str) -> String {
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" viewBox=\"0 0 4 4\">\
             <rect width=\"4\" height=\"2\" fill=\"#00ff00\"/>\
             <image width=\"4\" height=\"4\" xlink:href=\"{href}\"/></svg>"
        )
    }

    fn base64(bytes: &[u8]) -> String {
        const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for chunk in bytes.chunks(3) {
            let n = chunk.iter().enumerate().fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
            for i in 0..4 {
                out.push(if i <= chunk.len() { ABC[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
            }
        }
        out
    }

    #[test]
    fn an_svg_naming_a_file_is_told_apart_from_one_holding_its_images() {
        assert_eq!(names_files(svg("/dev/zero").as_bytes()), Some(true));
        assert_eq!(names_files(svg("art/x.png").as_bytes()), Some(true));
        let png = "data:image/png;base64,iVBORw0KGgo=";
        assert_eq!(names_files(svg(png).as_bytes()), Some(false));
        // A nested SVG's file names are ignored by usvg itself (0.46, as the
        // UI library has it, and 0.50): nothing is read for them.
        let nested = format!("data:image/svg+xml;base64,{}", base64(svg("/etc/hosts").as_bytes()));
        assert_eq!(names_files(svg(&nested).as_bytes()), Some(false));
        assert_eq!(names_files(b"<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1 1\"/>"), Some(false));
        assert_eq!(names_files(b"not an svg"), None);
    }

    /// Drawn here, an SVG naming `/dev/zero`, or a link beside it leading
    /// there, is drawn at once and the file never read: its shapes are.
    #[cfg(unix)]
    #[test]
    fn a_dangerous_svg_is_drawn_without_reading_what_it_names() {
        let dir = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink("/dev/zero", dir.path().join("zero.png")).unwrap();
        for (name, href) in [("abs.svg", "/dev/zero"), ("link.svg", "zero.png")] {
            std::fs::write(dir.path().join(name), svg(href)).unwrap();
            let drawn = image::load_from_memory(&png(&dir.path().join(name)).unwrap()).unwrap().to_rgba8();
            assert_eq!(drawn.dimensions(), (8, 8), "{name}: twice its size");
            assert_eq!(drawn.get_pixel(4, 1).0, [0, 255, 0, 255], "{name}: its shapes are drawn");
        }
    }
}
