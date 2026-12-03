//! Procedural frame textures, our own: a marble (mottled stone with
//! veins) graded through a look's colours as light, dark and contrasty as
//! printed frames measure, and the same finer and fainter for the plates'
//! and the text box's grain. The noise fields are computed at the
//! template's 2× (1488 × 2078), so baked frames have real detail there.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use resvg::tiny_skia::{FilterQuality, Paint, Pattern, Pixmap, SpreadMode, Transform};

use super::look::{Body, Look, times};

/// Texture pixels per canonical pixel.
const R: f32 = 1.;
const W: u32 = 744;
const H: u32 = 1039;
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

/// A pixmap and the canonical size it covers.
fn pattern(pixmap: &Pixmap, over_w: f32, over_h: f32, opacity: f32) -> Paint<'_> {
    let ts = Transform::from_scale(over_w / pixmap.width() as f32, over_h / pixmap.height() as f32);
    Paint {
        shader: Pattern::new(pixmap.as_ref(), SpreadMode::Pad, FilterQuality::Bicubic, opacity, ts),
        anti_alias: true,
        ..Paint::default()
    }
}

fn channels(c: u32) -> [f32; 3] {
    [(c >> 16) & 0xff, (c >> 8) & 0xff, c & 0xff].map(|c| c as f32)
}

/// The marble at feature scale `scale` (1: blotches about 100 canonical
/// pixels across), one value per pixel: mottling with lighter veins.
fn marble(scale: f32) -> Vec<f32> {
    let n = (W * H) as usize;
    let mut field = Vec::with_capacity(n);
    let unit = 100. * R * scale;
    for y in 0..H {
        for x in 0..W {
            let (u, v) = (x as f32 / unit, y as f32 / unit);
            let warp = fbm(u * 0.6, v * 0.6, 11, 3);
            let t = fbm(u * 0.9 + warp * 1.6, v * 0.9 - warp * 1.2, 23, 5);
            let tone = ((t - 0.5) * 1.9 + 0.5).clamp(0., 1.);
            // Veins: where a warped diagonal wave crosses zero.
            let wave = (u * 0.8 + v * 0.45 + fbm(u * 0.7, v * 0.7, 37, 4) * 3.4) * std::f32::consts::PI;
            let d = (wave.sin().abs() / 0.22).min(1.);
            let soft = 1. - d * d * (3. - 2. * d);
            let fine = fbm(u * 3., v * 3., 41, 2);
            let vein = (soft * (0.2 + 0.8 * fine) * 0.8).clamp(0., 1.);
            field.push(tone * 0.8 + vein * 0.5);
        }
    }
    field
}

/// A night sky's nebula at feature scale `scale`: soft clouds, no veins.
fn nebula(scale: f32) -> Vec<f32> {
    let mut field = Vec::with_capacity((W * H) as usize);
    let unit = 100. * R * scale;
    for y in 0..H {
        for x in 0..W {
            let (u, v) = (x as f32 / unit, y as f32 / unit);
            let warp = fbm(u * 0.5, v * 0.5, 13, 3);
            let cloud = fbm(u * 0.8 + warp * 2.2, v * 0.8 - warp * 1.7, 29, 6);
            let dust = fbm(u * 4., v * 4., 43, 3);
            field.push(cloud * 0.85 + dust * 0.15);
        }
    }
    field
}

/// Grainy metal at feature scale `scale`: a fine crackle, broad
/// mottling, and long thin scratches running diagonally, darker.
fn etched(scale: f32) -> Vec<f32> {
    let mut field = Vec::with_capacity((W * H) as usize);
    let unit = 100. * R * scale;
    for y in 0..H {
        for x in 0..W {
            let (u, v) = (x as f32 / unit, y as f32 / unit);
            let mottle = fbm(u * 0.7, v * 0.7, 17, 4);
            let crackle = fbm(u * 9., v * 9., 19, 3);
            // Noise stretched along a diagonal: long streaks.
            let streak = fbm((u + v * 0.35) * 0.6, (v - u * 0.35) * 16., 31, 3);
            let scratch = ((streak - 0.68) / 0.08).clamp(0., 1.);
            field.push(mottle * 0.55 + crackle * 0.45 - scratch * 0.35);
        }
    }
    field
}

