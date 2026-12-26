//! Per-card template part overrides: images in `<set>/template/cards/`
//! named after a part and a card (`landsymbol-Island.png`,
//! `card::card_parts`) drawn instead of that part of the template on that
//! card. Each part resolves as: the card's override (the version its
//! `[parts]` names, else the lowest) → the set's template file → the
//! built-in default. The override files are template files, so the
//! template's fingerprint (and the render cache key) follows them.
//! Also: the parts a card can override and the file "+ Override part…"
//! starts from ([`available`], [`source`]).

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use card::card_parts::PartIndex;
use card::mana::{self, Symbol};
use card::{Card, SetMeta};
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg;

use crate::canvas::Canvas;
use crate::compose::Ctx;
use crate::layout::Box2;
use crate::template::{Placed, Template};

/// The override file shown for each of a card's parts, relative to the
/// template folder (`cards/landsymbol-Island.png`).
#[derive(Clone, Debug, Default)]
pub(crate) struct Parts(BTreeMap<String, String>);

impl Parts {
    pub fn for_card(root: &Path, card: &Card) -> Parts {
        let index = PartIndex::cached(root);
        Parts(index.shown(card).into_iter().map(|(part, file)| (part, file.template_rel().to_string())).collect())
    }

    /// The override of `part`, if the card has one.
    pub fn get(&self, part: &str) -> Option<&str> {
        self.0.get(part).map(String::as_str)
    }
}

fn is_svg(rel: &str) -> bool {
    rel.to_ascii_lowercase().ends_with(".svg")
}

/// The part file's own size in its pixels (an SVG's in its units).
fn natural_size(template: &Template, rel: &str) -> Option<(f32, f32)> {
    if is_svg(rel) {
        let size = template.svg(rel)?.size();
        Some((size.width(), size.height()))
    } else {
        let image = template.image(rel)?;
        Some((image.width() as f32, image.height() as f32))
    }
}

/// The part file `rel` placed on `rect` (canonical pixels) at scale `s`:
/// an image as the template's are (nine-slice at `slice`), an SVG
/// stretched to the box.
pub(crate) fn place(template: &Template, rel: &str, rect: Box2, slice: [f32; 4], s: f32) -> Option<Placed> {
    if !is_svg(rel) {
        return template.place(rel, rect, slice, s);
    }
    let tree = template.svg(rel)?;
    let (x0, y0) = ((rect.x * s).round() as i32, (rect.y * s).round() as i32);
    let (w, h) = (((rect.w * s).round() as u32).max(1), ((rect.h * s).round() as u32).max(1));
    let mut pix = Pixmap::new(w, h)?;
    let size = tree.size();
    let ts = Transform::from_scale(w as f32 / size.width(), h as f32 / size.height());
    resvg::render(&tree, ts, &mut pix.as_mut());
    Some(Placed { pix: Arc::new(pix), x: x0, y: y0 })
}

/// The box the part file `rel` fills inside `rect`, keeping its shape,
/// centered on `rect`'s middle (and right-aligned when `right`).
pub(crate) fn contained(template: &Template, rel: &str, rect: Box2, right: bool) -> Option<Box2> {
    let (w, h) = natural_size(template, rel)?;
    let k = (rect.w / w).min(rect.h / h);
    let (w, h) = (w * k, h * k);
    let x = if right { rect.right() - w } else { rect.x + (rect.w - w) / 2. };
    Some(Box2 { x, y: rect.center_y() - h / 2., w, h })
}

/// Draws the part file `rel` as large as fits in `rect`, keeping its
/// shape; returns the box it took.
pub(crate) fn draw_contained(
    canvas: &mut Canvas,
    template: &Template,
    rel: &str,
    rect: Box2,
    right: bool,
) -> Option<Box2> {
    let b = contained(template, rel, rect, right)?;
    let placed = place(template, rel, b, [0.; 4], canvas.s)?;
    crate::compose::blit(canvas, &placed, 1.);
    Some(b)
}

/// The parts `card` has that an override could replace, in keyword
/// order: its drawn layers, the loyalty badges, the set symbol, a basic
/// land's big symbol and each mana symbol it shows (`mana-<code>`).
pub fn available(card: &Card, root: &Path) -> Vec<String> {
    let template = Template::for_set(root);
    let ctx = Ctx::new(&template, card, 1.);
    let mut parts: Vec<String> = Vec::new();
    for (keyword, _) in card::card_parts::PART_KEYWORDS {
        let wanted = match keyword {
            "loyaltyplus" | "loyaltyminus" | "loyaltyzero" => card.loyalty.is_some() || ctx.layout.loyalty.is_some(),
            "setsymbol" => true,
            "landsymbol" => crate::render::basic_land_symbol(card).is_some(),
            "mana" => false,
            _ => template.manifest.layers.iter().any(|layer| layer.name == keyword && !layer.art && ctx.wants(layer)),
        };
        if wanted {
            parts.push(keyword.to_string());
        }
    }
    let text =
        [card.mana_cost.as_deref(), card.rules_text.as_deref()].into_iter().flatten().collect::<Vec<_>>().join(" ");
    let mut symbols: Vec<Symbol> = mana::symbols(&text);
    symbols.extend(crate::render::basic_land_symbol(card));
    for symbol in symbols {
        let part = format!("mana-{}", crate::symbols::file_stem(&symbol.0));
        if !parts.contains(&part) {
            parts.push(part);
        }
    }
    parts
}

