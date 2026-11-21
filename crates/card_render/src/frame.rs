//! The frame, drawn with tiny-skia to the layout's boxes in a card's
//! [`Look`]: border, marble body, plates with pinlines, the art window and
//! text box sunk into the frame, the P/T and loyalty plates and the
//! legendary crown. Textures come from `texture.rs`.

use card::Border;
use resvg::tiny_skia::{Paint, Path, PathBuilder, Stroke};

use crate::canvas::{Canvas, gradient, gradient_alpha, mix, rgb, rgba, rounded, solid, vertical};
use crate::layout::{Box2, Layout};
use crate::look::Look;
use crate::texture;

/// The colour of a pinline: one colour, or two blended left to right
/// across the card (gold two-colour frames).
#[derive(Clone, Copy, Debug)]
pub enum Pin {
    Solid(u32),
    Split(u32, u32),
}

impl Pin {
    fn paint(self, width: f32) -> Paint<'static> {
        match self {
            Pin::Solid(color) => solid(rgb(color)),
            Pin::Split(a, b) => gradient(
                (0., 0.),
                (width, 0.),
                &[(0., a), (0.4, a), (0.6, b), (1., b)],
            ),
        }
    }
}

fn stroke(canvas: &mut Canvas, path: &Path, paint: &Paint, width: f32) {
    let stroke = Stroke {
        width,
        ..Stroke::default()
    };
    let ts = canvas.ts();
    canvas.pix.stroke_path(path, paint, &stroke, ts, None);
}

/// The card's outline: the whole card with rounded corners.
pub fn card_outline(layout: &Layout) -> Path {
    let card = Box2 {
        x: 0.,
        y: 0.,
        w: layout.width as f32,
        h: layout.height as f32,
    };
    rounded(card, layout.corner_radius)
}

/// The border round the card.
pub fn border(canvas: &mut Canvas, layout: &Layout, border: Border) {
    let outline = card_outline(layout);
    let (w, h) = (layout.width as f32, layout.height as f32);
    match border {
        Border::Black => canvas.fill(&outline, &solid(rgb(0x0c0b0b))),
        Border::White => {
            canvas.fill(&outline, &solid(rgb(0xf4f2ee)));
            canvas.stroke(
                &rounded(
                    Box2 {
                        x: 0.5,
                        y: 0.5,
                        w: w - 1.,
                        h: h - 1.,
                    },
                    layout.corner_radius,
                ),
                rgb(0xc9c6c0),
                1.,
            );
        }
        Border::Silver => canvas.fill(
            &outline,
            &gradient(
                (0., 0.),
                (w, h),
                &[
                    (0., 0xd9dde1),
                    (0.45, 0xa3aab0),
                    (0.55, 0xc5cacf),
                    (1., 0x8e959b),
                ],
            ),
        ),
        Border::Borderless => {}
    }
}

/// The frame body: `look`'s marble inside the border, with a thin bevel.
pub fn body(canvas: &mut Canvas, layout: &Layout, look: &Look, borderless: bool) {
    let (w, h) = (layout.width as f32, layout.height as f32);
    let (b, radius) = if borderless {
        (Box2 { x: 0., y: 0., w, h }, layout.corner_radius)
    } else {
        (layout.frame, layout.frame_radius)
    };
    let path = rounded(b, radius);
    let stone = texture::stone(look);
    canvas.fill(&path, &texture::card_paint(&stone, 1.));
    if !borderless {
        canvas.stroke(&path, rgba(0x000000, 0.6), 2.);
        canvas.stroke(&rounded(b.inset(2.), radius - 2.), rgba(0xffffff, 0.22), 1.5);
        canvas.stroke(&rounded(b.inset(4.), radius - 4.), rgba(0x000000, 0.12), 1.5);
    }
}

