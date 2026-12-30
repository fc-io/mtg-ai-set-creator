//! Position the visible ink, not the SVG view box. The reference is
//! always the original at 100%, never the last preview or applied design.
use super::{draw, symbol_path};
use crate::{
    Layout, Template,
    canvas::Canvas,
    layout::{Box2, SetSymbol},
};
use card::{
    Card, SetMeta,
    set_symbol::appearance::{self, Offset},
};
use resvg::tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};
use std::path::Path;

#[cfg(test)]
mod tests;

/// Nudges that still fit on this plate, in the same units as set.toml.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    pub min: Offset,
    pub max: Offset,
}

impl Limits {
    pub fn constrain(&self, [x, y]: Offset) -> Offset {
        [x.clamp(self.min[0], self.max[0]), y.clamp(self.min[1], self.max[1])]
    }
}

/// A small, transparent drawing made with the actual rarity paints,
/// cutouts and outlines. Looking at alpha also handles clips, hidden
/// layers and raster images in an SVG, unlike a path bounding box.
struct Stamp {
    pixels: Pixmap,
    ink: Box2,
    origin: [f32; 2],
    scale: f32,
}

impl Stamp {
    fn new(template: &Template, spec: &SetSymbol, card: &Card, set: &SetMeta, root: &Path, scale: f32) -> Option<Self> {
        let largest = appearance::MAX as f32 / 100.;
        let w = (spec.max_width * largest).ceil() + 16.;
        let h = (spec.height * largest / 2.).ceil() * 2. + 16.;
        if !(16.0..=1024.).contains(&w) || !(16.0..=1024.).contains(&h) {
            return None;
        }
        let mut stamp = Canvas::new(w as u32, h as u32, scale);
        let local = SetSymbol { right: w - 8., center_y: h / 2., ..spec.clone() };
        let origin = [spec.right - local.right, spec.center_y - local.center_y];
        draw(&mut stamp, template, &local, card, set, root);
        let pixels = stamp.pix;
        let ink = Self::visible(&pixels, scale)?;
        Some(Self { pixels, ink, origin, scale })
    }

    fn visible(pixels: &Pixmap, scale: f32) -> Option<Box2> {
        let (mut l, mut t, mut r, mut b) = (pixels.width(), pixels.height(), 0, 0);
        for (i, pixel) in pixels.pixels().iter().enumerate() {
            if pixel.alpha() < 8 {
                continue;
            }
            let (x, y) = (i as u32 % pixels.width(), i as u32 / pixels.width());
            l = l.min(x);
            t = t.min(y);
            r = r.max(x + 1);
            b = b.max(y + 1);
        }
        if r <= l || b <= t {
            return None;
        }
        Some(Box2 { x: l as f32 / scale, y: t as f32 / scale, w: (r - l) as f32 / scale, h: (b - t) as f32 / scale })
    }

    fn center(&self) -> [f32; 2] {
        [self.origin[0] + self.ink.x + self.ink.w * 0.5, self.origin[1] + self.ink.center_y()]
    }

    fn place(&self, canvas: &mut Canvas, center: [f32; 2], shrink: f32) {
        let x = (center[0] - (self.ink.x + self.ink.w / 2.) * shrink) * canvas.s;
        let y = (center[1] - self.ink.center_y() * shrink) * canvas.s;
        let k = canvas.s * shrink / self.scale;
        let paint = PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() };
        canvas.pix.draw_pixmap(
            0,
            0,
            self.pixels.as_ref(),
            &paint,
            Transform::from_scale(k, k).post_translate(x, y),
            None,
        );
    }

    fn overlay(&self, canvas: &mut Canvas) {
        let x = (self.origin[0] * canvas.s).round() as i32;
        let y = (self.origin[1] * canvas.s).round() as i32;
        let w = self.pixels.width() as i32;
        for (i, pixel) in self.pixels.pixels().iter().enumerate() {
            let a = pixel.alpha();
            if a == 0 {
                continue;
            }
            canvas.blend(x + i as i32 % w, y + i as i32 / w, 0, 120, 255, a / 2);
        }
    }
}

