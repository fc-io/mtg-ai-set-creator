//! The set symbol at the right of the type line, in the rarity's colours
//! with a dark outline, as printed: the set's own symbol (an SVG named by
//! `symbol = "path.svg"` in set.toml, or a card's `set_symbol` ending in
//! `.svg`) drawn as a silhouette, or else a cut gem.

use std::path::{Path, PathBuf};

use card::{Card, Rarity, SetMeta};
use resvg::tiny_skia::{FillRule, Mask, MaskType, Paint, PathBuilder, Pixmap, Transform};
use resvg::usvg;

use crate::canvas::{Canvas, gradient, rgb, rgba, solid};
use crate::layout::{Box2, SetSymbol};

/// The symbol file a card uses, relative to the set's folder, if any.
pub fn symbol_path(card: &Card, set: &SetMeta) -> Option<String> {
    let own = card
        .set_symbol
        .as_deref()
        .map(str::trim)
        .filter(|s| s.to_ascii_lowercase().ends_with(".svg"));
    let set = set.extra.get("symbol").and_then(|v| v.as_str()).map(str::trim);
    own.or(set).filter(|s| !s.is_empty()).map(str::to_string)
}

/// The rarity's fill: black, silver, gold, orange-red, purple; and the
/// outline round it.
fn rarity_paint(rarity: Rarity, b: Box2) -> (Paint<'static>, u32) {
    let (stops, outline): (&[(f32, u32)], u32) = match rarity {
        Rarity::Common => (&[(0., 0x2a2a2a), (1., 0x050505)], 0xe8e4dc),
        Rarity::Uncommon => (
            &[(0., 0x5d7480), (0.45, 0xe4eff4), (0.55, 0xc4d4dc), (1., 0x5d7480)],
            0x0a0a0a,
        ),
        Rarity::Rare => (
            &[(0., 0x8a6a22), (0.45, 0xf4dc94), (0.55, 0xdcbc68), (1., 0x8a6a22)],
            0x0a0a0a,
        ),
        Rarity::Mythic => (
            &[(0., 0xb2260e), (0.45, 0xf9b03a), (0.55, 0xee8a26), (1., 0xb2260e)],
            0x0a0a0a,
        ),
        Rarity::Special => (
            &[(0., 0x4a1f5e), (0.45, 0xc39bd8), (0.55, 0xa478bd), (1., 0x4a1f5e)],
            0x0a0a0a,
        ),
    };
    (gradient((b.x, b.y), (b.right(), b.bottom()), stops), outline)
}

fn load_svg(path: &Path) -> Option<usvg::Tree> {
    let data = std::fs::read(path).ok()?;
    let opts = usvg::Options {
        resources_dir: path.parent().map(PathBuf::from),
        ..Default::default()
    };
    usvg::Tree::from_data(&data, &opts).ok()
}

/// Draws the symbol right-aligned at `spec.right`, centred on
/// `spec.center_y`, and returns its left edge.
pub fn draw(canvas: &mut Canvas, spec: &SetSymbol, card: &Card, set: &SetMeta, root: &Path) -> f32 {
    let tree = symbol_path(card, set).and_then(|path| load_svg(&root.join(path)));
    match tree {
        Some(tree) => draw_svg(canvas, spec, &tree, card.rarity()),
        None => draw_gem(canvas, spec, card.rarity()),
    }
}

/// The SVG's shape, scaled to fit, filled with the rarity's colours.
fn draw_svg(canvas: &mut Canvas, spec: &SetSymbol, tree: &usvg::Tree, rarity: Rarity) -> f32 {
    let s = canvas.s;
    let size = tree.size();
    let k = (spec.height / size.height()).min(spec.max_width / size.width());
    let (w, h) = (size.width() * k, size.height() * k);
    let b = Box2 {
        x: spec.right - w,
        y: spec.center_y - h / 2.,
        w,
        h,
    };
    // The silhouette in a small pixmap round it, in physical pixels.
    let pad = 4.;
    let (ox, oy) = (((b.x - pad) * s).floor(), ((b.y - pad) * s).floor());
    let cw = ((b.w + 2. * pad) * s).ceil() as u32 + 1;
    let ch = ((b.h + 2. * pad) * s).ceil() as u32 + 1;
    let mut shape = Pixmap::new(cw, ch).expect("the symbol has a size");
    let ts = Transform::from_scale(k * s, k * s).post_translate(b.x * s - ox, b.y * s - oy);
    resvg::render(tree, ts, &mut shape.as_mut());
    let mask = Mask::from_pixmap(shape.as_ref(), MaskType::Alpha);
    let (fill, outline) = rarity_paint(rarity, b);
    // The outline: the silhouette nudged round, in the outline's colour.
    let mut spread = Pixmap::new(cw, ch).expect("the symbol has a size");
    let r = (1.8 * s).round() as i32;
    for (dx, dy) in [(-r, 0), (r, 0), (0, -r), (0, r), (-r, -r), (r, r), (-r, r), (r, -r)] {
        spread.draw_pixmap(dx, dy, shape.as_ref(), &Default::default(), Transform::identity(), None);
    }
    let mut edge = Pixmap::new(cw, ch).expect("the symbol has a size");
    edge.fill(rgb(outline));
    edge.apply_mask(&Mask::from_pixmap(spread.as_ref(), MaskType::Alpha));
    // The fill, its gradient placed as on the card.
    let mut filled = Pixmap::new(cw, ch).expect("the symbol has a size");
    let all = crate::canvas::rounded(b.inset(-pad), 0.);
    let to_local = Transform::from_scale(s, s).post_translate(-ox, -oy);
    filled.fill_path(&all, &fill, FillRule::Winding, to_local, None);
    filled.apply_mask(&mask);
    canvas.blit(&edge, ox as i32, oy as i32, None);
    canvas.blit(&filled, ox as i32, oy as i32, None);
    b.x
}

