//! The images of the layouts beyond M15 (`faces.rs`): the face marks
//! double-faced cards show by their name, a saga's chapter badge, a
//! battle's defense shield, an adventure's page, a modal double-faced
//! card's hint strip and a class's level bar. Each is drawn at its
//! layout box's size, at 2×.

use resvg::tiny_skia::{PathBuilder, Pixmap};

use super::S;
use super::look::Look;
use crate::canvas::{Canvas, ellipse, rgb, rgba, rounded, solid, vertical};
use crate::layout::Box2;

/// The brush before the artist's name, as printed: a forked handle end
/// and a body tapering to a point on the right, a dark line along it.
pub(super) const BRUSH: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 30" width="64" height="30"><path fill="#ffffff" d="M1 4 L14 11 Q24 3 40 5 Q54 8 63 15 Q54 22 40 25 Q24 27 14 19 L1 26 L7 15 Z"/><path fill="none" stroke="#000000" stroke-opacity="0.85" stroke-width="2.2" stroke-linecap="round" d="M20 15 Q38 11 58 15"/></svg>"##;

/// A canvas the size of `b` (canonical pixels), at 2×.
fn canvas(b: Box2) -> Canvas {
    Canvas::new(b.w.round() as u32, b.h.round() as u32, S)
}

/// A transform card's mark, as printed since March of the Machine: a
/// near-black disc with a white ring and a white triangle, pointing up
/// on the front, down on the back.
fn circled_triangle(d: f32, up: bool) -> Pixmap {
    let mut canvas = canvas(Box2 { x: 0., y: 0., w: d, h: d });
    let (c, r) = (d / 2., d / 2. - 1.);
    canvas.fill(&ellipse(c, c, r, r), &solid(rgb(0x141313)));
    canvas.stroke(&ellipse(c, c, r - 3.2, r - 3.2), rgb(0xf4f2ee), 2.4);
    let (h, w) = (r * 0.62, r * 0.78);
    let (top, bottom) = if up { (c - h * 0.55, c + h * 0.45) } else { (c + h * 0.55, c - h * 0.45) };
    let mut p = PathBuilder::new();
    p.move_to(c, top);
    p.line_to(c + w / 2., bottom);
    p.line_to(c - w / 2., bottom);
    p.close();
    if let Some(path) = p.finish() {
        canvas.fill(&path, &solid(rgb(0xf4f2ee)));
    }
    canvas.pix
}

/// A transform card's front mark.
pub(super) fn sun(d: f32) -> Pixmap {
    circled_triangle(d, true)
}

/// A transform card's back mark.
pub(super) fn moon(d: f32) -> Pixmap {
    circled_triangle(d, false)
}

