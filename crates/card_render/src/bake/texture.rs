//! Procedural frame textures, our own: a marble for the frame body
//! (mottled stone with soft veins, lit from the top left) coloured per
//! look, and grain overlays that give the plates and the text box's
//! parchment their texture. The noise fields are computed at the
//! template's 2× (1488 × 2078), so baked frames have real detail there.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use resvg::tiny_skia::{FilterQuality, Paint, Pattern, Pixmap, SpreadMode, Transform};

use super::look::Look;

/// Texture pixels per canonical pixel.
const R: f32 = 2.;
const W: u32 = 744 * 2;
const H: u32 = 1039 * 2;
/// The canonical size the textures cover.
const CW: f32 = 744.;
const CH: f32 = 1039.;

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

/// Smooth value noise, 0..1.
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
    top + (c + (d - c) * sx - top) * sy
}

/// `octaves` of noise, 0..1.
fn fbm(x: f32, y: f32, seed: u32, octaves: u32) -> f32 {
    let (mut sum, mut amp, mut freq, mut total) = (0., 0.5, 1., 0.);
    for octave in 0..octaves {
        sum += noise(x * freq, y * freq, seed + octave) * amp;
        total += amp;
        amp *= 0.5;
        freq *= 2.03;
    }
    sum / total
}

/// The marble's two fields per canonical pixel: the mottling (0..1) and
/// how much vein is there (0..1).
struct Marble {
    tone: Vec<f32>,
    vein: Vec<f32>,
}

static MARBLE: LazyLock<Marble> = LazyLock::new(|| {
    let n = (W * H) as usize;
    let (mut tone, mut vein) = (Vec::with_capacity(n), Vec::with_capacity(n));
    for y in 0..H {
        for x in 0..W {
            // Units of about 100 canonical pixels.
            let (u, v) = (x as f32 / (100. * R), y as f32 / (100. * R));
            let warp = fbm(u * 0.6, v * 0.6, 11, 3);
            let t = fbm(u * 0.9 + warp * 1.6, v * 0.9 - warp * 1.2, 23, 5);
            // Contrast round the middle.
            tone.push(((t - 0.5) * 1.9 + 0.5).clamp(0., 1.));
            // Veins: where a warped diagonal wave crosses zero.
            let wave =
                (u * 0.8 + v * 0.45 + fbm(u * 0.7, v * 0.7, 37, 4) * 3.4) * std::f32::consts::PI;
            let d = (wave.sin().abs() / 0.22).min(1.);
            let soft = 1. - d * d * (3. - 2. * d);
            let fine = fbm(u * 3., v * 3., 41, 2);
            vein.push((soft * (0.2 + 0.8 * fine) * 0.8).clamp(0., 1.));
        }
    }
    Marble { tone, vein }
});

/// A pixmap and the canonical size it covers.
fn pattern(pixmap: &Pixmap, over_w: f32, over_h: f32, opacity: f32) -> Paint<'_> {
    let ts = Transform::from_scale(
        over_w / pixmap.width() as f32,
        over_h / pixmap.height() as f32,
    );
    Paint {
        shader: Pattern::new(
            pixmap.as_ref(),
            SpreadMode::Pad,
            FilterQuality::Bicubic,
            opacity,
            ts,
        ),
        anti_alias: true,
        ..Paint::default()
    }
}

fn channels(c: u32) -> [f32; 3] {
    [(c >> 16) & 0xff, (c >> 8) & 0xff, c & 0xff].map(|c| c as f32)
}

/// The marble in `look`'s stone colours, lit from the top left.
fn colour_stone(look: &Look) -> Pixmap {
    let marble = &*MARBLE;
    let (light, dark, vein) = (
        channels(look.stone.0),
        channels(look.stone.1),
        channels(look.stone.2),
    );
    let mut pixmap = Pixmap::new(W, H).expect("the texture has a size");
    for (i, px) in pixmap
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        let (x, y) = ((i as u32 % W) as f32, (i as u32 / W) as f32);
        let lit = 1. - (x / W as f32 * 0.35 + y / H as f32 * 0.65);
        let t = (marble.tone[i] * 0.75 + lit * 0.25).clamp(0., 1.);
        let k = marble.vein[i] * 0.55;
        for c in 0..3 {
            let base = dark[c] + (light[c] - dark[c]) * t;
            px[c] = (base + (vein[c] - base) * k).round() as u8;
        }
        px[3] = 255;
    }
    pixmap
}

