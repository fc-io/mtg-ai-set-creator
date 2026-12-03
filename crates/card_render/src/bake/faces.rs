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

/// The rim every mark and badge has, light on dark.
const RIM: u32 = 0xc8ccd0;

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

/// A modal double-faced card's mark, as printed: a light tab pointing
/// left out of the title plate, a dark outline round it, with a triangle
/// pointing up on the front, and one down beside one up on the back.
pub(super) fn triangle([w, h]: [f32; 2], front: bool) -> Pixmap {
    let mut canvas = canvas(Box2 { x: 0., y: 0., w, h });
    let tab = |inset: f32| {
        let mut p = PathBuilder::new();
        p.move_to(w - 1., 1. + inset);
        p.line_to(h * 0.5 + inset * 0.4, 1. + inset);
        p.line_to(1. + inset * 1.4, h / 2.);
        p.line_to(h * 0.5 + inset * 0.4, h - 1. - inset);
        p.line_to(w - 1., h - 1. - inset);
        p.close();
        p.finish().expect("the tab is a path")
    };
    canvas.fill(&tab(0.), &solid(rgb(0x0d0c0c)));
    canvas.fill(&tab(1.8), &vertical(0., h, &[(0., 0xf3efe9), (1., 0xd9d3cb)]));
    let tri = |cx: f32, up: bool, s: f32| {
        let (top, bottom) =
            if up { (h / 2. - s * 0.5, h / 2. + s * 0.42) } else { (h / 2. + s * 0.5, h / 2. - s * 0.42) };
        let mut p = PathBuilder::new();
        p.move_to(cx, top);
        p.line_to(cx + s * 0.58, bottom);
        p.line_to(cx - s * 0.58, bottom);
        p.close();
        p.finish().expect("a triangle is a path")
    };
    let ink = solid(rgb(0x3b1c17));
    if front {
        canvas.fill(&tri(w * 0.5, true, h * 0.42), &ink);
    } else {
        canvas.fill(&tri(w * 0.4, false, h * 0.36), &ink);
        canvas.fill(&tri(w * 0.66, true, h * 0.36), &ink);
    }
    canvas.pix
}

/// A saga's chapter badge: a dark hexagon, pointed at the top and
/// bottom, with a light rim.
pub(super) fn chapter([w, h]: [f32; 2]) -> Pixmap {
    let mut canvas = canvas(Box2 { x: 0., y: 0., w, h });
    let (cx, m) = (w / 2., 2.);
    let mut p = PathBuilder::new();
    p.move_to(cx, m);
    p.line_to(w - m, h * 0.25);
    p.line_to(w - m, h * 0.75);
    p.line_to(cx, h - m);
    p.line_to(m, h * 0.75);
    p.line_to(m, h * 0.25);
    p.close();
    let path = p.finish().expect("the hexagon is a path");
    canvas.fill(&path, &vertical(0., h, &[(0., 0x3a3836), (1., 0x0d0c0c)]));
    canvas.stroke(&path, rgb(RIM), 2.5);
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

/// An adventure's page: parchment with a darker strip under the name and
/// one under the type line (at the adventure layout's `title` and
/// `type_line` plates), a fold shadow on the spine side.
pub(super) fn adventure_page(page: Box2, title: Box2, type_line: Box2) -> Pixmap {
    let mut canvas = canvas(page);
    let local = |b: Box2| Box2 { x: b.x - page.x, y: b.y - page.y, ..b };
    let whole = Box2 { x: 1., y: 1., w: page.w - 2., h: page.h - 2. };
    canvas.fill(&rounded(whole, 8.), &vertical(0., page.h, &[(0., 0xf3ead6), (1., 0xe6d8b8)]));
    // The spine: a shadow along the right edge.
    let spine = Box2 { x: page.w - 22., y: 1., w: 21., h: page.h - 2. };
    canvas.fill(
        &rounded(spine, 0.),
        &crate::canvas::gradient_alpha((spine.x, 0.), (spine.right(), 0.), &[(0., 0x000000, 0.), (1., 0x3a2a14, 0.35)]),
    );
    for strip in [local(title), local(type_line)] {
        canvas.fill(&rounded(strip, 5.), &solid(rgba(0x9c7f52, 0.35)));
        canvas.stroke(&rounded(strip, 5.), rgba(0x5a4224, 0.55), 1.2);
    }
    canvas.stroke(&rounded(whole, 8.), rgb(0x5a4224), 2.);
    canvas.pix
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

/// A class's level bar (and a fuse card's fuse bar): dark, a little
/// lighter at the top, with the light rim the marks have. Nine-sliced to
/// the bar's length.
pub(super) fn level([w, h]: [f32; 2]) -> Pixmap {
    let mut canvas = canvas(Box2 { x: 0., y: 0., w, h });
    let b = Box2 { x: 1.5, y: 1.5, w: w - 3., h: h - 3. };
    canvas.fill(&rounded(b, 8.), &vertical(0., h, &[(0., 0x4a4642), (0.45, 0x24221f), (1., 0x0f0e0d)]));
    canvas.stroke(&rounded(b, 8.), rgb(RIM), 2.);
    canvas.pix
}
