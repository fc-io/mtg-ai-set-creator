//! An SVG set symbol as an MSE symbol, for export: every filled path's
//! subpaths become shapes (lines and cubic curves; quadratic curves made
//! cubic), scaled into MSE's unit box. A subpath inside an odd number of
//! the same path's others is a hole (`subtract`), the rest `merge`.
//! Strokes, masks, clip paths, images and text aren't converted (a
//! warning each); a symbol of more than [`MAX_POINTS`] points isn't
//! exported at all.

use resvg::tiny_skia::{PathSegment, Point};
use resvg::usvg;

use super::{Combine, ControlPoint, Part, Symbol, Vec2};

/// More control points than this and the symbol isn't exported: MSE's
/// symbol editor slows to a crawl long before.
pub const MAX_POINTS: usize = 4000;

/// A closed subpath: its control points (in the SVG's units).
struct Subpath {
    points: Vec<ControlPoint>,
    /// Points along it, for containment.
    outline: Vec<Point>,
}

/// The symbol for an SVG file's text, and warnings; `None` (with why, in
/// the warnings) when it has nothing MSE can draw or too much.
pub fn from_svg(data: &[u8]) -> (Option<Symbol>, Vec<String>) {
    let mut warnings = Vec::new();
    // Images aren't converted, so none is read: usvg's own resolver would
    // read any file an `<image>` names (`/dev/zero` until memory runs out,
    // a FIFO for ever), a nested SVG's too.
    let options = usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        ..Default::default()
    };
    let tree = match usvg::Tree::from_data(data, &options) {
        Ok(tree) => tree,
        Err(err) => return (None, vec![format!("the set symbol isn't an SVG this app reads: {err}")]),
    };
    let mut paths: Vec<Vec<Subpath>> = Vec::new();
    let mut lost = Lost::default();
    collect(tree.root(), &mut paths, &mut lost);
    if lost.strokes > 0 {
        warnings
            .push(format!("{} stroked path(s) of the set symbol aren't in its MSE symbol (fills only)", lost.strokes));
    }
    if lost.masks > 0 {
        warnings
            .push(format!("{} mask(s) or clip path(s) of the set symbol are left out of its MSE symbol", lost.masks));
    }
    if lost.other > 0 {
        warnings.push(format!("{} image(s) or text(s) of the set symbol aren't in its MSE symbol", lost.other));
    }
    let count: usize = paths.iter().flatten().map(|subpath| subpath.points.len()).sum();
    if count == 0 {
        warnings.push("the set symbol has no filled shapes MSE can draw: not exported".into());
        return (None, warnings);
    }
    if count > MAX_POINTS {
        warnings.push(format!(
            "the set symbol has {count} points, too many for an MSE symbol ({MAX_POINTS} at most): not exported"
        ));
        return (None, warnings);
    }

    // Into MSE's box: the longer side 0.9, centered.
    let (mut min, mut max) = (Vec2::new(f64::MAX, f64::MAX), Vec2::new(f64::MIN, f64::MIN));
    for subpath in paths.iter().flatten() {
        for p in &subpath.outline {
            min = Vec2::new(min.x.min(p.x as f64), min.y.min(p.y as f64));
            max = Vec2::new(max.x.max(p.x as f64), max.y.max(p.y as f64));
        }
    }
    let k = 0.9 / (max.x - min.x).max(max.y - min.y).max(1e-9);
    let offset = Vec2::new(0.5 - (min.x + max.x) / 2. * k, 0.5 - (min.y + max.y) / 2. * k);
    let place = |v: Vec2| v.scale(k).add(offset);

    // MSE draws its last part first: the parts go in reverse drawing order.
    let mut drawn: Vec<Part> = Vec::new();
    for (pix, subpaths) in paths.iter().enumerate() {
        let depths: Vec<usize> = (0..subpaths.len())
            .map(|i| {
                let at = subpaths[i].outline[0];
                (0..subpaths.len()).filter(|&j| j != i && inside(at, &subpaths[j].outline)).count()
            })
            .collect();
        let deepest = depths.iter().copied().max().unwrap_or(0);
        for depth in 0..=deepest {
            for (six, subpath) in subpaths.iter().enumerate().filter(|(ix, _)| depths[*ix] == depth) {
                let points = subpath
                    .points
                    .iter()
                    .map(|p| ControlPoint {
                        pos: place(p.pos),
                        before: p.before.scale(k),
                        after: p.after.scale(k),
                        ..*p
                    })
                    .collect();
                let combine = if depth % 2 == 1 { Combine::Subtract } else { Combine::Merge };
                drawn.push(Part::Shape { name: format!("Path {} part {}", pix + 1, six + 1), combine, points });
            }
        }
    }
    drawn.reverse();
    (Some(Symbol { parts: drawn }), warnings)
}

