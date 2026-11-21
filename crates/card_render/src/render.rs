//! Draws a card, layer by layer: border and frame, art, plates, text,
//! symbols, P/T or loyalty, the collector line; then clips the corners.

use std::path::Path;

use card::mana::{self, Symbol};
use card::{Border, Card, Frame, Rarity, SetMeta};
use resvg::tiny_skia::{FillRule, Mask, MaskType, PathBuilder, Pixmap};

use crate::art;
use crate::canvas::{Canvas, gradient_alpha, rgba, solid, vertical};
use crate::frame::{self, Pin};
use crate::look::{self, Look, Scheme};
use crate::layout::{Box2, Layout};
use crate::set_symbol;
use crate::symbols;
use crate::text::{Face, Fonts, SymbolSpot, fonts, paragraphs};

const INK: u32 = 0x111010;

pub fn draw(card: &Card, set: &SetMeta, root: &Path, layout: &Layout, s: f32) -> Pixmap {
    let frame = card.frame();
    let border = card.border();
    let scheme = look::scheme(card);
    let mut canvas = Canvas::new(layout.width, layout.height, s);
    let mut fonts = fonts();

    frame::border(&mut canvas, layout, border);
    match scheme {
        Scheme::One(look) => {
            let pin = Pin::Solid(look.pinline);
            draw_frame(&mut canvas, &mut fonts, card, root, layout, &look, pin);
        }
        Scheme::Gold { base, left, right } => {
            let pin = Pin::Split(left.pinline, right.pinline);
            draw_frame(&mut canvas, &mut fonts, card, root, layout, &base, pin);
        }
        Scheme::Split { left, right } => {
            // The frame in each colour, the right one over the left
            // through a mask that fades in across the middle.
            let pin = Pin::Solid(left.pinline);
            draw_frame(&mut canvas, &mut fonts, card, root, layout, &left, pin);
            let mut over = Canvas::new(layout.width, layout.height, s);
            frame::border(&mut over, layout, border);
            let pin = Pin::Solid(right.pinline);
            draw_frame(&mut over, &mut fonts, card, root, layout, &right, pin);
            let mask = split_mask(&canvas, layout);
            canvas.blit(&over.pix, 0, 0, Some(&mask));
        }
    }

    let types = card.type_line.as_deref().unwrap_or("");
    draw_title(&mut canvas, &mut fonts, card, layout);
    draw_type_line(&mut canvas, &mut fonts, card, set, root, layout, types);
    draw_rules(&mut canvas, &mut fonts, card, layout);
    let pin = match scheme {
        Scheme::Gold { left, right, .. } => Pin::Split(left.pinline, right.pinline),
        _ => Pin::Solid(scheme.main().pinline),
    };
    draw_corner_box(&mut canvas, &mut fonts, card, layout, scheme.main(), pin);
    draw_collector(&mut canvas, &mut fonts, card, set, layout, frame, border);

    let mask = canvas.mask(&frame::card_outline(layout));
    canvas.pix.apply_mask(&mask);
    canvas.pix
}

/// A mask from nothing on the card's left to everything on its right,
/// fading across the middle, as split frames blend.
fn split_mask(canvas: &Canvas, layout: &Layout) -> Mask {
    let w = layout.width as f32;
    let mut pixmap = Pixmap::new(canvas.pix.width(), canvas.pix.height()).expect("a size");
    let all = Box2 {
        x: 0.,
        y: 0.,
        w,
        h: layout.height as f32,
    };
    pixmap.fill_path(
        &crate::canvas::rounded(all, 0.),
        &gradient_alpha(
            (w * 0.4, 0.),
            (w * 0.6, 0.),
            &[(0., 0x000000, 0.), (1., 0x000000, 1.)],
        ),
        FillRule::Winding,
        canvas.ts(),
        None,
    );
    Mask::from_pixmap(pixmap.as_ref(), MaskType::Alpha)
}

/// Everything of the frame in one look: body, art, crown, plates and the
/// text box.
fn draw_frame(
    canvas: &mut Canvas,
    fonts: &mut Fonts,
    card: &Card,
    root: &Path,
    layout: &Layout,
    look: &Look,
    pin: Pin,
) {
    let borderless = card.border() == Border::Borderless;
    let width = layout.width as f32;
    frame::body(canvas, layout, look, borderless);
    let window = if borderless {
        layout.art.borderless
    } else {
        layout.art.window
    };
    draw_art(canvas, fonts, card, root, window, card.frame());
    if !borderless {
        frame::art_edge(canvas, window, pin, width);
    }
    let types = card.type_line.as_deref().unwrap_or("");
    if types.to_ascii_lowercase().contains("legendary") {
        frame::crown(canvas, layout, look, pin);
    }
    frame::plate(canvas, layout.title.plate, look, pin, width);
    frame::plate(canvas, layout.type_line.plate, look, pin, width);
    frame::panel(canvas, layout.rules.panel, look, pin, width);
}

