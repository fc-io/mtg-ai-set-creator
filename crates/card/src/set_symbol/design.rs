//! A small, high-contrast mark. Local designs are radial seals with a
//! cutout. An image model instead draws black on white; trace its contours
//! into closed paths so the renderer can use the template's rarity paints.

use anyhow::{Result, ensure};
use std::collections::BTreeMap;
use std::fmt::Write as _;

pub fn prompt(idea: &str) -> String {
    format!(
        "Design a single original trading-card expansion symbol: {idea}. \
        One compact, bold, recognizable silhouette of solid black ink on plain white. \
        Use large white cutouts for negative space. Center it with a small white margin. \
        Legible at 20 pixels. No color, gray, gradients, shading, text, letters, card, border, \
        mockup or watermark. Just one flat black emblem."
    )
}

fn svg(path: &str, view: &str) -> String {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{view}"><path fill="black" fill-rule="evenodd" d="{path}"/></svg>"#
    )
}

/// Vary the number, sweep and depth of the points, and the center.
pub fn seal(seed: &str, variation: usize) -> String {
    let hash = blake3::hash(seed.as_bytes());
    let bytes = hash.as_bytes();
    let points = 4 + (usize::from(bytes[0]) + variation) % 6;
    let angle = std::f64::consts::TAU / points as f64;
    let mut path = String::new();
    let turn = f64::from(bytes[(variation % 31) + 1]) / 255.;
    let inner = 27. + turn * 9.;
    let sweep = 0.19 + turn * 0.42;
    let point = |angle: f64, radius: f64| (50. + radius * angle.sin(), 50. - radius * angle.cos());
    for i in 0..points {
        let a = angle * i as f64;
        let (x, y) = point(a, 49.);
        let (u, v) = point(a + angle * sweep, inner);
        let (p, q) = point(a + angle * 0.83, inner - 5.);
        let (s, t) = point(a + angle, 49.);
        if i == 0 {
            let _ = write!(path, "M{x:.2} {y:.2}");
        }
        let _ = write!(path, "L{u:.2} {v:.2}Q{p:.2} {q:.2} {s:.2} {t:.2}");
    }
    path.push('Z');
    path.push_str(match (variation + usize::from(bytes[2])) % 3 {
        0 => "M50 29L63 50L50 71L37 50Z",
        1 => "M50 30Q54 46 70 50Q54 54 50 70Q46 54 30 50Q46 46 50 30Z",
        _ => "M50 33A17 17 0 1 1 50 67A17 17 0 1 1 50 33Z",
    });
    svg(&path, "0 0 100 100")
}

type Point = (i32, i32);

/// Trace a bounded mask, not the rectangular background. All boundaries
/// have ink on their right; even-odd fill preserves holes and islands.
pub fn trace(image: &image::DynamicImage) -> Result<String> {
    let small = image.resize(128, 128, image::imageops::FilterType::Triangle).to_luma_alpha8();
    let (w, h) = (small.width() as i32, small.height() as i32);
    let ink = |x: i32, y: i32| {
        if x < 0 || y < 0 || x >= w || y >= h {
            return false;
        }
        let [light, alpha] = small.get_pixel(x as u32, y as u32).0;
        u32::from(255 - light) * u32::from(alpha) >= 128 * 255
    };
    let mut edges = BTreeMap::<Point, Vec<Point>>::new();
    let (mut left, mut top, mut right, mut bottom) = (w, h, 0, 0);
    let mut area = 0;
    for y in 0..h {
        for x in 0..w {
            if !ink(x, y) {
                continue;
            }
            area += 1;
            (left, top, right, bottom) = (left.min(x), top.min(y), right.max(x + 1), bottom.max(y + 1));
            for (outside, a, b) in [
                ((x, y - 1), (x, y), (x + 1, y)),
                ((x + 1, y), (x + 1, y), (x + 1, y + 1)),
                ((x, y + 1), (x + 1, y + 1), (x, y + 1)),
                ((x - 1, y), (x, y + 1), (x, y)),
            ] {
                if !ink(outside.0, outside.1) {
                    edges.entry(a).or_default().push(b);
                }
            }
        }
    }
    ensure!(area > w * h / 100 && area < w * h * 89 / 100, "No clear silhouette. Try a solid black symbol on white.");
    let mut path = String::new();
    let mut count = 0;
    while let Some(&start) = edges.keys().next() {
        let mut points = vec![start];
        let mut at = start;
        loop {
            let next = edges.get_mut(&at).unwrap();
            let b = next.pop().unwrap();
            if next.is_empty() {
                edges.remove(&at);
            }
            if b == start {
                break;
            }
            points.push(b);
            at = b;
        }
        if points.len() < 10 {
            continue;
        }
        // Round the pixel corners by joining edge midpoints through the
        // original boundary. Long straight runs need just their endpoints.
        let mut corners = Vec::new();
        let n = points.len();
        for (i, &p) in points.iter().enumerate() {
            let (a, b) = (points[(i + n - 1) % n], points[(i + 1) % n]);
            if a.0 != b.0 && a.1 != b.1 {
                corners.push(p);
            }
        }
        count += corners.len();
        ensure!(count <= 3500, "Too many fine details. Try a simpler silhouette.");
        let Some(&last) = corners.last() else { continue };
        let mut prev = last;
        for (i, &p) in corners.iter().enumerate() {
            let (x, y) = (prev.0 + p.0, prev.1 + p.1);
            if i == 0 {
                let _ = write!(path, "M{x} {y}");
            }
            let q = corners[(i + 1) % corners.len()];
            let near = |a: i32, b: i32| 2 * a + (b - a).signum();
            let _ = write!(
                path,
                "L{} {}Q{} {} {} {}",
                near(p.0, prev.0),
                near(p.1, prev.1),
                2 * p.0,
                2 * p.1,
                near(p.0, q.0),
                near(p.1, q.1)
            );
            prev = p;
        }
        let _ = write!(path, "L{} {}Z", last.0 + corners[0].0, last.1 + corners[0].1);
    }
    ensure!(!path.is_empty(), "No solid shape found. Try a simpler symbol.");
    Ok(svg(&path, &format!("{} {} {} {}", 2 * left, 2 * top, 2 * (right - left), 2 * (bottom - top))))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn traces_the_mark_and_its_hole_but_not_the_paper() {
        let mark = image::GrayImage::from_fn(128, 128, |x, y| {
            let square = |a, b| (a..b).contains(&x) && (a..b).contains(&y);
            image::Luma([if square(12, 116) && !square(46, 82) { 0 } else { 255 }])
        });
        let result = trace(&mark.into()).unwrap();
        assert!(result.contains("24 24 208 208"));
        assert_eq!(result.matches('M').count(), 2);
        assert!(trace(&image::DynamicImage::new_rgba8(32, 32)).is_err());
        assert_ne!(seal("Dawn", 1), seal("Dawn", 2));
    }
}