/// A cut gem: a crown above the girdle, a pavilion to a point below, its
/// facets picked out in light and shade.
fn draw_gem(canvas: &mut Canvas, spec: &SetSymbol, rarity: Rarity) -> f32 {
    let h = spec.height * 0.86;
    let w = h * 1.1;
    let (cx, cy) = (spec.right - w / 2. - 2., spec.center_y);
    let (top, girdle, point) = (cy - h * 0.46, cy - h * 0.12, cy + h * 0.5);
    let (left, right) = (cx - w / 2., cx + w / 2.);
    let (table_l, table_r) = (cx - w * 0.27, cx + w * 0.27);
    let poly = |points: &[(f32, f32)]| {
        let mut p = PathBuilder::new();
        p.move_to(points[0].0, points[0].1);
        for (x, y) in &points[1..] {
            p.line_to(*x, *y);
        }
        p.close();
        p.finish().expect("a gem facet is a path")
    };
    let outline = poly(&[(left, girdle), (table_l, top), (table_r, top), (right, girdle), (cx, point)]);
    let b = Box2 {
        x: left,
        y: top,
        w,
        h: point - top,
    };
    let (fill, edge) = rarity_paint(rarity, b);
    canvas.fill(&outline, &fill);
    // Light on the crown's left facets, shade on the pavilion's right.
    let crown_left = poly(&[(left, girdle), (table_l, top), (cx - w * 0.1, girdle)]);
    let table = poly(&[(table_l, top), (table_r, top), (cx + w * 0.1, girdle), (cx - w * 0.1, girdle)]);
    let pavilion_right = poly(&[(cx, girdle), (right, girdle), (cx, point)]);
    let pavilion_mid = poly(&[(cx - w * 0.1, girdle), (cx + w * 0.1, girdle), (cx, point)]);
    canvas.fill(&crown_left, &solid(rgba(0xffffff, 0.3)));
    canvas.fill(&table, &solid(rgba(0xffffff, 0.18)));
    canvas.fill(&pavilion_right, &solid(rgba(0x000000, 0.25)));
    canvas.fill(&pavilion_mid, &solid(rgba(0x000000, 0.1)));
    let mut facets = PathBuilder::new();
    facets.move_to(left, girdle);
    facets.line_to(right, girdle);
    for (from, to) in [
        ((table_l, top), (cx - w * 0.1, girdle)),
        ((table_r, top), (cx + w * 0.1, girdle)),
        ((cx - w * 0.1, girdle), (cx, point)),
        ((cx + w * 0.1, girdle), (cx, point)),
    ] {
        facets.move_to(from.0, from.1);
        facets.line_to(to.0, to.1);
    }
    if let Some(path) = facets.finish() {
        canvas.stroke(&path, rgba(edge, 0.55), 1.);
    }
    canvas.stroke(&outline, rgb(edge), 2.2);
    left
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_set_names_its_symbol() {
        let mut set = SetMeta::default();
        let mut card = Card::named("Bolt");
        assert_eq!(symbol_path(&card, &set), None);
        set.extra.insert("symbol".into(), "symbol.svg".into());
        assert_eq!(symbol_path(&card, &set).as_deref(), Some("symbol.svg"));
        card.set_symbol = Some("own.svg".into());
        assert_eq!(symbol_path(&card, &set).as_deref(), Some("own.svg"));
        // A code isn't a file.
        card.set_symbol = Some("ABC".into());
        assert_eq!(symbol_path(&card, &set).as_deref(), Some("symbol.svg"));
    }

    #[test]
    fn an_svg_symbol_is_drawn_in_the_rarity_colours() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("symbol.svg"),
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" width="100" height="100"><circle cx="50" cy="50" r="45" fill="#123456"/></svg>"##,
        )
        .unwrap();
        let mut set = SetMeta::default();
        set.extra.insert("symbol".into(), "symbol.svg".into());
        let mut card = Card::named("Bolt");
        card.rarity = Some("rare".into());
        let spec = crate::Layout::m15().set_symbol.clone();
        let mut canvas = Canvas::new(744, 1039, 1.);
        let left = draw(&mut canvas, &spec, &card, &set, dir.path());
        assert!((spec.right - left - spec.height).abs() < 0.5, "{left}");
        let p = canvas.pix.pixel((spec.right - spec.height / 2.) as u32, spec.center_y as u32).unwrap();
        // Gold, not the SVG's own blue.
        assert!(p.red() > p.blue() && p.alpha() == 255, "{p:?}");
    }
}
