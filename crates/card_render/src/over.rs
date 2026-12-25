//! Drawing one pixmap over another at whole-pixel offsets, as card layers,
//! symbols and art are composed.

use std::sync::LazyLock;

use resvg::tiny_skia::{Mask, Pixmap, PixmapPaint, Transform};

/// Draws `src` over `dst` with its top left at (`x`, `y`) in `dst`, its
/// alpha times `opacity` (source-over, premultiplied).
///
/// Byte for byte what tiny-skia's `draw_pixmap` draws (the tests check
/// every pixel value), without its pipeline: a pixmap pattern samples with
/// a `gather` stage its fast integer pipeline lacks, so tiny-skia draws
/// every pixel in f32 through a chain of stage calls, most of a card's
/// render time. This does the same f32 arithmetic in the same order (each
/// channel `d × (1 − sa) + s`, clamped, `× 255`, rounded half to even, as
/// its SIMD and plain paths round), and skips clear source pixels and
/// copies opaque ones at full opacity, which the tests show are the same.
pub(crate) fn draw(dst: &mut Pixmap, src: &Pixmap, x: i32, y: i32, opacity: f32) {
    // tiny-skia takes opacity as a NormalizedF32, clamped to 0..=1; at 0
    // it draws nothing.
    let opacity = if opacity.is_nan() { 0. } else { opacity.clamp(0., 1.) };
    if opacity == 0. {
        return;
    }
    if !plain(dst, src, x, y) {
        let paint = PixmapPaint { opacity, ..Default::default() };
        dst.draw_pixmap(x, y, src.as_ref(), &paint, Transform::identity(), None);
        return;
    }
    let unit = &*UNIT;
    for_rows(dst, src, x, y, |_, row_src, row_dst| {
        let pairs = row_src.iter().zip(row_dst);
        if opacity == 1. {
            for (s, d) in pairs {
                match s[3] {
                    0 => {}
                    255 => *d = *s,
                    _ => over(unit, s, d, |c| c),
                }
            }
        } else {
            for (s, d) in pairs {
                if s[3] != 0 {
                    over(unit, s, d, |c| c * opacity);
                }
            }
        }
    });
}

/// Draws `src` over `dst` at (`x`, `y`) where `mask` (in `dst`'s pixels)
/// lets it show, its alpha times the mask's: tiny-skia's `draw_pixmap`
/// with a mask, which scales the source by `m / 255.0` before blending
/// (where a mask value is 255, that's the plain draw's arithmetic).
pub(crate) fn draw_masked(dst: &mut Pixmap, src: &Pixmap, x: i32, y: i32, mask: &Mask) {
    if !plain(dst, src, x, y) || (mask.width(), mask.height()) != (dst.width(), dst.height()) {
        dst.draw_pixmap(x, y, src.as_ref(), &PixmapPaint::default(), Transform::identity(), Some(mask));
        return;
    }
    let unit = &*UNIT;
    let coverage = &*COVERAGE;
    let (mask_w, values) = (mask.width() as usize, mask.data());
    for_rows(dst, src, x, y, |(dx, dy), row_src, row_dst| {
        let row_mask = &values[dy * mask_w + dx..][..row_src.len()];
        for ((s, d), &m) in row_src.iter().zip(row_dst).zip(row_mask) {
            match (m, s[3]) {
                (0, _) | (_, 0) => {}
                (255, 255) => *d = *s,
                (255, _) => over(unit, s, d, |c| c),
                _ => {
                    let k = coverage[m as usize];
                    over(unit, s, d, |c| c * k)
                }
            }
        }
    });
}

