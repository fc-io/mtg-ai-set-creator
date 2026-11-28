//! MSE's set symbols (`.mse-symbol` files, the same indented format as the
//! `set` file): parts that are shapes (closed paths of control points,
//! each segment a line or a cubic curve), symmetries (copies of their
//! parts rotated or reflected round a centre) and groups, each shape
//! combined with those under it (`merge`, `subtract`, `intersection`,
//! `difference`, `overlap`, `border`). Read with [`parse`], drawn as an
//! SVG with [`svg::to_svg`] (as MagicSetEditor2's `SymbolViewer` draws
//! it), and written from an SVG's paths with [`from_svg::from_svg`].

pub mod from_svg;
pub mod svg;

use anyhow::bail;

use crate::tree::{self, Entry};

/// A point of the plane, in MSE's symbol units (the symbol's box is 0 to
/// 1 each way, y down).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec2 {
    pub x: f64,
    pub y: f64,
}

impl Vec2 {
    pub fn new(x: f64, y: f64) -> Vec2 {
        Vec2 { x, y }
    }

    fn add(self, other: Vec2) -> Vec2 {
        Vec2::new(self.x + other.x, self.y + other.y)
    }

    fn sub(self, other: Vec2) -> Vec2 {
        Vec2::new(self.x - other.x, self.y - other.y)
    }

    fn scale(self, k: f64) -> Vec2 {
        Vec2::new(self.x * k, self.y * k)
    }

    /// MSE's `(0.25,0.5)`.
    fn parse(text: &str) -> Option<Vec2> {
        let inner = text.trim().strip_prefix('(')?.strip_suffix(')')?;
        let (x, y) = inner.split_once(',')?;
        Some(Vec2::new(x.trim().parse().ok()?, y.trim().parse().ok()?))
    }

    fn write(self) -> String {
        format!("({:.10},{:.10})", self.x, self.y)
    }
}

/// A shape's control point: where it is, its handles (relative to it),
/// and whether the segment after it is a curve.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ControlPoint {
    pub pos: Vec2,
    pub before: Vec2,
    pub after: Vec2,
    pub curve_after: bool,
}

/// How a shape combines with the shapes under it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Combine {
    /// On top of those under it, with its own border.
    #[default]
    Overlap,
    /// One shape with those under it.
    Merge,
    Subtract,
    Intersection,
    /// Where exactly one of it and those under it is.
    Difference,
    /// More border for the shape under it.
    Border,
}

