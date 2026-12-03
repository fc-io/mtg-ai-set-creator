//! The M15 frame's P/T box and a leveler's LEVEL badge, as printed: one
//! construction for both (they are the same element, and on a leveler
//! the same colour). A flat face in the frame's P/T colour sits in a rim
//! a little lighter than it, a soft shadow lies inside its top and right
//! edges, and a drop shadow falls below it, wider than the box. The
//! numbers are measured on an average of 16 boxes and badges (8 printed
//! M15 levelers, both level bands), each over its face's colour
//! (docs/templates.md, "The P/T box and level badge").

use resvg::tiny_skia::{
    BlendMode, Color, FillRule, Mask, MaskType, Paint, Path, PathBuilder, Pixmap, PixmapPaint, Rect, Transform,
};

use super::look::{Look, times};
use crate::canvas::{Canvas, gradient_alpha, rgb, solid, vertical};
use crate::layout::Box2;

/// How one box is lit, in canonical pixels.
struct Style {
    /// The rim's width: left, top, right (or the point's sides), bottom.
    rim: [f32; 4],
    /// The rim's colour over the face's, at its top and at its bottom.
    rim_light: (f32, f32),
    /// The darkness of the shadow inside the face's top edge, and inside
    /// its right edge (or the point's upper side) at the top and bottom.
    top_shadow: f32,
    right_shadow: (f32, f32),
}

/// The drop shadow: the box grown by `SPREAD`, moved `DROP` (x, y),
/// blurred by `BLUR` and this dark. It falls below and a little left.
const SPREAD: f32 = 5.;
const DROP: (f32, f32) = (-4., 7.);
const BLUR: f32 = 2.5;
const SHADOW: f32 = 0.76;
/// How far the face is moved down, and down and left, to find the edges
/// the inner shadow lies along (the top, and the right or the point's
/// upper side), and how soft it is.
const INNER: (f32, f32) = (6., 6.);
const INNER_BLUR: f32 = 0.8;

const PT: Style = Style { rim: [8., 1., 5., 8.], rim_light: (1.05, 1.17), top_shadow: 0.68, right_shadow: (0.55, 0.4) };
const BADGE: Style =
    Style { rim: [7., 1., 3., 7.], rim_light: (1.07, 1.2), top_shadow: 0.68, right_shadow: (0.55, 0.4) };

/// The P/T box filling `b`: straight top and bottom, its ends bowed out
/// a little, the top corners nearly square and the bottom ones rounder.
pub fn pt_box(canvas: &mut Canvas, b: Box2, look: &Look) {
    draw(canvas, b, look, &PT, |inset| pt_outline(b, inset));
}

/// A leveler's badge filling `b`: square on the left, pointed on the
/// right, the point about half as long as the badge is tall (its sides
/// near 45°).
pub fn level_badge(canvas: &mut Canvas, b: Box2, look: &Look) {
    draw(canvas, b, look, &BADGE, |inset| badge_outline(b, b.h * 0.48, inset));
}

/// The outline inset by `[left, top, right, bottom]`.
fn pt_outline(b: Box2, [l, t, r, bottom]: [f32; 4]) -> Path {
    let bow = 1.5;
    let (x0, x1) = (b.x + bow + l, b.right() - bow - r);
    let (y0, y1) = (b.y + t, b.bottom() - bottom);
    let (rt, rb) = ((4. - t).max(1.), (10. - bottom).max(2.));
    let mid = (y0 + y1) / 2.;
    let mut p = PathBuilder::new();
    p.move_to(x0 + rt, y0);
    p.line_to(x1 - rt, y0);
    p.quad_to(x1, y0, x1, y0 + rt);
    p.quad_to(x1 + 2. * bow, mid, x1, y1 - rb);
    p.quad_to(x1, y1, x1 - rb, y1);
    p.line_to(x0 + rb, y1);
    p.quad_to(x0, y1, x0, y1 - rb);
    p.quad_to(x0 - 2. * bow, mid, x0, y0 + rt);
    p.quad_to(x0, y0, x0 + rt, y0);
    p.close();
    p.finish().expect("the P/T box is a path")
}

