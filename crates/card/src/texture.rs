//! Frame textures: the mottled, stone-like fill printed frames have, in
//! each frame's colours. The preview lays it under the bars and boxes.

use image::{Rgb, RgbImage};

use crate::Frame;

/// The texture's size, in the card's 63:88 proportions; it is stretched
/// over the frame.
pub const WIDTH: u32 = 315;
pub const HEIGHT: u32 = 440;

/// A frame's light and dark colours, as printed: gold for multicolor,
/// grey-brown for artifacts, tan for lands.
pub fn frame_colors(frame: Frame) -> (u32, u32) {
    match frame {
        Frame::White => (0xf3efdc, 0xc8c0a2),
        Frame::Blue => (0x5ca3dc, 0x0f4a84),
        Frame::Black => (0x55504d, 0x141112),
        Frame::Red => (0xec7f55, 0x972c13),
        Frame::Green => (0x67a468, 0x1b4b29),
        Frame::Multicolor => (0xf2da8e, 0xa9832a),
        Frame::Colorless => (0xe2e4e6, 0xa0a5aa),
        Frame::Artifact => (0xbdb3a7, 0x665c52),
        Frame::Land => (0xd3bb93, 0x7a5f42),
    }
}

fn rgb(color: u32) -> [f32; 3] {
    [(color >> 16) & 0xff, (color >> 8) & 0xff, color & 0xff].map(|c| c as f32)
}

/// A hash of a lattice point to 0..1.
fn lattice(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32)
        .wrapping_mul(0x8da6_b343)
        .wrapping_add((y as u32).wrapping_mul(0xd816_3841))
        .wrapping_add(seed.wrapping_mul(0xcb1a_b31f));
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h & 0xffff) as f32 / 65535.
}

/// Smooth value noise at (x, y), 0..1.
fn noise(x: f32, y: f32, seed: u32) -> f32 {
    let (x0, y0) = (x.floor(), y.floor());
    let (tx, ty) = (x - x0, y - y0);
    let (sx, sy) = (tx * tx * (3. - 2. * tx), ty * ty * (3. - 2. * ty));
    let (ix, iy) = (x0 as i32, y0 as i32);
    let a = lattice(ix, iy, seed);
    let b = lattice(ix + 1, iy, seed);
    let c = lattice(ix, iy + 1, seed);
    let d = lattice(ix + 1, iy + 1, seed);
    let top = a + (b - a) * sx;
    let bottom = c + (d - c) * sx;
    top + (bottom - top) * sy
}

/// Several octaves of noise, 0..1.
fn fbm(x: f32, y: f32, seed: u32) -> f32 {
    let (mut sum, mut amp, mut freq, mut total) = (0., 0.5, 1., 0.);
    for octave in 0..5 {
        sum += noise(x * freq, y * freq, seed + octave) * amp;
        total += amp;
        amp *= 0.5;
        freq *= 2.1;
    }
    sum / total
}

/// The texture of `frame`: its colours mottled with noise, lighter at the
/// top left as if lit from there.
pub fn frame_texture(frame: Frame) -> RgbImage {
    let (light, dark) = frame_colors(frame);
    let (light, dark) = (rgb(light), rgb(dark));
    let seed = frame as u32 + 7;
    RgbImage::from_fn(WIDTH, HEIGHT, |x, y| {
        let (u, v) = (x as f32 / WIDTH as f32, y as f32 / HEIGHT as f32);
        // Broad, stretched mottling with fine grain on top.
        let broad = fbm(u * 5., v * 3., seed);
        let grain = noise(x as f32 * 0.6, y as f32 * 0.6, seed + 99);
        let light_fall = 0.5 - (u * 0.35 + v * 0.65) * 0.5;
        let t = (0.55 - (broad - 0.5) * 1.4 - light_fall * 0.5 + (grain - 0.5) * 0.08).clamp(0., 1.);
        Rgb([0, 1, 2].map(|i| (light[i] + (dark[i] - light[i]) * t).clamp(0., 255.) as u8))
    })
}

/// Writes the texture of `frame` to `dir/frame-<name>.png` unless it is
/// there, and returns its path.
pub fn cached_texture(dir: &std::path::Path, frame: Frame) -> anyhow::Result<std::path::PathBuf> {
    // The version in the name redraws textures when their look changes.
    let path = dir.join(format!("frame-v1-{}.png", frame.name()));
    if !path.exists() {
        std::fs::create_dir_all(dir)?;
        let tmp = dir.join(format!(".frame-{}-{}.png", frame.name(), std::process::id()));
        frame_texture(frame).save(&tmp)?;
        std::fs::rename(&tmp, &path)?;
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn textures_are_stable_and_in_colour() {
        let gold = frame_texture(Frame::Multicolor);
        assert_eq!(gold, frame_texture(Frame::Multicolor));
        assert_eq!(gold.dimensions(), (WIDTH, HEIGHT));
        // Gold: more red and green than blue everywhere.
        assert!(gold.pixels().all(|p| p[0] > p[2] && p[1] > p[2]));
        // Not flat.
        let first = gold.get_pixel(0, 0);
        assert!(gold.pixels().any(|p| p != first));
    }

    #[test]
    fn caches_textures() {
        let dir = tempfile::tempdir().unwrap();
        let path = cached_texture(dir.path(), Frame::Land).unwrap();
        assert!(path.exists());
        assert_eq!(cached_texture(dir.path(), Frame::Land).unwrap(), path);
    }
}