impl Combine {
    pub fn parse(text: &str) -> Option<Combine> {
        Some(match text.trim() {
            "overlap" | "" => Combine::Overlap,
            "merge" => Combine::Merge,
            "subtract" => Combine::Subtract,
            "intersection" => Combine::Intersection,
            "difference" => Combine::Difference,
            "border" => Combine::Border,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Combine::Overlap => "overlap",
            Combine::Merge => "merge",
            Combine::Subtract => "subtract",
            Combine::Intersection => "intersection",
            Combine::Difference => "difference",
            Combine::Border => "border",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SymmetryKind {
    Rotation,
    Reflection,
}

/// A part of a symbol.
#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    Shape {
        name: String,
        combine: Combine,
        points: Vec<ControlPoint>,
    },
    Symmetry {
        kind: SymmetryKind,
        copies: usize,
        center: Vec2,
        /// The reflection's axis (its direction), or the rotation's handle.
        handle: Vec2,
        parts: Vec<Part>,
    },
    Group {
        parts: Vec<Part>,
    },
}

/// A symbol: its parts, the first on top.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Symbol {
    pub parts: Vec<Part>,
}

/// Reads an `.mse-symbol` file's text.
pub fn parse(text: &str) -> anyhow::Result<Symbol> {
    let text = text.trim_start_matches('\u{feff}');
    let entries = tree::parse(text);
    let parts = parts(&entries)?;
    if parts.is_empty() {
        bail!("no parts: not an MSE symbol");
    }
    let mut symbol = Symbol { parts };
    // Symbols from before MSE 0.1.2 run from 0 to 500.
    if tree::get(&entries, "mse_version").is_none() {
        let mut max: f64 = 0.;
        symbol.each_point(&mut |p| max = max.max(p.pos.x).max(p.pos.y));
        if max >= 100. {
            symbol.each_point(&mut |p| {
                p.pos = p.pos.scale(1. / 500.);
                p.before = p.before.scale(1. / 500.);
                p.after = p.after.scale(1. / 500.);
            });
        }
    }
    Ok(symbol)
}

fn parts(entries: &[Entry]) -> anyhow::Result<Vec<Part>> {
    entries.iter().filter(|entry| entry.key == "part").map(part).collect()
}

fn part(entry: &Entry) -> anyhow::Result<Part> {
    let vec = |key: &str| Vec2::parse(entry.str(key)).unwrap_or_default();
    Ok(match entry.str("type").trim() {
        "shape" | "" => {
            let combine = Combine::parse(entry.str("combine"))
                .ok_or_else(|| anyhow::anyhow!("unknown combine mode “{}”", entry.str("combine").trim()))?;
            let points = entry
                .nested
                .iter()
                .filter(|e| e.key == "point")
                .map(|point| ControlPoint {
                    pos: Vec2::parse(point.str("position")).unwrap_or_default(),
                    before: Vec2::parse(point.str("handle_before")).unwrap_or_default(),
                    after: Vec2::parse(point.str("handle_after")).unwrap_or_default(),
                    curve_after: point.str("line_after").trim() == "curve",
                })
                .collect();
            Part::Shape { name: entry.str("name").trim().to_string(), combine, points }
        }
        "symmetry" => Part::Symmetry {
            kind: if entry.str("kind").trim() == "reflection" {
                SymmetryKind::Reflection
            } else {
                SymmetryKind::Rotation
            },
            copies: entry.str("copies").trim().parse().unwrap_or(2),
            center: vec("center"),
            handle: vec("handle"),
            parts: parts(&entry.nested)?,
        },
        "group" => Part::Group { parts: parts(&entry.nested)? },
        other => bail!("unknown symbol part type “{other}”"),
    })
}

impl Symbol {
    fn each_point(&mut self, f: &mut impl FnMut(&mut ControlPoint)) {
        fn walk(parts: &mut [Part], f: &mut impl FnMut(&mut ControlPoint)) {
            for part in parts {
                match part {
                    Part::Shape { points, .. } => points.iter_mut().for_each(&mut *f),
                    Part::Symmetry { parts, .. } | Part::Group { parts } => walk(parts, f),
                }
            }
        }
        walk(&mut self.parts, f);
    }

    /// How many shapes it has, symmetries' copies not counted.
    pub fn shape_count(&self) -> usize {
        fn count(parts: &[Part]) -> usize {
            parts
                .iter()
                .map(|part| match part {
                    Part::Shape { .. } => 1,
                    Part::Symmetry { parts, .. } | Part::Group { parts } => count(parts),
                })
                .sum()
        }
        count(&self.parts)
    }