/// Whether tiny-skia draws `src` at (`x`, `y`) on `dst` as a plain
/// whole-pixel copy of the overlap. It rounds a negative edge toward
/// zero and makes the rect at least a pixel, so a line one pixel wide (or
/// high) just off the left (or top) edge still draws column (or row) 0
/// from its clamped pattern; and it tiles pixmaps over 8191 pixels.
/// Keeps `pix` only where `mask` lets it show: each channel times the
/// mask's value (tiny-skia's `apply_mask`, destination-in). A mask of
/// another size changes nothing, as tiny-skia's doesn't.
///
/// Byte for byte tiny-skia's integer pipeline, `(c × m + 255) >> 8`,
/// which keeps a pixel under 255 and clears it under 0, so only the
/// outline's edge needs the arithmetic: about 4× faster than running
/// every pixel of the card through the pipeline's stages.
pub(crate) fn apply_mask(pix: &mut Pixmap, mask: &Mask) {
    if (mask.width(), mask.height()) != (pix.width(), pix.height()) {
        return;
    }
    for (px, &m) in pix.data_mut().as_chunks_mut::<4>().0.iter_mut().zip(mask.data()) {
        match m {
            255 => {}
            0 => px.fill(0),
            m => {
                for c in px {
                    *c = ((u16::from(*c) * u16::from(m) + 255) >> 8) as u8;
                }
            }
        }
    }
}

fn plain(dst: &Pixmap, src: &Pixmap, x: i32, y: i32) -> bool {
    !((src.width() == 1 && x == -1) || (src.height() == 1 && y == -1) || dst.width() > 8191 || dst.height() > 8191)
}

/// Calls `row` with each row of the overlap of `src` at (`x`, `y`) with
/// `dst`: where it starts in `dst`, and the pixels of both.
fn for_rows(
    dst: &mut Pixmap,
    src: &Pixmap,
    x: i32,
    y: i32,
    mut row: impl FnMut((usize, usize), &[[u8; 4]], &mut [[u8; 4]]),
) {
    let (dw, dh) = (dst.width() as i64, dst.height() as i64);
    let (sw, sh) = (src.width() as i64, src.height() as i64);
    let (x0, x1) = ((x as i64).max(0), (x as i64 + sw).min(dw));
    let (y0, y1) = ((y as i64).max(0), (y as i64 + sh).min(dh));
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let n = (x1 - x0) as usize;
    let src_pixels = src.data().as_chunks::<4>().0;
    let dst_pixels = dst.data_mut().as_chunks_mut::<4>().0;
    let sx = (x0 - x as i64) as usize;
    for dy in y0..y1 {
        let sy = (dy - y as i64) as usize;
        let from = sy * sw as usize + sx;
        let to = dy as usize * dw as usize + x0 as usize;
        row((x0 as usize, dy as usize), &src_pixels[from..from + n], &mut dst_pixels[to..to + n]);
    }
}

/// `c / 255` as tiny-skia loads a channel: `c as f32 * (1.0 / 255.0)`.
static UNIT: LazyLock<[f32; 256]> = LazyLock::new(|| std::array::from_fn(|c| c as f32 * (1.0 / 255.0)));

/// A mask value as tiny-skia's mask stage takes it: `m as f32 / 255.0`.
static COVERAGE: LazyLock<[f32; 256]> = LazyLock::new(|| std::array::from_fn(|m| m as f32 / 255.0));

/// One pixel of source-over in tiny-skia's highp arithmetic; `scale` is
/// its opacity stage, applied to the source before blending.
#[inline(always)]
fn over(unit: &[f32; 256], s: &[u8; 4], d: &mut [u8; 4], scale: impl Fn(f32) -> f32) {
    let sa = scale(unit[s[3] as usize]);
    let inv = 1.0 - sa;
    for i in 0..4 {
        let v = unit[d[i] as usize] * inv + scale(unit[s[i] as usize]);
        d[i] = (v.clamp(0.0, 1.0) * 255.0).round_ties_even() as u8;
    }
}

#[cfg(test)]
mod tests {
    use resvg::tiny_skia::{PixmapPaint, PremultipliedColorU8, Transform};

    use super::*;

