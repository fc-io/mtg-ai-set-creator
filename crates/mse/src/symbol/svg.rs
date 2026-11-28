//! An MSE symbol as an SVG, drawn the way MagicSetEditor2 draws it
//! (`render/symbol/viewer.cpp`): the parts from the last (bottom) to the
//! first, each shape combined into a border region and an interior region
//! by its combine mode; an `overlap` shape first puts what is under it on
//! the picture (its border over what was there, its interior over that).
//! MSE colours the interior with the rarity's fill and the border with the
//! rarity's border colour; the app draws an SVG symbol's shape in the
//! rarity's fill with an outline round it (`card_render::set_symbol`), so
//! the SVG has the interior as its shape (black) and, as
//! `class="outline"`, the border MSE draws inside the symbol: the lines
//! between overlapping shapes and `border` shapes. The outer border is
//! the app's own outline. The regions are built from the shapes with
//! masks, which resvg draws.

use std::fmt::Write as _;

use super::{Combine, ControlPoint, Part, Symbol, SymmetryKind, Vec2};

/// The SVG's units per symbol unit.
const UNIT: f64 = 100.;
/// MSE's default border radius (`SymbolField`'s `border_radius`): the pen's
/// width, in symbol units.
const BORDER: f64 = 0.05;

/// MSE's `Matrix2D`: two vectors, multiplied as MSE does.
#[derive(Clone, Copy, Debug)]
struct Mat {
    mx: Vec2,
    my: Vec2,
}

impl Mat {
    const IDENTITY: Mat = Mat { mx: Vec2 { x: 1., y: 0. }, my: Vec2 { x: 0., y: 1. } };

    fn new(a: f64, b: f64, c: f64, d: f64) -> Mat {
        Mat { mx: Vec2::new(a, b), my: Vec2::new(c, d) }
    }

    /// `v * m`.
    fn apply(self, v: Vec2) -> Vec2 {
        Vec2::new(v.x * self.mx.x + v.y * self.mx.y, v.x * self.my.x + v.y * self.my.y)
    }

    /// `self * m`.
    fn then(self, m: Mat) -> Mat {
        Mat { mx: m.apply(self.mx), my: m.apply(self.my) }
    }
}

/// A shape to draw, placed: its path's data and how it combines.
struct Placed {
    d: String,
    combine: Combine,
    /// An `overlap` shape may put what's under it on the picture (only a
    /// symmetry's first copy may).
    may_flush: bool,
    points: Vec<Vec2>,
}

/// The shapes in the order MSE draws them, bottom first.
fn placed(symbol: &Symbol) -> Vec<Placed> {
    fn walk(parts: &[Part], m: Mat, origin: Vec2, allow: bool, out: &mut Vec<Placed>) {
        for part in parts.iter().rev() {
            match part {
                Part::Shape { combine, points, .. } => {
                    if points.len() < 2 {
                        continue;
                    }
                    let at = |p: Vec2| origin.add(m.apply(p));
                    let (d, outline) = path(points, &at);
                    out.push(Placed { d, combine: *combine, may_flush: allow, points: outline });
                }
                Part::Symmetry { kind, copies, center, handle, parts } => {
                    let b = 2. * handle.y.atan2(handle.x);
                    let copies = if *kind == SymmetryKind::Reflection { copies / 2 * 2 } else { *copies }.max(1);
                    for part in parts.iter().rev() {
                        for i in (0..copies).rev() {
                            let a = i as f64 * 2. * std::f64::consts::PI / copies as f64;
                            let rot = if *kind == SymmetryKind::Rotation || i % 2 == 0 {
                                Mat::new(a.cos(), -a.sin(), a.sin(), a.cos())
                            } else {
                                Mat::new((a + b).cos(), (a + b).sin(), (a + b).sin(), -(a + b).cos())
                            };
                            let m2 = rot.then(m);
                            let o2 = origin.add(m.apply(center.sub(rot.apply(*center))));
                            walk(std::slice::from_ref(part), m2, o2, allow && i == copies - 1, out);
                        }
                    }
                }
                Part::Group { parts } => walk(parts, m, origin, allow, out),
            }
        }
    }
    let mut out = Vec::new();
    walk(&symbol.parts, Mat::IDENTITY, Vec2::default(), true, &mut out);
    out
}