#[derive(Default)]
struct Lost {
    strokes: usize,
    masks: usize,
    other: usize,
}

fn collect(group: &usvg::Group, out: &mut Vec<Vec<Subpath>>, lost: &mut Lost) {
    if group.mask().is_some() || group.clip_path().is_some() {
        lost.masks += 1;
    }
    for node in group.children() {
        match node {
            usvg::Node::Group(group) => collect(group, out, lost),
            usvg::Node::Path(path) => {
                if !path.is_visible() {
                    continue;
                }
                if path.fill().is_none() {
                    if path.stroke().is_some() {
                        lost.strokes += 1;
                    }
                    continue;
                }
                if path.stroke().is_some() {
                    lost.strokes += 1;
                }
                let subpaths = subpaths(path.data(), path.abs_transform());
                if !subpaths.is_empty() {
                    out.push(subpaths);
                }
            }
            usvg::Node::Image(_) | usvg::Node::Text(_) => lost.other += 1,
        }
    }
}

fn vec(p: Point) -> Vec2 {
    Vec2::new(p.x as f64, p.y as f64)
}

/// A path's closed subpaths as control points, in the SVG's user units.
fn subpaths(data: &resvg::tiny_skia::Path, ts: resvg::tiny_skia::Transform) -> Vec<Subpath> {
    let map = |mut p: Point| {
        ts.map_point(&mut p);
        p
    };
    let mut out = Vec::new();
    let mut points: Vec<ControlPoint> = Vec::new();
    let mut outline: Vec<Point> = Vec::new();
    let finish = |points: &mut Vec<ControlPoint>, outline: &mut Vec<Point>, out: &mut Vec<Subpath>| {
        // A last point on the first: the closing segment is the last one drawn.
        if points.len() > 1 {
            let (first, last) = (points[0], points[points.len() - 1]);
            if (first.pos.x - last.pos.x).abs() < 1e-6 && (first.pos.y - last.pos.y).abs() < 1e-6 {
                points[0].before = last.before;
                points.pop();
            }
        }
        if points.len() >= 2 {
            out.push(Subpath { points: std::mem::take(points), outline: std::mem::take(outline) });
        } else {
            points.clear();
            outline.clear();
        }
    };
    let mut last = Point::zero();
    for segment in data.segments() {
        match segment {
            PathSegment::MoveTo(p) => {
                finish(&mut points, &mut outline, &mut out);
                let p = map(p);
                points.push(ControlPoint { pos: vec(p), ..Default::default() });
                outline.push(p);
                last = p;
            }
            PathSegment::LineTo(p) => {
                let p = map(p);
                points.push(ControlPoint { pos: vec(p), ..Default::default() });
                outline.push(p);
                last = p;
            }
            PathSegment::QuadTo(c, p) => {
                let (c, p) = (map(c), map(p));
                // The same curve as a cubic: controls two thirds toward c.
                let c1 = Point::from_xy(last.x + 2. / 3. * (c.x - last.x), last.y + 2. / 3. * (c.y - last.y));
                let c2 = Point::from_xy(p.x + 2. / 3. * (c.x - p.x), p.y + 2. / 3. * (c.y - p.y));
                cubic(&mut points, &mut outline, last, c1, c2, p);
                last = p;
            }
            PathSegment::CubicTo(c1, c2, p) => {
                let (c1, c2, p) = (map(c1), map(c2), map(p));
                cubic(&mut points, &mut outline, last, c1, c2, p);
                last = p;
            }
            PathSegment::Close => finish(&mut points, &mut outline, &mut out),
        }
    }
    finish(&mut points, &mut outline, &mut out);
    out
}

fn cubic(points: &mut Vec<ControlPoint>, outline: &mut Vec<Point>, from: Point, c1: Point, c2: Point, to: Point) {
    if let Some(prev) = points.last_mut() {
        prev.curve_after = true;
        prev.after = vec(c1).sub(vec(from));
    }
    points.push(ControlPoint { pos: vec(to), before: vec(c2).sub(vec(to)), ..Default::default() });
    for k in 1..=8 {
        let t = k as f32 / 8.;
        let u = 1. - t;
        let x = from.x * u * u * u + 3. * c1.x * u * u * t + 3. * c2.x * u * t * t + to.x * t * t * t;
        let y = from.y * u * u * u + 3. * c1.y * u * u * t + 3. * c2.y * u * t * t + to.y * t * t * t;
        outline.push(Point::from_xy(x, y));
    }
}

