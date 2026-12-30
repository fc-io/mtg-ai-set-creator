//! Mana symbols, from the template's SVGs (`symbols/<code>.svg`, bolder
//! ones for small sizes in `symbols/small/`, larger glyphs for title costs
//! in `symbols/cost/`), rasterized with resvg. Costs
//! get a shadow of the symbol's shape, symbols in rules text a dark rim
//! inside its edge (the template's `cost_shadow` and `text_rim`).
//! Rasterized symbols are cached per template by symbol, size and kind.

use std::sync::Arc;

use card::mana::Symbol;
use resvg::tiny_skia::{FilterQuality, Mask, MaskType, Pixmap, PixmapPaint, Transform};
use resvg::usvg;

use crate::canvas::rgba;
use crate::template::Template;

/// A symbol's file name without `.svg`: its code in lower case without
/// slashes (`W/U` → `wu`, `2/R` → `2r`, `G/P` → `gp`, `∞` → `infinity`).
pub fn file_stem(code: &str) -> String {
    match code {
        "∞" => "infinity".into(),
        "½" => "half".into(),
        _ => code.to_lowercase().replace('/', ""),
    }
}

/// The default template's SVG of `symbol` as text, for drawing it outside
/// a card (the agent chat): the bolder small version when `bold` > 0. The
/// shadow costs have on cards is left out.
pub fn symbol_svg(symbol: &Symbol, _shadow: bool, bold: f32) -> String {
    let template = Template::builtin();
    let dir = &template.manifest.symbols.dir;
    let stem = file_stem(&symbol.0);
    let mut files = vec![format!("{dir}/{stem}.svg"), format!("{dir}/blank.svg")];
    if bold > 0. {
        files.insert(0, format!("{dir}/small/{stem}.svg"));
    }
    files
        .iter()
        .find_map(|rel| crate::template::builtin_file(rel))
        .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
        .unwrap_or_default()
}

/// Try the title artwork for costs, then the regular symbol, preferring
/// the small version of each below `small_below` pixels. Hybrids work in
/// either order; a missing symbol gets the blank disc.
fn tree(template: &Template, code: &str, diameter: f32, cost: bool) -> Option<Arc<usvg::Tree>> {
    let spec = &template.manifest.symbols;
    let stem = file_stem(code);
    let mut stems = vec![stem.clone()];
    let parts: Vec<&str> = code.split('/').collect();
    if parts.len() == 2 {
        stems.push(file_stem(&format!("{}/{}", parts[1], parts[0])));
    }
    let small = diameter < spec.small_below;
    for stem in &stems {
        let dir = &spec.dir;
        let paths = [
            (cost && small).then(|| format!("{dir}/cost/small/{stem}.svg")),
            cost.then(|| format!("{dir}/cost/{stem}.svg")),
            small.then(|| format!("{dir}/small/{stem}.svg")),
            Some(format!("{dir}/{stem}.svg")),
        ];
        let candidates = paths.iter().flatten();
        // A set's custom symbol must not be hidden by a new stock cost.
        // A dedicated cost override is more specific still.
        if cost
            && let Some(tree) =
                candidates.clone().filter(|rel| template.overrides(rel)).find_map(|rel| template.svg(rel))
        {
            return Some(tree);
        }
        if let Some(tree) = candidates.filter(|rel| template.has(rel)).find_map(|rel| template.svg(rel)) {
            return Some(tree);
        }
    }
    template.svg(&format!("{}/blank.svg", spec.dir))
}

/// The room round the symbol for its shadow, as a share of its size:
/// left, top, right, bottom.
fn padding(template: &Template) -> [f32; 4] {
    let [dx, dy] = template.manifest.symbols.cost_shadow.map_or([0., 0.], |shadow| shadow.offset);
    [(0.01 - dx).max(0.04), (0.01 - dy).max(0.), (dx + 0.01).max(0.04), (dy + 0.02).max(0.1)]
}

/// The symbol rasterized `diameter` physical pixels across; returns the
/// pixmap and the symbol's top left within it.
pub fn render(template: &Template, symbol: &Symbol, diameter: f32, shadow: bool) -> (Arc<Pixmap>, (f32, f32)) {
    let pad = padding(template).map(|p| p * diameter);
    let origin = (pad[0], pad[1]);
    let key = (symbol.0.clone(), (diameter * 64.).round() as u32, shadow);
    if let Some(pixmap) = template.symbols.lock().unwrap().get(&key) {
        return (pixmap.clone(), origin);
    }
    let w = (diameter + pad[0] + pad[2]).ceil() as u32;
    let h = (diameter + pad[1] + pad[3]).ceil() as u32;
    let mut shape = Pixmap::new(w.max(1), h.max(1)).expect("a symbol has a size");
    if let Some(tree) = tree(template, &symbol.0, diameter, shadow) {
        let size = tree.size();
        let k = diameter / size.width().max(size.height());
        let (ox, oy) = (pad[0] + (diameter - size.width() * k) / 2., pad[1] + (diameter - size.height() * k) / 2.);
        resvg::render(&tree, Transform::from_scale(k, k).post_translate(ox, oy), &mut shape.as_mut());
    }
    let spec = &template.manifest.symbols;
    let out = match (shadow, spec.cost_shadow, spec.text_rim) {
        (true, Some(cast), _) => {
            let mut out = Pixmap::new(shape.width(), shape.height()).expect("a size");
            out.fill(rgba(cast.color.rgb, cast.color.alpha));
            let mut moved = Pixmap::new(shape.width(), shape.height()).expect("a size");
            let paint = PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() };
            let (dx, dy) = (cast.offset[0] * diameter, cast.offset[1] * diameter);
            moved.draw_pixmap(0, 0, shape.as_ref(), &paint, Transform::from_translate(dx, dy), None);
            out.apply_mask(&Mask::from_pixmap(moved.as_ref(), MaskType::Alpha));
            out.draw_pixmap(0, 0, shape.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
            out
        }
        (false, _, Some(rim)) => {
            let mut out = shape.clone();
            add_rim(&mut out, &shape, rim.width * diameter, rim.color.rgb, rim.color.alpha);
            out
        }
        _ => shape,
    };
    let out = Arc::new(out);
    template.symbols.lock().unwrap().insert(key, out.clone());
    (out, origin)
}

