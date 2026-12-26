//! A frame's colors blended into one image, as Magic Set Editor's M15
//! frames blend them (docs/templates.md, "Colors, lands and artifacts"):
//! up to five colors in bands left to right (`horizontal`) or top to
//! bottom (`vertical`) with soft edges, round the card (`radial`), or two
//! laid over each other (`overlay`). Two colors side by side meet
//! through the template's `split_mask`, one above the other through its
//! `vertical_mask`; the edges of more bands are ramps at MSE's places.

use std::sync::Arc;

use card::frame_color::Blend;
use resvg::tiny_skia::Pixmap;

use crate::template::Placed;

/// Where one color gives way to the next: a whole-card mask's alpha, or
/// a ramp from `from` to `to` (fractions of the card's width, or height
/// when `vertical`).
#[derive(Clone)]
pub(crate) enum Edge {
    Mask(Placed),
    Ramp { vertical: bool, from: f32, to: f32 },
}

/// How the colors mix: one color, or the first part giving way to the
/// second across an edge.
#[derive(Clone)]
pub(crate) enum Node {
    Color(usize),
    Mix(Box<Node>, Box<Node>, Edge),
}

/// The whole-card masks for two colors, where the template has them.
pub(crate) struct Masks {
    pub split: Option<Placed>,
    pub vertical: Option<Placed>,
    /// The card's size in physical pixels.
    pub size: (f32, f32),
}

/// MSE's band edges for three, four and five colors in a row.
fn stops(n: usize) -> &'static [(f32, f32)] {
    match n {
        3 => &[(0.22, 0.4), (0.6, 0.78)],
        4 => &[(0.15, 0.31), (0.42, 0.58), (0.69, 0.85)],
        _ => &[(2. / 15., 4. / 15.), (5. / 15., 7. / 15.), (8. / 15., 10. / 15.), (11. / 15., 13. / 15.)],
    }
}

fn mix(a: Node, b: Node, edge: Edge) -> Node {
    Node::Mix(Box::new(a), Box::new(b), edge)
}

fn ramp(vertical: bool, from: f32, to: f32) -> Edge {
    Edge::Ramp { vertical, from, to }
}

/// How `n` colors (1 to 5) mix in `blend`. Overlay is drawn on its own
/// ([`overlay`]); here it is two colors side by side.
pub(crate) fn tree(blend: Blend, n: usize, masks: &Masks) -> Node {
    use Node::Color;
    let side_by_side = || masks.split.clone().map_or(ramp(false, 0.4, 0.6), Edge::Mask);
    let pair = |a, b| mix(Color(a), Color(b), side_by_side());
    // Bands in a row: each color gives way to the rest at its edge.
    let bands = |vertical: bool| {
        let stops = stops(n);
        let mut node = Color(n - 1);
        for (i, &(from, to)) in stops.iter().enumerate().rev() {
            node = mix(Color(i), node, ramp(vertical, from, to));
        }
        node
    };
    match (blend, n) {
        (_, 0 | 1) => Color(0),
        (Blend::Vertical, 2) => {
            mix(Color(0), Color(1), masks.vertical.clone().map_or(ramp(true, 0.4, 0.6), Edge::Mask))
        }
        (Blend::Vertical, _) => bands(true),
        (Blend::Horizontal | Blend::Overlay, 2) | (Blend::Radial, 2) => pair(0, 1),
        (Blend::Horizontal | Blend::Overlay, _) => bands(false),
        // Clockwise from the top left: two on top, the third along the
        // bottom; four in the corners; five with a middle band.
        (Blend::Radial, 3) => mix(pair(0, 1), Color(2), ramp(true, 0.55, 0.77)),
        (Blend::Radial, 4) => mix(pair(0, 1), pair(3, 2), ramp(true, 0.4, 0.62)),
        (Blend::Radial, _) => {
            mix(mix(pair(0, 1), pair(4, 2), ramp(true, 0.19, 0.35)), Color(3), ramp(true, 0.777, 0.937))
        }
    }
}

impl Edge {
    /// How far (0 to 1) toward the second part the physical pixel `x, y`
    /// is.
    fn at(&self, x: i32, y: i32, size: (f32, f32)) -> f32 {
        match self {
            Edge::Mask(mask) => alpha_at(mask, x, y) as f32 / 255.,
            Edge::Ramp { vertical, from, to } => {
                let t = if *vertical { (y as f32 + 0.5) / size.1 } else { (x as f32 + 0.5) / size.0 };
                ((t - from) / (to - from)).clamp(0., 1.)
            }
        }
    }
}

