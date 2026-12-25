//! Placeholder art: an abstract gradient with soft circles in the card's
//! colors, the same for the same seed, until real art is drawn.

use std::path::Path;

use image::{Rgb, RgbImage};

use crate::Frame;

/// The size of placeholder art: the art box's 1.37:1 at a size that reads
/// well when scaled.
pub const WIDTH: u32 = 548;
pub const HEIGHT: u32 = 400;

/// The two colors a frame's art leans to.
fn palette(frame: Frame) -> ([u8; 3], [u8; 3]) {
    match frame {
        Frame::White => ([250, 240, 205], [170, 160, 120]),
        Frame::Blue => ([60, 130, 210], [10, 30, 80]),
        Frame::Black => ([90, 70, 110], [15, 10, 20]),
        Frame::Red => ([240, 120, 50], [110, 20, 15]),
        Frame::Green => ([110, 180, 80], [20, 60, 30]),
        Frame::Multicolor => ([230, 190, 90], [120, 70, 30]),
        Frame::Colorless => ([200, 200, 210], [80, 85, 95]),
        Frame::Artifact => ([190, 180, 170], [70, 65, 60]),
        Frame::Land => ([170, 140, 100], [60, 50, 40]),
    }
}

/// A small deterministic generator, so `seed` picks the same picture.
struct Rng(u64);

impl Rng {
    fn new(seed: &str) -> Self {
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        for byte in seed.bytes() {
            hash = (hash ^ byte as u64).wrapping_mul(0x0100_0000_01b3);
        }
        Rng(hash | 1)
    }

    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}

fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0., 1.);
    [0, 1, 2].map(|i| a[i] as f32 * (1. - t) + b[i] as f32 * t)
}

/// Draws placeholder art for a card of `frame`, picked by `seed`.
pub fn placeholder(seed: &str, frame: Frame) -> RgbImage {
    let (light, dark) = palette(frame);
    let mut rng = Rng::new(seed);
    let angle = rng.next() * std::f32::consts::TAU;
    let (dx, dy) = (angle.cos(), angle.sin());
    let circles: Vec<(f32, f32, f32, f32)> = (0..7)
        .map(|_| {
            (rng.next() * WIDTH as f32, rng.next() * HEIGHT as f32, 40. + rng.next() * 160., rng.next() * 0.5 - 0.15)
        })
        .collect();
    RgbImage::from_fn(WIDTH, HEIGHT, |x, y| {
        let (fx, fy) = (x as f32, y as f32);
        let u = ((fx / WIDTH as f32 - 0.5) * dx + (fy / HEIGHT as f32 - 0.5) * dy) + 0.5;
        let mut color = mix(light, dark, u);
        for &(cx, cy, r, strength) in &circles {
            let d = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt() / r;
            if d < 1. {
                let glow = (1. - d * d) * strength;
                for c in &mut color {
                    *c += (255. - *c) * glow.max(0.) + *c * glow.min(0.);
                }
            }
        }
        // A soft vignette, as art boxes have.
        let vx = fx / WIDTH as f32 - 0.5;
        let vy = fy / HEIGHT as f32 - 0.5;
        let vignette = 1. - (vx * vx + vy * vy) * 0.8;
        Rgb(color.map(|c| (c * vignette).clamp(0., 255.) as u8))
    })
}

/// Placeholder art for version `version` of a card's art: another
/// picture from the same seed, its colors turned round the hue circle
/// (version 1 is [`placeholder`]).
pub fn placeholder_version(seed: &str, frame: Frame, version: u32) -> RgbImage {
    if version <= 1 {
        return placeholder(seed, frame);
    }
    let mut image = placeholder(&format!("{seed} #{version}"), frame);
    let degrees = 50. * (version - 1) as f32;
    for pixel in image.pixels_mut() {
        pixel.0 = rotate_hue(pixel.0, degrees);
    }
    image
}