/// The field's values at its 10th, 50th and 90th percentiles where the
/// frame body shows on a regular card (its sides and top), the parts
/// print was measured on.
fn percentiles(field: &[f32]) -> [f32; 3] {
    let at = |x: f32, y: f32| field[(y * R) as usize * W as usize + (x * R) as usize];
    let mut sample = Vec::new();
    for y in (50..900).step_by(2) {
        for x in (30..50).chain(694..714).step_by(2) {
            sample.push(at(x as f32, y as f32));
        }
    }
    for y in (30..46).step_by(2) {
        for x in (60..680).step_by(4) {
            sample.push(at(x as f32, y as f32));
        }
    }
    sample.sort_by(f32::total_cmp);
    let at = |q: f32| sample[((sample.len() - 1) as f32 * q) as usize];
    [at(0.1), at(0.5), at(0.9)]
}

/// The marble in `look`'s stone colours: the field's 10th, 50th and 90th
/// percentiles get the three colours, as printed frames' darkest tenth,
/// middle and lightest tenth measure, and the rest is graded between
/// (and beyond) them, so the texture is as light, dark and contrasty as
/// print's.
fn colour_stone(stone: (u32, u32, u32), grain: f32, body: Body) -> Pixmap {
    let field = match body {
        Body::Nyx => nebula(grain),
        Body::Etched => etched(grain),
        _ => marble(grain),
    };
    let q = percentiles(&field);
    let c = [channels(stone.0), channels(stone.1), channels(stone.2)];
    let mut pixmap = Pixmap::new(W, H).expect("the texture has a size");
    for (px, &f) in pixmap.data_mut().as_chunks_mut::<4>().0.iter_mut().zip(&field) {
        // The segment f falls in, extended past the ends.
        let (i, t) = if f < q[1] { (0, (f - q[0]) / (q[1] - q[0])) } else { (1, (f - q[1]) / (q[2] - q[1])) };
        for ch in 0..3 {
            px[ch] = (c[i][ch] + (c[i + 1][ch] - c[i][ch]) * t).round().clamp(0., 255.) as u8;
        }
        px[3] = 255;
    }
    pixmap
}

type Key = [u32; 5];
static STONES: LazyLock<Mutex<HashMap<Key, Pixmap>>> = LazyLock::new(Default::default);

/// `look`'s frame body over the whole card (canonical pixels): its
/// marble, or the marble under frost. (A nyx sky's stars
/// are drawn over it at full size: `stars`.)
pub fn stone(look: &Look) -> Pixmap {
    match look.body {
        Body::Marble | Body::Nyx | Body::Etched => graded_as(look.stone, look.grain, look.body),
        Body::Snow => snow(look),
        Body::Beaded => beaded(look),
    }
}

/// Frost drifting over the marble, as printed snow frames are: about
/// half the frame white, the colour showing through between.
fn snow(look: &Look) -> Pixmap {
    let mut pixmap = graded(look.stone, look.grain);
    let unit = 90. * R;
    let (lo, hi) = (channels(0xcfd3dd), channels(0xfaf9fc));
    for (i, px) in pixmap.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = ((i as u32 % W) as f32 / unit, (i as u32 / W) as f32 / unit);
        let drift = fbm(x * 1.3, y * 1.3, 53, 5);
        let cover = ((drift - 0.36) / 0.14).clamp(0., 1.);
        let cover = cover * cover * (3. - 2. * cover);
        // The frost's own grain, and crystals: fine bright specks.
        let grain = fbm(x * 9., y * 9., 59, 2);
        let speck = if lattice((x * unit / 2.) as i32, (y * unit / 2.) as i32, 61) > 0.985 { 1. } else { 0. };
        let tone = (grain * 0.8 + speck * 0.4).min(1.);
        for ch in 0..3 {
            let frost = lo[ch] + (hi[ch] - lo[ch]) * tone;
            px[ch] = (px[ch] as f32 + (frost - px[ch] as f32) * cover).round() as u8;
        }
    }
    pixmap
}