/// The badge's outline inset by `[left, top, sides of the point,
/// bottom]`: the point's sides move in square to themselves.
fn badge_outline(b: Box2, point: f32, [l, t, s, bottom]: [f32; 4]) -> Path {
    let (x0, x1, mid) = (b.x + l, b.right(), b.y + b.h / 2.);
    let corner = x1 - point;
    // x per y along the point's sides, and how far a side moves in x
    // when it moves in by `s`.
    let k = point / (b.h / 2.);
    let shift = s * (1. + k * k).sqrt();
    let (y0, y1) = (b.y + t, b.bottom() - bottom);
    let r = 1.5;
    let mut p = PathBuilder::new();
    p.move_to(x0 + r, y0);
    p.line_to(corner + t * k - shift, y0);
    p.line_to(x1 - shift, mid);
    p.line_to(corner + bottom * k - shift, y1);
    p.line_to(x0 + r, y1);
    p.quad_to(x0, y1, x0, y1 - r);
    p.line_to(x0, y0 + r);
    p.quad_to(x0, y0, x0 + r, y0);
    p.close();
    p.finish().expect("the badge is a path")
}

fn draw(canvas: &mut Canvas, b: Box2, look: &Look, style: &Style, outline: impl Fn([f32; 4]) -> Path) {
    let s = canvas.s;
    let (w, h) = (canvas.pix.width(), canvas.pix.height());
    let shape = outline([0.; 4]);
    let face_path = outline(style.rim);

    // The drop shadow.
    let grown = outline([-SPREAD; 4]);
    let mut shadow = alpha(w, h, &grown, Transform::from_scale(s, s).post_translate(DROP.0 * s, DROP.1 * s));
    blur(&mut shadow, BLUR * s);
    paint_through(canvas, &shadow, Color::from_rgba(0., 0., 0., SHADOW).expect("a colour"));

    // The rim, then the face.
    let face = look.pt_face();
    let (top, bottom) = (times(face, [style.rim_light.0; 3]), times(face, [style.rim_light.1; 3]));
    canvas.fill(&shape, &vertical(b.y, b.bottom(), &[(0., top), (1., bottom)]));
    canvas.fill(&face_path, &solid(rgb(face)));

    // The shadow inside the face's top edge, and inside its right edge
    // (the point's upper side): what of the face isn't covered by the
    // face moved down, and moved down and left. The lower side of a
    // badge's point stays lit.
    let at = |dx: f32, dy: f32| alpha(w, h, &face_path, Transform::from_scale(s, s).post_translate(dx * s, dy * s));
    let inside = at(0., 0.);
    let cut = |band: &mut Pixmap, by: &Pixmap| {
        let out = PixmapPaint { blend_mode: BlendMode::DestinationOut, ..Default::default() };
        band.draw_pixmap(0, 0, by.as_ref(), &out, Transform::identity(), None);
    };
    let mut top_band = inside.clone();
    cut(&mut top_band, &at(0., INNER.1));
    let mut right_band = inside.clone();
    cut(&mut right_band, &at(-INNER.0, INNER.1));
    cut(&mut right_band, &top_band);
    for band in [&mut top_band, &mut right_band] {
        blur(band, INNER_BLUR * s);
        let keep = PixmapPaint { blend_mode: BlendMode::DestinationIn, ..Default::default() };
        band.draw_pixmap(0, 0, inside.as_ref(), &keep, Transform::identity(), None);
    }
    paint_through(canvas, &top_band, Color::from_rgba(0., 0., 0., style.top_shadow).expect("a colour"));
    let (r0, r1) = style.right_shadow;
    let paint = gradient_alpha((0., b.y), (0., b.bottom()), &[(0., 0, r0), (1., 0, r1)]);
    paint_through_with(canvas, &right_band, &paint);
}

