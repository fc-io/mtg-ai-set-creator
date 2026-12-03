//! A nyx frame's night sky, as printed on Theros enchantment creatures: a
//! dark sky in the frame's colour with a print's coarse grain, faint
//! nebula clouds, many pin-point stars (some cyan, magenta or yellow),
//! fewer large ones with soft glows, and thin constellation lines between
//! some of the large ones. The sky is a texture like the marble; the stars
//! are drawn on the 2× frame, so they stay sharp.

use resvg::tiny_skia::Pixmap;

use super::look::Look;
use super::texture::{graded_as, lattice};

/// The sky: the nebula graded through `look`'s stone, with grain.
pub fn sky(look: &Look) -> Pixmap {
    let mut pixmap = graded_as(look.stone, look.grain, look.body);
    let width = pixmap.width();
    for (i, px) in pixmap.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = ((i as u32 % width) as i32, (i as u32 / width) as i32);
        // Print's halftone: about 10 levels of light and 14 of colour.
        let light = (lattice(x, y, 131) - 0.5) * 36.;
        for (ch, value) in px.iter_mut().take(3).enumerate() {
            let tint = (lattice(x, y, 137 + ch as u32) - 0.5) * 50.;
            *value = (*value as f32 + light + tint).round().clamp(0., 255.) as u8;
        }
    }
    pixmap
}

/// A star: canonical centre, core radius, brightness, colour, and its
/// glow's spread (canonical) and strength.
struct Star {
    x: f32,
    y: f32,
    r: f32,
    k: f32,
    color: [f32; 3],
    spread: f32,
    glow: f32,
}

const WHITE: [f32; 3] = [255., 255., 250.];
/// The small stars' colours: mostly white, some cyan, magenta and yellow.
const TINTS: [[f32; 3]; 4] = [WHITE, [130., 232., 255.], [255., 122., 216.], [255., 226., 122.]];

fn stars(glow: [f32; 3]) -> (Vec<Star>, Vec<(usize, usize)>) {
    let (cw, ch) = (744., 1039.);
    let at = |i: i32, seed: u32| (lattice(i, 1, seed) * cw, lattice(i, 2, seed) * ch);
    let mut out = Vec::new();
    // Large, with soft glows in the sky's own light.
    let big = 700;
    for i in 0..big {
        let (x, y) = at(i, 151);
        let size = lattice(i, 3, 151);
        let color = if lattice(i, 4, 151) < 0.5 { WHITE } else { glow };
        out.push(Star { x, y, r: 1.4 + size * 1.4, k: 1., color, spread: 3. + size * 3., glow: 0.9 });
    }
    // Medium, coloured, with a little glow.
    for i in 0..1800 {
        let (x, y) = at(i, 157);
        let pick = lattice(i, 3, 157);
        let color = TINTS[if pick < 0.45 { 0 } else { 1 + ((pick - 0.45) / 0.55 * 3.) as usize % 3 }];
        let k = 0.55 + 0.45 * lattice(i, 4, 157);
        out.push(Star { x, y, r: 0.55 + 0.45 * lattice(i, 5, 157), k, color, spread: 1.5, glow: 0.45 });
    }
    // Pin-points.
    for i in 0..7000 {
        let (x, y) = at(i, 163);
        let k = 0.3 + 0.6 * lattice(i, 3, 163);
        out.push(Star { x, y, r: 0.3 + 0.25 * lattice(i, 4, 163), k, color: WHITE, spread: 0., glow: 0. });
    }
    // Constellation lines: a third of the large stars to their nearest
    // large neighbour, when it's not too far.
    let mut lines = Vec::new();
    for i in 0..big as usize {
        if lattice(i as i32, 6, 151) > 0.35 {
            continue;
        }
        let nearest = (0..big as usize)
            .filter(|&j| j != i)
            .map(|j| (j, (out[j].x - out[i].x).hypot(out[j].y - out[i].y)))
            .filter(|&(_, d)| d > 20.)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((j, d)) = nearest
            && d < 110.
        {
            lines.push((i, j));
        }
    }
    (out, lines)
}

/// Screens `color` at `alpha` over the pixel at `i` of `data`.
fn screen(data: &mut [u8], i: usize, color: [f32; 3], alpha: f32) {
    if alpha <= 0.002 {
        return;
    }
    for ch in 0..3 {
        let base = data[i + ch] as f32 / 255.;
        let over = color[ch] / 255. * alpha.min(1.);
        data[i + ch] = ((1. - (1. - base) * (1. - over)) * 255.).round() as u8;
    }
}

/// Draws the stars and constellation lines on `pix`, a frame at `scale`
/// pixels per canonical pixel; the large stars' glows lean to `look`'s
/// lightest stone colour.
pub fn draw_stars(pix: &mut Pixmap, scale: f32, look: &Look) {
    let p90 = [(look.stone.2 >> 16) & 0xff, (look.stone.2 >> 8) & 0xff, look.stone.2 & 0xff].map(|c| c as f32);
    let max = p90.iter().copied().fold(1., f32::max);
    let glow = p90.map(|c| 255. - (255. - c / max * 255.) * 0.6);
    let (stars, lines) = stars(glow);
    let (w, h) = (pix.width() as i32, pix.height() as i32);
    let data = pix.data_mut();
    let mut each = |cx: f32, cy: f32, reach: f32, mut f: Box<dyn FnMut(f32, f32) -> ([f32; 3], f32) + '_>| {
        let (x0, x1) = (((cx - reach) * scale).floor() as i32, ((cx + reach) * scale).ceil() as i32);
        let (y0, y1) = (((cy - reach) * scale).floor() as i32, ((cy + reach) * scale).ceil() as i32);
        for py in y0.max(0)..y1.min(h) {
            for px in x0.max(0)..x1.min(w) {
                let (x, y) = ((px as f32 + 0.5) / scale, (py as f32 + 0.5) / scale);
                let (color, alpha) = f(x, y);
                screen(data, ((py * w + px) * 4) as usize, color, alpha);
            }
        }
    };
    for &(a, b) in &lines {
        let (sa, sb) = (&stars[a], &stars[b]);
        let (dx, dy) = (sb.x - sa.x, sb.y - sa.y);
        let len2 = dx * dx + dy * dy;
        let (mx, my) = ((sa.x + sb.x) / 2., (sa.y + sb.y) / 2.);
        each(
            mx,
            my,
            len2.sqrt() / 2. + 3.,
            Box::new(move |x, y| {
                let t = (((x - sa.x) * dx + (y - sa.y) * dy) / len2).clamp(0., 1.);
                let d = (x - sa.x - t * dx).hypot(y - sa.y - t * dy);
                (WHITE, 0.3 * (-d * d / 0.5).exp() + 0.1 * (-d * d / 4.).exp())
            }),
        );
    }
    for star in &stars {
        let reach = star.r + 1. + star.spread * 3.;
        each(
            star.x,
            star.y,
            reach,
            Box::new(move |x, y| {
                let d = (x - star.x).hypot(y - star.y);
                let core = (star.r + 0.5 / scale - d).clamp(0., 1. / scale) * scale;
                let halo =
                    if star.spread > 0. { star.glow * (-d * d / (2. * star.spread * star.spread)).exp() } else { 0. };
                // The core white-hot, the halo in the star's colour.
                let alpha = (core * star.k).max(halo);
                let mix = if core * star.k >= halo { 0.25 } else { 1. };
                let color = [0, 1, 2].map(|ch| WHITE[ch] + (star.color[ch] - WHITE[ch]) * mix);
                (color, alpha)
            }),
        );
    }
}