/// Clouded dark stone (no veins) set with glossy beads, as printed black
/// frames are: in cells about 16 px across, a bead of 4 to 8 px in about
/// two thirds of them, near-black with a highlight up and to the left and
/// a faint rim.
fn beaded(look: &Look) -> Pixmap {
    let mut pixmap = graded_as(look.stone, look.grain, Body::Nyx);
    let cell = 16. * R;
    let bead = |cx: i32, cy: i32| -> Option<(f32, f32, f32)> {
        if lattice(cx, cy, 83) > 0.65 {
            return None;
        }
        let x = (cx as f32 + 0.2 + 0.6 * lattice(cx, cy, 89)) * cell;
        let y = (cy as f32 + 0.2 + 0.6 * lattice(cx, cy, 97)) * cell;
        Some((x, y, (4. + 4. * lattice(cx, cy, 101)) * R))
    };
    let shine = channels(0xd8dde0);
    for (i, px) in pixmap.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = ((i as u32 % W) as f32, (i as u32 / W) as f32);
        let (gx, gy) = ((x / cell) as i32, (y / cell) as i32);
        for (cx, cy) in (gx - 1..=gx + 1).flat_map(|cx| (gy - 1..=gy + 1).map(move |cy| (cx, cy))) {
            let Some((bx, by, r)) = bead(cx, cy) else { continue };
            let (dx, dy) = ((x - bx) / r, (y - by) / r);
            let d2 = dx * dx + dy * dy;
            if d2 > 1. {
                continue;
            }
            // A sphere lit from the upper left: dark body, a sharp
            // highlight, a lighter rim.
            let nz = (1. - d2).sqrt();
            let light = ((-dx * 0.5 - dy * 0.6 + nz * 0.62) / 1.).max(0.);
            let spec = light.powi(16);
            let rim = d2.powi(3) * 0.3;
            let k = (0.06 + 0.8 * spec + rim).min(1.);
            for ch in 0..3 {
                let base = 10. + 8. * nz;
                px[ch] = (base + (shine[ch] - base) * k).round().clamp(0., 255.) as u8;
            }
            break;
        }
    }
    pixmap
}

/// A nyx sky's stars, at canonical positions: (x, y, radius, brightness);
/// a few large and soft, most pin-points.
pub fn stars() -> Vec<(f32, f32, f32, f32)> {
    (0..3200)
        .map(|i| {
            let x = lattice(i, 1, 71) * CW;
            let y = lattice(i, 2, 71) * CH;
            let size = lattice(i, 3, 71);
            let r = 0.4 + size.powi(5) * 3.2;
            (x, y, r, 0.45 + 0.55 * lattice(i, 4, 71))
        })
        .collect()
}

/// A plain colour's texture: `color` in the middle, `k` of it darker and
/// lighter at the 10th and 90th percentiles, as printed plates and text
/// boxes vary.
pub fn grained(color: u32, k: f32, grain: f32) -> Pixmap {
    graded((times(color, [1. - k; 3]), color, times(color, [1. + k; 3])), grain)
}

fn graded(stone: (u32, u32, u32), grain: f32) -> Pixmap {
    graded_as(stone, grain, Body::Marble)
}

fn graded_as(stone: (u32, u32, u32), grain: f32, body: Body) -> Pixmap {
    let key = [stone.0, stone.1, stone.2, grain.to_bits(), body as u32];
    let mut cache = STONES.lock().unwrap();
    // Land tints and pairs make more looks than frames; keep a few.
    if cache.len() > 40 {
        cache.clear();
    }
    cache.entry(key).or_insert_with(|| colour_stone(stone, grain, body)).clone()
}

pub fn card_paint(pixmap: &Pixmap, opacity: f32) -> Paint<'_> {
    pattern(pixmap, CW, CH, opacity)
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
        let (min, max) =
            (0..pixels.len()).step_by(97).fold((u32::MAX, 0), |(lo, hi), i| (lo.min(lum(i)), hi.max(lum(i))));
        assert!(max - min > 120, "mottled: {min}..{max}");
        let mid = pixels[pixels.len() / 2];
        assert!(mid.blue() > mid.red(), "blue: {mid:?}");
    }
}
