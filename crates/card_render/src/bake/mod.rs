//! `card-render bake-template <dir>`: draws the procedural frame, symbols
//! and gems the renderer used to draw itself into a template's files, at
//! the template's 2×. This is how `template-default/` was made; the
//! hand-written files (template.toml, layouts, fonts, licenses) are copied
//! from the built-in default first. The procedural drawing lives only
//! here.

mod faces;
mod frame;
mod gem;
mod look;
mod m15box;
mod nyx;
mod outline;
mod symbols;
mod texture;

use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use card::mana::{ManaColor, Symbol};
use card::{Border, Frame, Rarity};
use image::{GrayAlphaImage, LumaA};
use resvg::tiny_skia::{IntRect, Pixmap};

use crate::canvas::{Canvas, gradient_alpha, rounded};
use crate::layout::{Box2, Layout};
use crate::template::{self, Template, frame_key};
use frame::Pin;
use look::Look;

/// Template pixels per canonical pixel.
const S: f32 = 2.;

/// Writes the default template into `dir`: the hand-written files where
/// `dir` lacks them, and every baked image and SVG (replacing what is
/// there). Returns the files written.
pub fn bake(dir: &Path) -> anyhow::Result<Vec<PathBuf>> {
    let mut written = template::copy_default(dir)?;
    let builtin = Template::builtin();
    let manifest = &builtin.manifest;
    let (m15, pw) = (Layout::m15(), Layout::planeswalker());
    let mut out = Out { dir, written: &mut written };

    for layer in &manifest.layers {
        let Some(file) = layer.file.as_deref() else {
            continue;
        };
        let (_, area, rect) = placing(layer)?;
        if file.contains("{frame}") {
            for (key, look) in looks(layer) {
                let pix = part(&layer.name, &look, Pin(look.pinline), area)?;
                out.png(&file.replace("{frame}", key), &crop(&pix, rect))?;
            }
            if let Some(mask) = &layer.pinline_mask {
                // Where the pinline is: what changes with its color.
                let look = Look::of(Frame::White);
                let red = crop(&part(&layer.name, &look, Pin(0xff0000), area)?, rect);
                let cyan = crop(&part(&layer.name, &look, Pin(0x00ffff), area)?, rect);
                out.mask(mask, &difference(&red, &cyan))?;
            }
        } else if layer.name == "stamp_notch" {
            for border in [Border::Black, Border::White, Border::Silver] {
                let mut canvas = Canvas::new(744, 1039, S);
                frame::stamp_notch(&mut canvas, m15, area, border);
                out.png(&file.replace("{border}", border.name()), &crop(&canvas.pix, rect))?;
            }
            // A borderless card has no border to cut: nothing.
            let none = Canvas::new(744, 1039, S);
            out.png(&file.replace("{border}", Border::Borderless.name()), &crop(&none.pix, rect))?;
        } else if layer.name == "crown_border" {
            for border in [Border::Black, Border::White, Border::Silver] {
                let mut canvas = Canvas::new(744, 1039, S);
                frame::crown_border(&mut canvas, m15, border);
                out.png(&file.replace("{border}", border.name()), &crop(&canvas.pix, rect))?;
            }
        } else if file.contains("{border}") {
            borders(&mut out, file, m15)?;
        } else if layer.name == "defense" {
            out.png(file, &faces::defense(area))?;
        } else if layer.name == "shield" {
            let mut canvas = Canvas::new(744, 1039, S);
            frame::loyalty_shield(&mut canvas, area);
            out.png(file, &crop(&canvas.pix, rect))?;
        } else {
            bail!("layer {}: don't know how to bake {file}", layer.name);
        }
    }

    // A double-faced card's back: its plates, P/T box and text box in the
    // night colors; its hint banner light (the front's is dark).
    for (name, file) in &manifest.faces.night.files {
        let Some(layer) = manifest.layers.iter().find(|layer| &layer.name == name) else { continue };
        let (_, area, rect) = placing(layer)?;
        for (key, look) in looks(layer) {
            let (part_name, look) = if name == "hint" { ("hint_back", look) } else { (name.as_str(), look.night()) };
            let pix = part(part_name, &look, Pin(look.pinline), area)?;
            out.png(&file.replace("{frame}", key), &crop(&pix, rect))?;
        }
    }
    // A modal double-faced card's back's own images (its lighter text box).
    for (name, file) in &manifest.faces.night.mdfc {
        let Some(layer) = manifest.layers.iter().find(|layer| &layer.name == name) else { continue };
        let (_, area, rect) = placing(layer)?;
        for (key, look) in looks(layer) {
            let look = look.mdfc_night();
            let pix = part(name, &look, Pin(look.pinline), area)?;
            out.png(&file.replace("{frame}", key), &crop(&pix, rect))?;
        }
    }

    // A two-color card's halves: each color's lighter text box.
    for layer in manifest.layers.iter().filter(|layer| layer.split_file.is_some()) {
        let file = layer.split_file.as_deref().unwrap_or_default();
        let (_, area, rect) = placing(layer)?;
        for frame in [Frame::White, Frame::Blue, Frame::Black, Frame::Red, Frame::Green] {
            let Some(look) = Look::of(frame).split_half(frame) else { continue };
            let pix = part(&layer.name, &look, Pin(look.pinline), area)?;
            out.png(&file.replace("{frame}", frame_key(frame)), &crop(&pix, rect))?;
        }
    }

    // Frame effects: their layers' images in each frame's look with the
    // effect (a nyx sky, frost and white plates, a see-through body).
    for (name, effect) in &manifest.effects {
        let kind = match name.as_str() {
            "nyx" => card::FrameEffect::Nyx,
            "snow" => card::FrameEffect::Snow,
            "devoid" => card::FrameEffect::Devoid,
            other => bail!("don't know how to bake the frame effect {other:?}"),
        };
        for (layer_name, file) in &effect.files {
            let Some(layer) = manifest.layers.iter().find(|layer| &layer.name == layer_name) else { continue };
            let (_, area, rect) = placing(layer)?;
            let part_name = layer_name;
            // An empty file: the layer isn't drawn. One with no {frame}:
            // the same for every frame, in the colorless frame's look.
            let looks = match file.as_str() {
                "" => Vec::new(),
                f if !f.contains("{frame}") => vec![("colorless", Look::of(Frame::Colorless), Some(Frame::Colorless))],
                _ => effect_looks(layer),
            };
            for (key, look, frame) in looks {
                let look = look.with_effect(kind, frame);
                let pix = crop(&part(part_name, &look, Pin(look.pinline), area)?, rect);
                let rel = file.replace("{frame}", key);
                if rel.ends_with(".jpg") { out.jpg(&rel, &pix)? } else { out.png(&rel, &pix)? }
            }
        }
    }

    // The layouts' own borders (a battle's, a split card's half's): their
    // frames cut out.
    // Their own images of other layers (a token's and a planeswalker's
    // see-through text box), in every frame's look.
    for name in crate::template::OTHER_LAYOUTS.iter().chain(&["planeswalker"]) {
        let layout = crate::layout::builtin_layout(name).with_context(|| format!("no {name} layout"))?;
        for (layer_name, file) in &layout.layer_files {
            if layer_name == "border" {
                borders(&mut out, file, &layout)?;
                continue;
            }
            let Some(layer) = manifest.layers.iter().find(|layer| &layer.name == layer_name) else { continue };
            if !file.contains("{frame}") {
                continue;
            }
            let area = layout.named_box(layer.area.as_deref().unwrap_or("card")).context("the layer's box")?;
            let m = layer.margin;
            let rect = Box2 { x: area.x - m[0], y: area.y - m[1], w: area.w + m[0] + m[2], h: area.h + m[1] + m[3] };
            let part_name = if file.contains("-glass") { format!("{layer_name}_glass") } else { layer_name.clone() };
            for (key, mut look) in looks(layer) {
                // A black token's name plate is dark, as printed.
                if file.contains("-token") && key == "b" {
                    look.plate = (0x2e2c2b, 0x2e2c2b);
                }
                let pix = part(&part_name, &look, Pin(look.pinline), area)?;
                out.png(&file.replace("{frame}", key), &crop(&pix, rect))?;
            }
        }
    }

    // Loyalty badges, drawn on the planeswalker layout's badge size.
    let loyalty = pw.loyalty.as_ref().context("the planeswalker layout has loyalty")?;
    let [w, h] = loyalty.badge_size;
    let m = manifest.loyalty.badge_margin;
    let (cx, cy) = (200., 300.);
    let rect = Box2 { x: cx - w / 2. - m[0], y: cy - h / 2. - m[1], w: w + m[0] + m[2], h: h + m[1] + m[3] };
    for (file, cost) in [(&manifest.loyalty.plus, "+1"), (&manifest.loyalty.minus, "−1"), (&manifest.loyalty.zero, "0")]
    {
        let mut canvas = Canvas::new(744, 1039, S);
        frame::loyalty_badge(&mut canvas, cx, cy, loyalty.badge_size, cost);
        out.png(file, &crop(&canvas.pix, rect))?;
    }

    // The marks of double-faced cards and a saga's chapter badge.
    let faces_spec = &manifest.faces;
    let icon = crate::layout::builtin_layout("transform").and_then(|l| l.face_icon).context("a face mark box")?;
    out.png(&faces_spec.sun, &faces::sun(icon.w))?;
    out.png(&faces_spec.moon, &faces::moon(icon.w))?;
    let tab = crate::layout::builtin_layout("modal_dfc").and_then(|l| l.face_icon).context("an MDFC mark box")?;
    // A modal double-faced card's mark in each frame's colors.
    for &frame in &Frame::ALL {
        let key = frame_key(frame);
        let look = Look::of(frame);
        let (rim, fill) = (look.pinline, look.night_plate);
        let size = [tab.w, tab.h];
        out.png(&faces_spec.mdfc_front.replace("{frame}", key), &faces::triangle(size, true, rim, fill))?;
        out.png(&faces_spec.mdfc_back.replace("{frame}", key), &faces::triangle(size, false, rim, fill))?;
    }
    let saga = crate::layout::builtin_layout("saga").and_then(|l| l.saga).context("the saga layout's badges")?;
    out.png(&faces_spec.chapter, &faces::chapter(saga.badge_size))?;
    out.png(&faces_spec.saga_spine, &faces::saga_spine([saga.badge_size[0] * 0.55, 120.]))?;
    let class = crate::layout::builtin_layout("class").and_then(|l| Some((l.rules.panel, l.class?)));
    let (panel, class) = class.context("the class layout's level bar")?;
    out.png(&faces_spec.level, &faces::level([panel.w, class.bar]))?;
    // The brush before the artist's name.
    out.text(&faces_spec.brush, faces::BRUSH)?;
    // The flavor bar: a thin dark line fading in and out, as printed
    // (about 2.5 px of a fifth's darkness on Lightning Bolt).
    let rules = m15.rules.text.inset(m15.rules.padding);
    let mut canvas = Canvas::new(rules.w.round() as u32, 4, S);
    let line = Box2 { x: 0., y: 0.8, w: rules.w, h: 2.4 };
    let fade = |a: f32| [(0., 0x000000, 0.), (0.12, 0x000000, a), (0.88, 0x000000, a), (1., 0x000000, 0.)];
    canvas.fill(&rounded(line, 0.), &gradient_alpha((0., 0.), (rules.w, 0.), &fade(0.22)));
    out.png(&faces_spec.flavor_bar, &canvas.pix)?;
    // A fuse card's bar: a light plate, as the halves' plates.
    let fuse = crate::layout::builtin_layout("split").and_then(|l| l.halves?.fuse).context("the fuse bar")?;
    let mut canvas = Canvas::new(744, 1039, S);
    let (look, plate) = (Look::of(Frame::Colorless), Box2 { x: 10., y: 10., ..fuse.plate });
    frame::plate(&mut canvas, plate, &look, Pin(look.pinline), 744.);
    out.png(&faces_spec.fuse, &crop(&canvas.pix, Box2 { x: 8., y: 8., w: plate.w + 4., h: plate.h + 8. }))?;

    // The two-color blend: nothing on the left, all on the right, fading
    // across the middle eighth (about 90 px, as printed).
    let mut canvas = Canvas::new(744, 1039, S);
    canvas.fill(
        &rounded(Box2 { x: 0., y: 0., w: 744., h: 1039. }, 0.),
        &gradient_alpha((744. * 0.44, 0.), (744. * 0.56, 0.), &[(0., 0xffffff, 0.), (1., 0xffffff, 1.)]),
    );
    out.mask(&manifest.frames.split_mask, &canvas.pix)?;
    // And top to bottom, for `vertical`.
    let mut canvas = Canvas::new(744, 1039, S);
    canvas.fill(
        &rounded(Box2 { x: 0., y: 0., w: 744., h: 1039. }, 0.),
        &gradient_alpha((0., 1039. * 0.4), (0., 1039. * 0.6), &[(0., 0xffffff, 0.), (1., 0xffffff, 1.)]),
    );
    out.mask(&manifest.frames.vertical_mask, &canvas.pix)?;

    // Mana symbols, and bolder ones for small sizes.
    let dir_symbols = &manifest.symbols.dir;
    for code in symbol_codes() {
        let symbol = Symbol(code.clone());
        let stem = crate::symbols::file_stem(&code);
        for (size, bold) in [("", 0.), ("small/", 3.)] {
            if bold > 0. && !symbols::has_thin_glyph(&symbol) {
                continue;
            }
            out.text(&format!("{dir_symbols}/{size}{stem}.svg"), &symbols::symbol_svg(&symbol, bold))?;
            if let Some(cost) = symbols::cost_svg(&symbol, bold) {
                out.text(&format!("{dir_symbols}/cost/{size}{stem}.svg"), &cost)?;
            }
        }
    }
    // A basic land's big symbol per color.
    for color in [ManaColor::White, ManaColor::Blue, ManaColor::Black, ManaColor::Red, ManaColor::Green] {
        let file = manifest.symbols.land.replace("{color}", &color.letter().to_ascii_lowercase().to_string());
        out.text(&file, &symbols::land_symbol_svg(color))?;
    }
    out.text(
        &format!("{dir_symbols}/blank.svg"),
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" width="100" height="100"><circle cx="50" cy="50" r="50" fill="#cbc3bf"/></svg>"##,
    )?;

    // Rarity gems.
    let rarities = &manifest.set_symbol.rarity;
    for (rarity, paint) in [
        (Rarity::Common, &rarities.common),
        (Rarity::Uncommon, &rarities.uncommon),
        (Rarity::Rare, &rarities.rare),
        (Rarity::Mythic, &rarities.mythic),
        (Rarity::Special, &rarities.special),
    ] {
        let file = manifest.set_symbol.gem.replace("{rarity}", rarity.name());
        out.text(&file, &gem::gem_svg(paint, m15.set_symbol.height))?;
    }
    Ok(written)
}