/// A band `width` pixels wide inside `shape`'s edge, in `color`, over
/// `out`: the shape less the shape shrunk by `width`.
fn add_rim(out: &mut Pixmap, shape: &Pixmap, width: f32, color: u32, alpha: f32) {
    let (w, h) = (shape.width() as i32, shape.height() as i32);
    let a = |x: i32, y: i32| -> u8 {
        if x < 0 || y < 0 || x >= w || y >= h { 0 } else { shape.pixels()[(y * w + x) as usize].alpha() }
    };
    let mut offsets = Vec::new();
    for step in [width, width / 2.] {
        let d = step * std::f32::consts::FRAC_1_SQRT_2;
        for (dx, dy) in [(step, 0.), (-step, 0.), (0., step), (0., -step), (d, d), (-d, d), (d, -d), (-d, -d)] {
            offsets.push((dx.round() as i32, dy.round() as i32));
        }
    }
    let (r, g, b) = (((color >> 16) & 0xff) as f32, ((color >> 8) & 0xff) as f32, (color & 0xff) as f32);
    let pixels = out.pixels_mut();
    for y in 0..h {
        for x in 0..w {
            let here = a(x, y);
            if here == 0 {
                continue;
            }
            let shrunk = offsets.iter().map(|(dx, dy)| a(x + dx, y + dy)).min().unwrap_or(0).min(here);
            let k = (here as f32 - shrunk as f32) / 255. * alpha;
            if k <= 0. {
                continue;
            }
            let i = (y * w + x) as usize;
            let p = pixels[i];
            let over = |src: f32, dst: u8| (src * k + dst as f32 * (1. - k)).round().clamp(0., 255.) as u8;
            let pa = p.alpha();
            let (nr, ng, nb) = (
                over(r * pa as f32 / 255., p.red()),
                over(g * pa as f32 / 255., p.green()),
                over(b * pa as f32 / 255., p.blue()),
            );
            pixels[i] =
                resvg::tiny_skia::PremultipliedColorU8::from_rgba(nr.min(pa), ng.min(pa), nb.min(pa), pa).unwrap_or(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stems() {
        assert_eq!(file_stem("W/U"), "wu");
        assert_eq!(file_stem("2/R"), "2r");
        assert_eq!(file_stem("B/G/P"), "bgp");
        assert_eq!(file_stem("∞"), "infinity");
        assert_eq!(file_stem("T"), "t");
    }

    #[test]
    fn only_numbers_and_colors_use_the_larger_title_glyphs() {
        let template = Template::builtin();
        for (code, diameter, title, inline) in [
            ("2", 34., "cost/small/2", "small/2"),
            ("10", 68., "cost/10", "10"),
            ("G", 34., "cost/g", "g"),
            ("U", 68., "cost/u", "u"),
            ("U/W", 34., "wu", "wu"),
            ("G/P", 68., "gp", "gp"),
            ("X", 34., "small/x", "small/x"),
        ] {
            for (cost, path) in [(true, title), (false, inline)] {
                let expected = template.svg(&format!("symbols/{path}.svg")).unwrap();
                assert!(Arc::ptr_eq(&tree(&template, code, diameter, cost).unwrap(), &expected), "{path}");
            }
        }
    }

    #[test]
    fn a_custom_symbol_beats_stock_costs_but_not_a_custom_cost() {
        let dir = tempfile::tempdir().unwrap();
        let symbols = dir.path().join("template/symbols");
        std::fs::create_dir_all(symbols.join("cost")).unwrap();
        for rel in ["g.svg", "cost/g.svg"] {
            let stock = crate::template::builtin_file(&format!("symbols/{rel}")).unwrap();
            std::fs::write(symbols.join(rel), stock).unwrap();
        }
        let check = |title: &str| {
            crate::invalidate_template(dir.path());
            let t = Template::for_set(dir.path());
            for (cost, path) in [(true, title), (false, "g.svg")] {
                let expected = t.svg(&format!("symbols/{path}")).unwrap();
                assert!(Arc::ptr_eq(&tree(&t, "G", 34., cost).unwrap(), &expected), "{path}");
            }
        };
        check("cost/g.svg");
        let custom = r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><circle r="5"/></svg>"#;
        std::fs::write(symbols.join("g.svg"), custom).unwrap();
        check("g.svg");
        std::fs::write(symbols.join("cost/g.svg"), custom).unwrap();
        check("cost/g.svg");
    }

    #[test]
    fn every_kind_renders() {
        let template = Template::builtin();
        for code in [
            "W", "U", "B", "R", "G", "C", "X", "S", "T", "Q", "E", "0", "7", "12", "20", "W/U", "U/W", "2/R", "G/P",
            "B/G/P", "H",
        ] {
            let (pixmap, _) = render(&template, &Symbol(code.into()), 35., true);
            let painted = pixmap.pixels().iter().filter(|p| p.alpha() > 0).count();
            assert!(painted > 400, "{code}: {painted}");
        }
    }
}