/// A sunken bevel `w` wide round `b`, as if `b` were set into the frame:
/// shadowed above and to the left, lit below and to the right.
pub fn inset_bevel(canvas: &mut Canvas, b: Box2, w: f32, depth: f32) {
    let (x0, y0, x1, y1) = (b.x, b.y, b.right(), b.bottom());
    let band = |points: [(f32, f32); 4]| {
        let mut p = PathBuilder::new();
        p.move_to(points[0].0, points[0].1);
        for (x, y) in &points[1..] {
            p.line_to(*x, *y);
        }
        p.close();
        p.finish().expect("a bevel band is a path")
    };
    let top = band([(x0 - w, y0 - w), (x1 + w, y0 - w), (x1, y0), (x0, y0)]);
    let left = band([(x0 - w, y0 - w), (x0, y0), (x0, y1), (x0 - w, y1 + w)]);
    let bottom = band([(x0 - w, y1 + w), (x0, y1), (x1, y1), (x1 + w, y1 + w)]);
    let right = band([(x1 + w, y0 - w), (x1 + w, y1 + w), (x1, y1), (x1, y0)]);
    canvas.fill(&top, &solid(rgba(0x000000, 0.5 * depth)));
    canvas.fill(&left, &solid(rgba(0x000000, 0.35 * depth)));
    canvas.fill(&bottom, &solid(rgba(0xffffff, 0.45 * depth)));
    canvas.fill(&right, &solid(rgba(0xffffff, 0.3 * depth)));
}

/// A pinline ring just outside the bevel round `b`, with a dark line on
/// its outer side.
fn pin_ring(canvas: &mut Canvas, b: Box2, bevel: f32, pin: Pin, width: f32) {
    let ring = b.inset(-(bevel + 1.6));
    stroke(canvas, &rounded(ring, 0.), &pin.paint(width), 3.2);
    canvas.stroke(&rounded(ring.inset(-2.2), 0.), rgba(0x000000, 0.45), 1.2);
}

/// The art window's edge: the pinline, a sunken bevel, a thin dark line
/// round the art and a soft shadow cast on the art's top.
pub fn art_edge(canvas: &mut Canvas, window: Box2, pin: Pin, width: f32) {
    pin_ring(canvas, window, 4., pin, width);
    inset_bevel(canvas, window, 4., 1.);
    canvas.fill(
        &rounded(Box2 { h: 10., ..window }, 0.),
        &gradient_alpha(
            (0., window.y),
            (0., window.y + 10.),
            &[(0., 0x000000, 0.45), (1., 0x000000, 0.)],
        ),
    );
    canvas.stroke(&rounded(window.inset(-0.75), 0.), rgba(0x0a0908, 0.95), 1.5);
}

/// A bevelled plate: the title and type bars, ends gently rounded, in
/// `look`'s plate colours with the marble's grain, edged by the pinline.
pub fn plate(canvas: &mut Canvas, b: Box2, look: &Look, pin: Pin, width: f32) {
    let radius = b.h * 0.32;
    let path = rounded(b, radius);
    // A soft shadow under the plate.
    canvas.fill(
        &rounded(Box2 { y: b.y + 3., ..b }, radius),
        &solid(rgba(0x000000, 0.35)),
    );
    canvas.fill(
        &path,
        &vertical(
            b.y,
            b.bottom(),
            &[
                (0., look.plate.0),
                (0.55, mix(look.plate.0, look.plate.1, 0.45)),
                (1., look.plate.1),
            ],
        ),
    );
    canvas.fill(&path, &texture::plate_grain());
    canvas.stroke(
        &rounded(b.inset(4.5), radius - 4.5),
        rgba(0xffffff, 0.5),
        1.5,
    );
    stroke(canvas, &rounded(b.inset(1.8), radius - 1.8), &pin.paint(width), 3.);
    canvas.stroke(&rounded(b.inset(3.6), radius - 3.6), rgba(look.edge, 0.35), 0.8);
    canvas.stroke(&path, rgb(look.edge), 1.6);
}