/// The layout a layer's images are drawn for (the one with its box), the
/// box, and the rectangle the image covers (its margins added).
fn placing(layer: &crate::template::manifest::LayerSpec) -> anyhow::Result<(Layout, Box2, Box2)> {
    let layout = match layer.area.as_deref() {
        Some("shield") => Layout::planeswalker().clone(),
        Some(
            name @ ("adventure" | "hint" | "defense" | "level_band" | "level_badge" | "level_shade" | "indicator"
            | "back_pt_notch"),
        ) => {
            let kind = match name {
                "adventure" => "adventure",
                "hint" => "modal_dfc",
                "defense" => "battle",
                "indicator" | "back_pt_notch" => "transform",
                _ => "leveler",
            };
            crate::layout::builtin_layout(kind).with_context(|| format!("no {kind} layout"))?
        }
        _ => Layout::m15().clone(),
    };
    let area = layout
        .named_box(layer.area.as_deref().unwrap_or("card"))
        .with_context(|| format!("layer {}: no box {:?}", layer.name, layer.area))?;
    let m = layer.margin;
    let rect = Box2 { x: area.x - m[0], y: area.y - m[1], w: area.w + m[0] + m[2], h: area.h + m[1] + m[3] };
    Ok((layout, area, rect))
}

/// The frame keys a `{frame}` layer is baked for, each with its look:
/// every frame, a land's in each color (not its body, which is the
/// land frame's), and hybrids' neutral plates for `neutral` layers.
fn looks(layer: &crate::template::manifest::LayerSpec) -> Vec<(&'static str, Look)> {
    let mut looks: Vec<(&str, Look)> = Frame::ALL.iter().map(|&f| (frame_key(f), Look::of(f))).collect();
    if layer.name != "frame" {
        for color in [Frame::White, Frame::Blue, Frame::Black, Frame::Red, Frame::Green, Frame::Multicolor] {
            looks.push((crate::look::land_key(frame_key(color)), Look::land(color)));
        }
    }
    if layer.neutral {
        looks.push(("neutral", Look::neutral()));
    }
    looks
}