    /// tiny-skia's own drawing, which `draw` has to match byte for byte.
    fn reference(dst: &mut Pixmap, src: &Pixmap, x: i32, y: i32, opacity: f32) {
        let paint = PixmapPaint { opacity, ..Default::default() };
        dst.draw_pixmap(x, y, src.as_ref(), &paint, Transform::identity(), None);
    }

    fn pixmap(w: u32, h: u32, mut pixel: impl FnMut(u32, u32) -> [u8; 4]) -> Pixmap {
        let mut pix = Pixmap::new(w, h).unwrap();
        for y in 0..h {
            for x in 0..w {
                let [r, g, b, a] = pixel(x, y);
                pix.pixels_mut()[(y * w + x) as usize] = PremultipliedColorU8::from_rgba(r, g, b, a).unwrap();
            }
        }
        pix
    }

    /// A small xorshift, so the cases are the same on every run.
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 32) as u32
        }

        fn below(&mut self, n: u32) -> u32 {
            self.next() % n
        }

        /// A premultiplied pixel: often clear or opaque, as card layers are.
        fn pixel(&mut self) -> [u8; 4] {
            let a = match self.below(4) {
                0 => 0,
                1 => 255,
                _ => self.below(256) as u8,
            };
            let mut c = || (self.below(a as u32 + 1)) as u8;
            [c(), c(), c(), a]
        }
    }

    /// Every source color and alpha over every destination value: a row
    /// per source value, a column per destination value.
    #[test]
    fn matches_tiny_skia_for_every_pixel_value() {
        for sa in 0..=255u8 {
            let src = pixmap(256, 256, |_, s| {
                let s = (s as u8).min(sa);
                [s, sa - s, s / 2, sa]
            });
            let dst = pixmap(256, 256, |d, _| [d as u8, d as u8 / 3, d as u8, d as u8]);
            // Full opacity, and the effects' and land tints' partial ones.
            for opacity in [1., 0.6, 0.35] {
                let mut ours = dst.clone();
                let mut theirs = dst.clone();
                draw(&mut ours, &src, 0, 0, opacity);
                reference(&mut theirs, &src, 0, 0, opacity);
                assert!(ours.data() == theirs.data(), "source alpha {sa}, opacity {opacity}");
            }
        }
    }

    /// Random sizes, offsets (partly or wholly outside, negative too) and
    /// opacities.
    #[test]
    fn matches_tiny_skia_at_any_offset_and_opacity() {
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        for case in 0..2000 {
            let (dw, dh) = (1 + rng.below(40), 1 + rng.below(40));
            let (sw, sh) = (1 + rng.below(40), 1 + rng.below(40));
            let x = rng.below(dw + sw + 10) as i32 - sw as i32 - 5;
            let y = rng.below(dh + sh + 10) as i32 - sh as i32 - 5;
            // Lines just off the edges, as tiny-skia rounds them.
            let (sw, x) = if case % 20 == 0 { (1, -1) } else { (sw, x) };
            let (sh, y) = if case % 20 == 10 { (1, -1) } else { (sh, y) };
            let opacity = match rng.below(5) {
                0 => 1.,
                1 => 0.6,
                2 => 0.,
                _ => rng.below(1001) as f32 / 1000.,
            };
            let src = pixmap(sw, sh, |_, _| rng.pixel());
            let dst = pixmap(dw, dh, |_, _| rng.pixel());
            let mut ours = dst.clone();
            let mut theirs = dst;
            draw(&mut ours, &src, x, y, opacity);
            reference(&mut theirs, &src, x, y, opacity);
            assert!(
                ours.data() == theirs.data(),
                "case {case}: {sw}×{sh} at ({x}, {y}) on {dw}×{dh}, opacity {opacity}"
            );
        }
    }

    fn mask(w: u32, h: u32, mut value: impl FnMut(u32, u32) -> u8) -> Mask {
        let mut mask = Mask::new(w, h).unwrap();
        for y in 0..h {
            for x in 0..w {
                mask.data_mut()[(y * w + x) as usize] = value(x, y);
            }
        }
        mask
    }

    fn reference_masked(dst: &mut Pixmap, src: &Pixmap, x: i32, y: i32, mask: &Mask) {
        dst.draw_pixmap(x, y, src.as_ref(), &PixmapPaint::default(), Transform::identity(), Some(mask));
    }

    /// Every source value over every destination value, each pair under
    /// a different mask value for each source alpha.
    #[test]
    fn masked_matches_tiny_skia_for_every_pixel_value() {
        for sa in 0..=255u8 {
            let src = pixmap(256, 256, |_, s| {
                let s = (s as u8).min(sa);
                [s, sa - s, s / 2, sa]
            });
            let dst = pixmap(256, 256, |d, _| [d as u8, d as u8 / 3, d as u8, d as u8]);
            let shade = mask(256, 256, |x, y| match (x + y) % 5 {
                0 => 0,
                1 => 255,
                _ => ((x * 7 + y * 13 + sa as u32 * 3) % 256) as u8,
            });
            let mut ours = dst.clone();
            let mut theirs = dst;
            draw_masked(&mut ours, &src, 0, 0, &shade);
            reference_masked(&mut theirs, &src, 0, 0, &shade);
            assert!(ours.data() == theirs.data(), "source alpha {sa}");
        }
    }

    #[test]
    fn masked_matches_tiny_skia_at_any_offset() {
        let mut rng = Rng(0x2545_f491_4f6c_dd1d);
        for case in 0..2000 {
            let (dw, dh) = (1 + rng.below(40), 1 + rng.below(40));
            let (sw, sh) = (1 + rng.below(40), 1 + rng.below(40));
            let x = rng.below(dw + sw + 10) as i32 - sw as i32 - 5;
            let y = rng.below(dh + sh + 10) as i32 - sh as i32 - 5;
            let (sw, x) = if case % 20 == 0 { (1, -1) } else { (sw, x) };
            let (sh, y) = if case % 20 == 10 { (1, -1) } else { (sh, y) };
            let src = pixmap(sw, sh, |_, _| rng.pixel());
            let dst = pixmap(dw, dh, |_, _| rng.pixel());
            let shade = mask(dw, dh, |_, _| match rng.below(3) {
                0 => 0,
                1 => 255,
                _ => rng.below(256) as u8,
            });
            let mut ours = dst.clone();
            let mut theirs = dst;
            draw_masked(&mut ours, &src, x, y, &shade);
            reference_masked(&mut theirs, &src, x, y, &shade);
            assert!(ours.data() == theirs.data(), "case {case}: {sw}×{sh} at ({x}, {y}) on {dw}×{dh}");
        }
    }

    fn reference_apply(pix: &mut Pixmap, mask: &Mask) {
        pix.apply_mask(mask);
    }

    /// Every pixel value under every mask value.
    #[test]
    fn apply_mask_matches_tiny_skia_for_every_value() {
        for a in 0..=255u8 {
            let pix = pixmap(256, 256, |x, _| {
                let c = (x as u8).min(a);
                [c, a - c, c / 2, a]
            });
            let shade = mask(256, 256, |_, y| y as u8);
            let mut ours = pix.clone();
            let mut theirs = pix;
            apply_mask(&mut ours, &shade);
            reference_apply(&mut theirs, &shade);
            assert!(ours.data() == theirs.data(), "alpha {a}");
        }
    }

    #[test]
    fn apply_mask_matches_tiny_skia_on_random_sizes() {
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        for case in 0..500 {
            let (w, h) = (1 + rng.below(70), 1 + rng.below(70));
            let pix = pixmap(w, h, |_, _| rng.pixel());
            // Now and then a mask of another size, which changes nothing.
            let (mw, mh) = if case % 25 == 0 { (w + 1, h) } else { (w, h) };
            let shade = mask(mw, mh, |_, _| match rng.below(3) {
                0 => 0,
                1 => 255,
                _ => rng.below(256) as u8,
            });
            let mut ours = pix.clone();
            let mut theirs = pix;
            apply_mask(&mut ours, &shade);
            reference_apply(&mut theirs, &shade);
            assert!(ours.data() == theirs.data(), "case {case}: {w}×{h}, mask {mw}×{mh}");
        }
    }

    /// A card's rounded outline over a whole card, at 1× and 2×, as every
    /// render ends.
    #[test]
    fn apply_mask_matches_tiny_skia_on_a_card_outline() {
        let mut rng = Rng(7);
        let layout = crate::Layout::m15();
        for s in [1., 2.] {
            let (w, h) = ((layout.width as f32 * s) as u32, (layout.height as f32 * s) as u32);
            let canvas = crate::canvas::Canvas { pix: pixmap(w, h, |_, _| rng.pixel()), s };
            let outline = canvas.mask(&crate::render::card_outline(layout));
            let mut ours = canvas.pix.clone();
            let mut theirs = canvas.pix;
            apply_mask(&mut ours, &outline);
            reference_apply(&mut theirs, &outline);
            assert!(ours.data() == theirs.data(), "at {s}×");
        }
    }

    /// Guard: the card outline at 2× at least twice as fast as tiny-skia's
    /// (about 4× when added: 1.5 vs 6.5 ms). Run alone, in release:
    /// `cargo test --release -p card_render apply_mask_is_faster -- --ignored --nocapture`.
    #[test]
    #[ignore = "timing; run in release"]
    fn apply_mask_is_faster_than_tiny_skias() {
        let mut rng = Rng(11);
        let layout = crate::Layout::m15();
        let (w, h) = (layout.width * 2, layout.height * 2);
        let canvas = crate::canvas::Canvas { pix: pixmap(w, h, |_, _| rng.pixel()), s: 2. };
        let outline = canvas.mask(&crate::render::card_outline(layout));
        let best = |f: &dyn Fn(&mut Pixmap)| {
            (0..15)
                .map(|_| {
                    let mut pix = canvas.pix.clone();
                    let started = std::time::Instant::now();
                    f(&mut pix);
                    started.elapsed()
                })
                .min()
                .unwrap()
        };
        let ours = best(&|pix| apply_mask(pix, &outline));
        let theirs = best(&|pix| reference_apply(pix, &outline));
        println!("apply_mask at 2×: ours {ours:?}, tiny-skia {theirs:?}");
        assert!(ours * 2 < theirs, "ours {ours:?}, tiny-skia {theirs:?}");
    }

    /// Card-sized layers: a frame over a background, as most draws are.
    #[test]
    fn matches_tiny_skia_on_a_card_sized_layer() {
        let mut rng = Rng(42);
        let src = pixmap(750, 1046, |x, y| if (x / 50 + y / 50) % 3 == 0 { [0; 4] } else { rng.pixel() });
        let dst = pixmap(744, 1039, |_, _| rng.pixel());
        for (x, y, opacity) in [(0, 0, 1.), (-3, -7, 1.), (5, 9, 0.6)] {
            let mut ours = dst.clone();
            let mut theirs = dst.clone();
            draw(&mut ours, &src, x, y, opacity);
            reference(&mut theirs, &src, x, y, opacity);
            assert!(ours.data() == theirs.data(), "at ({x}, {y}), opacity {opacity}");
        }
        // The art under a frame's window, as Draw::art clips it.
        let window =
            mask(
                744,
                1039,
                |x, y| if (40..700).contains(&x) && (80..560).contains(&y) { 255 } else { (x % 3) as u8 * 60 },
            );
        let mut ours = dst.clone();
        let mut theirs = dst;
        draw_masked(&mut ours, &src, 0, 0, &window);
        reference_masked(&mut theirs, &src, 0, 0, &window);
        assert!(ours.data() == theirs.data(), "masked");
    }
}