impl Node {
    /// Each color's share at the physical pixel `x, y`, times `k`.
    fn weights(&self, x: i32, y: i32, size: (f32, f32), k: f32, out: &mut [f32]) {
        match self {
            Node::Color(i) => out[*i] += k,
            Node::Mix(a, b, edge) => {
                let t = edge.at(x, y, size);
                if t < 1. {
                    a.weights(x, y, size, k * (1. - t), out);
                }
                if t > 0. {
                    b.weights(x, y, size, k * t, out);
                }
            }
        }
    }
}

/// The alpha (0 to 255) of `mask` at the card's physical pixel `x, y`.
pub(crate) fn alpha_at(mask: &Placed, x: i32, y: i32) -> u32 {
    let (mx, my) = (x - mask.x, y - mask.y);
    if mx < 0 || my < 0 || mx >= mask.pix.width() as i32 || my >= mask.pix.height() as i32 {
        return 0;
    }
    mask.pix.data()[((my * mask.pix.width() as i32 + mx) * 4 + 3) as usize] as u32
}

/// The alpha of `mask` along the card's physical row `y` from `x`, `w`
/// pixels: [`alpha_at`] for each, 0 outside it.
pub(crate) fn alpha_row(mask: &Placed, x: i32, y: i32, w: usize) -> impl Iterator<Item = u8> + '_ {
    let (mw, mh) = (mask.pix.width() as i32, mask.pix.height() as i32);
    let my = y - mask.y;
    let row = (0..mh).contains(&my).then(|| &mask.pix.data()[(my * mw * 4) as usize..((my + 1) * mw * 4) as usize]);
    (0..w as i32).map(move |i| {
        let mx = x + i - mask.x;
        match row {
            Some(row) if (0..mw).contains(&mx) => row[mx as usize * 4 + 3],
            _ => 0,
        }
    })
}

/// The pixel of `image` at the card's physical pixel `x, y`
/// (premultiplied RGBA; transparent outside it).
fn pixel_at(image: &Placed, x: i32, y: i32) -> [u8; 4] {
    let (ix, iy) = (x - image.x, y - image.y);
    if ix < 0 || iy < 0 || ix >= image.pix.width() as i32 || iy >= image.pix.height() as i32 {
        return [0; 4];
    }
    let at = ((iy * image.pix.width() as i32 + ix) * 4) as usize;
    image.pix.data()[at..at + 4].try_into().expect("four bytes")
}

/// `images` (one per color, placed for the same layer) mixed as `tree`
/// says, on the first one's pixels.
pub(crate) fn mix_images(images: &[Placed], tree: &Node, size: (f32, f32)) -> Placed {
    let first = &images[0];
    if images.len() == 1 {
        return first.clone();
    }
    let mut pix = Pixmap::new(first.pix.width(), first.pix.height()).expect("a size");
    let w = pix.width() as i32;
    let data = pix.data_mut();
    let mut weights = vec![0f32; images.len()];
    for (i, px) in data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (first.x + i as i32 % w, first.y + i as i32 / w);
        weights.fill(0.);
        tree.weights(x, y, size, 1., &mut weights);
        let mut sum = [0f32; 4];
        for (image, &k) in images.iter().zip(&weights) {
            if k <= 0. {
                continue;
            }
            let p = pixel_at(image, x, y);
            for c in 0..4 {
                sum[c] += p[c] as f32 * k;
            }
        }
        // Premultiplied: a color never above its alpha.
        let a = sum[3].round().clamp(0., 255.);
        *px = [sum[0].round().min(a) as u8, sum[1].round().min(a) as u8, sum[2].round().min(a) as u8, a as u8];
    }
    Placed { pix: Arc::new(pix), ..first.clone() }
}

