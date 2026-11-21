//! The procedural frame: border, textured frame body, bevelled title and
//! type plates, the text panel, the P/T and loyalty plates and the
//! legendary crown, all drawn with tiny-skia to the layout's boxes.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use card::{Border, Frame};
use resvg::tiny_skia::{
    FilterQuality, Paint, Path, PathBuilder, Pattern, Pixmap, SpreadMode, Transform,
};

use crate::canvas::{Canvas, gradient, gradient_alpha, mix, rgb, rgba, rounded, solid, vertical};
use crate::layout::{Box2, Layout};

/// The colours of one frame, beyond its texture.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    /// The title and type plates, top and bottom of their gradient.
    pub plate: (u32, u32),
    /// Outlines of plates and panels.
    pub edge: u32,
    /// The text box.
    pub panel: u32,
}

pub fn palette(frame: Frame) -> Palette {
    let (plate, edge, panel) = match frame {
        Frame::White => ((0xfbf8ee, 0xdcd3b9), 0x7d735c, 0xf7f3e8),
        Frame::Blue => ((0xd9e8f3, 0x95bbd8), 0x24486a, 0xe6eff6),
        Frame::Black => ((0xd9d3cf, 0x9d948f), 0x1e1a19, 0xe4e0dd),
        Frame::Red => ((0xf7dccd, 0xdc9d82), 0x6e2512, 0xf7e8df),
        Frame::Green => ((0xd7e8d2, 0x96bd90), 0x1f4529, 0xe5eee2),
        Frame::Multicolor => ((0xf9ecbf, 0xd9b766), 0x6e5418, 0xf9f1d9),
        Frame::Colorless => ((0xf1f1f1, 0xc2c2c2), 0x5c5c5c, 0xf3f3f3),
        Frame::Artifact => ((0xe5e8ea, 0xaab1b6), 0x464d53, 0xeef0f2),
        Frame::Land => ((0xefe6d4, 0xc5ae88), 0x56422b, 0xf4eee3),
    };
    Palette { plate, edge, panel }
}

static TEXTURES: LazyLock<Mutex<HashMap<Frame, Pixmap>>> = LazyLock::new(Default::default);

/// The frame's mottled texture (`card::texture`) as a pixmap.
fn texture(frame: Frame) -> Pixmap {
    let mut cache = TEXTURES.lock().unwrap();
    cache
        .entry(frame)
        .or_insert_with(|| {
            let image = card::texture::frame_texture(frame);
            let mut pixmap =
                Pixmap::new(image.width(), image.height()).expect("textures have a size");
            for (dst, src) in pixmap
                .data_mut()
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(image.pixels())
            {
                dst.copy_from_slice(&[src[0], src[1], src[2], 255]);
            }
            pixmap
        })
        .clone()
}

/// Fills `path` with the frame texture stretched over `over`, darkened by
/// `shade` (0 none, 1 black).
fn fill_textured(canvas: &mut Canvas, path: &Path, frame: Frame, over: Box2, shade: f32) {
    let texture = texture(frame);
    let ts = Transform::from_scale(
        over.w / texture.width() as f32,
        over.h / texture.height() as f32,
    )
    .post_translate(over.x, over.y);
    let paint = Paint {
        shader: Pattern::new(
            texture.as_ref(),
            SpreadMode::Pad,
            FilterQuality::Bicubic,
            1.,
            ts,
        ),
        anti_alias: true,
        ..Paint::default()
    };
    canvas.fill(path, &paint);
    if shade > 0. {
        canvas.fill(path, &solid(rgba(0x000000, shade)));
    }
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

/// The border, then the frame body inside it.
pub fn border_and_body(canvas: &mut Canvas, layout: &Layout, frame: Frame, border: Border) {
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
    let body = if border == Border::Borderless {
        Box2 { x: 0., y: 0., w, h }
    } else {
        layout.frame
    };
    let radius = if border == Border::Borderless {
        layout.corner_radius
    } else {
        layout.frame_radius
    };
    let path = rounded(body, radius);
    fill_textured(canvas, &path, frame, body, 0.);
    if border != Border::Borderless {
        // A thin bevel: dark outside, light just inside.
        canvas.stroke(&path, rgba(0x000000, 0.55), 2.);
        canvas.stroke(
            &rounded(body.inset(2.), radius - 2.),
            rgba(0xffffff, 0.18),
            1.5,
        );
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

/// The art window's edge: a sunken bevel, a thin dark line round the art
/// and a soft shadow cast on the art's top.
pub fn art_edge(canvas: &mut Canvas, window: Box2) {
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

/// A bevelled plate: the title and type bars, ends gently rounded.
pub fn plate(canvas: &mut Canvas, b: Box2, palette: &Palette) {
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
                (0., palette.plate.0),
                (0.55, mix(palette.plate.0, palette.plate.1, 0.45)),
                (1., palette.plate.1),
            ],
        ),
    );
    canvas.stroke(
        &rounded(b.inset(2.5), radius - 2.5),
        rgba(0xffffff, 0.55),
        1.5,
    );
    canvas.stroke(&path, rgb(palette.edge), 2.5);
}

/// The text box's panel: sunk into the frame with a bevel and a thin dark
/// edge.
pub fn panel(canvas: &mut Canvas, b: Box2, palette: &Palette) {
    inset_bevel(canvas, b, 3., 0.9);
    let path = rounded(b, 0.);
    canvas.fill(
        &path,
        &vertical(
            b.y,
            b.bottom(),
            &[
                (0., mix(palette.panel, 0xffffff, 0.35)),
                (1., mix(palette.panel, 0x000000, 0.04)),
            ],
        ),
    );
    canvas.stroke(&rounded(b.inset(2.5), 0.), rgba(0x000000, 0.07), 2.);
    canvas.stroke(&rounded(b.inset(0.75), 0.), rgba(0x0a0908, 0.8), 1.5);
}

/// The P/T plate: a small bevelled box in the frame's colours.
pub fn pt_plate(canvas: &mut Canvas, b: Box2, frame: Frame, palette: &Palette) {
    let path = rounded(b, 12.);
    canvas.fill(
        &rounded(Box2 { y: b.y + 3., ..b }, 12.),
        &solid(rgba(0x000000, 0.4)),
    );
    fill_textured(canvas, &path, frame, b, 0.1);
    canvas.stroke(&path, rgb(palette.edge), 2.5);
    let inner = b.inset(5.);
    plate(canvas, inner, palette);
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
pub fn crown(canvas: &mut Canvas, layout: &Layout, frame: Frame, palette: &Palette) {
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
    let over = Box2 {
        x: x0,
        y: peak,
        w: x1 - x0,
        h: base - peak,
    };
    canvas.fill(&outline(-2.), &solid(rgba(0x000000, 0.5)));
    fill_textured(canvas, &path, frame, over, 0.);
    let sheen = vertical(
        peak,
        base,
        &[
            (0., mix(palette.plate.0, 0xffffff, 0.3)),
            (1., palette.plate.1),
        ],
    );
    canvas.fill(&path, &sheen.with_opacity(0.45));
    canvas.stroke(&outline(5.), rgba(0x000000, 0.35), 1.5);
    canvas.stroke(&outline(6.5), rgba(0xffffff, 0.35), 1.);
    canvas.stroke(&path, rgb(palette.edge), 2.5);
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
