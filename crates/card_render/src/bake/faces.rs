//! The images of the layouts beyond M15 (`faces.rs`): the face marks
//! double-faced cards show by their name, a saga's chapter badge, a
//! battle's defense shield, an adventure's page, a modal double-faced
//! card's hint strip, a class's level bar and a leveler's level badge
//! and band shading. Each is drawn at its layout box's size, at 2×.

use resvg::tiny_skia::{PathBuilder, Pixmap};

use super::S;
use crate::canvas::{Canvas, ellipse, rgb, rgba, rounded, solid, vertical};
use crate::layout::Box2;

/// The rim every mark and badge has, light on dark.
const RIM: u32 = 0xc8ccd0;

/// A canvas the size of `b` (canonical pixels), at 2×.
fn canvas(b: Box2) -> Canvas {
    Canvas::new(b.w.round() as u32, b.h.round() as u32, S)
}

/// A dark disc with a light rim, filling a `d` × `d` canvas.
fn disc(canvas: &mut Canvas, d: f32) -> (f32, f32, f32) {
    let (c, r) = (d / 2., d / 2. - 2.);
    let path = ellipse(c, c, r, r);
    canvas.fill(&path, &vertical(c - r, c + r, &[(0., 0x3a3836), (1., 0x0d0c0c)]));
    canvas.stroke(&path, rgb(RIM), 2.5);
    (c, c, r)
}

/// A transform card's front: a sun.
pub(super) fn sun(d: f32) -> Pixmap {
    let mut canvas = canvas(Box2 { x: 0., y: 0., w: d, h: d });
    let (cx, cy, r) = disc(&mut canvas, d);
    let light = solid(rgb(0xf3e3b0));
    canvas.fill(&ellipse(cx, cy, r * 0.32, r * 0.32), &light);
    let mut rays = PathBuilder::new();
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::FRAC_PI_4;
        let (inner, outer, half) = (r * 0.45, r * 0.78, 0.22);
        rays.move_to(cx + inner * (a - half).cos(), cy + inner * (a - half).sin());
        rays.line_to(cx + outer * a.cos(), cy + outer * a.sin());
        rays.line_to(cx + inner * (a + half).cos(), cy + inner * (a + half).sin());
        rays.close();
    }
    if let Some(path) = rays.finish() {
        canvas.fill(&path, &light);
    }
    canvas.pix
}

/// A transform card's back: a crescent moon (a light circle with the
/// disc's dark over most of it).
pub(super) fn moon(d: f32) -> Pixmap {
    let mut canvas = canvas(Box2 { x: 0., y: 0., w: d, h: d });
    let (cx, cy, r) = disc(&mut canvas, d);
    canvas.fill(&ellipse(cx, cy, r * 0.6, r * 0.6), &solid(rgb(0xdfe6ee)));
    let (ox, oy, r2) = (cx + r * 0.3, cy - r * 0.18, r * 0.5);
    canvas.fill(&ellipse(ox, oy, r2, r2), &vertical(cy - r, cy + r, &[(0., 0x3a3836), (1., 0x0d0c0c)]));
    canvas.pix
}

/// A modal double-faced card's mark: a triangle, up on the front, down
/// on the back.
pub(super) fn triangle(d: f32, up: bool) -> Pixmap {
    let mut canvas = canvas(Box2 { x: 0., y: 0., w: d, h: d });
    let (cx, cy, r) = disc(&mut canvas, d);
    let (h, w) = (r * 0.95, r * 1.1);
    let (top, bottom) = if up { (cy - h * 0.55, cy + h * 0.45) } else { (cy + h * 0.55, cy - h * 0.45) };
    let mut p = PathBuilder::new();
    p.move_to(cx, top);
    p.line_to(cx + w / 2., bottom);
    p.line_to(cx - w / 2., bottom);
    p.close();
    if let Some(path) = p.finish() {
        canvas.fill(&path, &solid(rgb(0xf0ece4)));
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

/// A battle's defense shield: a heater shield, dark red, with a rim.
pub(super) fn defense(b: Box2) -> Pixmap {
    let mut canvas = canvas(b);
    let (w, h, m) = (b.w, b.h, 3.);
    let cx = w / 2.;
    let mut p = PathBuilder::new();
    p.move_to(m, m + h * 0.08);
    p.quad_to(cx, m - h * 0.04, w - m, m + h * 0.08);
    p.line_to(w - m, h * 0.5);
    p.quad_to(w - m, h * 0.82, cx, h - m);
    p.quad_to(m, h * 0.82, m, h * 0.5);
    p.close();
    let path = p.finish().expect("the shield is a path");
    canvas.fill(&path, &vertical(0., h, &[(0., 0x6a2a22), (1., 0x200b08)]));
    canvas.stroke(&path, rgb(RIM), 3.);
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

/// A modal double-faced card's hint strip: dark, slightly see-through,
/// with a light line along the top.
pub(super) fn hint(plate: Box2) -> Pixmap {
    let mut canvas = canvas(plate);
    let b = Box2 { x: 1., y: 1., w: plate.w - 2., h: plate.h - 2. };
    canvas.fill(&rounded(b, 10.), &solid(rgba(0x121110, 0.88)));
    canvas.stroke(&rounded(b, 10.), rgba(0xd8d4cc, 0.7), 1.5);
    canvas.pix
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

/// A leveler's level badge: a silver tab pointed at the right, as the
/// arrows on Rise of the Eldrazi's level up cards, with a dark rim.
pub(super) fn level_badge([w, h]: [f32; 2]) -> Pixmap {
    let mut canvas = canvas(Box2 { x: 0., y: 0., w, h });
    let (m, point) = (2., h * 0.42);
    let mut p = PathBuilder::new();
    p.move_to(m + 6., m);
    p.line_to(w - m - point, m);
    p.line_to(w - m, h / 2.);
    p.line_to(w - m - point, h - m);
    p.line_to(m + 6., h - m);
    p.quad_to(m, h - m, m, h - m - 6.);
    p.line_to(m, m + 6.);
    p.quad_to(m, m, m + 6., m);
    p.close();
    let path = p.finish().expect("the badge is a path");
    canvas.fill(&path, &vertical(0., h, &[(0., 0xf2f1ee), (0.5, 0xd2d1cc), (1., 0xa9a8a2)]));
    canvas.stroke(&path, rgba(0xffffff, 0.8), 5.);
    canvas.stroke(&path, rgb(0x2b2926), 2.);
    canvas.pix
}

/// A leveler's level band: see-through dark over the text box, with a
/// darker line along its top. Drawn more strongly for each higher level,
/// nine-sliced to the band.
pub(super) fn level_band([w, h]: [f32; 2]) -> Pixmap {
    let mut canvas = canvas(Box2 { x: 0., y: 0., w, h });
    canvas.fill(&rounded(Box2 { x: 0., y: 0., w, h }, 0.), &solid(rgba(0x1a1810, 0.2)));
    canvas.fill(&rounded(Box2 { x: 0., y: 0., w, h: 2. }, 0.), &solid(rgba(0x000000, 0.35)));
    canvas.fill(&rounded(Box2 { x: 0., y: 2., w, h: 1.5 }, 0.), &solid(rgba(0xffffff, 0.18)));
    canvas.pix
}