/// A modal double-faced card's mark, as printed (Valakut Awakening,
/// Zendikar Rising's and Kaldheim's): a drop pointing left over the
/// title plate's end, rimmed in the frame's band colour (`rim`) inside a
/// near-black line, then a white ring between two thin dark lines; the
/// front's light with a dark triangle, the back's in the frame's darker
/// colour (`fill`) with two white triangles, one pointing up and one down.
pub(super) fn triangle([w, h]: [f32; 2], front: bool, rim: u32, fill: u32) -> Pixmap {
    let mut canvas = canvas(Box2 { x: 0., y: 0., w, h });
    // The drop inset by `d`: round at the right, its sides tangent to the
    // circle from the point at the left.
    let (cx, cy, r, tip) = (w - h / 2., h / 2., h / 2. - 0.5, 0.5);
    let drop = |d: f32| {
        let r = r - d;
        let sin = (h / 2. - 0.5) / (cx - tip);
        let px = tip + d / sin;
        let a = (r / (cx - px)).clamp(-1., 1.).asin();
        let (tx, ty) = (cx - r * a.sin(), r * a.cos());
        let mut p = PathBuilder::new();
        p.move_to(px, cy);
        p.line_to(tx, cy - ty);
        // The round end as four cubic arcs from the upper tangent point.
        let start = std::f32::consts::PI / 2. + a;
        let sweep = -(std::f32::consts::PI + 2. * a);
        let steps = 4;
        let step = sweep / steps as f32;
        let k = 4. / 3. * (step / 4.).tan();
        for i in 0..steps {
            let (a0, a1) = (start + step * i as f32, start + step * (i + 1) as f32);
            let (x0, y0) = (cx + r * a0.cos(), cy - r * a0.sin());
            let (x1, y1) = (cx + r * a1.cos(), cy - r * a1.sin());
            p.cubic_to(
                x0 - k * r * a0.sin(),
                y0 - k * r * a0.cos(),
                x1 + k * r * a1.sin(),
                y1 + k * r * a1.cos(),
                x1,
                y1,
            );
        }
        p.close();
        p.finish().expect("the drop is a path")
    };
    let dark = 0x0d0c0c;
    let face = if front { 0xf1e9e4 } else { fill };
    for (inset, color) in [(0., dark), (1.6, rim), (5.4, dark), (6.8, 0xfbf9f7), (10., dark), (11., face)] {
        canvas.fill(&drop(inset), &solid(rgb(color)));
    }
    if front {
        // A light face shaded toward the bottom, as printed.
        let face = drop(11.);
        canvas.fill(&face, &vertical(10., h - 10., &[(0., 0xf3ede9), (1., 0xd8cbc6)]));
    }
    // A triangle with its corners rounded, as printed.
    let tri = |x: f32, up: bool, tw: f32, th: f32| {
        let (apex, base) = if up { (cy - th * 0.55, cy + th * 0.45) } else { (cy + th * 0.55, cy - th * 0.45) };
        let corners = [(x, apex), (x + tw / 2., base), (x - tw / 2., base)];
        let toward = |(ax, ay): (f32, f32), (bx, by): (f32, f32)| {
            let d = (bx - ax).hypot(by - ay);
            (ax + (bx - ax) * 2.2 / d, ay + (by - ay) * 2.2 / d)
        };
        let mut p = PathBuilder::new();
        for i in 0..3 {
            let (c, prev, next) = (corners[i], corners[(i + 2) % 3], corners[(i + 1) % 3]);
            let (a, b) = (toward(c, prev), toward(c, next));
            if i == 0 {
                p.move_to(a.0, a.1)
            } else {
                p.line_to(a.0, a.1)
            }
            p.quad_to(c.0, c.1, b.0, b.1);
        }
        p.close();
        p.finish().expect("a triangle is a path")
    };
    let mid = w * 0.58;
    if front {
        canvas.fill(&tri(mid, true, 27., 23.), &solid(rgb(0x1a1716)));
    } else {
        // Up on the left, down on the right.
        let ink = solid(rgb(0xfbf9f7));
        canvas.fill(&tri(mid - 10., true, 21., 17.), &ink);
        canvas.fill(&tri(mid + 10., false, 21., 17.), &ink);
    }
    canvas.pix
}

/// A saga's chapter badge, as printed: a light hexagon, pointed at the
/// top and bottom, with a dark outline and a lit rim.
pub(super) fn chapter([w, h]: [f32; 2]) -> Pixmap {
    let mut canvas = canvas(Box2 { x: 0., y: 0., w, h });
    let hexagon = |m: f32| {
        let cx = w / 2.;
        let mut p = PathBuilder::new();
        p.move_to(cx, m);
        p.line_to(w - m, h * 0.25 + m * 0.3);
        p.line_to(w - m, h * 0.75 - m * 0.3);
        p.line_to(cx, h - m);
        p.line_to(m, h * 0.75 - m * 0.3);
        p.line_to(m, h * 0.25 + m * 0.3);
        p.close();
        p.finish().expect("the hexagon is a path")
    };
    canvas.fill(&hexagon(1.), &solid(rgb(0x1a1612)));
    canvas.fill(&hexagon(3.), &vertical(0., h, &[(0., 0xf4efe2), (0.6, 0xe4dcc7), (1., 0xc9bc9c)]));
    canvas.stroke(&hexagon(5.), rgba(0xffffff, 0.45), 1.2);
    canvas.pix
}

