//! Real MSE set symbols (`tests/fixtures/symbols/`): each reads, draws as
//! an SVG resvg renders (a shape where the symbol is, its box filled
//! about as MSE's is), goes out to MSE and back, and an SVG made from
//! scratch goes out as an MSE symbol that draws the same.
//! `MSE_SYMBOL_PNG=<dir>` writes each drawing there to look at.

use std::path::{Path, PathBuf};

use mse::symbol::{self, from_svg, svg};
use resvg::{tiny_skia, usvg};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/symbols").join(name)
}

const SYMBOLS: [&str; 4] =
    ["monster-hunter.mse-symbol", "godspine.mse-symbol", "card-coliseum.mse-symbol", "mse-survivor-6.mse-symbol"];

/// The SVG drawn `height` pixels tall: (pixmap, opaque share of its
/// pixels, the opaque pixels' box as shares of the width and height).
fn draw(svg: &str, height: u32) -> (tiny_skia::Pixmap, f32, [f32; 4]) {
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default()).unwrap();
    let k = height as f32 / tree.size().height();
    let width = (tree.size().width() * k).ceil() as u32;
    let mut pix = tiny_skia::Pixmap::new(width, height).unwrap();
    resvg::render(&tree, tiny_skia::Transform::from_scale(k, k), &mut pix.as_mut());
    let (mut n, mut b) = (0, [u32::MAX, u32::MAX, 0, 0]);
    for y in 0..height {
        for x in 0..width {
            if pix.pixel(x, y).unwrap().alpha() > 128 {
                n += 1;
                b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
            }
        }
    }
    let share = n as f32 / (width * height) as f32;
    let bounds = [
        b[0] as f32 / width as f32,
        b[1] as f32 / height as f32,
        b[2] as f32 / width as f32,
        b[3] as f32 / height as f32,
    ];
    (pix, share, bounds)
}

fn save(pix: &tiny_skia::Pixmap, name: &str) {
    if let Some(dir) = std::env::var_os("MSE_SYMBOL_PNG") {
        std::fs::create_dir_all(&dir).unwrap();
        pix.save_png(Path::new(&dir).join(format!("{name}.png"))).unwrap();
    }
}

#[test]
fn real_symbols_draw() {
    for name in SYMBOLS {
        let text = std::fs::read_to_string(fixture(name)).unwrap();
        let symbol = symbol::parse(&text).unwrap_or_else(|err| panic!("{name}: {err}"));
        assert!(symbol.shape_count() >= 4, "{name}");
        let svg = svg::to_svg(&symbol, Some(&text)).unwrap();
        let (pix, share, bounds) = draw(&svg, 200);
        save(&pix, name);
        // A symbol, not a speck or a block: a fair share of its box, and
        // reaching near each edge of it (the view box is its bounds).
        assert!((0.15..0.95).contains(&share), "{name}: {share}");
        assert!(bounds[0] < 0.1 && bounds[1] < 0.1 && bounds[2] > 0.9 && bounds[3] > 0.9, "{name}: {bounds:?}");
        // The MSE text comes back for export while the SVG is as made.
        assert_eq!(svg::original(&svg).as_deref(), Some(text.as_str()), "{name}");
    }
}

#[test]
fn real_symbols_use_their_combine_modes() {
    // Godspine: overlapping ellipses on a merged shape, with border shapes.
    let text = std::fs::read_to_string(fixture("godspine.mse-symbol")).unwrap();
    let svg = svg::to_svg(&symbol::parse(&text).unwrap(), None).unwrap();
    assert!(svg.contains("class=\"outline\""));
    let fill_only = svg.replace("<use class=\"outline\"", "<use display=\"none\" class=\"outline\"");
    let (_, all, _) = draw(&svg, 200);
    let (_, fill, _) = draw(&fill_only, 200);
    assert!(fill < all - 0.01, "the lines inside it are outline: {fill} vs {all}");
    // Monster Hunter's subtracts cut holes in it.
    let text = std::fs::read_to_string(fixture("monster-hunter.mse-symbol")).unwrap();
    let symbol = symbol::parse(&text).unwrap();
    let svg = svg::to_svg(&symbol, None).unwrap();
    assert!(svg.matches("<mask").count() >= 2);
}

#[test]
fn symbols_go_out_to_mse_and_back() {
    // An MSE symbol written and read again is the same symbol.
    for name in SYMBOLS {
        let symbol = symbol::parse(&std::fs::read_to_string(fixture(name)).unwrap()).unwrap();
        assert_eq!(symbol::parse(&symbol.write()).unwrap(), symbol, "{name}");
    }
    // An SVG drawn by hand goes out as MSE parts that draw the same shape.
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">
        <path fill="#000" d="M50 5 C80 5 95 30 95 50 C95 80 70 95 50 95 C20 95 5 70 5 50 C5 20 30 5 50 5 Z M50 35 L65 65 L35 65 Z"/>
    </svg>"##;
    let (symbol, warnings) = from_svg::from_svg(svg);
    assert!(warnings.is_empty(), "{warnings:?}");
    let symbol = symbol.unwrap();
    let again = svg::to_svg(&symbol::parse(&symbol.write()).unwrap(), None).unwrap();
    let (pix, share, bounds) = draw(&again, 200);
    save(&pix, "round-trip");
    // A disc (π/4 of its box) less the triangle.
    assert!((0.62..0.76).contains(&share), "{share}");
    assert!(bounds[0] < 0.05 && bounds[2] > 0.95, "{bounds:?}");
    // The triangle is a hole.
    assert_eq!(pix.pixel(100, 120).unwrap().alpha(), 0);
    assert_eq!(pix.pixel(100, 40).unwrap().alpha(), 255);
}
