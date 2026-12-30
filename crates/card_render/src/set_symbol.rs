//! The set symbol at the right of the type line, as printed: the set's own
//! symbol (a card's `set_symbol` ending in `.svg`, an SVG named by
//! `symbol = "path.svg"` in set.toml, or the template's
//! `set-symbol/symbol.svg`, where a set keeps it: `card::set_symbol`)
//! drawn as a silhouette in the rarity's colors inside an outline (the
//! template's `[set_symbol.rarity]`), or else the template's gem for the
//! rarity, drawn as it is. Parts of the SVG with `class="outline"` are
//! drawn in the outline's color, not filled: the lines inside a symbol
//! converted from Magic Set Editor (`mse::symbol::svg`).

use std::path::Path;

pub(crate) mod placement;

use card::{Card, Rarity, SetMeta};
use resvg::tiny_skia::{
    FillRule, GradientStop, LinearGradient, Mask, MaskType, Paint, Pixmap, Point, Shader, SpreadMode, Transform,
};
use resvg::usvg;

use crate::canvas::{Canvas, rgb, rgba};
use crate::layout::{Box2, SetSymbol};
use crate::template::Template;

/// The symbol file a card uses, relative to the set's folder, if any.
pub fn symbol_path(card: &Card, set: &SetMeta) -> Option<String> {
    let own = card.set_symbol.as_deref().map(str::trim).filter(|s| s.to_ascii_lowercase().ends_with(".svg"));
    let set = set.extra.get("symbol").and_then(|v| v.as_str()).map(str::trim);
    // A path that leaves the set (`..`, a full path) names no symbol of it.
    own.or(set).filter(|s| card::paths::is_inside(s)).map(str::to_string)
}

/// The rarity's fill, a gradient across `b`, and the outline round it.
fn rarity_paint(template: &Template, rarity: Rarity, b: Box2) -> (Paint<'static>, u32) {
    let colors = &template.manifest.set_symbol.rarity;
    let paint = match rarity {
        Rarity::Common => &colors.common,
        Rarity::Uncommon => &colors.uncommon,
        Rarity::Rare => &colors.rare,
        Rarity::Mythic => &colors.mythic,
        Rarity::Special => &colors.special,
    };
    let n = paint.fill.len().max(2) as f32 - 1.;
    let stops = paint
        .fill
        .iter()
        .enumerate()
        .map(|(i, color)| {
            let at = paint.stops.get(i).copied().unwrap_or(i as f32 / n);
            GradientStop::new(at, rgba(color.rgb, color.alpha))
        })
        .collect();
    let shader = LinearGradient::new(
        Point::from_xy(b.x, b.y),
        Point::from_xy(b.right(), b.bottom()),
        stops,
        SpreadMode::Pad,
        Transform::identity(),
    )
    .unwrap_or_else(|| Shader::SolidColor(rgba(paint.fill.first().map_or(0, |c| c.rgb), 1.)));
    let fill = Paint { shader, anti_alias: true, ..Paint::default() };
    (fill, paint.outline.rgb)
}

/// The class of an SVG symbol's parts drawn in the outline's color.
const OUTLINE_CLASS: &str = "outline";

/// An SVG symbol: all of it, and, when it has parts of
/// [`OUTLINE_CLASS`], the rest without them (the part filled).
fn load_svg(path: &Path) -> Option<(usvg::Tree, Option<usvg::Tree>)> {
    let data = card::platform::read_regular(path).ok()?;
    let all = usvg::Tree::from_data(&data, &crate::template::svg_options(path.parent())).ok()?;
    Some((all, fill_only(&data, path.parent())))
}

fn fill_only(data: &[u8], folder: Option<&Path>) -> Option<usvg::Tree> {
    if !String::from_utf8_lossy(data).contains(&format!("class=\"{OUTLINE_CLASS}\"")) {
        return None;
    }
    let style_sheet = Some(format!(".{OUTLINE_CLASS} {{ display: none }}"));
    usvg::Tree::from_data(data, &usvg::Options { style_sheet, ..crate::template::svg_options(folder) }).ok()
}