/// [`looks`] with the frame each is of (`None`: a land's in a color, a
/// hybrid's neutral plates).
fn effect_looks(layer: &crate::template::manifest::LayerSpec) -> Vec<(&'static str, Look, Option<Frame>)> {
    looks(layer)
        .into_iter()
        .map(|(key, look)| (key, look, Frame::ALL.into_iter().find(|&f| frame_key(f) == key)))
        .collect()
}

/// `file` for each border color: the border with `layout`'s frame cut
/// out, on the layout's card.
fn borders(out: &mut Out, file: &str, layout: &Layout) -> anyhow::Result<()> {
    for border in [Border::Black, Border::White, Border::Silver] {
        let mut canvas = Canvas::new(layout.width, layout.height, S);
        frame::border_with_hole(&mut canvas, layout, border);
        out.png(&file.replace("{border}", border.name()), &canvas.pix)?;
    }
    Ok(())
}

/// Every symbol code the default template has a file for.
fn symbol_codes() -> Vec<String> {
    let colors = ["W", "U", "B", "R", "G"];
    let mut codes: Vec<String> = colors.iter().map(|c| c.to_string()).collect();
    for code in ["C", "S", "T", "Q", "E", "X", "Y", "Z", "∞", "100"] {
        codes.push(code.into());
    }
    codes.extend((0..=20).map(|n| n.to_string()));
    // Hybrids in the order cards print them.
    let pairs = ["W/U", "U/B", "B/R", "R/G", "G/W", "W/B", "U/R", "B/G", "R/W", "G/U"];
    codes.extend(pairs.iter().map(|p| p.to_string()));
    codes.extend(colors.iter().map(|c| format!("2/{c}")));
    codes.extend(colors.iter().map(|c| format!("{c}/P")));
    codes.extend(pairs.iter().map(|p| format!("{p}/P")));
    codes
}

