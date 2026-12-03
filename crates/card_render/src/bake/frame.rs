//! The procedural frame the default template was baked from, drawn with
//! tiny-skia to the layout's boxes in a frame's [`Look`]: border, plates
//! with pinlines, the art window and text box sunk into the frame, a
//! leveler's band shading, the loyalty plates and the legendary crown.
//! The P/T box and a leveler's badge are `m15box.rs`; textures come from
//! `texture.rs`.

use card::Border;
use resvg::tiny_skia::{Color, Paint, Path, PathBuilder, Stroke};

use super::look::Look;
use super::outline::frame_outline;
use super::texture;
use crate::canvas::{Canvas, gradient, gradient_alpha, rgb, rgba, rounded, solid, vertical};
use crate::layout::{Box2, Layout};
use crate::render::card_outline;

/// The colour of a pinline.
#[derive(Clone, Copy, Debug)]
pub struct Pin(pub u32);

impl Pin {
    pub(super) fn paint(self, _width: f32) -> Paint<'static> {
        solid(rgb(self.0))
    }
}

fn stroke(canvas: &mut Canvas, path: &Path, paint: &Paint, width: f32) {
    let stroke = Stroke { width, ..Stroke::default() };
    let ts = canvas.ts();
    canvas.pix.stroke_path(path, paint, &stroke, ts, None);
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
                &rounded(Box2 { x: 0.5, y: 0.5, w: w - 1., h: h - 1. }, layout.corner_radius),
                rgb(0xc9c6c0),
                1.,
            );
        }
        Border::Silver => canvas.fill(
            &outline,
            &gradient((0., 0.), (w, h), &[(0., 0xd9dde1), (0.45, 0xa3aab0), (0.55, 0xc5cacf), (1., 0x8e959b)]),
        ),
        Border::Borderless => {}
    }
}

/// The border with the layout's frame (its outline, `outline.rs`) cut
/// out of it, and the frame body's bevel just inside.
pub fn border_with_hole(canvas: &mut Canvas, layout: &Layout, border: Border) {
    self::border(canvas, layout, border);
    let clear = Paint { blend_mode: resvg::tiny_skia::BlendMode::Clear, ..Paint::default() };
    let hole = frame_outline(layout);
    canvas.fill(&hole, &clear);
    body_edge(canvas, &hole);
}

/// The frame body's bevel: a dark line along the border's edge.
fn body_edge(canvas: &mut Canvas, hole: &Path) {
    canvas.stroke(hole, rgba(0x000000, 0.6), 2.);
}

/// A box with ends rounded as half ellipses `rx` wide (the full height
/// tall), as printed plates are.
fn lens(b: Box2, rx: f32) -> Path {
    let rx = rx.min(b.w / 2.).max(0.);
    let (x0, y0, x1, y1, cy, ry) = (b.x, b.y, b.right(), b.bottom(), b.center_y(), b.h / 2.);
    let (kx, ky) = (rx * 0.552_284_8, ry * 0.552_284_8);
    let mut p = PathBuilder::new();
    p.move_to(x0 + rx, y0);
    p.line_to(x1 - rx, y0);
    p.cubic_to(x1 - rx + kx, y0, x1, cy - ky, x1, cy);
    p.cubic_to(x1, cy + ky, x1 - rx + kx, y1, x1 - rx, y1);
    p.line_to(x0 + rx, y1);
    p.cubic_to(x0 + rx - kx, y1, x0, cy + ky, x0, cy);
    p.cubic_to(x0, cy - ky, x0 + rx - kx, y0, x0 + rx, y0);
    p.close();
    p.finish().expect("a lens is a path")
}

/// The region between two boxes (`outer` round `inner`), for rings.
fn ring(outer: Box2, inner: Box2) -> Path {
    let mut p = PathBuilder::new();
    for (b, clockwise) in [(outer, true), (inner, false)] {
        let (x0, y0, x1, y1) = (b.x, b.y, b.right(), b.bottom());
        p.move_to(x0, y0);
        if clockwise {
            p.line_to(x1, y0);
            p.line_to(x1, y1);
            p.line_to(x0, y1);
        } else {
            p.line_to(x0, y1);
            p.line_to(x1, y1);
            p.line_to(x1, y0);
        }
        p.close();
    }
    p.finish().expect("a ring is a path")
}