/// Draws the symbol right-aligned at `spec.right`, centered on
/// `spec.center_y`, and returns its left edge.
pub fn draw(
    canvas: &mut Canvas,
    template: &Template,
    spec: &SetSymbol,
    card: &Card,
    set: &SetMeta,
    root: &Path,
) -> f32 {
    // Scale a set-wide symbol within the layout. Card-specific drawings
    // and the per-card template parts handled by type_line keep their fit.
    let own = card.set_symbol.as_deref().is_some_and(|s| {
        let s = s.trim();
        s.to_ascii_lowercase().ends_with(".svg") && card::paths::is_inside(s)
    });
    let factor = if own { 1. } else { card::set_symbol::appearance::percent(set) as f32 / 100. };
    let scaled = SetSymbol { height: spec.height * factor, max_width: spec.max_width * factor, ..spec.clone() };
    let spec = &scaled;
    if let Some((tree, fill)) = symbol_path(card, set).and_then(|path| load_svg(&root.join(path))) {
        return draw_svg(canvas, template, spec, &tree, fill.as_ref(), card.rarity(), factor);
    }
    let symbol = &template.manifest.set_symbol.symbol;
    if let Some(tree) = template.has(symbol).then(|| template.svg(symbol)).flatten() {
        let fill = template.symbol_fill.get_or_init(|| {
            let path = root.join(crate::template::DIR).join(symbol);
            fill_only(&template.file_bytes(symbol)?, path.parent())
        });
        return draw_svg(canvas, template, spec, &tree, fill.as_ref(), card.rarity(), factor);
    }
    let gem = template.manifest.set_symbol.gem.replace("{rarity}", card.rarity().name());
    match template.svg(&gem) {
        Some(tree) => draw_tree(canvas, spec, &tree),
        None => spec.right,
    }
}

/// The SVG at `svg` drawn as a regular card of the set at `root` draws
/// it for `rarity` (the template's colors and outline), alone on a
/// transparent image `scale` times the size it has on the card (a card
/// 744 pixels wide): what the symbol's Preview shows.
pub fn preview(root: &Path, svg: &Path, rarity: Rarity, scale: f32) -> Option<image::RgbaImage> {
    let template = Template::for_set(root);
    let (tree, fill) = load_svg(svg)?;
    let card = template.layout_named("m15").set_symbol.clone();
    let size = tree.size();
    let k = (card.height / size.height()).min(card.max_width / size.width());
    // Room for the outline round it.
    let pad = 6.;
    let (w, h) = (size.width() * k + 2. * pad, size.height() * k + 2. * pad);
    let spec = SetSymbol { right: w - pad, center_y: h / 2., ..card };
    let mut canvas = Canvas::new(w.ceil() as u32, h.ceil() as u32, scale);
    draw_svg(&mut canvas, &template, &spec, &tree, fill.as_ref(), rarity, 1.);
    placement::swatch(&canvas.pix)
}

/// The template's fallback gem, as drawn on a card without an SVG.
pub fn gem_preview(root: &Path, rarity: Rarity, scale: f32) -> Option<image::RgbaImage> {
    let template = Template::for_set(root);
    let gem = template.manifest.set_symbol.gem.replace("{rarity}", rarity.name());
    let tree = template.svg(&gem)?;
    let card = template.layout_named("m15").set_symbol.clone();
    let (b, _) = fit(&card, &tree);
    let spec = SetSymbol { right: b.w + 6., center_y: b.h / 2. + 6., ..card };
    let mut canvas = Canvas::new((b.w + 12.).ceil() as u32, (b.h + 12.).ceil() as u32, scale);
    draw_tree(&mut canvas, &spec, &tree);
    placement::swatch(&canvas.pix)
}

/// Where an SVG goes: scaled to the symbol's height (or its widest),
/// right-aligned, and the scale.
fn fit(spec: &SetSymbol, tree: &usvg::Tree) -> (Box2, f32) {
    let size = tree.size();
    let k = (spec.height / size.height()).min(spec.max_width / size.width());
    let (w, h) = (size.width() * k, size.height() * k);
    let b = Box2 { x: spec.right - w, y: spec.center_y - h / 2., w, h };
    (b, k)
}