/// A saga's spine, as printed: a tan ribbon down the frame's left edge
/// behind the chapter badges, pointed at the bottom. Nine-sliced to the
/// chapters' height.
pub(super) fn saga_spine([w, h]: [f32; 2]) -> Pixmap {
    let mut canvas = canvas(Box2 { x: 0., y: 0., w, h });
    let ribbon = |m: f32| {
        let mut p = PathBuilder::new();
        p.move_to(m, m);
        p.line_to(w - m, m);
        p.line_to(w - m, h - w * 0.9);
        p.line_to(w / 2., h - m * 1.5);
        p.line_to(m, h - w * 0.9);
        p.close();
        p.finish().expect("the ribbon is a path")
    };
    canvas.fill(&ribbon(0.5), &solid(rgb(0x2a2216)));
    canvas.fill(
        &ribbon(2.),
        &crate::canvas::gradient((0., 0.), (w, 0.), &[(0., 0xc9ad6c), (0.45, 0xeedcaa), (1., 0xb3955a)]),
    );
    canvas.pix
}

/// A battle's defense shield, as printed: a black eight-pointed burst,
/// its corners the longest points, with a silver rim.
pub(super) fn defense(b: Box2) -> Pixmap {
    let mut canvas = canvas(b);
    let (cx, cy) = (b.w / 2., b.h / 2.);
    let half = b.w.min(b.h) / 2. - 4.;
    let mut p = PathBuilder::new();
    for i in 0..16 {
        let a = i as f32 * std::f32::consts::PI / 8. - std::f32::consts::FRAC_PI_2;
        let r = match i % 4 {
            0 => half * 0.95,
            2 => half * 0.9 * std::f32::consts::SQRT_2,
            _ => half * 0.62,
        };
        let (x, y) = (cx + r * a.cos(), cy + r * a.sin());
        if i == 0 { p.move_to(x, y) } else { p.line_to(x, y) }
    }
    p.close();
    let path = p.finish().expect("the burst is a path");
    canvas.stroke(&path, rgb(0x6d7073), 6.);
    canvas.fill(&path, &vertical(0., b.h, &[(0., 0x1d1d1e), (1., 0x0b0b0c)]));
    canvas.stroke(&path, rgb(0xe4e6e8), 3.);
    canvas.pix
}

/// An adventure's page, as printed: parchment a little darker than the
/// text box, its right edge curling to the book's spine, with the name's
/// bar and the type line's bar across its top in the frame's night
/// colour (the type line's darker), each with a dark edge.
pub(super) fn adventure_page(canvas: &mut Canvas, page: Box2, title: Box2, type_line: Box2, look: &Look) {
    let body = super::look::times(look.panel, [0.95, 0.95, 0.95]);
    let grain = super::texture::grained(body, 0.017, 0.12);
    canvas.fill(&rounded(page, 0.), &super::texture::card_paint(&grain, 1.));
    // The curl at the spine: shaded toward the right edge.
    let spine = Box2 { x: page.right() - 16., w: 16., ..page };
    canvas.fill(
        &rounded(spine, 0.),
        &crate::canvas::gradient_alpha((spine.x, 0.), (spine.right(), 0.), &[(0., 0x000000, 0.), (1., 0x3a2414, 0.4)]),
    );
    canvas.stroke(&rounded(page.inset(0.75), 0.), rgba(0x1a1210, 0.85), 1.5);
    let night = look.night_plate;
    for (bar, top, bottom) in [
        (title, crate::canvas::mix(night, 0xffffff, 0.12), night),
        (type_line, crate::canvas::mix(night, 0x000000, 0.12), crate::canvas::mix(night, 0x000000, 0.22)),
    ] {
        canvas.fill(&rounded(bar, 0.), &vertical(bar.y, bar.bottom(), &[(0., top), (1., bottom)]));
        let edge = Box2 { y: bar.bottom() - 2., h: 2., ..bar };
        canvas.fill(&rounded(edge, 0.), &solid(rgba(0x1a0c08, 0.75)));
    }
}