/// How far the coloured band reaches round a plate, the art and the text
/// box, and the dark line on its outer side, as printed (6 px and 1.5).
const BAND: f32 = 6.;
const BAND_EDGE: f32 = 1.5;

/// The art window's edge, as printed: a 2 px near-black line round the
/// art, the coloured band round that, and a dark line on its outer side.
pub fn art_edge(canvas: &mut Canvas, window: Box2, pin: Pin, _width: f32) {
    let line = window.inset(-2.);
    let band = line.inset(-BAND);
    canvas.fill(&ring(band.inset(-BAND_EDGE), band), &solid(rgba(0x000000, 0.7)));
    canvas.fill(&ring(band, line), &pin.paint(0.));
    canvas.fill(&ring(line, window), &solid(rgb(0x0b0a09)));
}

/// A title or type plate, as printed: flat and finely grained in
/// `look`'s plate colour, its ends rounded, a light rim along its top and
/// a dark one along its bottom, a near-black line round it, and the
/// coloured band round that.
pub fn plate(canvas: &mut Canvas, b: Box2, look: &Look, pin: Pin, _width: f32) {
    let band = Box2 { x: b.x - 9., y: b.y - (BAND - 1.), w: b.w + 18., h: b.h + 2. * (BAND - 1.) };
    canvas.fill(&lens(band.inset(-BAND_EDGE), 18.), &solid(rgba(0x000000, 0.7)));
    canvas.fill(&lens(band, 17.), &pin.paint(0.));
    // The line round it: two pixels of near-black, as printed.
    canvas.fill(&lens(b, 9.), &solid(rgb(0x0a0906)));
    let inner = b.inset(2.2);
    let path = lens(inner, 8.);
    let grain = texture::grained(look.plate.0, 0.04, 0.35);
    canvas.fill(&path, &texture::card_paint(&grain, 1.));
    // The bevel: lit along the top, shaded along the bottom and the ends.
    canvas.stroke(&lens(inner.inset(1.5), 6.5), rgba(0x000000, 0.12), 3.);
    let lit = gradient_alpha(
        (0., inner.y),
        (0., inner.bottom()),
        &[(0., 0xffffff, 0.55), (0.1, 0xffffff, 0.3), (0.2, 0xffffff, 0.), (0.86, 0x000000, 0.), (1., 0x000000, 0.5)],
    );
    stroke(canvas, &lens(inner.inset(1.5), 6.5), &lit, 3.);
    show_through(canvas, &path, look.inside);
}

/// Makes what's drawn inside `path` `opacity` as opaque (1: as it is).
fn show_through(canvas: &mut Canvas, path: &Path, opacity: f32) {
    if opacity >= 1. {
        return;
    }
    let mask = canvas.mask(path);
    for (px, m) in canvas.pix.data_mut().as_chunks_mut::<4>().0.iter_mut().zip(mask.data()) {
        let k = 1. - *m as f32 / 255. * (1. - opacity);
        for c in px.iter_mut() {
            *c = (*c as f32 * k).round() as u8;
        }
    }
}

/// The text box, as printed: flat, finely grained parchment in `look`'s
/// panel colour with a thin dark line round it, the coloured band round
/// that and a dark line on its outer side.
pub fn panel(canvas: &mut Canvas, b: Box2, look: &Look, pin: Pin, _width: f32) {
    let band = b.inset(-BAND);
    canvas.fill(&ring(band.inset(-BAND_EDGE), band), &solid(rgba(0x000000, 0.7)));
    canvas.fill(&ring(band, b), &pin.paint(0.));
    let path = rounded(b, 0.);
    let grain = texture::grained(look.panel, 0.017, 0.12);
    canvas.fill(&path, &texture::card_paint(&grain, 1.));
    canvas.stroke(&rounded(b.inset(0.6), 0.), rgba(0x000000, 0.35), 1.2);
    show_through(canvas, &rounded(b.inset(1.2), 0.), look.inside);
}