/// A closed shape as SVG path data (in SVG units), and points along it
/// for its bounds.
fn path(points: &[ControlPoint], at: &impl Fn(Vec2) -> Vec2) -> (String, Vec<Vec2>) {
    let n = |v: Vec2| {
        let v = at(v);
        format!("{:.3} {:.3}", v.x * UNIT, v.y * UNIT)
    };
    let mut d = format!("M{}", n(points[0].pos));
    let mut outline = vec![at(points[0].pos)];
    for ix in 0..points.len() {
        let (p, q) = (points[ix], points[(ix + 1) % points.len()]);
        if p.curve_after {
            let (c1, c2) = (p.pos.add(p.after), q.pos.add(q.before));
            let _ = write!(d, "C{} {} {}", n(c1), n(c2), n(q.pos));
            for k in 1..=8 {
                let t = k as f64 / 8.;
                let u = 1. - t;
                let point = p
                    .pos
                    .scale(u * u * u)
                    .add(c1.scale(3. * u * u * t))
                    .add(c2.scale(3. * u * t * t))
                    .add(q.pos.scale(t * t * t));
                outline.push(at(point));
            }
        } else if ix + 1 < points.len() {
            let _ = write!(d, "L{}", n(q.pos));
            outline.push(at(q.pos));
        }
    }
    d.push('Z');
    (d, outline)
}

/// Regions of the plane as SVG: each a `<g id>` in `<defs>` that paints
/// it in the colour it's used with (`currentColor`), combined with masks.
struct Regions {
    defs: String,
    next: usize,
    /// The masks' box, in SVG units.
    area: (f64, f64, f64, f64),
}

type Region = Option<usize>;

impl Regions {
    fn add(&mut self, body: &str) -> usize {
        self.next += 1;
        let _ = writeln!(self.defs, "<g id=\"r{}\">{body}</g>", self.next);
        self.next
    }

    fn mask(&mut self, body: &str) -> usize {
        self.next += 1;
        let (x, y, w, h) = self.area;
        let _ = writeln!(
            self.defs,
            "<mask id=\"m{}\" maskUnits=\"userSpaceOnUse\" x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"{h:.1}\">{body}</mask>",
            self.next
        );
        self.next
    }

    fn union(&mut self, a: Region, b: Region) -> Region {
        match (a, b) {
            (None, x) | (x, None) => x,
            (Some(a), Some(b)) => Some(self.add(&format!("<use href=\"#r{a}\"/><use href=\"#r{b}\"/>"))),
        }
    }

    fn minus(&mut self, a: Region, b: Region) -> Region {
        let (Some(a), Some(b)) = (a, b) else { return a };
        let (x, y, w, h) = self.area;
        let mask = self.mask(&format!(
            "<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"{h:.1}\" fill=\"white\"/><use href=\"#r{b}\" color=\"black\"/>"
        ));
        Some(self.add(&format!("<g mask=\"url(#m{mask})\"><use href=\"#r{a}\"/></g>")))
    }

    fn intersect(&mut self, a: Region, b: Region) -> Region {
        let (Some(a), Some(b)) = (a, b) else { return None };
        let mask = self.mask(&format!("<use href=\"#r{b}\" color=\"white\"/>"));
        Some(self.add(&format!("<g mask=\"url(#m{mask})\"><use href=\"#r{a}\"/></g>")))
    }

    fn xor(&mut self, a: Region, b: Region) -> Region {
        let left = self.minus(a, b);
        let right = self.minus(b, a);
        self.union(left, right)
    }
}

/// One shape's regions, made when first asked for: its interior, the
/// interior with the border pen round its edge, and the pen alone.
struct ShapeRegions<'a> {
    d: &'a str,
    pen: f64,
    fill: Region,
    padded: Region,
    band: Region,
}