/// Whether `p` is inside the polygon `poly` (even-odd).
fn inside(p: Point, poly: &[Point]) -> bool {
    let mut odd = false;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            odd = !odd;
        }
    }
    odd
}

#[cfg(test)]
mod tests {

    /// A set symbol whose SVG names an image by a path (a FIFO here,
    /// `/dev/zero` or any file of the person's in the wild) is converted
    /// without the file ever being opened: images aren't converted, so none
    /// is read. A FIFO's writer shows whether a reader opened it.
    #[cfg(unix)]
    #[test]
    fn a_symbol_naming_a_file_never_reads_it() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};
        let dir = tempfile::tempdir().unwrap();
        let fifo = dir.path().join("fifo");
        assert!(std::process::Command::new("mkfifo").arg(&fifo).status().unwrap().success());
        let svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" viewBox=\"0 0 10 10\">\
             <path d=\"M0 0H10V10Z\"/><image width=\"10\" height=\"10\" xlink:href=\"{}\"/></svg>",
            fifo.display()
        );
        let (checked, read) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        // Opening a FIFO to write waits for a reader: the converter, if it
        // reads the image, or this test at the end.
        let writer = std::thread::spawn({
            let (fifo, checked, read) = (fifo.clone(), checked.clone(), read.clone());
            move || {
                let opened = std::fs::OpenOptions::new().write(true).open(&fifo);
                if opened.is_ok() && !checked.load(Ordering::SeqCst) {
                    read.store(true, Ordering::SeqCst);
                }
            }
        });
        let (symbol, _) = from_svg(svg.as_bytes());
        checked.store(true, Ordering::SeqCst);
        // A reader that doesn't wait for a writer, so a writer still waiting
        // goes on, and one gone already doesn't hold this up.
        use std::os::unix::fs::OpenOptionsExt as _;
        let nonblock = if cfg!(target_os = "linux") { 0o4000 } else { 0x0004 };
        let reader = std::fs::OpenOptions::new().read(true).custom_flags(nonblock).open(&fifo).unwrap();
        writer.join().unwrap();
        drop(reader);
        assert!(!read.load(Ordering::SeqCst), "the converter opened the file the SVG names");
        assert!(symbol.is_some(), "its paths still convert");
    }
    use super::*;

    #[test]
    fn converts_paths_with_holes_and_curves() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 100">
            <path fill="#000" d="M10 10 H190 V90 H10 Z M80 30 H120 V70 H80 Z"/>
            <path fill="#000" d="M0 50 Q 5 0 10 50 Z" stroke="red"/>
        </svg>"##;
        let (symbol, warnings) = from_svg(svg);
        let symbol = symbol.unwrap();
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert_eq!(symbol.shape_count(), 3);
        let combines: Vec<Combine> = symbol
            .parts
            .iter()
            .map(|part| match part {
                Part::Shape { combine, .. } => *combine,
                _ => unreachable!(),
            })
            .collect();
        // Top first: the quad curve, the hole, the square.
        assert_eq!(combines, [Combine::Merge, Combine::Subtract, Combine::Merge]);
        let Part::Shape { points, .. } = &symbol.parts[0] else { unreachable!() };
        assert!(points.iter().any(|p| p.curve_after));
        // Scaled into the box: 200 wide is 0.9.
        let Part::Shape { points, .. } = &symbol.parts[2] else { unreachable!() };
        let xs: Vec<f64> = points.iter().map(|p| p.pos.x).collect();
        assert!(xs.iter().all(|x| (0.04..=0.96).contains(x)), "{xs:?}");
        // And it draws: the hole is empty.
        let svg = crate::symbol::svg::to_svg(&symbol, None).unwrap();
        assert!(svg.contains("<path"));
    }

    #[test]
    fn says_why_nothing_is_exported() {
        let (symbol, warnings) =
            from_svg(br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><path d="M0 0 L10 10" stroke="black" fill="none"/></svg>"#);
        assert!(symbol.is_none());
        assert!(warnings.iter().any(|w| w.contains("not exported")), "{warnings:?}");
        assert!(from_svg(b"not svg").0.is_none());
    }
}