/// The art cover-fitted into `window`, or a placeholder with its prompt.
fn draw_art(
    canvas: &mut Canvas,
    fonts: &mut Fonts,
    card: &Card,
    root: &Path,
    window: Box2,
    frame: Frame,
) {
    let s = canvas.s;
    let (px, py) = ((window.x * s).round() as i32, (window.y * s).round() as i32);
    let (pw, ph) = ((window.w * s).round() as u32, (window.h * s).round() as u32);
    let image = card
        .art
        .as_deref()
        .and_then(|art| art::load(&root.join(art)).ok());
    if let Some(image) = image {
        let fitted = art::to_pixmap(&art::cover(&image, pw, ph));
        canvas.blit(&fitted, px, py, None);
        return;
    }
    let (light, dark) = card::texture::frame_colors(frame);
    let path = crate::canvas::rounded(window, 0.);
    canvas.fill(
        &path,
        &vertical(window.y, window.bottom(), &[(0., light), (1., dark)]),
    );
    let Some(prompt) = card.art_prompt.as_deref().filter(|p| !p.trim().is_empty()) else {
        return;
    };
    let area = window.inset(48.);
    let paras = paragraphs("", prompt);
    let spec = crate::layout::Rules {
        size: 30.,
        min_size: 14.,
        ..crate::Layout::m15().rules.clone()
    };
    let laid = fonts.fit_rules(&paras, area, None, &spec);
    let color = if matches!(
        frame,
        Frame::Black | Frame::Blue | Frame::Red | Frame::Green
    ) {
        0xf4efe6
    } else {
        0x2a2520
    };
    for (shaped, _, x, y) in &laid.paras {
        // Centre each line in the window.
        let left = x + (area.w - shaped.width()) / 2.;
        fonts.draw(canvas, shaped, left, *y, color);
    }
}

/// Mana cost symbols right-aligned in the title bar, then the name in
/// what's left.
fn draw_title(canvas: &mut Canvas, fonts: &mut Fonts, card: &Card, layout: &Layout) {
    let spec = &layout.cost;
    let costs = mana::symbols(card.mana_cost.as_deref().unwrap_or(""));
    let n = costs.len() as f32;
    let cost_w = if costs.is_empty() {
        0.
    } else {
        n * spec.diameter + (n - 1.) * spec.gap
    };
    let mut x = spec.right - cost_w;
    for symbol in &costs {
        draw_symbol(
            canvas,
            symbol,
            x,
            spec.center_y - spec.diameter / 2.,
            spec.diameter,
            true,
        );
        x += spec.diameter + spec.gap;
    }
    let text = layout.title.text;
    let room = if costs.is_empty() {
        text.w
    } else {
        spec.right - cost_w - 12. - text.x
    };
    let shaped = fonts.fit_line(
        &card.name,
        Face::Title,
        layout.title.size,
        layout.title.min_size,
        room,
    );
    draw_line(canvas, fonts, &shaped, text.x, text, INK);
}

/// Draws one shaped line with its caps centred in `b`'s height.
fn draw_line(
    canvas: &mut Canvas,
    fonts: &mut Fonts,
    shaped: &crate::text::Shaped,
    x: f32,
    b: Box2,
    color: u32,
) {
    let baseline = b.center_y() + Face::Title.cap_height() * shaped.size / 2.;
    fonts.draw(canvas, shaped, x, baseline - shaped.baseline(), color);
}

/// The set symbol at the right, then the type line.
fn draw_type_line(
    canvas: &mut Canvas,
    fonts: &mut Fonts,
    card: &Card,
    set: &SetMeta,
    root: &Path,
    layout: &Layout,
    types: &str,
) {
    let text = layout.type_line.text;
    let left = set_symbol::draw(canvas, &layout.set_symbol, card, set, root);
    let room = left - 10. - text.x;
    let types = types.replace(" - ", " — ");
    let shaped = fonts.fit_line(
        &types,
        Face::Title,
        layout.type_line.size,
        layout.type_line.min_size,
        room,
    );
    draw_line(canvas, fonts, &shaped, text.x, text, INK);
}