/// The SVG as it is, in its own colors.
fn draw_tree(canvas: &mut Canvas, spec: &SetSymbol, tree: &usvg::Tree) -> f32 {
    let s = canvas.s;
    let (b, k) = fit(spec, tree);
    let ts = Transform::from_scale(k * s, k * s).post_translate(b.x * s, b.y * s);
    resvg::render(tree, ts, &mut canvas.pix.as_mut());
    b.x
}

/// The SVG's shape, scaled to fit, filled with the rarity's colors, in
/// an outline; `fill` (the SVG without its outline parts), if given, is
/// the part filled, the rest of the shape drawn in the outline's color.
fn draw_svg(
    canvas: &mut Canvas,
    template: &Template,
    spec: &SetSymbol,
    tree: &usvg::Tree,
    fill: Option<&usvg::Tree>,
    rarity: Rarity,
    factor: f32,
) -> f32 {
    let s = canvas.s;
    let (b, k) = fit(spec, tree);
    // The silhouette in a small pixmap round it, in physical pixels.
    let pad = 4.;
    let (ox, oy) = (((b.x - pad) * s).floor(), ((b.y - pad) * s).floor());
    let cw = ((b.w + 2. * pad) * s).ceil() as u32 + 1;
    let ch = ((b.h + 2. * pad) * s).ceil() as u32 + 1;
    let mut shape = Pixmap::new(cw, ch).expect("the symbol has a size");
    let ts = Transform::from_scale(k * s, k * s).post_translate(b.x * s - ox, b.y * s - oy);
    resvg::render(tree, ts, &mut shape.as_mut());
    let mask = match fill {
        Some(fill) => {
            let mut filled = Pixmap::new(cw, ch).expect("the symbol has a size");
            resvg::render(fill, ts, &mut filled.as_mut());
            Mask::from_pixmap(filled.as_ref(), MaskType::Alpha)
        }
        None => Mask::from_pixmap(shape.as_ref(), MaskType::Alpha),
    };
    let (fill, outline) = rarity_paint(template, rarity, b);
    // The outline: the silhouette nudged round, in the outline's color
    // (and the silhouette itself, under the fill: its outline parts).
    let mut spread = Pixmap::new(cw, ch).expect("the symbol has a size");
    let r = (1.8 * s * factor).round().max(1.) as i32;
    for (dx, dy) in [(0, 0), (-r, 0), (r, 0), (0, -r), (0, r), (-r, -r), (r, r), (-r, r), (r, -r)] {
        crate::over::draw(&mut spread, &shape, dx, dy, 1.);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaling_changes_the_space_used_by_a_set_but_not_card_overrides() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("wide.svg"),r#"<svg xmlns="http://www.w3.org/2000/svg" width="300" height="100"><rect width="300" height="100"/></svg>"#).unwrap();
        let template = Template::builtin();
        let spec = &template.regular.set_symbol;
        let draw_at = |size: i64, file: bool, own: bool| {
            let mut set = SetMeta::default();
            set.extra.insert("symbol_size".into(), size.into());
            if file {
                set.extra.insert("symbol".into(), "wide.svg".into());
            }
            let mut card = Card::named("Moon");
            if own {
                card.set_symbol = Some("wide.svg".into());
            }
            let mut canvas = Canvas::new(744, 1039, 1.);
            let left = draw(&mut canvas, &template, spec, &card, &set, root);
            (spec.right - left, canvas.pix)
        };
        for file in [true, false] {
            let (full, _) = draw_at(100, file, false);
            let (small, _) = draw_at(75, file, false);
            assert!((small - full * 0.75).abs() < 0.01);
        }
        let (width, full) = draw_at(100, true, true);
        assert_eq!(width, spec.max_width);
        assert_eq!(draw_at(50, true, true).1.data(), full.data());
    }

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
        let left = draw(&mut canvas, &Template::builtin(), &spec, &card, &set, dir.path());
        assert!((spec.right - left - spec.height).abs() < 0.5, "{left}");
        let p = canvas.pix.pixel((spec.right - spec.height / 2.) as u32, spec.center_y as u32).unwrap();
        // Gold, not the SVG's own blue.
        assert!(p.red() > p.blue() && p.alpha() == 255, "{p:?}");
    }
}