/// A see-through text box over the art, as printed tokens and
/// planeswalkers have: the parchment at three quarters, with the band
/// and its lines round it.
pub fn glass_panel(canvas: &mut Canvas, b: Box2, look: &Look, pin: Pin) {
    let band = b.inset(-BAND);
    canvas.fill(&ring(band.inset(-BAND_EDGE), band), &solid(rgba(0x000000, 0.7)));
    canvas.fill(&ring(band, b), &pin.paint(0.));
    let grain = texture::grained(look.panel, 0.017, 0.12);
    canvas.fill(&rounded(b, 0.), &texture::card_paint(&grain, 0.78));
    canvas.stroke(&rounded(b.inset(0.6), 0.), rgba(0x000000, 0.35), 1.2);
}

/// A leveler's level band: see-through over the text box, so that on a
/// two-level card the last band is the parchment times `look.band`, as
/// printed bands measure against the first. (The parchment is flat, as
/// printed, so `_bands`, the leveler layout's, don't change it.)
pub fn level_band(canvas: &mut Canvas, b: Box2, look: &Look, _bands: [f32; 3]) {
    canvas.fill(&rounded(b, 0.), &solid(see_through(look.panel, look.band)));
}

/// What a leveler's level band does to the P/T boxes and badges on it:
/// see-through, turning the P/T face into the face times `look.band_pt`.
/// Drawn over each, clipped to it.
pub fn level_shade(canvas: &mut Canvas, b: Box2, look: &Look) {
    canvas.fill(&rounded(b, 0.), &solid(see_through(look.pt_face(), look.band_pt)));
}

/// A colour at a fixed opacity that, drawn over `under`, turns it into
/// `under` times `k`.
fn see_through(under: u32, k: [f32; 3]) -> Color {
    let alpha = 0.5;
    let channel = |shift: u32, k: f32| {
        let under = ((under >> shift) & 0xff) as f32;
        ((under - under * (1. - k) / alpha).round().clamp(0., 255.) as u32) << shift
    };
    rgba(channel(16, k[0]) | channel(8, k[1]) | channel(0, k[2]), alpha)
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
    canvas.fill(&path, &vertical(y0, y0 + h, &[(0., 0x3a3836), (1., 0x0d0c0c)]));
    canvas.stroke(&path, rgb(0xc8ccd0), 3.);
    Box2 { x: x0, y: y0, w, h: h * 0.8 }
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
    canvas.fill(&path, &vertical(y0, y0 + h, &[(0., 0x3a3836), (1., 0x0d0c0c)]));
    canvas.stroke(&path, rgb(0xc8ccd0), 2.);
    Box2 { x: x0, y: y0, w, h }
}

/// The printed legendary crown's outline, left half, on a 744-wide card
/// whose title plate is 43–701 across and 49–110 down: its scalloped
/// top (traced on Scryfall's scans of Niv-Mizzet, Parun; Squee, Dubious
/// Monarch; Bruna, the Fading Light), then down its lobed left side.
const CROWN_TOP: [(f32, f32); 30] = [
    (40., 32.),
    (44., 30.),
    (48., 33.),
    (56., 37.),
    (64., 40.),
    (74., 43.),
    (90., 45.),
    (118., 45.),
    (120., 41.),
    (124., 36.),
    (128., 32.),
    (132., 29.),
    (136., 26.),
    (140., 28.),
    (150., 33.),
    (160., 37.),
    (170., 40.),
    (180., 42.),
    (192., 44.),
    (202., 45.),
    (224., 45.),
    (236., 43.),
    (260., 39.),
    (280., 34.),
    (298., 28.),
    (302., 31.),
    (307., 35.),
    (316., 31.),
    (340., 24.),
    (360., 21.),
];
const CROWN_SIDE: [(f32, f32); 13] = [
    (33., 41.),
    (29., 47.),
    (26., 53.),
    (23., 62.),
    (23., 68.),
    (25., 74.),
    (29., 83.),
    (23., 89.),
    (21., 93.),
    (23., 101.),
    (27., 113.),
    (31., 119.),
    (35., 125.),
];