/// `rgb` turned `degrees` round the hue circle, keeping its luminance.
fn rotate_hue(rgb: [u8; 3], degrees: f32) -> [u8; 3] {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let [r, g, b] = rgb.map(|c| c as f32);
    // The standard luminance-preserving hue rotation matrix.
    let rows = [
        [(0.213, 0.787, -0.213), (0.715, -0.715, -0.715), (0.072, -0.072, 0.928)],
        [(0.213, -0.213, 0.143), (0.715, 0.285, 0.140), (0.072, -0.072, -0.283)],
        [(0.213, -0.213, -0.787), (0.715, -0.715, 0.715), (0.072, 0.928, 0.072)],
    ];
    rows.map(|row| {
        let weight = |(lum, c, s): (f32, f32, f32)| lum + c * cos + s * sin;
        (r * weight(row[0]) + g * weight(row[1]) + b * weight(row[2])).round().clamp(0., 255.) as u8
    })
}

/// Writes placeholder art for `frame`, picked by `seed`, as a PNG at `path`.
pub fn write_placeholder(path: &Path, seed: &str, frame: Frame) -> anyhow::Result<()> {
    write_png(path, &placeholder(seed, frame))
}

/// Writes [`placeholder_version`] `version` as a PNG at `path`.
pub fn write_placeholder_version(path: &Path, seed: &str, frame: Frame, version: u32) -> anyhow::Result<()> {
    write_png(path, &placeholder_version(seed, frame, version))
}

/// `image` as a PNG at `path`, never through a link there or beside it
/// ([`crate::project::atomic_write_bytes`]).
fn write_png(path: &Path, image: &RgbImage) -> anyhow::Result<()> {
    let mut png = std::io::Cursor::new(Vec::new());
    image.write_to(&mut png, image::ImageFormat::Png)?;
    crate::project::atomic_write_bytes(path, png.get_ref())?;
    Ok(())
}

/// Whether the image at `path` looks like placeholder art: drawn by this
/// module, at exactly its size. Missing or unreadable files count too, so
/// generated art replaces them.
pub fn is_placeholder(path: &Path) -> bool {
    image::image_dimensions(path).map_or(true, |size| size == (WIDTH, HEIGHT))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A set from someone else can bring a link where the art goes, to a
    /// file outside the set that isn't there yet.
    #[cfg(unix)]
    #[test]
    fn placeholder_art_replaces_a_link_at_its_name_and_never_writes_through_it() {
        let dir = tempfile::tempdir().unwrap();
        let (art, outside) = (dir.path().join("set/card art/bear.png"), dir.path().join("outside.png"));
        std::fs::create_dir_all(art.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&outside, &art).unwrap();
        write_placeholder(&art, "Bear", Frame::Green).unwrap();
        assert!(!outside.exists(), "nothing was written outside the set");
        assert!(std::fs::symlink_metadata(&art).unwrap().is_file());
        assert_eq!(image::image_dimensions(&art).unwrap(), (WIDTH, HEIGHT));
    }

    #[test]
    fn same_seed_same_picture() {
        let a = placeholder("Serra Angel", Frame::White);
        assert_eq!(a, placeholder("Serra Angel", Frame::White));
        assert_ne!(a, placeholder("Shivan Dragon", Frame::White));
        assert_eq!(placeholder_version("Serra Angel", Frame::White, 1), a);
        assert_ne!(placeholder_version("Serra Angel", Frame::White, 2), a);
    }

    #[test]
    fn knows_placeholders_by_size() {
        let dir = tempfile::tempdir().unwrap();
        let placeholder = dir.path().join("a.png");
        write_placeholder(&placeholder, "A", Frame::Red).unwrap();
        assert!(is_placeholder(&placeholder));
        assert!(is_placeholder(&dir.path().join("missing.png")));
        let real = dir.path().join("b.png");
        RgbImage::new(1536, 1024).save(&real).unwrap();
        assert!(!is_placeholder(&real));
    }

    #[test]
    fn hue_rotation_keeps_grey_and_turns_colour() {
        assert_eq!(rotate_hue([128, 128, 128], 120.), [128, 128, 128]);
        let [r, g, _] = rotate_hue([200, 30, 30], 120.);
        assert!(g > r, "red turns towards green");
    }
}