impl ShapeRegions<'_> {
    fn fill(&mut self, regions: &mut Regions) -> Region {
        if self.fill.is_none() {
            self.fill =
                Some(regions.add(&format!("<path d=\"{}\" fill=\"currentColor\" fill-rule=\"evenodd\"/>", self.d)));
        }
        self.fill
    }

    fn padded(&mut self, regions: &mut Regions) -> Region {
        if self.pen <= 0. {
            return self.fill(regions);
        }
        if self.padded.is_none() {
            self.padded = Some(regions.add(&format!(
                "<path d=\"{}\" fill=\"currentColor\" fill-rule=\"evenodd\" stroke=\"currentColor\" stroke-width=\"{:.2}\" stroke-linejoin=\"round\"/>",
                self.d, self.pen
            )));
        }
        self.padded
    }

    fn band(&mut self, regions: &mut Regions) -> Region {
        if self.pen <= 0. {
            return None;
        }
        if self.band.is_none() {
            self.band = Some(regions.add(&format!(
                "<path d=\"{}\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"{:.2}\" stroke-linejoin=\"round\"/>",
                self.d, self.pen
            )));
        }
        self.band
    }
}

/// The picture MSE draws, with the border pen `pen` wide (SVG units): its
/// interior, and everything it covers (interior and border).
fn draw(shapes: &[Placed], pen: f64, regions: &mut Regions) -> (Region, Region) {
    let (mut fill, mut covered): (Region, Region) = (None, None);
    let (mut border, mut interior): (Region, Region) = (None, None);
    let mut filled = false;
    let flush =
        |fill: &mut Region, covered: &mut Region, border: &mut Region, interior: &mut Region, regions: &mut Regions| {
            let under = regions.minus(*fill, *border);
            *fill = regions.union(under, *interior);
            let layer = regions.union(*border, *interior);
            *covered = regions.union(*covered, layer);
            *border = None;
            *interior = None;
        };
    for shape in shapes {
        if shape.combine == Combine::Overlap && filled && shape.may_flush {
            flush(&mut fill, &mut covered, &mut border, &mut interior, regions);
        }
        let mut s = ShapeRegions { d: &shape.d, pen, fill: None, padded: None, band: None };
        match shape.combine {
            Combine::Overlap | Combine::Merge => {
                let padded = s.padded(regions);
                border = regions.union(border, padded);
                let inside = s.fill(regions);
                interior = regions.union(interior, inside);
            }
            Combine::Subtract => {
                // The border keeps the pen's band round the hole.
                let (inside, band) = (s.fill(regions), s.band(regions));
                let hole = regions.minus(inside, band);
                border = regions.minus(border, hole);
                interior = regions.minus(interior, inside);
            }
            Combine::Intersection => {
                let padded = s.padded(regions);
                border = regions.intersect(border, padded);
                let inside = s.fill(regions);
                interior = regions.intersect(interior, inside);
            }
            Combine::Difference => {
                let (inside, padded) = (s.fill(regions), s.padded(regions));
                let kept = regions.minus(border, inside);
                let ring = regions.minus(padded, inside);
                border = regions.union(kept, ring);
                interior = regions.xor(interior, inside);
            }
            Combine::Border => {
                let inside = s.fill(regions);
                border = regions.union(border, inside);
            }
        }
        filled = true;
    }
    flush(&mut fill, &mut covered, &mut border, &mut interior, regions);
    (fill, covered)
}

/// The SVG of `symbol`, or `None` for a symbol with nothing to draw. The
/// file holds the symbol's MSE text in a `<metadata>` element, so an
/// export can write it back unchanged while the SVG is as made here
/// ([`original`]).
pub fn to_svg(symbol: &Symbol, source: Option<&str>) -> Option<String> {
    let shapes = placed(symbol);
    let (mut min, mut max) = (Vec2::new(f64::MAX, f64::MAX), Vec2::new(f64::MIN, f64::MIN));
    for shape in shapes.iter().filter(|shape| !matches!(shape.combine, Combine::Subtract | Combine::Intersection)) {
        for p in &shape.points {
            min = Vec2::new(min.x.min(p.x), min.y.min(p.y));
            max = Vec2::new(max.x.max(p.x), max.y.max(p.y));
        }
    }
    if min.x > max.x {
        return None;
    }
    let pen = BORDER * UNIT;
    let pad = pen / 2. + 0.5;
    let (x, y) = (min.x * UNIT - pad, min.y * UNIT - pad);
    let (w, h) = ((max.x - min.x) * UNIT + 2. * pad, (max.y - min.y) * UNIT + 2. * pad);
    let mut regions = Regions { defs: String::new(), next: 0, area: (x - pad, y - pad, w + 2. * pad, h + 2. * pad) };
    let (fill, _) = draw(&shapes, pen, &mut regions);
    let (_, covered) = draw(&shapes, 0., &mut regions);
    // MSE's border inside the symbol: what it covers that isn't interior.
    let outline = regions.minus(covered, fill);
    let fill = fill?;
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{x:.2} {y:.2} {w:.2} {h:.2}\" width=\"{w:.2}\" height=\"{h:.2}\">\n"
    );
    if let Some(source) = source {
        let _ = writeln!(
            svg,
            "<metadata id=\"mse-symbol\"><![CDATA[{}]]></metadata>",
            source.replace("]]>", "]]]]><![CDATA[>")
        );
    }
    let _ = write!(svg, "<defs>\n{}</defs>\n", regions.defs);
    if let Some(outline) = outline {
        let _ = writeln!(svg, "<use class=\"outline\" href=\"#r{outline}\" color=\"#404040\"/>");
    }
    let _ = writeln!(svg, "<use href=\"#r{fill}\" color=\"#000000\"/>");
    svg.push_str("</svg>\n");
    Some(svg)
}