/// A symbol whose circle has its top left at canonical (`x`, `y`).
pub(crate) fn draw_symbol(
    canvas: &mut Canvas,
    symbol: &Symbol,
    x: f32,
    y: f32,
    diameter: f32,
    shadow: bool,
) {
    let s = canvas.s;
    let (pixmap, origin) = symbols::render(symbol, diameter * s, shadow);
    canvas.blit(
        &pixmap,
        (x * s - origin.0).round() as i32,
        (y * s - origin.1).round() as i32,
        None,
    );
}

/// Draws shaped rules text with its top left at canonical (`x`, `y`) and
/// its symbols inline, centred on the capitals.
pub(crate) fn draw_rich(
    canvas: &mut Canvas,
    fonts: &mut Fonts,
    shaped: &crate::text::Shaped,
    x: f32,
    y: f32,
) {
    let cap = Face::Rules.cap_height() * shaped.size;
    let (diameter, _) = crate::text::inline_symbol(shaped.size);
    let spots: Vec<SymbolSpot> = fonts.draw(canvas, shaped, x, y, INK);
    for spot in spots {
        // A little below the capitals' middle, as printed.
        let cy = spot.baseline - cap * 0.44;
        let left = spot.x + (spot.w - diameter) / 2.;
        draw_symbol(
            canvas,
            &shaped.symbols[spot.index],
            left,
            cy - diameter / 2.,
            diameter,
            false,
        );
    }
}

/// Rules and flavor text, fitted to the text box, with inline symbols,
/// loyalty badges and the line before the flavor.
fn draw_rules(canvas: &mut Canvas, fonts: &mut Fonts, card: &Card, layout: &Layout) {
    let spec = &layout.rules;
    if let Some(symbol) = basic_land_symbol(card) {
        // As printed on basic lands: the mana symbol, large.
        let d = (spec.panel.h * 0.42).min(120.);
        let (cx, cy) = (spec.panel.x + spec.panel.w / 2., spec.panel.center_y());
        draw_symbol(canvas, &symbol, cx - d / 2., cy - d / 2., d, false);
        return;
    }
    let paras = paragraphs(
        card.rules_text.as_deref().unwrap_or(""),
        card.flavor_text.as_deref().unwrap_or(""),
    );
    if paras.is_empty() {
        return;
    }
    let area = spec.text.inset(spec.padding);
    let avoid = (card.has_power_toughness() || card.loyalty.is_some()).then_some(layout.pt.plate);
    let laid = fonts.fit_rules(&paras, area, avoid, spec);
    // Planeswalker rows: shaded in turn, running the panel's width.
    let panel = spec.panel;
    for (i, &(top, bottom)) in laid.rows.iter().enumerate() {
        let top = if i == 0 { panel.y } else { top };
        let bottom = if i + 1 == laid.rows.len() {
            panel.bottom()
        } else {
            bottom
        };
        let row = Box2 {
            x: panel.x,
            y: top,
            w: panel.w,
            h: bottom - top,
        };
        if i % 2 == 1 {
            canvas.fill(&crate::canvas::rounded(row, 0.), &solid(rgba(0x000000, 0.07)));
        }
        if i > 0 {
            let mut p = PathBuilder::new();
            p.move_to(panel.x + 2., top);
            p.line_to(panel.right() - 2., top);
            if let Some(path) = p.finish() {
                canvas.stroke(&path, rgba(0x000000, 0.18), 1.);
            }
        }
    }
    for (i, (shaped, loyalty, x, y)) in laid.paras.iter().enumerate() {
        draw_rich(canvas, fonts, shaped, *x, *y);
        let Some(cost) = loyalty else { continue };
        let (cx, cy, size, text) = match &layout.loyalty {
            Some(spec) => {
                let (top, bottom) = laid.rows[i];
                (spec.badge_x, (top + bottom) / 2., spec.badge_size, spec.badge_text)
            }
            None => (area.x + 22., y + shaped.height() / 2., [60., 42.], 27.),
        };
        let badge = frame::loyalty_badge(canvas, cx, cy, size, cost);
        let label = fonts.fit_line(cost, Face::Title, text, 14., badge.w - 6.);
        draw_line(
            canvas,
            fonts,
            &label,
            badge.x + (badge.w - label.width()) / 2.,
            badge,
            0xffffff,
        );
    }
    if let Some(y) = laid.rule_y {
        let mut p = PathBuilder::new();
        p.move_to(area.x + 24., y);
        p.line_to(area.right() - 24., y);
        if let Some(path) = p.finish() {
            canvas.stroke(&path, rgba(0x000000, 0.45), 1.5);
        }
    }
}