/// The arch a holo stamp's box `b` cuts into the text box: half an
/// ellipse standing on the text box's band (the box's bottom less 24),
/// as wide as the box, its top 2 px below the box's.
fn stamp_arch(b: Box2, grow: f32) -> Path {
    let (cx, base) = (b.x + b.w / 2., b.bottom() - 24.);
    let (rx, ry) = (b.w / 2. - 2. + grow, base - b.y - 2. + grow);
    let k = 0.552_284_8;
    let mut p = PathBuilder::new();
    p.move_to(cx - rx, base);
    p.cubic_to(cx - rx, base - ry * k, cx - rx * k, base - ry, cx, base - ry);
    p.cubic_to(cx + rx * k, base - ry, cx + rx, base - ry * k, cx + rx, base);
    p.close();
    p.finish().expect("an arch is a path")
}

/// The border showing in a holo stamp's arch (`b`, the layout's stamp
/// box), over the text box.
pub fn stamp_notch(canvas: &mut Canvas, layout: &Layout, b: Box2, border: Border) {
    let mut full = Canvas::new(layout.width, layout.height, canvas.s);
    self::border(&mut full, layout, border);
    let mask = canvas.mask(&stamp_arch(b, 0.));
    canvas.pix.draw_pixmap(
        0,
        0,
        full.pix.as_ref(),
        &Default::default(),
        resvg::tiny_skia::Transform::identity(),
        Some(&mask),
    );
}

/// A holo stamp, as printed: the coloured band round its arch (`b`, the
/// layout's stamp box) with a dark line outside it, and a silver oval,
/// our own foil pattern of overlapping scales, in the arch.
pub fn stamp(canvas: &mut Canvas, b: Box2, pin: Pin) {
    let arch = stamp_arch(b, 0.);
    canvas.fill(&stamp_arch(b, 4. + BAND_EDGE), &solid(rgba(0x000000, 0.7)));
    canvas.fill(&stamp_arch(b, 4.), &pin.paint(0.));
    canvas.fill(&arch, &solid(rgb(0x0c0b0b)));
    let (cx, cy) = (b.x + b.w / 2., b.bottom() - 20.);
    let (rx, ry) = (b.w * 0.31, 15.);
    let oval = crate::canvas::ellipse(cx, cy, rx, ry);
    canvas.fill(
        &oval,
        &gradient(
            (cx - rx, cy - ry),
            (cx + rx, cy + ry),
            &[(0., 0xd8dade), (0.35, 0x8d9096), (0.6, 0xe7e9ec), (1., 0x6f7277)],
        ),
    );
    let mask = canvas.mask(&oval);
    let mut scales = Canvas::new(canvas.pix.width(), canvas.pix.height(), 1.);
    scales.s = canvas.s;
    for row in 0..3 {
        for col in 0..6 {
            let x = cx - rx + col as f32 * 12. + if row % 2 == 1 { 6. } else { 0. };
            let y = cy - ry + 6. + row as f32 * 10.;
            let mut p = PathBuilder::new();
            p.move_to(x - 7., y + 6.);
            p.quad_to(x, y - 7., x + 7., y + 6.);
            if let Some(path) = p.finish() {
                scales.stroke(&path, rgba(0xffffff, 0.55), 1.2);
                let mut q = PathBuilder::new();
                q.move_to(x - 7., y + 7.2);
                q.quad_to(x, y - 5.8, x + 7., y + 7.2);
                if let Some(shade) = q.finish() {
                    scales.stroke(&shade, rgba(0x2a2c30, 0.35), 1.);
                }
            }
        }
    }
    canvas.pix.draw_pixmap(
        0,
        0,
        scales.pix.as_ref(),
        &Default::default(),
        resvg::tiny_skia::Transform::identity(),
        Some(&mask),
    );
    canvas.stroke(&oval, rgba(0x000000, 0.8), 1.4);
}