type Key = [u32; 3];
static STONES: LazyLock<Mutex<HashMap<Key, Pixmap>>> = LazyLock::new(Default::default);

/// A paint of `look`'s marble over the whole card (canonical pixels).
pub fn stone(look: &Look) -> Pixmap {
    let key = [look.stone.0, look.stone.1, look.stone.2];
    let mut cache = STONES.lock().unwrap();
    // Land tints and pairs make more looks than frames; keep a few.
    if cache.len() > 24 {
        cache.clear();
    }
    cache
        .entry(key)
        .or_insert_with(|| colour_stone(look))
        .clone()
}

pub fn card_paint(pixmap: &Pixmap, opacity: f32) -> Paint<'_> {
    pattern(pixmap, CW, CH, opacity)
}

/// The grain over plates: the marble's mottling as light and shade with
/// little alpha, so any colour shows through.
static PLATE_GRAIN: LazyLock<Pixmap> = LazyLock::new(|| {
    let marble = &*MARBLE;
    let mut pixmap = Pixmap::new(W, H).expect("the texture has a size");
    for (i, px) in pixmap
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        let d = marble.tone[i] - 0.5 + marble.vein[i] * 0.4;
        let a = (d.abs() * 0.5).min(1.);
        let c = if d > 0. { a } else { 0. };
        // Premultiplied: white for light, black for shade.
        let (c, a) = ((c * 255.).round() as u8, (a * 255.).round() as u8);
        *px = [c, c, c, a];
    }
    pixmap
});

/// The parchment over text boxes: soft blotches and fibres running across.
static PARCHMENT: LazyLock<Pixmap> = LazyLock::new(|| {
    let (w, h) = (W, H);
    let mut pixmap = Pixmap::new(w, h).expect("the texture has a size");
    for (i, px) in pixmap
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        let (u, v) = (
            (i as u32 % w) as f32 / (100. * R),
            (i as u32 / w) as f32 / (100. * R),
        );
        let blotch = fbm(u * 0.7, v * 0.7, 53, 5) - 0.5;
        let fibre = fbm(u * 1.5, v * 14., 59, 2) - 0.5;
        let speck = lattice(i as i32, 7, 61) - 0.5;
        let d = blotch * 0.8 + fibre * 0.25 + speck * 0.12;
        let a = (d.abs() * 0.2).min(1.);
        let c = if d > 0. { a } else { 0. };
        let (c, a) = ((c * 255.).round() as u8, (a * 255.).round() as u8);
        *px = [c, c, c, a];
    }
    pixmap
});

pub fn plate_grain() -> Paint<'static> {
    card_paint(&PLATE_GRAIN, 1.)
}

pub fn parchment() -> Paint<'static> {
    pattern(&PARCHMENT, CW, CH, 1.)
}

#[cfg(test)]
mod tests {
    use super::*;
    use card::Frame;

    #[test]
    fn stones_are_textured_and_in_their_colours() {
        let blue = stone(&Look::of(Frame::Blue));
        let pixels = blue.pixels();
        let lum = |i: usize| {
            let p = pixels[i];
            p.red() as u32 + p.green() as u32 + p.blue() as u32
        };
        let (min, max) = (0..pixels.len())
            .step_by(97)
            .fold((u32::MAX, 0), |(lo, hi), i| {
                (lo.min(lum(i)), hi.max(lum(i)))
            });
        assert!(max - min > 120, "mottled: {min}..{max}");
        let mid = pixels[pixels.len() / 2];
        assert!(mid.blue() > mid.red(), "blue: {mid:?}");
    }
}