/// One frame part drawn on a whole card at 2×.
fn part(name: &str, look: &Look, pin: Pin, area: Box2) -> anyhow::Result<Pixmap> {
    let m15 = Layout::m15();
    let mut canvas = Canvas::new(744, 1039, S);
    let width = 744.;
    match name {
        "frame" => {
            let stone = texture::stone(look);
            canvas.fill(&rounded(Box2 { x: 0., y: 0., w: 744., h: 1039. }, 0.), &texture::card_paint(&stone, 1.));
            if look.body == look::Body::Nyx {
                nyx::draw_stars(&mut canvas.pix, S, look);
            }
        }
        "window" => frame::art_edge(&mut canvas, area, pin, width),
        "crown" => frame::crown(&mut canvas, m15, look, pin),
        "title" | "type" => frame::plate(&mut canvas, area, look, pin, width),
        "textbox" => frame::panel(&mut canvas, area, look, pin, width),
        "textbox_glass" => frame::glass_panel(&mut canvas, area, look, pin),
        "pt" => m15box::pt_box(&mut canvas, area, look),
        "level_badge" => m15box::level_badge(&mut canvas, area, look),
        "level_band" => {
            let leveler = crate::layout::builtin_layout("leveler").and_then(|l| l.leveler.clone());
            frame::level_band(&mut canvas, area, look, leveler.context("the leveler layout's bands")?.bands)
        }
        "level_shade" => frame::level_shade(&mut canvas, area, look),
        "stamp" => frame::stamp(&mut canvas, area, pin),
        "hint" => faces::hint(&mut canvas, area, look, true),
        "hint_back" => faces::hint(&mut canvas, area, look, false),
        "indicator" => faces::indicator(&mut canvas, area, pin),
        "back_pt_notch" => frame::back_pt_notch(&mut canvas, area, look, pin),
        "adventure" => {
            let adventure = crate::layout::builtin_layout("adventure").and_then(|l| l.adventure);
            let spec = adventure.context("the adventure layout has a page")?;
            faces::adventure_page(&mut canvas, area, spec.title.plate, spec.type_line.plate, look)
        }
        other => bail!("don't know how to bake the frame part {other:?}"),
    }
    Ok(canvas.pix)
}

