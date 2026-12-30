//! The mana symbols the default template was baked from, as SVG: our own
//! colored circles, with the glyphs of the Mana font (andrewgioia/mana,
//! OFL) on top, as outlines.

use std::fmt::Write;
use std::sync::LazyLock;

use card::mana::{ManaColor, Symbol, SymbolKind};

use crate::text::MANA_FONT;

/// Circle colors, as printed.
fn circle(color: ManaColor) -> &'static str {
    match color {
        ManaColor::White => "#fdfbe0",
        ManaColor::Blue => "#a9dcf5",
        ManaColor::Black => "#c9c0bd",
        ManaColor::Red => "#f6a68b",
        ManaColor::Green => "#9fd2ad",
    }
}

const GENERIC: &str = "#cbc3bf";
const INK: &str = "#120d0a";

/// The Mana font's code point for a symbol's glyph.
fn glyph(code: &str) -> Option<char> {
    Some(match code {
        "W" => '\u{e600}',
        "U" => '\u{e601}',
        "B" => '\u{e602}',
        "R" => '\u{e603}',
        "G" => '\u{e604}',
        "X" => '\u{e615}',
        "Y" => '\u{e616}',
        "Z" => '\u{e617}',
        "P" => '\u{e618}',
        "S" => '\u{e619}',
        "T" => '\u{e61a}',
        "Q" => '\u{e61b}',
        "C" => '\u{e904}',
        "E" => '\u{e907}',
        "∞" => '\u{e903}',
        number => match number.parse::<u32>().ok()? {
            n @ 0..=15 => char::from_u32(0xe605 + n)?,
            n @ 16..=20 => char::from_u32(0xe62a + n - 16)?,
            100 => '\u{e900}',
            _ => return None,
        },
    })
}

/// A glyph's outline as SVG path data in font units (y up), with its
/// bounding box.
struct Outline {
    path: String,
    bbox: ttf_parser::Rect,
}

static MANA: LazyLock<ttf_parser::Face<'static>> =
    LazyLock::new(|| ttf_parser::Face::parse(MANA_FONT, 0).expect("the mana font parses"));

struct SvgPath(String);

impl ttf_parser::OutlineBuilder for SvgPath {
    fn move_to(&mut self, x: f32, y: f32) {
        let _ = write!(self.0, "M{x} {y}");
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let _ = write!(self.0, "L{x} {y}");
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let _ = write!(self.0, "Q{x1} {y1} {x} {y}");
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let _ = write!(self.0, "C{x1} {y1} {x2} {y2} {x} {y}");
    }
    fn close(&mut self) {
        self.0.push('Z');
    }
}

fn outline(ch: char) -> Option<Outline> {
    let id = MANA.glyph_index(ch)?;
    let mut path = SvgPath(String::new());
    let bbox = MANA.outline_glyph(id, &mut path)?;
    Some(Outline { path: path.0, bbox })
}

