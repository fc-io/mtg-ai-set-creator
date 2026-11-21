//! The rarity gems the default template was baked with, as SVG: a cut gem
//! (a crown above the girdle, a pavilion to a point below) in the
//! rarity's colours, its facets picked out in light and shade, on a view
//! box as tall as the layout's set symbol so it is drawn at that size.

use std::fmt::Write;

use crate::template::manifest::RarityPaint;

/// The gem's SVG, `height` canonical pixels tall.
pub fn gem_svg(paint: &RarityPaint, height: f32) -> String {
    let h = height * 0.86;
    let w = h * 1.1;
    // Room for the outline on the left and 2 px on the right, as placed.
    let (pad_left, pad_right) = (1.5, 2.);
    let vw = w + pad_left + pad_right;
    let (cx, cy) = (pad_left + w / 2., height / 2.);
    let (top, girdle, point) = (cy - h * 0.46, cy - h * 0.12, cy + h * 0.5);
    let (left, right) = (cx - w / 2., cx + w / 2.);
    let (table_l, table_r) = (cx - w * 0.27, cx + w * 0.27);
    let poly = |points: &[(f32, f32)]| {
        points
            .iter()
            .map(|(x, y)| format!("{x:.2},{y:.2}"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let hex = |rgb: u32| format!("#{rgb:06x}");
    let mut stops = String::new();
    let n = paint.fill.len().max(2) as f32 - 1.;
    for (i, color) in paint.fill.iter().enumerate() {
        let at = paint.stops.get(i).copied().unwrap_or(i as f32 / n);
        let _ = write!(
            stops,
            r#"<stop offset="{at}" stop-color="{}"/>"#,
            hex(color.rgb)
        );
    }
    let edge = hex(paint.outline.rgb);
    let outline = poly(&[
        (left, girdle),
        (table_l, top),
        (table_r, top),
        (right, girdle),
        (cx, point),
    ]);
    let crown_left = poly(&[(left, girdle), (table_l, top), (cx - w * 0.1, girdle)]);
    let table = poly(&[
        (table_l, top),
        (table_r, top),
        (cx + w * 0.1, girdle),
        (cx - w * 0.1, girdle),
    ]);
    let pavilion_right = poly(&[(cx, girdle), (right, girdle), (cx, point)]);
    let pavilion_mid = poly(&[(cx - w * 0.1, girdle), (cx + w * 0.1, girdle), (cx, point)]);
    let mut facets = format!("M{left:.2} {girdle:.2}L{right:.2} {girdle:.2}");
    for ((x0, y0), (x1, y1)) in [
        ((table_l, top), (cx - w * 0.1, girdle)),
        ((table_r, top), (cx + w * 0.1, girdle)),
        ((cx - w * 0.1, girdle), (cx, point)),
        ((cx + w * 0.1, girdle), (cx, point)),
    ] {
        let _ = write!(facets, "M{x0:.2} {y0:.2}L{x1:.2} {y1:.2}");
    }
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {vw:.2} {height}" width="{vw:.2}" height="{height}">
<defs><linearGradient id="fill" gradientUnits="userSpaceOnUse" x1="{left:.2}" y1="{top:.2}" x2="{right:.2}" y2="{point:.2}">{stops}</linearGradient></defs>
<polygon points="{outline}" fill="url(#fill)"/>
<polygon points="{crown_left}" fill="#fff" fill-opacity="0.3"/>
<polygon points="{table}" fill="#fff" fill-opacity="0.18"/>
<polygon points="{pavilion_right}" fill="#000" fill-opacity="0.25"/>
<polygon points="{pavilion_mid}" fill="#000" fill-opacity="0.1"/>
<path d="{facets}" stroke="{edge}" stroke-opacity="0.55" stroke-width="1" fill="none"/>
<polygon points="{outline}" stroke="{edge}" stroke-width="2.2" fill="none"/>
</svg>
"##
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn gems_parse() {
        let manifest = crate::Template::builtin();
        let svg = super::gem_svg(&manifest.manifest.set_symbol.rarity.mythic, 43.);
        let tree = resvg::usvg::Tree::from_str(&svg, &Default::default()).unwrap();
        assert_eq!(tree.size().height(), 43.);
    }
}