/// Two images laid over each other, as MSE's "symmetric overlay": the
/// mean of each overlaid on the other, channel by channel.
pub(crate) fn overlay(a: &Placed, b: &Placed) -> Placed {
    fn over(a: u32, b: u32) -> u32 {
        if a < 128 { (a * b) >> 7 } else { 255 - (((255 - a) * (255 - b)) >> 7) }
    }
    let mut pix = Pixmap::new(a.pix.width(), a.pix.height()).expect("a size");
    let w = pix.width() as i32;
    for (i, px) in pix.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (a.x + i as i32 % w, a.y + i as i32 / w);
        let (pa, pb) = (pixel_at(a, x, y), pixel_at(b, x, y));
        let alpha = pa[3].max(pb[3]) as u32;
        if alpha == 0 {
            continue;
        }
        // Each without its alpha, mixed, then premultiplied again.
        let plain = |p: [u8; 4], c: usize| if p[3] == 0 { 0 } else { (p[c] as u32 * 255 / p[3] as u32).min(255) };
        for (c, out) in px.iter_mut().take(3).enumerate() {
            let (ca, cb) = (plain(pa, c), plain(pb, c));
            let mixed = (over(ca, cb).min(255) + over(cb, ca).min(255)) / 2;
            *out = (mixed * alpha / 255) as u8;
        }
        px[3] = alpha as u8;
    }
    Placed { pix: Arc::new(pix), ..a.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (f32, f32) = (100., 200.);

    fn masks() -> Masks {
        Masks { split: None, vertical: None, size: SIZE }
    }

    fn shares(tree: &Node, n: usize, x: i32, y: i32) -> Vec<f32> {
        let mut out = vec![0.; n];
        tree.weights(x, y, SIZE, 1., &mut out);
        out
    }

    fn main_color(tree: &Node, n: usize, x: i32, y: i32) -> usize {
        let out = shares(tree, n, x, y);
        assert!((out.iter().sum::<f32>() - 1.).abs() < 1e-4, "shares sum to one: {out:?}");
        (0..n).max_by(|&a, &b| out[a].total_cmp(&out[b])).unwrap()
    }

    #[test]
    fn two_colours_meet_in_the_middle() {
        let across = tree(Blend::Horizontal, 2, &masks());
        assert_eq!((main_color(&across, 2, 5, 100), main_color(&across, 2, 95, 100)), (0, 1));
        assert!((shares(&across, 2, 49, 100)[1] - 0.5).abs() < 0.05);
        let down = tree(Blend::Vertical, 2, &masks());
        assert_eq!((main_color(&down, 2, 50, 10), main_color(&down, 2, 50, 190)), (0, 1));
        assert_eq!(main_color(&down, 2, 95, 10), 0);
    }

    #[test]
    fn many_colours_make_equal_bands() {
        for n in 3..=5 {
            let across = tree(Blend::Horizontal, n, &masks());
            let down = tree(Blend::Vertical, n, &masks());
            for i in 0..n {
                // The middle of each band is that color alone.
                let at = ((i as f32 + 0.5) / n as f32 * 100.) as i32;
                assert_eq!(shares(&across, n, at, 100)[i], 1., "{n} colors, band {i}");
                assert_eq!(shares(&down, n, 50, at * 2)[i], 1., "{n} colors, band {i} down");
            }
        }
    }

    #[test]
    fn radial_goes_round_clockwise() {
        let three = tree(Blend::Radial, 3, &masks());
        assert_eq!(main_color(&three, 3, 5, 10), 0);
        assert_eq!(main_color(&three, 3, 95, 10), 1);
        assert_eq!(main_color(&three, 3, 50, 195), 2);
        let four = tree(Blend::Radial, 4, &masks());
        let corners = [(5, 5), (95, 5), (95, 195), (5, 195)];
        let got: Vec<usize> = corners.iter().map(|&(x, y)| main_color(&four, 4, x, y)).collect();
        assert_eq!(got, [0, 1, 2, 3]);
        let five = tree(Blend::Radial, 5, &masks());
        let at = [(5, 5), (95, 5), (95, 100), (50, 199), (5, 100)];
        let got: Vec<usize> = at.iter().map(|&(x, y)| main_color(&five, 5, x, y)).collect();
        assert_eq!(got, [0, 1, 2, 3, 4]);
    }

    #[test]
    fn a_row_of_alphas_is_each_pixels() {
        let mut pix = Pixmap::new(5, 3).unwrap();
        for (i, px) in pix.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
            *px = [0, 0, 0, (i * 17) as u8];
        }
        let mask = Placed { pix: Arc::new(pix), x: 2, y: 1 };
        for y in -1..6 {
            for x in -3..9 {
                let row: Vec<u32> = alpha_row(&mask, x, y, 7).map(u32::from).collect();
                let each: Vec<u32> = (0..7).map(|i| alpha_at(&mask, x + i, y)).collect();
                assert_eq!(row, each, "from {x}, {y}");
            }
        }
    }

    #[test]
    fn overlay_mixes_two_images() {
        let flat = |rgb: [u8; 3]| {
            let mut pix = Pixmap::new(2, 2).unwrap();
            for px in pix.data_mut().as_chunks_mut::<4>().0 {
                *px = [rgb[0], rgb[1], rgb[2], 255];
            }
            Placed { pix: Arc::new(pix), x: 0, y: 0 }
        };
        let mixed = overlay(&flat([200, 40, 40]), &flat([40, 40, 200]));
        let px = &mixed.pix.data()[..4];
        // Red and blue overlaid: the same purple both ways round.
        assert_eq!(px[0], px[2]);
        assert!(px[0] > px[1] && px[3] == 255, "{px:?}");
        let back = overlay(&flat([40, 40, 200]), &flat([200, 40, 40]));
        assert_eq!(&back.pix.data()[..4], px);
    }
}