/// The notch the text box's band makes beside the back face's P/T on a
/// double-faced card's front, as printed: a point jutting right out of
/// the band, the parchment inside it. `b` is its box; the text box's
/// right edge is 5 px into it.
pub fn back_pt_notch(canvas: &mut Canvas, b: Box2, look: &Look, pin: Pin) {
    let edge = b.x + 5.;
    let chevron = |grow: f32| {
        let mut p = PathBuilder::new();
        p.move_to(edge - 6., b.y - grow);
        p.line_to(edge + BAND + grow * 0.5, b.y - grow);
        p.line_to(b.right() - 2. + grow, b.center_y());
        p.line_to(edge + BAND + grow * 0.5, b.bottom() + grow);
        p.line_to(edge - 6., b.bottom() + grow);
        p.close();
        p.finish().expect("the notch is a path")
    };
    canvas.fill(&chevron(BAND + BAND_EDGE), &solid(rgba(0x000000, 0.7)));
    canvas.fill(&chevron(BAND), &pin.paint(0.));
    let grain = texture::grained(look.panel, 0.017, 0.12);
    canvas.fill(&chevron(0.), &texture::card_paint(&grain, 1.));
}

/// The crown's outline for a title plate at `plate`.
fn crown_outline(plate: Box2) -> Path {
    // The traced crown's plate is 43–701; the shape is placed on ours.
    let (left, right, top) = (plate.x - 43., plate.right() + 43., plate.y - 49.);
    let mid = (plate.x + plate.right()) / 2.;
    let at = |(x, y): (f32, f32), mirror: bool| {
        let x = left + x;
        if mirror { (2. * mid - x, y + top) } else { (x, y + top) }
    };
    let mut p = PathBuilder::new();
    let (x, y) = at(CROWN_SIDE[CROWN_SIDE.len() - 1], false);
    p.move_to(x, y);
    let points = CROWN_SIDE
        .iter()
        .rev()
        .map(|&pt| at(pt, false))
        .chain(CROWN_TOP.iter().map(|&pt| at(pt, false)))
        .chain(CROWN_TOP.iter().rev().map(|&pt| at(pt, true)))
        .chain(CROWN_SIDE.iter().map(|&pt| at(pt, true)));
    for (x, y) in points {
        p.line_to(x, y);
    }
    // Under the plate (and its band): closed along its middle.
    p.line_to(right - 50., plate.y + 40.);
    p.line_to(left + 50., plate.y + 40.);
    p.close();
    p.finish().expect("the crown is a path")
}

/// The border's colour above the crown's outline, down to the title
/// plate's band: where the crown dips, the border shows.
pub fn crown_border(canvas: &mut Canvas, layout: &Layout, border: Border) {
    self::border(canvas, layout, border);
    let clear = Paint { blend_mode: resvg::tiny_skia::BlendMode::Clear, ..Paint::default() };
    let plate = layout.title.plate;
    canvas.fill(&crown_outline(plate), &clear);
    let below = Box2 { x: 0., y: plate.y - 4., w: layout.width as f32, h: layout.height as f32 };
    canvas.fill(&rounded(below, 0.), &clear);
}

/// The legendary crown, as printed: the frame's stone in a scalloped band
/// over the title plate, reaching up into the border and down its sides,
/// with a dark outline. Drawn for a plate at `layout.title.plate`.
pub fn crown(canvas: &mut Canvas, layout: &Layout, look: &Look, _pin: Pin) {
    let path = crown_outline(layout.title.plate);
    let stone = texture::stone(look);
    canvas.fill(&path, &texture::card_paint(&stone, 1.));
    canvas.stroke(&path, rgba(0x000000, 0.85), 1.6);
}
