//! Mana symbols, drawn as SVG and rasterised with resvg: our own coloured
//! circles, with the glyphs of the Mana font (andrewgioia/mana, OFL) on
//! top. Rasterised symbols are cached by symbol, size and shadow.

use std::collections::HashMap;
use std::fmt::Write;
use std::sync::{LazyLock, Mutex};

use card::mana::{ManaColor, Symbol, SymbolKind};
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg;

use crate::text::MANA_FONT;

/// Circle colours, as printed.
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

/// `<path>` for the glyph of `code`, centred on (`cx`, `cy`) and scaled so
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
        format!(
            r#" stroke="{fill}" stroke-width="{}" stroke-linejoin="round""#,
            bold / k
        )
    } else {
        String::new()
    };
    format!(
        r#"<path fill="{fill}"{stroke} d="{}" transform="translate({cx} {cy}) scale({k} {}) translate({} {})"/>"#,
        outline.path, -k, -bx, -by
    )
}

/// How big a glyph sits in its circle, as a share of the diameter: numbers
/// and letters a little smaller than the colour emblems.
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

/// The symbol as an SVG on a 100 × 100 view box (plus room for the
/// shadow). Costs have a drop shadow; symbols in rules text (`shadow`
/// false) get a thin dark rim to stand out from the text box. Line-drawn
/// glyphs (C, T, Q, numbers, letters) are emboldened by `bold` units, so
/// they stay legible when small.
pub fn symbol_svg(symbol: &Symbol, shadow: bool, bold: f32) -> String {
    let mut body = String::new();
    let glyph_svg = |code: &str, cx: f32, cy: f32, size: f32, fill: &str| {
        let thin = !matches!(code, "W" | "U" | "B" | "R" | "G" | "S" | "E");
        glyph_svg(code, cx, cy, size, fill, if thin { bold } else { 0. })
    };
    let disc = |fill: &str| format!(r#"<circle cx="50" cy="50" r="50" fill="{fill}"/>"#);
    let half = |fill: &str, first: bool| {
        // Split along the top-right to bottom-left diagonal.
        let d = if first {
            "M85.36 14.64 A50 50 0 0 0 14.64 85.36 Z"
        } else {
            "M85.36 14.64 A50 50 0 0 1 14.64 85.36 Z"
        };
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
    // The view box leaves room for the shadow below and to the left.
    let round = symbol.kind() != SymbolKind::Energy;
    let shadow_svg = if shadow && round {
        r##"<circle cx="47" cy="58" r="50" fill="#000"/>"##
    } else {
        ""
    };
    if !shadow && round {
        body += r##"<circle cx="50" cy="50" r="48.5" fill="none" stroke="#000" stroke-opacity="0.45" stroke-width="3"/>"##;
    }
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-4 0 108 110" width="108" height="110">{shadow_svg}{body}</svg>"#
    )
}

/// The view box's padding around the 100-unit circle: left, top, right,
/// bottom.
const PAD: (f32, f32, f32, f32) = (4., 0., 4., 10.);

type Key = (String, u32, bool);
static CACHE: LazyLock<Mutex<HashMap<Key, Pixmap>>> = LazyLock::new(Default::default);

/// The symbol rasterised with a circle of `diameter` physical pixels;
/// returns the pixmap and the circle's top left within it.
pub fn render(symbol: &Symbol, diameter: f32, shadow: bool) -> (Pixmap, (f32, f32)) {
    let k = diameter / 100.;
    let origin = (PAD.0 * k, PAD.1 * k);
    let key = (symbol.0.clone(), (diameter * 64.).round() as u32, shadow);
    if let Some(pixmap) = CACHE.lock().unwrap().get(&key) {
        return (pixmap.clone(), origin);
    }
    // Rules text's symbols are small at 1×: thicken thin glyphs there.
    let bold = if shadow {
        0.
    } else {
        3. * ((56. - diameter) / 28.).clamp(0., 1.)
    };
    let svg = symbol_svg(symbol, shadow, bold);
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default()).expect("symbol SVGs parse");
    let w = ((100. + PAD.0 + PAD.2) * k).ceil() as u32;
    let h = ((100. + PAD.1 + PAD.3) * k).ceil() as u32;
    let mut pixmap = Pixmap::new(w.max(1), h.max(1)).expect("a symbol has a size");
    // The view box already starts at the padding's corner.
    resvg::render(&tree, Transform::from_scale(k, k), &mut pixmap.as_mut());
    CACHE.lock().unwrap().insert(key, pixmap.clone());
    (pixmap, origin)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_renders() {
        for code in [
            "W", "U", "B", "R", "G", "C", "X", "S", "T", "Q", "E", "0", "7", "12", "20", "W/U",
            "2/R", "G/P", "B/G/P", "H",
        ] {
            let (pixmap, _) = render(&Symbol(code.into()), 35., true);
            let painted = pixmap.pixels().iter().filter(|p| p.alpha() > 0).count();
            assert!(painted > 400, "{code}: {painted}");
        }
    }

    #[test]
    fn glyphs_exist_for_the_common_symbols() {
        for code in [
            "W", "U", "B", "R", "G", "C", "X", "S", "T", "Q", "P", "E", "1", "10", "16",
        ] {
            assert!(glyph(code).and_then(outline).is_some(), "{code}");
        }
    }
}
