//! The pixmap a card is drawn on, addressed in canonical pixels: every
//! shape is built at 744 × 1039 and scaled by `s` when filled.

use resvg::tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Mask, Paint, Path, PathBuilder, Pixmap, Point,
    PremultipliedColorU8, Rect, Shader, SpreadMode, Stroke, Transform,
};

use crate::layout::Box2;

pub(crate) struct Canvas {
    pub pix: Pixmap,
    /// Physical pixels per canonical pixel.
    pub s: f32,
}

/// `0xrrggbb` as a colour.
pub(crate) fn rgb(hex: u32) -> Color {
    Color::from_rgba8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255)
}

pub(crate) fn rgba(hex: u32, alpha: f32) -> Color {
    let mut color = rgb(hex);
    color.set_alpha(alpha);
    color
}

/// `a` and `b` mixed: `t` = 0 is `a`, 1 is `b`.
pub(crate) fn mix(a: u32, b: u32, t: f32) -> u32 {
    let channel = |shift: u32| {
        let (x, y) = (((a >> shift) & 0xff) as f32, ((b >> shift) & 0xff) as f32);
        ((x + (y - x) * t).round() as u32) << shift
    };
    channel(16) | channel(8) | channel(0)
}

pub(crate) fn solid(color: Color) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    paint
}

/// A vertical gradient over `from..to` (canonical y) through `stops`.
pub(crate) fn vertical(from: f32, to: f32, stops: &[(f32, u32)]) -> Paint<'static> {
    gradient((0., from), (0., to), stops)
}

pub(crate) fn gradient(from: (f32, f32), to: (f32, f32), stops: &[(f32, u32)]) -> Paint<'static> {
    let stops: Vec<_> = stops.iter().map(|&(at, color)| (at, color, 1.)).collect();
    gradient_alpha(from, to, &stops)
}

/// A gradient through stops of colour and alpha.
pub(crate) fn gradient_alpha(
    from: (f32, f32),
    to: (f32, f32),
    stops: &[(f32, u32, f32)],
) -> Paint<'static> {
    let stops = stops
        .iter()
        .map(|&(at, color, alpha)| GradientStop::new(at, rgba(color, alpha)))
        .collect();
    let shader = LinearGradient::new(
        Point::from_xy(from.0, from.1),
        Point::from_xy(to.0, to.1),
        stops,
        SpreadMode::Pad,
        Transform::identity(),
    )
    .unwrap_or(Shader::SolidColor(Color::BLACK));
    Paint {
        shader,
        anti_alias: true,
        ..Paint::default()
    }
}

/// A rectangle with corners of radius `r` (clamped to fit).
pub(crate) fn rounded(b: Box2, r: f32) -> Path {
    let r = r.min(b.w / 2.).min(b.h / 2.).max(0.);
    let (x0, y0, x1, y1) = (b.x, b.y, b.right(), b.bottom());
    // The circle's control point distance for a quarter arc.
    let k = r * 0.552_284_8;
    let mut p = PathBuilder::new();
    p.move_to(x0 + r, y0);
    p.line_to(x1 - r, y0);
    p.cubic_to(x1 - r + k, y0, x1, y0 + r - k, x1, y0 + r);
    p.line_to(x1, y1 - r);
    p.cubic_to(x1, y1 - r + k, x1 - r + k, y1, x1 - r, y1);
    p.line_to(x0 + r, y1);
    p.cubic_to(x0 + r - k, y1, x0, y1 - r + k, x0, y1 - r);
    p.line_to(x0, y0 + r);
    p.cubic_to(x0, y0 + r - k, x0 + r - k, y0, x0 + r, y0);
    p.close();
    p.finish().expect("a rounded rectangle is a path")
}

#[allow(dead_code)]
pub(crate) fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Path {
    PathBuilder::from_oval(Rect::from_xywh(cx - rx, cy - ry, 2. * rx, 2. * ry).unwrap())
        .expect("an ellipse is a path")
}

impl Canvas {
    pub fn new(width: u32, height: u32, s: f32) -> Canvas {
        let pix = Pixmap::new((width as f32 * s) as u32, (height as f32 * s) as u32)
            .expect("the card has a size");
        Canvas { pix, s }
    }

    pub fn ts(&self) -> Transform {
        Transform::from_scale(self.s, self.s)
    }

    pub fn fill(&mut self, path: &Path, paint: &Paint) {
        let ts = self.ts();
        self.pix.fill_path(path, paint, FillRule::Winding, ts, None);
    }

    pub fn stroke(&mut self, path: &Path, color: Color, width: f32) {
        let stroke = Stroke {
            width,
            ..Stroke::default()
        };
        let ts = self.ts();
        self.pix.stroke_path(path, &solid(color), &stroke, ts, None);
    }

    /// A mask that is `path`, for clipping later drawing to it.
    pub fn mask(&self, path: &Path) -> Mask {
        let mut mask = Mask::new(self.pix.width(), self.pix.height()).expect("the card has a size");
        mask.fill_path(path, FillRule::Winding, true, self.ts());
        mask
    }

    /// Draws `other` (physical pixels) with its top left at physical
    /// (`x`, `y`).
    pub fn blit(&mut self, other: &Pixmap, x: i32, y: i32, mask: Option<&Mask>) {
        self.pix.draw_pixmap(
            x,
            y,
            other.as_ref(),
            &Default::default(),
            Transform::identity(),
            mask,
        );
    }

    /// Blends one physical pixel of `color` (straight alpha) over the canvas,
    /// as glyph masks are drawn.
    pub fn blend(&mut self, x: i32, y: i32, r: u8, g: u8, b: u8, a: u8) {
        if a == 0 || x < 0 || y < 0 || x >= self.pix.width() as i32 || y >= self.pix.height() as i32
        {
            return;
        }
        let index = y as usize * self.pix.width() as usize + x as usize;
        let pixels = self.pix.pixels_mut();
        let dst = pixels[index];
        let (sa, inv) = (a as u32, 255 - a as u32);
        let over = |src: u8, dst: u8| ((src as u32 * sa + dst as u32 * inv + 127) / 255) as u8;
        let alpha = (sa + (dst.alpha() as u32 * inv + 127) / 255).min(255) as u8;
        let r = over(r, dst.red()).min(alpha);
        let g = over(g, dst.green()).min(alpha);
        let b = over(b, dst.blue()).min(alpha);
        pixels[index] = PremultipliedColorU8::from_rgba(r, g, b, alpha)
            .unwrap_or(PremultipliedColorU8::TRANSPARENT);
    }
}