/// The text box: parchment in `look`'s panel colour, sunk into the frame
/// with a bevel, a thin dark edge and the pinline round it.
pub fn panel(canvas: &mut Canvas, b: Box2, look: &Look, pin: Pin, width: f32) {
    pin_ring(canvas, b, 3., pin, width);
    inset_bevel(canvas, b, 3., 0.9);
    let path = rounded(b, 0.);
    canvas.fill(
        &path,
        &vertical(
            b.y,
            b.bottom(),
            &[
                (0., mix(look.panel, 0xffffff, 0.3)),
                (1., mix(look.panel, 0x000000, 0.05)),
            ],
        ),
    );
    canvas.fill(&path, &texture::parchment());
    canvas.stroke(&rounded(b.inset(2.5), 0.), rgba(0x000000, 0.07), 2.);
    canvas.stroke(&rounded(b.inset(0.75), 0.), rgba(0x0a0908, 0.8), 1.5);
}

/// The P/T plate: a small marble box holding a plate.
pub fn pt_plate(canvas: &mut Canvas, b: Box2, look: &Look, pin: Pin, width: f32) {
    let path = rounded(b, 12.);
    canvas.fill(
        &rounded(Box2 { y: b.y + 3., ..b }, 12.),
        &solid(rgba(0x000000, 0.4)),
    );
    let stone = texture::stone(look);
    canvas.fill(&path, &texture::card_paint(&stone, 1.));
    canvas.fill(&path, &solid(rgba(0x000000, 0.08)));
    canvas.stroke(&path, rgb(look.edge), 2.5);
    plate(canvas, b.inset(5.), look, pin, width);
}

/// A planeswalker's loyalty: a dark shield with a silver rim filling `b`.
/// Returns the box its number is centred in.
pub fn loyalty_shield(canvas: &mut Canvas, b: Box2) -> Box2 {
    let (cx, w, h) = (b.x + b.w / 2., b.w, b.h);
    let (x0, y0) = (cx - w / 2., b.y);
    let mut p = PathBuilder::new();
    p.move_to(x0, y0);
    p.line_to(x0 + w, y0);
    p.line_to(x0 + w, y0 + h * 0.55);
    p.quad_to(x0 + w, y0 + h * 0.8, cx, y0 + h);
    p.quad_to(x0, y0 + h * 0.8, x0, y0 + h * 0.55);
    p.close();
    let path = p.finish().expect("the shield is a path");
    canvas.fill(
        &path,
        &vertical(y0, y0 + h, &[(0., 0x3a3836), (1., 0x0d0c0c)]),
    );
    canvas.stroke(&path, rgb(0xc8ccd0), 3.);
    Box2 {
        x: x0,
        y: y0,
        w,
        h: h * 0.8,
    }
}

/// A loyalty ability's cost badge: up for `+`, down for `−`, flat for 0.
/// Returns the box the cost's text is centred in.
pub fn loyalty_badge(canvas: &mut Canvas, cx: f32, cy: f32, size: [f32; 2], cost: &str) -> Box2 {
    let ([w, h], tip) = (size, size[1] * 0.24);
    let (x0, y0) = (cx - w / 2., cy - h / 2.);
    let mut p = PathBuilder::new();
    if cost.starts_with('+') {
        p.move_to(x0, y0 + tip);
        p.line_to(cx, y0 - tip / 2.);
        p.line_to(x0 + w, y0 + tip);
        p.line_to(x0 + w, y0 + h);
        p.line_to(x0, y0 + h);
    } else if cost.starts_with('−') {
        p.move_to(x0, y0);
        p.line_to(x0 + w, y0);
        p.line_to(x0 + w, y0 + h - tip);
        p.line_to(cx, y0 + h + tip / 2.);
        p.line_to(x0, y0 + h - tip);
    } else {
        p.move_to(x0, y0 + 2.);
        p.line_to(x0 + w, y0 + 2.);
        p.line_to(x0 + w, y0 + h - 2.);
        p.line_to(x0, y0 + h - 2.);
    }
    p.close();
    let path = p.finish().expect("the badge is a path");
    canvas.fill(
        &path,
        &vertical(y0, y0 + h, &[(0., 0x3a3836), (1., 0x0d0c0c)]),
    );
    canvas.stroke(&path, rgb(0xc8ccd0), 2.);
    Box2 { x: x0, y: y0, w, h }
}