/// `rect` (canonical) of a 2× card.
fn crop(pix: &Pixmap, rect: Box2) -> Pixmap {
    let (x0, y0) = ((rect.x * S).round() as i32, (rect.y * S).round() as i32);
    let (x1, y1) = ((rect.right() * S).round() as i32, (rect.bottom() * S).round() as i32);
    let rect = IntRect::from_ltrb(x0, y0, x1, y1).expect("a crop");
    pix.clone_rect(rect).expect("the crop is on the card")
}

/// How much two images differ, per pixel, as alpha: where the pinline is.
fn difference(a: &Pixmap, b: &Pixmap) -> Pixmap {
    let mut out = Pixmap::new(a.width(), a.height()).expect("a size");
    for ((dst, pa), pb) in out.pixels_mut().iter_mut().zip(a.pixels()).zip(b.pixels()) {
        let d = [pa.red().abs_diff(pb.red()), pa.green().abs_diff(pb.green()), pa.blue().abs_diff(pb.blue())];
        let alpha = d.into_iter().max().unwrap_or(0);
        *dst = resvg::tiny_skia::PremultipliedColorU8::from_rgba(alpha, alpha, alpha, alpha).expect("valid");
    }
    out
}

struct Out<'a> {
    dir: &'a Path,
    written: &'a mut Vec<PathBuf>,
}