#[cfg(test)]
mod outline_tests {
    use super::*;

    #[test]
    fn outline_parts_are_drawn_in_the_outline_colour() {
        let dir = tempfile::tempdir().unwrap();
        // A gold rare: a bar across the symbol is outline, not fill.
        std::fs::write(
            dir.path().join("symbol.svg"),
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" width="100" height="100"><rect x="0" y="0" width="100" height="40" fill="#000"/><rect x="0" y="60" width="100" height="40" fill="#000"/><rect class="outline" x="0" y="40" width="100" height="20" fill="#444"/></svg>"##,
        )
        .unwrap();
        let mut set = SetMeta::default();
        set.extra.insert("symbol".into(), "symbol.svg".into());
        let mut card = Card::named("Bolt");
        card.rarity = Some("rare".into());
        let spec = crate::Layout::m15().set_symbol.clone();
        let mut canvas = Canvas::new(744, 1039, 2.);
        draw(&mut canvas, &Template::builtin(), &spec, &card, &set, dir.path());
        let x = ((spec.right - spec.height / 2.) * 2.) as u32;
        let top = spec.center_y - spec.height / 2.;
        let at = |share: f32| canvas.pix.pixel(x, ((top + spec.height * share) * 2.) as u32).unwrap();
        let (fill, line) = (at(0.2), at(0.5));
        assert!(fill.red() > fill.blue() + 40 && fill.alpha() == 255, "gold: {fill:?}");
        assert!(line.alpha() == 255 && line.red() < 80 && line.green() < 80, "the outline's color: {line:?}");
        let target = dir.path().join(card::set_symbol::TEMPLATE_SYMBOL);
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::copy(dir.path().join("symbol.svg"), &target).unwrap();
        let mut imported = Canvas::new(744, 1039, 2.);
        draw(&mut imported, &Template::for_set(dir.path()), &spec, &card, &SetMeta::default(), dir.path());
        assert!(canvas.pix.data() == imported.pix.data(), "MSE symbols keep their internal outlines in the template");
    }
}

#[cfg(test)]
mod preview_tests {
    use super::*;

    #[test]
    fn the_preview_draws_each_rarity_in_its_colours() {
        let dir = tempfile::tempdir().unwrap();
        let svg = dir.path().join("symbol.svg");
        std::fs::write(
            &svg,
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" width="100" height="100"><circle cx="50" cy="50" r="45" fill="#123456"/></svg>"##,
        )
        .unwrap();
        let centre = |rarity| {
            let image = preview(dir.path(), &svg, rarity, 3.).unwrap();
            assert!(image.height() > 120, "{}", image.height());
            // Transparent round it.
            assert_eq!(image.get_pixel(0, 0).0[3], 0);
            image.get_pixel(image.width() / 2, image.height() / 2).0
        };
        let (common, rare) = (centre(Rarity::Common), centre(Rarity::Rare));
        assert!(common[0] < 60 && common[3] == 255, "black: {common:?}");
        assert!(rare[0] > rare[2] + 40 && rare[3] == 255, "gold: {rare:?}");
        assert_ne!(centre(Rarity::Mythic), centre(Rarity::Special));
        assert!(preview(dir.path(), &dir.path().join("none.svg"), Rarity::Common, 1.).is_none());
    }
}

#[cfg(test)]
mod gem_tests {
    use super::*;

    #[test]
    fn without_a_symbol_the_rarity_gem_is_drawn() {
        let spec = crate::Layout::m15().set_symbol.clone();
        let mut card = Card::named("Bolt");
        card.rarity = Some("mythic".into());
        let mut canvas = Canvas::new(744, 1039, 1.);
        let left = draw(&mut canvas, &Template::builtin(), &spec, &card, &SetMeta::default(), Path::new("."));
        assert!(left < spec.right - 30., "{left}");
        let p = canvas.pix.pixel((spec.right - 20.) as u32, spec.center_y as u32).unwrap();
        assert!(p.red() > p.blue() && p.alpha() > 200, "orange-red: {p:?}");
    }
}