/// Center the swatches by their visible shape too, keeping the original
/// scale and transparent padding. Only the type line shows nudges.
pub(super) fn swatch(pixels: &Pixmap) -> Option<image::RgbaImage> {
    let b = Stamp::visible(pixels, 1.)?;
    let dx = ((pixels.width() as f32 - b.w) * 0.5 - b.x).round() as i32;
    let dy = (pixels.height() as f32 * 0.5 - b.center_y()).round() as i32;
    let mut centered = Pixmap::new(pixels.width(), pixels.height())?;
    crate::over::draw(&mut centered, pixels, dx, dy, 1.);
    Some(crate::art::to_image(&centered))
}

struct Placement {
    center: [f32; 2],
    shrink: f32,
    limits: Limits,
}

fn placement(layout: &Layout, original: &Stamp, selected: &Stamp, set: &SetMeta) -> Placement {
    let spec = &layout.set_symbol;
    let plate = layout.type_line.plate;
    let unit = (spec.height / 43.).max(0.01);
    let anchor = original.center();
    let inset = (4. * unit).max(2.);
    let low = [(spec.right - spec.max_width - 4. * unit).max(plate.x + inset), plate.y + inset];
    let high = [(spec.right + 5. * unit).min(plate.right() - inset), plate.bottom() - inset];
    let extent = [selected.ink.w / 2., selected.ink.h / 2.];
    // Reserve room on *both* sides of the original center. A very wide
    // replacement scales down instead of sliding left or crossing the rim.
    let mut shrink = 1.0_f32;
    let size = (appearance::percent(set) as f32 / 100.).min(1.);
    for axis in 0..2 {
        let room = (anchor[axis] - low[axis]).min(high[axis] - anchor[axis]);
        shrink = shrink.min((room.max(0.) * size) / extent[axis]);
    }
    let mut limits = Limits { min: [0; 2], max: [0; 2] };
    for axis in 0..2 {
        let margin = extent[axis] * shrink;
        let range = appearance::LIMIT[axis];
        limits.min[axis] = (((low[axis] + margin - anchor[axis]) / unit).ceil() as i64).clamp(-range, 0);
        limits.max[axis] = (((high[axis] - margin - anchor[axis]) / unit).floor() as i64).clamp(0, range);
    }
    let [x, y] = limits.constrain(appearance::offset(set));
    Placement { center: [anchor[0] + x as f32 * unit, anchor[1] + y as f32 * unit], shrink, limits }
}

/// The leftmost occupied edge is what the type-line fitter needs. Return
/// the actual safe movement range to the preview's arrow controls too.
pub(crate) fn on_plate(
    canvas: &mut Canvas,
    template: &Template,
    layout: &Layout,
    card: &Card,
    set: &SetMeta,
    root: &Path,
    preview: Option<bool>,
) -> (f32, Option<Limits>) {
    let spec = &layout.set_symbol;
    let own = card.set_symbol.as_deref().is_some_and(|s| s.trim().to_ascii_lowercase().ends_with(".svg"));
    let plain =
        symbol_path(card, set).is_none() && appearance::percent(set) == 100 && appearance::offset(set) == [0, 0];
    if own || (plain && preview.is_none()) {
        return (draw(canvas, template, spec, card, set, root), None);
    }
    let scale = canvas.s.max(2.);
    let original = Stamp::new(template, spec, card, &SetMeta::default(), root, scale);
    let Some(original) = original else { return (draw(canvas, template, spec, card, set, root), None) };
    let chosen = (!plain).then(|| Stamp::new(template, spec, card, set, root, scale)).flatten();
    let stamp = chosen.as_ref().unwrap_or(&original);
    let p = placement(layout, &original, stamp, set);
    let left = if plain {
        draw(canvas, template, spec, card, set, root)
    } else if p.shrink > 0. {
        stamp.place(canvas, p.center, p.shrink);
        p.center[0] - stamp.ink.w * p.shrink / 2.
    } else {
        spec.right
    };
    if preview == Some(true) {
        original.overlay(canvas);
    }
    (left, Some(p.limits))
}