/// The MSE symbol text an SVG made by [`to_svg`] holds, if it still is
/// exactly what [`to_svg`] makes of it (so it wasn't edited since).
pub fn original(svg: &str) -> Option<String> {
    let start = svg.find("<metadata id=\"mse-symbol\"><![CDATA[")? + "<metadata id=\"mse-symbol\"><![CDATA[".len();
    let end = start + svg[start..].find("]]></metadata>")?;
    let source = svg[start..end].replace("]]]]><![CDATA[>", "]]>");
    let symbol = super::parse(&source).ok()?;
    (to_svg(&symbol, Some(&source)).as_deref() == Some(svg)).then_some(source)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::symbol::parse;

    /// A shape of straight lines through `points`.
    fn shape(combine: &str, points: &[(f64, f64)]) -> String {
        let mut text = format!("part:\n\ttype: shape\n\tname: s\n\tcombine: {combine}\n");
        for (x, y) in points {
            text.push_str(&format!("\tpoint:\n\t\tposition: ({x},{y})\n\t\tlock: free\n\t\tline_after: line\n"));
        }
        text
    }

    fn square(combine: &str, x0: f64, y0: f64, x1: f64, y1: f64) -> String {
        shape(combine, &[(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
    }

    /// The SVG drawn 100 px a symbol unit over its view box; alpha at a
    /// symbol point.
    fn alpha_at(svg: &str, points: &[(f64, f64)]) -> Vec<u8> {
        let tree = resvg::usvg::Tree::from_str(svg, &Default::default()).unwrap();
        let view = svg.split("viewBox=\"").nth(1).unwrap();
        let nums: Vec<f64> = view.split('"').next().unwrap().split(' ').map(|n| n.parse().unwrap()).collect();
        let size = tree.size();
        let mut pix = resvg::tiny_skia::Pixmap::new(size.width().ceil() as u32, size.height().ceil() as u32).unwrap();
        resvg::render(&tree, resvg::tiny_skia::Transform::default(), &mut pix.as_mut());
        points
            .iter()
            .map(|(x, y)| {
                let (px, py) = (x * UNIT - nums[0], y * UNIT - nums[1]);
                let outside = px < 0. || py < 0. || px >= pix.width() as f64 || py >= pix.height() as f64;
                if outside { 0 } else { pix.pixel(px as u32, py as u32).map_or(0, |p| p.alpha()) }
            })
            .collect()
    }

    #[test]
    fn merges_shapes() {
        let text = format!(
            "mse_version: 0.3.5\n{}{}",
            square("merge", 0.1, 0.1, 0.5, 0.5),
            square("merge", 0.4, 0.4, 0.9, 0.9)
        );
        let svg = to_svg(&parse(&text).unwrap(), None).unwrap();
        assert_eq!(alpha_at(&svg, &[(0.2, 0.2), (0.8, 0.8), (0.45, 0.45), (0.8, 0.2)]), [255, 255, 255, 0]);
        // Merged: no line between them.
        assert!(!svg.contains("class=\"outline\"") || alpha_at(&svg, &[(0.47, 0.47)])[0] == 255);
    }

    #[test]
    fn subtracts_a_hole() {
        // The first part is on top: the hole is cut from the square under it.
        let text = format!(
            "mse_version: 0.3.5\n{}{}",
            square("subtract", 0.4, 0.4, 0.6, 0.6),
            square("merge", 0.1, 0.1, 0.9, 0.9)
        );
        let svg = to_svg(&parse(&text).unwrap(), None).unwrap();
        assert_eq!(alpha_at(&svg, &[(0.5, 0.5), (0.2, 0.2), (0.8, 0.5)]), [0, 255, 255]);
    }

    #[test]
    fn intersects_and_differs() {
        let both = |mode: &str| {
            let text = format!(
                "mse_version: 0.3.5\n{}{}",
                square(mode, 0.4, 0.1, 0.9, 0.9),
                square("merge", 0.1, 0.1, 0.6, 0.9)
            );
            let svg = to_svg(&parse(&text).unwrap(), None).unwrap();
            // Left only, both, right only.
            alpha_at(&svg, &[(0.2, 0.5), (0.5, 0.5), (0.8, 0.5)])
        };
        assert_eq!(both("intersection"), [0, 255, 0]);
        assert_eq!(both("difference"), [255, 0, 255]);
    }

    #[test]
    fn an_overlapping_shape_has_a_line_round_it() {
        // A small square on top of a big one, overlapping: MSE draws its
        // border over the big one; the SVG has it as the outline.
        let text = format!(
            "mse_version: 0.3.5\n{}{}",
            square("overlap", 0.3, 0.3, 0.7, 0.7),
            square("merge", 0.1, 0.1, 0.9, 0.9)
        );
        let svg = to_svg(&parse(&text).unwrap(), None).unwrap();
        assert!(svg.contains("class=\"outline\""));
        // Inside the small one and the big one: fill; on the small one's edge: the line (still opaque).
        assert_eq!(alpha_at(&svg, &[(0.5, 0.5), (0.15, 0.15), (0.285, 0.5)]), [255, 255, 255]);
        let fill_only = svg.replace("<use class=\"outline\"", "<use display=\"none\" class=\"outline\"");
        assert_eq!(alpha_at(&fill_only, &[(0.5, 0.5), (0.15, 0.15), (0.285, 0.5)]), [255, 255, 0]);
    }

    #[test]
    fn a_border_shape_is_outline() {
        let text = format!(
            "mse_version: 0.3.5\n{}{}",
            square("border", 0.0, 0.4, 1.0, 0.6),
            square("merge", 0.2, 0.2, 0.8, 0.8)
        );
        let svg = to_svg(&parse(&text).unwrap(), None).unwrap();
        let fill_only = svg.replace("<use class=\"outline\"", "<use display=\"none\" class=\"outline\"");
        // Outside the square, the border shape is outline; inside, fill.
        assert_eq!(alpha_at(&svg, &[(0.1, 0.5)]), [255]);
        assert_eq!(alpha_at(&fill_only, &[(0.1, 0.5), (0.5, 0.5)]), [0, 255]);
    }

    #[test]
    fn reflects_a_symmetry() {
        // A square on the left, reflected round x = 0.5 (MSE's handle points
        // across the mirror): one on the right too.
        let text = format!(
            "mse_version: 0.3.5\npart:\n\ttype: symmetry\n\tkind: reflection\n\tcopies: 2\n\tcenter: (0.5,0.5)\n\thandle: (0.2,0)\n{}",
            square("merge", 0.1, 0.4, 0.3, 0.6).replace("\n\t", "\n\t\t").replacen("part:", "\tpart:", 1)
        );
        let svg = to_svg(&parse(&text).unwrap(), None).unwrap();
        assert_eq!(alpha_at(&svg, &[(0.2, 0.5), (0.8, 0.5), (0.5, 0.5)]), [255, 255, 0]);
    }

    #[test]
    fn keeps_the_mse_text_while_unchanged() {
        let text = format!("mse_version: 0.3.5\n{}", square("merge", 0.1, 0.1, 0.5, 0.5));
        let svg = to_svg(&parse(&text).unwrap(), Some(&text)).unwrap();
        assert_eq!(original(&svg).as_deref(), Some(text.as_str()));
        assert_eq!(original(&svg.replace("#000000", "#111111")), None);
    }
}