/// A modal double-faced card's hint banner, as printed: pointed at the
/// left, with a small triangle there, and at the right, finely grained,
/// with a dark outline; on the front in the frame's night colour (the
/// back's plates'), on the back in its plate colour. Drawn on the whole
/// card at `plate`.
pub(super) fn hint(canvas: &mut Canvas, plate: Box2, look: &Look, front: bool) {
    let (x0, y0, x1, y1, cy) = (plate.x, plate.y, plate.right(), plate.bottom(), plate.center_y());
    let tip = plate.h * 0.52;
    let mut p = PathBuilder::new();
    p.move_to(x0 + tip, y0);
    p.line_to(x1 - tip, y0);
    p.quad_to(x1 - tip * 0.35, y0 + plate.h * 0.32, x1, cy);
    p.quad_to(x1 - tip * 0.35, y1 - plate.h * 0.32, x1 - tip, y1);
    p.line_to(x0 + tip, y1);
    p.line_to(x0, cy);
    p.close();
    let path = p.finish().expect("the banner is a path");
    let fill = if front { look.night_plate } else { look.plate.0 };
    canvas.fill(&path, &crate::canvas::solid(rgba(0x000000, 0.85)));
    let inner = {
        let mut q = PathBuilder::new();
        let (i, t) = (1.8, tip - 1.);
        q.move_to(x0 + tip, y0 + i);
        q.line_to(x1 - tip, y0 + i);
        q.quad_to(x1 - t * 0.35 - i, y0 + plate.h * 0.32, x1 - i * 1.6, cy);
        q.quad_to(x1 - t * 0.35 - i, y1 - plate.h * 0.32, x1 - tip, y1 - i);
        q.line_to(x0 + tip, y1 - i);
        q.line_to(x0 + i * 1.6, cy);
        q.close();
        q.finish().expect("the banner is a path")
    };
    let grain = super::texture::grained(fill, 0.04, 0.3);
    canvas.fill(&inner, &super::texture::card_paint(&grain, 1.));
    // The small triangle pointing left.
    let (tx, th) = (x0 + tip * 0.62, plate.h * 0.3);
    let mut t = PathBuilder::new();
    t.move_to(tx, cy);
    t.line_to(tx + th * 0.8, cy - th / 2.);
    t.line_to(tx + th * 0.8, cy + th / 2.);
    t.close();
    if let Some(path) = t.finish() {
        canvas.fill(&path, &solid(rgb(if front { 0xf6f2ec } else { 0x1c1716 })));
    }
}

/// A back face's colour indicator, as printed: a disc in the band's
/// colour with a dark ring, filling `b`.
pub(super) fn indicator(canvas: &mut Canvas, b: Box2, pin: super::frame::Pin) {
    let (cx, cy, r) = (b.x + b.w / 2., b.center_y(), b.w.min(b.h) / 2. - 1.);
    canvas.fill(&ellipse(cx, cy, r, r), &solid(rgb(0x0d0c0c)));
    canvas.fill(&ellipse(cx, cy, r - 2.2, r - 2.2), &pin.paint(0.));
}

/// A class's level bar, as printed: a light band across the text with a
/// dark line along its top that dips in a point at the middle, and a
/// lighter line under it. Nine-sliced to the bar's length (the point
/// stays in the middle's slice).
pub(super) fn level([w, h]: [f32; 2]) -> Pixmap {
    let mut canvas = canvas(Box2 { x: 0., y: 0., w, h });
    let b = Box2 { x: 0., y: 0., w, h };
    canvas.fill(&rounded(b, 0.), &vertical(0., h, &[(0., 0xe4e0d6), (1., 0xd6d1c4)]));
    let (cx, dip) = (w / 2., 9.);
    let mut p = PathBuilder::new();
    p.move_to(0., 1.);
    p.line_to(cx - dip, 1.);
    p.line_to(cx, 1. + dip);
    p.line_to(cx + dip, 1.);
    p.line_to(w, 1.);
    if let Some(path) = p.finish() {
        canvas.stroke(&path, rgba(0x15110e, 0.9), 2.);
    }
    let bottom = Box2 { y: h - 1.5, h: 1.5, ..b };
    canvas.fill(&rounded(bottom, 0.), &solid(rgba(0x000000, 0.18)));
    canvas.pix
}