impl Out<'_> {
    fn path(&mut self, rel: &str) -> anyhow::Result<PathBuf> {
        let path = self.dir.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if !self.written.contains(&path) {
            self.written.push(path.clone());
        }
        Ok(path)
    }

    fn png(&mut self, rel: &str, pix: &Pixmap) -> anyhow::Result<()> {
        let path = self.path(rel)?;
        save_png(&path, &crate::art::to_image(pix))
    }

    /// An opaque image as a JPEG (a frame body: a tenth of its PNG's size).
    fn jpg(&mut self, rel: &str, pix: &Pixmap) -> anyhow::Result<()> {
        let path = self.path(rel)?;
        let rgb = image::DynamicImage::ImageRgba8(crate::art::to_image(pix)).into_rgb8();
        let file = std::io::BufWriter::new(std::fs::File::create(&path)?);
        image::codecs::jpeg::JpegEncoder::new_with_quality(file, 85).encode_image(&rgb)?;
        Ok(())
    }

    /// An alpha mask: white, its alpha `pix`'s.
    fn mask(&mut self, rel: &str, pix: &Pixmap) -> anyhow::Result<()> {
        let path = self.path(rel)?;
        let image = GrayAlphaImage::from_fn(pix.width(), pix.height(), |x, y| {
            LumaA([255, pix.pixel(x, y).map_or(0, |p| p.alpha())])
        });
        save_png(&path, &image)
    }

    fn text(&mut self, rel: &str, text: &str) -> anyhow::Result<()> {
        let path = self.path(rel)?;
        std::fs::write(path, text)?;
        Ok(())
    }
}

/// Saves `image` as a PNG, compressed as well as the encoder can.
fn save_png<P, C>(path: &Path, image: &image::ImageBuffer<P, C>) -> anyhow::Result<()>
where
    P: image::Pixel<Subpixel = u8> + image::PixelWithColorType,
    C: std::ops::Deref<Target = [u8]>,
{
    use image::ImageEncoder;
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    PngEncoder::new_with_quality(file, CompressionType::Best, FilterType::Adaptive).write_image(
        image.as_raw(),
        image.width(),
        image.height(),
        P::COLOR_TYPE,
    )?;
    Ok(())
}