/// A basic land whose text is only its mana ability's reminder (or
/// nothing): the symbol of the one colour it makes.
fn basic_land_symbol(card: &Card) -> Option<Symbol> {
    let types = card.type_line.as_deref().unwrap_or("").to_ascii_lowercase();
    let rules = card.rules_text.as_deref().unwrap_or("").trim();
    let reminder = rules.is_empty() || (rules.starts_with('(') && rules.ends_with(')'));
    if !types.contains("basic") || !types.contains("land") || !reminder {
        return None;
    }
    match look::land_colors(card).as_deref() {
        Some([one]) => Some(Symbol(one.letter().to_string())),
        _ => None,
    }
}

/// The P/T plate, or a planeswalker's loyalty shield.
fn draw_corner_box(
    canvas: &mut Canvas,
    fonts: &mut Fonts,
    card: &Card,
    layout: &Layout,
    look: &Look,
    pin: Pin,
) {
    let spec = &layout.pt;
    if let Some(loyalty) = card.loyalty.as_deref() {
        // Without a planeswalker layout: a shield over the P/T box.
        let over_pt = Box2 {
            x: spec.plate.x + spec.plate.w / 2. - 42.,
            y: spec.plate.y,
            w: 96.,
            h: 80.,
        };
        let place = layout.loyalty.as_ref().map_or(over_pt, |l| l.shield);
        let shield = frame::loyalty_shield(canvas, place);
        let label = fonts.fit_line(
            loyalty.trim(),
            Face::Title,
            spec.size + 2.,
            16.,
            shield.w - 16.,
        );
        draw_line(
            canvas,
            fonts,
            &label,
            shield.x + (shield.w - label.width()) / 2.,
            shield,
            0xffffff,
        );
        return;
    }
    if !card.has_power_toughness() {
        return;
    }
    frame::pt_plate(canvas, spec.plate, look, pin, layout.width as f32);
    let text = format!(
        "{}/{}",
        card.power.as_deref().unwrap_or("").trim(),
        card.toughness.as_deref().unwrap_or("").trim()
    );
    let label = fonts.fit_line(&text, Face::Title, spec.size, 16., spec.text.w);
    let middle = spec.plate.x + spec.plate.w / 2.;
    draw_line(
        canvas,
        fonts,
        &label,
        middle - label.width() / 2.,
        spec.text,
        INK,
    );
}

/// "001 · SMP · R" and "Illus. Artist" on the bottom border.
fn draw_collector(
    canvas: &mut Canvas,
    fonts: &mut Fonts,
    card: &Card,
    set: &SetMeta,
    layout: &Layout,
    frame: Frame,
    border: Border,
) {
    let spec = &layout.collector;
    let rarity = match card.rarity() {
        Rarity::Common => "C",
        Rarity::Uncommon => "U",
        Rarity::Rare => "R",
        Rarity::Mythic => "M",
        Rarity::Special => "S",
    };
    // A card's own set code; a symbol file isn't one.
    let code = card
        .set_symbol
        .clone()
        .filter(|code| !code.to_ascii_lowercase().ends_with(".svg"))
        .unwrap_or_else(|| set.code.clone());
    let first: Vec<&str> = [
        card.collector_number.as_deref().unwrap_or(""),
        code.trim(),
        rarity,
    ]
    .into_iter()
    .filter(|part| !part.trim().is_empty())
    .collect();
    let color = match border {
        Border::Black => 0xf2efe9,
        Border::White | Border::Silver => 0x141414,
        Border::Borderless
            if matches!(
                frame,
                Frame::White | Frame::Colorless | Frame::Artifact | Frame::Land | Frame::Multicolor
            ) =>
        {
            0x141414
        }
        Border::Borderless => 0xf2efe9,
    };
    let half = spec.area.h / 2.;
    let line1 = fonts.fit_line(
        &first.join(" · "),
        Face::SansBold,
        spec.size,
        9.,
        spec.area.w,
    );
    fonts.draw(
        canvas,
        &line1,
        spec.area.x,
        spec.area.y + half / 2. - line1.height() / 2.,
        color,
    );
    if let Some(artist) = card.artist.as_deref().filter(|a| !a.trim().is_empty()) {
        let line2 = fonts.fit_line(
            &format!("Illus. {}", artist.trim()),
            Face::Sans,
            spec.size,
            9.,
            spec.area.w,
        );
        fonts.draw(
            canvas,
            &line2,
            spec.area.x,
            spec.area.y + half * 1.5 - line2.height() / 2.,
            color,
        );
    }
}