    /// The `.mse-symbol` file's text, as MSE writes it.
    pub fn write(&self) -> String {
        let mut entries = vec![Entry::text("mse_version", "0.3.5")];
        entries.extend(self.parts.iter().map(write_part));
        tree::write(&entries)
    }
}

fn write_part(part: &Part) -> Entry {
    match part {
        Part::Shape { name, combine, points } => {
            let mut fields = vec![
                Entry::text("type", "shape"),
                Entry::text("name", name.clone()),
                Entry::text("combine", combine.name()),
            ];
            for (ix, point) in points.iter().enumerate() {
                let curve_before = points[(ix + points.len() - 1) % points.len()].curve_after;
                let mut p = vec![
                    Entry::text("position", point.pos.write()),
                    Entry::text("lock", "free"),
                    Entry::text("line_after", if point.curve_after { "curve" } else { "line" }),
                ];
                if curve_before {
                    p.push(Entry::text("handle_before", point.before.write()));
                }
                if point.curve_after {
                    p.push(Entry::text("handle_after", point.after.write()));
                }
                fields.push(Entry::block("point", p));
            }
            Entry::block("part", fields)
        }
        Part::Symmetry { kind, copies, center, handle, parts } => {
            let mut fields = vec![
                Entry::text("type", "symmetry"),
                Entry::text("kind", if *kind == SymmetryKind::Reflection { "reflection" } else { "rotation" }),
                Entry::text("copies", copies.to_string()),
                Entry::text("center", center.write()),
                Entry::text("handle", handle.write()),
            ];
            fields.extend(parts.iter().map(write_part));
            Entry::block("part", fields)
        }
        Part::Group { parts } => {
            let mut fields = vec![Entry::text("type", "group")];
            fields.extend(parts.iter().map(write_part));
            Entry::block("part", fields)
        }
    }
}

/// The name of the set symbol file a package's `set_info` names, if any.
pub fn package_symbol(package: &crate::Package) -> Option<&str> {
    let info = tree::get(&package.set, "set_info")?;
    let name = info.str("symbol").trim();
    (!name.is_empty()).then_some(name)
}

/// The package's set symbol as an SVG ([`svg::to_svg`], the MSE text kept
/// in it), with the file's name; `Err` says why it isn't.
pub fn package_svg(package: &crate::Package) -> Option<Result<(String, String), String>> {
    let name = package_symbol(package)?;
    let Some(bytes) = package.files.get(name) else {
        return Some(Err(format!("the set symbol {name} isn't in the package")));
    };
    let text = String::from_utf8_lossy(bytes).into_owned();
    Some(match parse(&text) {
        Ok(symbol) => match svg::to_svg(&symbol, Some(&text)) {
            Some(svg) => Ok((svg, name.to_string())),
            None => Err(format!("the set symbol {name} has nothing to draw")),
        },
        Err(err) => Err(format!("the set symbol {name} isn't read: {err}")),
    })
}

/// The `.mse-symbol` text for an SVG set symbol, with warnings: the MSE
/// symbol it was imported from while the SVG is unchanged, else its paths
/// converted ([`from_svg::from_svg`]); `None` when there's nothing to write.
pub fn mse_text_of_svg(data: &[u8]) -> (Option<String>, Vec<String>) {
    if let Some(original) = svg::original(&String::from_utf8_lossy(data)) {
        return (Some(original), Vec::new());
    }
    let (symbol, warnings) = from_svg::from_svg(data);
    (symbol.map(|symbol| symbol.write()), warnings)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SQUARE: &str = "mse_version: 0.3.5\npart:\n\ttype: shape\n\tname: Square\n\tcombine: merge\n\tpoint:\n\t\tposition: (0.2,0.2)\n\t\tlock: free\n\t\tline_after: line\n\tpoint:\n\t\tposition: (0.8,0.2)\n\t\tlock: free\n\t\tline_after: curve\n\t\thandle_after: (0.1,0.0)\n\tpoint:\n\t\tposition: (0.8,0.8)\n\t\tlock: free\n\t\tline_after: line\n\t\thandle_before: (0.0,-0.1)\n";

    #[test]
    fn reads_and_writes_a_symbol() {
        let symbol = parse(SQUARE).unwrap();
        let Part::Shape { name, combine, points } = &symbol.parts[0] else { panic!() };
        assert_eq!((name.as_str(), *combine, points.len()), ("Square", Combine::Merge, 3));
        assert!(points[1].curve_after && points[1].after == Vec2::new(0.1, 0.));
        assert_eq!(points[2].before, Vec2::new(0., -0.1));
        assert_eq!(parse(&symbol.write()).unwrap(), symbol);
        assert!(parse("mse_version: 0.3.5\n").is_err());
        assert!(parse("part:\n\ttype: blob\n").is_err());
    }
}