/// The file a new override of `part` starts from, and its extension: the
/// part as the card shows it now (its current override, else the set's
/// template file, else the default's). A frame layer is the card's
/// composite (two colors, land tint) at the template's image scale.
pub fn source(card: &Card, set: &SetMeta, root: &Path, part: &str) -> Option<(Vec<u8>, String)> {
    source_at(card, set, root, part).ok().flatten()
}

/// Why [`source`] has nothing for `part` when that's a link: the link out
/// of the set, not allowed on this computer, that the part's file is
/// behind ([`card::links::taking_through`]). Nothing behind one is copied
/// into the set; drawing it goes on.
pub fn source_link(card: &Card, set: &SetMeta, root: &Path, part: &str) -> Option<card::links::OutsideLink> {
    source_at(card, set, root, part).err().map(|link| *link)
}

fn source_at(
    card: &Card,
    set: &SetMeta,
    root: &Path,
    part: &str,
) -> Result<Option<(Vec<u8>, String)>, Box<card::links::OutsideLink>> {
    let template = Template::for_set(root);
    let dir = root.join(crate::template::DIR);
    let taken = |path: &Path| card::links::taking_through(path).map_or(Ok(()), |link| Err(Box::new(link)));
    let parts = Parts::for_card(root, card);
    if let Some(rel) = parts.get(part) {
        taken(&dir.join(rel))?;
        return Ok(template.file_bytes(rel).and_then(part_file));
    }
    // The template's reads keep to its folder: a path its manifest names
    // with `..` or in full is never read. A file of the set's (not the
    // default's) behind a link nobody allowed is never copied.
    let file = |rel: &str| {
        let path = dir.join(rel);
        if card::paths::is_inside(rel) && path.exists() {
            taken(&path)?;
        }
        Ok(template.file_bytes(rel).and_then(part_file))
    };
    let symbol_file =
        |code: &str| file(&format!("{}/{}.svg", template.manifest.symbols.dir, crate::symbols::file_stem(code)));
    let loyalty = &template.manifest.loyalty;
    match part {
        "loyaltyplus" => file(&loyalty.plus),
        "loyaltyminus" => file(&loyalty.minus),
        "loyaltyzero" => file(&loyalty.zero),
        "landsymbol" => match crate::render::basic_land_symbol(card) {
            Some(symbol) => symbol_file(&symbol.0),
            None => Ok(None),
        },
        // A set symbol outside the set isn't one ([`crate::set_symbol::symbol_path`]).
        "setsymbol" => match crate::set_symbol::symbol_path(card, set) {
            Some(path) => {
                taken(&root.join(&path))?;
                Ok(std::fs::read(root.join(path)).ok().and_then(part_file))
            }
            None => match file(&template.manifest.set_symbol.symbol)? {
                Some(found) => Ok(Some(found)),
                None => file(&template.manifest.set_symbol.gem.replace("{rarity}", card.rarity().name())),
            },
        },
        _ if part.starts_with("mana-") => symbol_file(&part["mana-".len()..]),
        _ => Ok(layer_png(&template, card, part).map(|bytes| (bytes, "png".into()))),
    }
}

/// `bytes` as a part file, with the extension its copy gets: a raster
/// image in its own format, or an SVG that parses (its images not looked
/// up). Anything else, whatever its name says (a file a link leads to),
/// is no part, so it never lands in the set as one.
fn part_file(bytes: Vec<u8>) -> Option<(Vec<u8>, String)> {
    if let Some(ext) = card::image_file::real_extension(&bytes) {
        return Some((bytes, ext.into()));
    }
    usvg::Tree::from_data(&bytes, &crate::template::svg_options(None)).ok()?;
    Some((bytes, "svg".into()))
}

/// The card's layer `name` drawn alone at the template's image scale,
/// cropped to its box, as PNG.
fn layer_png(template: &Template, card: &Card, name: &str) -> Option<Vec<u8>> {
    let s = template.asset_scale();
    let ctx = Ctx::new(template, card, s);
    let layer = template.manifest.layers.iter().find(|layer| layer.name == name && !layer.art)?;
    let rect = ctx.rect(layer)?;
    let mut canvas = Canvas::new(ctx.layout.width, ctx.layout.height, s);
    ctx.draw_layer(&mut canvas, layer);
    let image = crate::art::to_image(&canvas.pix);
    let (x, y) = ((rect.x * s).round().max(0.) as u32, (rect.y * s).round().max(0.) as u32);
    let w = ((rect.w * s).round() as u32).min(image.width().saturating_sub(x));
    let h = ((rect.h * s).round() as u32).min(image.height().saturating_sub(y));
    let crop = image::imageops::crop_imm(&image, x, y, w, h).to_image();
    let mut out = std::io::Cursor::new(Vec::new());
    crop.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

#[cfg(test)]
#[path = "parts_tests.rs"]
mod tests;