/// `path` filled opaque on a clear pixmap the canvas's size.
fn alpha(w: u32, h: u32, path: &Path, ts: Transform) -> Pixmap {
    let mut pix = Pixmap::new(w, h).expect("the card's size");
    let mut paint = Paint::default();
    paint.set_color(Color::BLACK);
    paint.anti_alias = true;
    pix.fill_path(path, &paint, FillRule::Winding, ts, None);
    pix
}

fn paint_through(canvas: &mut Canvas, mask: &Pixmap, color: Color) {
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    paint_through_with(canvas, mask, &paint);
}

/// Fills the canvas with `paint` where `mask` is opaque.
fn paint_through_with(canvas: &mut Canvas, mask: &Pixmap, paint: &Paint) {
    let mask = Mask::from_pixmap(mask.as_ref(), MaskType::Alpha);
    let s = canvas.s;
    let all = Rect::from_xywh(0., 0., canvas.pix.width() as f32 / s, canvas.pix.height() as f32 / s).expect("a rect");
    canvas.pix.fill_rect(all, paint, Transform::from_scale(s, s), Some(&mask));
}

/// A Gaussian-like blur of standard deviation `sigma` (physical pixels):
/// three box blurs each way.
fn blur(pix: &mut Pixmap, sigma: f32) {
    let r = (((4. * sigma * sigma + 1.).sqrt() - 1.) / 2.).round().max(1.) as usize;
    let (w, h) = (pix.width() as usize, pix.height() as usize);
    let mut a: Vec<f32> = pix.pixels().iter().map(|p| p.alpha() as f32).collect();
    let mut tmp = vec![0f32; a.len()];
    for _ in 0..3 {
        box_pass(&a, &mut tmp, w, h, r, 1, w);
        box_pass(&tmp, &mut a, h, w, r, w, 1);
    }
    for (px, v) in pix.pixels_mut().iter_mut().zip(a) {
        let v = v.round().clamp(0., 255.) as u8;
        *px = resvg::tiny_skia::PremultipliedColorU8::from_rgba(0, 0, 0, v).expect("black");
    }
}

/// One box blur along lines of `len` samples `step` apart, `lines` of
/// them `stride` apart.
fn box_pass(src: &[f32], dst: &mut [f32], len: usize, lines: usize, r: usize, step: usize, stride: usize) {
    let n = (2 * r + 1) as f32;
    for line in 0..lines {
        let at =
            |i: isize| -> f32 { if i < 0 || i >= len as isize { 0. } else { src[line * stride + i as usize * step] } };
        let mut sum: f32 = (-(r as isize)..=r as isize).map(at).sum();
        for i in 0..len {
            dst[line * stride + i * step] = sum / n;
            sum += at(i as isize + r as isize + 1) - at(i as isize - r as isize);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_box_is_lit_as_printed() {
        let look = Look::of(card::Frame::Blue);
        let mut canvas = Canvas::new(200, 120, 2.);
        let b = Box2 { x: 40., y: 30., w: 120., h: 55. };
        pt_box(&mut canvas, b, &look);
        let at = |x: f32, y: f32| {
            let p = canvas.pix.pixel((x * 2.) as u32, (y * 2.) as u32).unwrap();
            (p.red() as f32 + p.green() as f32 + p.blue() as f32) / 3.
        };
        let face = at(70., 58.);
        // The rim is lighter than the face, the shadow inside the top
        // edge darker, and the drop shadow lies below.
        assert!(at(42.5, 70.) > face);
        assert!(at(100., 33.5) < face * 0.8);
        assert!(canvas.pix.pixel(200, 178).unwrap().alpha() > 100);
        // Nothing above the box.
        assert_eq!(canvas.pix.pixel(200, 40).unwrap().alpha(), 0);
    }
}