/// The legendary crown: a band over the title plate, reaching up into
/// the border, with a raised arch in the middle.
pub fn crown(canvas: &mut Canvas, layout: &Layout, look: &Look, pin: Pin) {
    let plate = layout.title.plate;
    let (x0, x1) = (plate.x + 6., plate.right() - 6.);
    let cx = (x0 + x1) / 2.;
    let (base, top, peak) = (plate.y + 16., plate.y - 26., plate.y - 42.);
    let outline = |inset: f32| {
        let (x0, x1, top, peak) = (x0 + inset, x1 - inset, top + inset, peak + inset);
        let mut p = PathBuilder::new();
        p.move_to(x0, base);
        p.line_to(x0, top + 14.);
        p.quad_to(x0, top, x0 + 16., top);
        p.line_to(cx - 190., top);
        p.cubic_to(cx - 150., top, cx - 140., peak, cx - 90., peak);
        p.line_to(cx + 90., peak);
        p.cubic_to(cx + 140., peak, cx + 150., top, cx + 190., top);
        p.line_to(x1 - 16., top);
        p.quad_to(x1, top, x1, top + 14.);
        p.line_to(x1, base);
        p.close();
        p.finish().expect("the crown is a path")
    };
    let path = outline(0.);
    canvas.fill(&outline(-2.), &solid(rgba(0x000000, 0.5)));
    let stone = texture::stone(look);
    canvas.fill(&path, &texture::card_paint(&stone, 1.));
    let sheen = vertical(
        peak,
        base,
        &[
            (0., mix(look.plate.0, 0xffffff, 0.3)),
            (1., look.plate.1),
        ],
    );
    canvas.fill(&path, &sheen.with_opacity(0.45));
    canvas.stroke(&outline(5.), rgba(0x000000, 0.35), 1.5);
    canvas.stroke(&outline(6.5), rgba(0xffffff, 0.35), 1.);
    stroke(canvas, &outline(2.), &pin.paint(layout.width as f32), 2.5);
    canvas.stroke(&path, rgb(look.edge), 2.);
}

trait WithOpacity {
    fn with_opacity(self, opacity: f32) -> Self;
}

impl WithOpacity for Paint<'static> {
    fn with_opacity(mut self, opacity: f32) -> Self {
        self.shader.apply_opacity(opacity);
        self
    }
}

/// The set symbol: a badge in the rarity's colours. Returns the badge's
/// box and the colour its text should be.
pub fn set_badge(canvas: &mut Canvas, b: Box2, rarity: card::Rarity) -> u32 {
    let (stops, text): (&[(f32, u32)], u32) = match rarity {
        card::Rarity::Common => (&[(0., 0x2b2b2b), (1., 0x0a0a0a)], 0xf2f2f2),
        card::Rarity::Uncommon => (&[(0., 0x6d828c), (0.5, 0xdbe8ee), (1., 0x6d828c)], 0x101010),
        card::Rarity::Rare => (&[(0., 0x8a6d2a), (0.5, 0xeed58e), (1., 0x8a6d2a)], 0x101010),
        card::Rarity::Mythic => (&[(0., 0xb1270f), (0.5, 0xf6a12b), (1., 0xb1270f)], 0x101010),
        card::Rarity::Special => (&[(0., 0x4c2260), (0.5, 0xb488cc), (1., 0x4c2260)], 0x101010),
    };
    let path = rounded(b, b.h * 0.3);
    canvas.fill(&path, &gradient((b.x, b.y), (b.right(), b.bottom()), stops));
    canvas.stroke(&path, rgb(0x000000), 2.);
    text
}