/// `<path>` for the glyph of `code`, centered on (`cx`, `cy`) and scaled so
/// its larger side is `size` (in the SVG's 0..100 units), emboldened by a
/// stroke `bold` units wide.
fn glyph_svg(code: &str, cx: f32, cy: f32, size: f32, fill: &str, bold: f32) -> String {
    // A symbol the font has no glyph for is a plain circle.
    let Some(outline) = glyph(code).and_then(outline) else {
        return String::new();
    };
    let b = outline.bbox;
    let (w, h) = ((b.x_max - b.x_min) as f32, (b.y_max - b.y_min) as f32);
    let k = size / w.max(h);
    let (bx, by) = ((b.x_min as f32 + w / 2.), (b.y_min as f32 + h / 2.));
    let stroke = if bold > 0. {
        format!(r#" stroke="{fill}" stroke-width="{}" stroke-linejoin="round""#, bold / k)
    } else {
        String::new()
    };
    format!(
        r#"<path fill="{fill}"{stroke} d="{}" transform="translate({cx} {cy}) scale({k} {}) translate({} {})"/>"#,
        outline.path, -k, -bx, -by
    )
}

/// How big a glyph sits in its circle, as a share of the diameter: numbers
/// and letters a little smaller than the color emblems.
fn glyph_share(code: &str) -> f32 {
    match code {
        "W" => 0.74,
        "U" | "B" | "R" | "G" => 0.68,
        "C" => 0.76,
        "T" | "Q" => 0.70,
        "S" => 0.72,
        "P" => 0.66,
        _ => 0.62,
    }
}

/// Whether `code`'s glyph is line-drawn (C, T, Q, numbers, letters), so
/// it needs thickening when small.
pub fn is_thin(code: &str) -> bool {
    !matches!(code, "W" | "U" | "B" | "R" | "G" | "S" | "E")
}

/// The symbol as an SVG on a 100 × 100 view box. Line-drawn glyphs are
/// emboldened by `bold` units, so they stay legible when small.
pub fn symbol_svg(symbol: &Symbol, bold: f32) -> String {
    draw_symbol(symbol, bold, 1.)
}

/// Title costs have more ink than running text. These are multipliers of
/// the font's per-glyph fit, measured against Core Set 2021 printings.
/// Scale the stroke along with the outline, never the surrounding disc.
pub(super) fn cost_svg(symbol: &Symbol, bold: f32) -> Option<String> {
    let scale = match symbol.kind() {
        // The corners of two-digit glyphs already nearly reach the rim.
        // The font's 100 is a separate, much wider and shorter glyph.
        SymbolKind::Generic(10..=99) => 1.05,
        SymbolKind::Generic(_) => 1.20,
        SymbolKind::Color(ManaColor::White) => 1.15,
        SymbolKind::Color(ManaColor::Blue) => 1.16,
        SymbolKind::Color(ManaColor::Black) => 1.22,
        SymbolKind::Color(ManaColor::Red) => 1.19,
        SymbolKind::Color(ManaColor::Green) => 1.28,
        _ => return None,
    };
    Some(draw_symbol(symbol, bold, scale))
}

fn draw_symbol(symbol: &Symbol, bold: f32, scale: f32) -> String {
    let mut body = String::new();
    let glyph_svg = |code: &str, cx: f32, cy: f32, size: f32, fill: &str| {
        glyph_svg(code, cx, cy, size * scale, fill, if is_thin(code) { bold * scale } else { 0. })
    };
    let disc = |fill: &str| format!(r#"<circle cx="50" cy="50" r="50" fill="{fill}"/>"#);
    let half = |fill: &str, first: bool| {
        // Split along the top-right to bottom-left diagonal.
        let d =
            if first { "M85.36 14.64 A50 50 0 0 0 14.64 85.36 Z" } else { "M85.36 14.64 A50 50 0 0 1 14.64 85.36 Z" };
        format!(r#"<path d="{d}" fill="{fill}"/>"#)
    };
    let letter = |color: ManaColor| color.letter().to_string();
    match symbol.kind() {
        SymbolKind::Color(color) => {
            let code = letter(color);
            body += &disc(circle(color));
            body += &glyph_svg(&code, 50., 50., 100. * glyph_share(&code), INK);
        }
        SymbolKind::Hybrid(a, b) => {
            body += &half(circle(a), true);
            body += &half(circle(b), false);
            body += &glyph_svg(&letter(a), 31., 31., 42., INK);
            body += &glyph_svg(&letter(b), 69., 69., 42., INK);
        }
        SymbolKind::TwoHybrid(color) => {
            body += &half(GENERIC, true);
            body += &half(circle(color), false);
            body += &glyph_svg("2", 31., 31., 40., INK);
            body += &glyph_svg(&letter(color), 69., 69., 42., INK);
        }
        SymbolKind::Phyrexian(color) => {
            body += &disc(circle(color));
            body += &glyph_svg("P", 50., 50., 100. * glyph_share("P"), INK);
        }
        SymbolKind::PhyrexianHybrid(a, b) => {
            body += &half(circle(a), true);
            body += &half(circle(b), false);
            body += &glyph_svg("P", 31., 31., 40., INK);
            body += &glyph_svg("P", 69., 69., 40., INK);
        }
        SymbolKind::Untap => {
            body += &disc("#1a1716");
            body += &glyph_svg("Q", 50., 50., 70., "#fdfbf6");
        }
        SymbolKind::Energy => {
            body += &glyph_svg("E", 50., 50., 92., INK);
        }
        SymbolKind::Generic(_)
        | SymbolKind::Variable(_)
        | SymbolKind::Colorless
        | SymbolKind::Snow
        | SymbolKind::Tap
        | SymbolKind::Other => {
            body += &disc(GENERIC);
            body += &glyph_svg(&symbol.0, 50., 50., 100. * glyph_share(&symbol.0), INK);
        }
    }
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" width="100" height="100">{body}</svg>"#)
}

/// A basic land's big symbol, as printed: the color's emblem alone, in
/// the color (white, blue, black, red, green, measured on the Dominaria
/// United basics), with a soft shadow below it. The SVG is the emblem's
/// shape: 100 units tall.
pub fn land_symbol_svg(color: ManaColor) -> String {
    let (fill, rim) = match color {
        ManaColor::White => ("#f4f3f8", "#9a958c"),
        ManaColor::Blue => ("#3a62b8", "#2b4f9c"),
        ManaColor::Black => ("#1b1916", "#0d0c0a"),
        ManaColor::Red => ("#c92a2f", "#8f1d22"),
        ManaColor::Green => ("#317349", "#245a38"),
    };
    let code = color.letter().to_string();
    let Some(outline) = glyph(&code).and_then(outline) else { return String::new() };
    let b = outline.bbox;
    let (w, h) = ((b.x_max - b.x_min) as f32, (b.y_max - b.y_min) as f32);
    // The emblem 86 units tall, room round it for the shadow.
    let k = 86. / h;
    let width = (w * k + 14.).round();
    let (cx, cy) = (width / 2. - 1., 49.);
    let glyph = |dx: f32, dy: f32, attrs: &str| {
        format!(
            r#"<path {attrs} d="{}" transform="translate({} {}) scale({k} {}) translate({} {})"/>"#,
            outline.path,
            cx + dx,
            cy + dy,
            -k,
            -(b.x_min as f32 + w / 2.),
            -(b.y_min as f32 + h / 2.)
        )
    };
    let shadow = glyph(2.5, 3.5, r##"fill="#000000" fill-opacity="0.45" filter="url(#s)""##);
    let body = glyph(0., 0., &format!(r#"fill="{fill}" stroke="{rim}" stroke-width="{}""#, 0.8 / k));
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} 100" width="{width}" height="100"><defs><filter id="s" x="-20%" y="-20%" width="140%" height="140%"><feGaussianBlur stdDeviation="1.6"/></filter></defs>{shadow}{body}</svg>"#
    )
}

/// Whether `symbol`'s SVG changes with `bold`.
pub fn has_thin_glyph(symbol: &Symbol) -> bool {
    symbol_svg(symbol, 0.) != symbol_svg(symbol, 3.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glyphs_exist_for_the_common_symbols() {
        for code in ["W", "U", "B", "R", "G", "C", "X", "S", "T", "Q", "P", "E", "1", "10", "16"] {
            assert!(glyph(code).and_then(outline).is_some(), "{code}");
        }
    }

    #[test]
    fn title_ink_stays_clear_of_the_rim_even_on_two_digit_costs() {
        use resvg::tiny_skia::{Pixmap, Transform};

        for code in super::super::symbol_codes() {
            let symbol = Symbol(code.clone());
            for bold in [0., 3.] {
                let Some(svg) = cost_svg(&symbol, bold) else { continue };
                let tree = resvg::usvg::Tree::from_str(&svg, &Default::default()).unwrap();
                let mut pixmap = Pixmap::new(200, 200).unwrap();
                resvg::render(&tree, Transform::from_scale(2., 2.), &mut pixmap.as_mut());
                // A 100 px radius with at least 4 px of background around the ink.
                for (i, p) in pixmap.pixels().iter().enumerate() {
                    if p.alpha() > 127 && p.red() < 80 {
                        let x = (i % 200) as f32 - 99.5;
                        let y = (i / 200) as f32 - 99.5;
                        assert!(x.hypot(y) < 96., "{code} at stroke {bold} touches the rim");
                    }
                }
            }
        }
    }

    #[test]
    fn thin_glyphs_get_bolder() {
        assert!(has_thin_glyph(&Symbol("T".into())));
        assert!(!has_thin_glyph(&Symbol("R".into())));
        assert!(symbol_svg(&Symbol("W/U".into()), 0.).contains("<path"));
    }
}
