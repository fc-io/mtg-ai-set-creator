//! Draws a card, layer by layer: the template's frame layers with the
//! art among them (`compose.rs`), then text, symbols, loyalty badges and
//! the collector line in the template's fonts and styles; then clips the
//! corners.

use std::path::Path;

use card::mana::{self, Symbol};
use card::{Border, Card, Frame, Rarity, SetMeta};
use resvg::tiny_skia::{Path as SkPath, PathBuilder, Pixmap};

use crate::art;
use crate::canvas::{Canvas, ellipse, rgba, rounded, solid, vertical};
use crate::compose::{self, Ctx};
use crate::faces::Side;
use crate::layout::{Box2, Layout};
use crate::look;
use crate::parts::{self, Parts};
use crate::set_symbol;
use crate::symbols;
use crate::template::Template;
use crate::template::manifest::When;
use crate::text::{Face, Fonts, SymbolSpot, fonts, paragraphs};

/// The card's outline: the whole card with rounded corners.
pub fn card_outline(layout: &Layout) -> SkPath {
    let card = Box2 { x: 0., y: 0., w: layout.width as f32, h: layout.height as f32 };
    rounded(card, layout.corner_radius)
}

/// Draws one face of a card (`card` is the face, [`card::Card::face`]),
/// on its layout's canvas (a battle's is landscape); `side` says which
/// face it is and what the other is, for marks, hints and adventures.
pub fn draw(card: &Card, set: &SetMeta, root: &Path, template: &Template, s: f32, side: &Side) -> Pixmap {
    draw_on(template.layout_for(card), card, set, root, template, s, side)
}

/// [`draw`] on `layout`: a part of a card (an aftermath's halves), or a
/// layout the card's kind doesn't pick by itself.
pub(crate) fn draw_on(
    layout: &Layout,
    card: &Card,
    set: &SetMeta,
    root: &Path,
    template: &Template,
    s: f32,
    side: &Side,
) -> Pixmap {
    let mut canvas = Canvas::new(layout.width, layout.height, s);
    let mut fonts = fonts();
    fonts.use_template(template);
    let night = side.night();
    let back_pt = side.ix == 0
        && side.kind != Some(card::CardLayout::Adventure)
        && side.other.as_ref().is_some_and(|other| other.has_power_toughness());
    let ctx = Ctx { parts: Parts::for_card(root, card), layout, night, back_pt, ..Ctx::new(template, card, s) };
    let locale = &set.locale;
    let mut t = Draw { canvas: &mut canvas, fonts: &mut fonts, template, layout, parts: &ctx.parts, night, locale };
    // A see-through frame goes over the art, which fills the card.
    let full_art = ctx.full_art();
    for layer in &template.manifest.layers {
        if full_art && layer.name == "frame" {
            continue;
        }
        if let Some(leveler) = layout.leveler.as_ref().filter(|_| layer.area.as_deref() == Some("pt")) {
            // A leveler's P/T boxes: one per band, none in the corner.
            if card.shield_value().is_none() {
                t.leveler_plates(card, leveler, &ctx, layer);
            }
            continue;
        }
        if !ctx.wants(layer) {
            continue;
        }
        if let Some(leveler) = layout.leveler.as_ref().filter(|_| layer.when == When::Leveler) {
            // On each level's band.
            t.leveler_layer(card, leveler, &ctx, layer);
            continue;
        }
        if layer.art {
            let window = if card.border() == Border::Borderless { layout.art.borderless } else { layout.art.window };
            let clip = ctx.art_clip(t.canvas);
            if let Some(frame) = template.manifest.layers.iter().find(|l| l.name == "frame").filter(|_| full_art) {
                // The art softened over the whole card, so its colours
                // show through the frame, and as it is in the window.
                let card_box = Box2 { x: 0., y: 0., w: layout.width as f32, h: layout.height as f32 };
                t.art(card, root, card_box, clip.as_ref(), true);
                ctx.draw_layer(t.canvas, frame);
            }
            t.art(card, root, window, clip.as_ref(), false);
        } else {
            ctx.draw_layer(t.canvas, layer);
        }
    }
    t.face_icon(card, side);
    t.title(card);
    t.type_line(card, set, root);
    t.rules(card);
    t.adventure(side);
    t.hint(side);
    t.corner(card);
    t.back_pt(side);
    if !layout.collector.upright {
        t.collector(card, set);
    }

    let mask = canvas.mask(&card_outline(layout));
    canvas.pix.apply_mask(&mask);
    canvas.pix
}

/// What the rules text keeps clear of at the bottom right: the P/T
/// plate's box, when the card has a P/T, a loyalty or another counter.
pub(crate) fn rules_avoid(card: &Card, layout: &Layout) -> Option<Box2> {
    (card.has_power_toughness()
        || card.plate_value().is_some()
        || card.shield_value().is_some()
        || card.defense.is_some())
    .then_some(layout.pt.plate)
}

/// `pix`, a landscape card turned upright, with `card`'s collector line
/// drawn on it in `collector`'s box (on the upright card), as printed
/// battles and split cards have it along the portrait card's bottom.
pub(crate) fn with_upright_collector(
    mut pix: Pixmap,
    collector: &crate::layout::Collector,
    card: &Card,
    set: &SetMeta,
    template: &Template,
    s: f32,
) -> Pixmap {
    let layout = Layout { collector: collector.clone(), ..template.regular.clone() };
    let mut canvas = Canvas { pix: std::mem::replace(&mut pix, Pixmap::new(1, 1).expect("a size")), s };
    let mut fonts = fonts();
    fonts.use_template(template);
    let parts = Parts::default();
    let locale = &set.locale;
    let mut t =
        Draw { canvas: &mut canvas, fonts: &mut fonts, template, layout: &layout, parts: &parts, night: false, locale };
    t.collector(card, set);
    canvas.pix
}

/// Drawing on one card, with the template's styles.
pub(crate) struct Draw<'a> {
    pub canvas: &'a mut Canvas,
    pub fonts: &'a mut Fonts,
    pub template: &'a Template,
    pub layout: &'a Layout,
    pub parts: &'a Parts,
    /// A transform or meld card's back: the title, type line and P/T in
    /// the template's night text colour.
    pub night: bool,
    /// The language drawn in: the name, type line, rules and flavor text
    /// and the fixed words (`card::lang`; the cards' English fields
    /// decide everything else).
    pub locale: &'a card::lang::Locale,
}

/// Whether the background under the collector line is light.
fn light_under_collector(card: &Card) -> bool {
    match card.border() {
        Border::Black => false,
        Border::White | Border::Silver => true,
        Border::Borderless => {
            matches!(card.frame(), Frame::White | Frame::Colorless | Frame::Artifact | Frame::Land | Frame::Multicolor)
        }
    }
}

impl Draw<'_> {
    /// Draws `shaped` in `face`'s style (its light colour if `light`),
    /// shadow first, with its top left at (`x`, `y`).
    pub(crate) fn text(
        &mut self,
        face: Face,
        shaped: &crate::text::Shaped,
        x: f32,
        y: f32,
        light: bool,
    ) -> Vec<SymbolSpot> {
        let style = face.style(self.template);
        let color = if light { style.on_light.unwrap_or(style.color) } else { style.color };
        let color = match face {
            Face::Title | Face::TitleSc | Face::Type | Face::Pt if self.night => {
                self.template.manifest.faces.night.text
            }
            _ => color,
        };
        if let Some(shadow) = style.shadow {
            let [dx, dy] = shadow.offset;
            self.fonts.draw(self.canvas, shaped, x + dx, y + dy, shadow.color.rgb, shadow.color.alpha);
        }
        self.fonts.draw(self.canvas, shaped, x, y, color.rgb, color.alpha)
    }

    /// Draws one shaped line with its caps centred in `b`'s height.
    pub(crate) fn line(&mut self, face: Face, shaped: &crate::text::Shaped, x: f32, b: Box2) {
        let baseline = b.center_y() + self.fonts.cap_height(face) * shaped.size / 2.;
        self.text(face, shaped, x, baseline - shaped.baseline(), false);
    }

    /// A symbol whose top left is at canonical (`x`, `y`).
    pub fn symbol(&mut self, symbol: &Symbol, x: f32, y: f32, diameter: f32, shadow: bool) {
        let s = self.canvas.s;
        let part = format!("mana-{}", symbols::file_stem(&symbol.0));
        if let Some(rel) = self.parts.get(&part) {
            let rect = Box2 { x, y, w: diameter, h: diameter };
            if parts::draw_contained(self.canvas, self.template, rel, rect, false).is_some() {
                return;
            }
            self.template.warn(format!("{part}: {rel} doesn't load"));
        }
        let (pixmap, origin) = symbols::render(self.template, symbol, diameter * s, shadow);
        self.canvas.blit(&pixmap, (x * s - origin.0).round() as i32, (y * s - origin.1).round() as i32, None);
    }

    /// Shaped rules text with its top left at canonical (`x`, `y`) and its
    /// symbols inline, centred on the capitals.
    pub fn rich(&mut self, shaped: &crate::text::Shaped, x: f32, y: f32) {
        self.rich_in(Face::Rules, shaped, x, y);
    }

    /// [`Draw::rich`] in `face`'s style.
    pub(crate) fn rich_in(&mut self, face: Face, shaped: &crate::text::Shaped, x: f32, y: f32) {
        self.rich_ringed(face, shaped, x, y, None);
    }

    /// [`Draw::rich_in`] in the style's `on_light` colour when `light`.
    pub(crate) fn rich_light(&mut self, face: Face, shaped: &crate::text::Shaped, x: f32, y: f32, light: bool) {
        let cap = self.fonts.cap_height(face) * shaped.size;
        let diameter = crate::text::inline_symbol(shaped.size).0 * shaped.symbol_scale;
        let spots = self.text(face, shaped, x, y, light);
        for spot in spots {
            let cy = spot.baseline - cap * 0.44;
            let left = spot.x + (spot.w - diameter) / 2.;
            self.symbol(&shaped.symbols[spot.index], left, cy - diameter / 2., diameter, false);
        }
    }

    /// [`Draw::rich_in`], each symbol on a disc `ring` (colour, width)
    /// wider than it, to stand out on a dark ground.
    pub(crate) fn rich_ringed(
        &mut self,
        face: Face,
        shaped: &crate::text::Shaped,
        x: f32,
        y: f32,
        ring: Option<(u32, f32)>,
    ) {
        let cap = self.fonts.cap_height(face) * shaped.size;
        let diameter = crate::text::inline_symbol(shaped.size).0 * shaped.symbol_scale;
        let spots = self.text(face, shaped, x, y, false);
        for spot in spots {
            // A little below the capitals' middle, as printed.
            let cy = spot.baseline - cap * 0.44;
            let left = spot.x + (spot.w - diameter) / 2.;
            if let Some((color, width)) = ring {
                let r = diameter / 2. + width;
                self.canvas.fill(&ellipse(left + diameter / 2., cy, r, r), &solid(rgba(color, 1.)));
            }
            self.symbol(&shaped.symbols[spot.index], left, cy - diameter / 2., diameter, false);
        }
    }

    /// The art cover-fitted into `window`, or a placeholder with its
    /// prompt; only where `clip` lets it show. `soft`: blurred, with no
    /// prompt (under a see-through frame).
    fn art(&mut self, card: &Card, root: &Path, window: Box2, clip: Option<&resvg::tiny_skia::Mask>, soft: bool) {
        let Some(clip) = clip else { return self.art_in(card, root, window, soft) };
        let (w, h) = (self.canvas.pix.width(), self.canvas.pix.height());
        let mut own = Canvas { pix: Pixmap::new(w, h).expect("a size"), s: self.canvas.s };
        let mut t = Draw { canvas: &mut own, fonts: &mut *self.fonts, ..*self };
        t.art_in(card, root, window, soft);
        self.canvas.blit(&own.pix, 0, 0, Some(clip));
    }

    fn art_in(&mut self, card: &Card, root: &Path, window: Box2, soft: bool) {
        let s = self.canvas.s;
        let (px, py) = ((window.x * s).round() as i32, (window.y * s).round() as i32);
        let (pw, ph) = ((window.w * s).round() as u32, (window.h * s).round() as u32);
        let image = card.art.as_deref().and_then(|art| art::load(&root.join(art)).ok());
        if let Some(image) = image {
            let fitted = if soft {
                // Drawn small and stretched back: a blur.
                let small = art::cover(&image, (pw / 12).max(1), (ph / 12).max(1));
                image::imageops::resize(&small, pw, ph, image::imageops::FilterType::Triangle)
            } else {
                art::cover(&image, pw, ph)
            };
            self.canvas.blit(&art::to_pixmap(&fitted), px, py, None);
            return;
        }
        let frame = card.frame();
        let (light, dark) = card::texture::frame_colors(frame);
        let path = rounded(window, 0.);
        self.canvas.fill(&path, &vertical(window.y, window.bottom(), &[(0., light), (1., dark)]));
        let Some(prompt) = card.default_art_prompt().filter(|_| !soft) else {
            return;
        };
        let area = window.inset(48.);
        let paras = paragraphs("", prompt);
        let spec = crate::layout::Rules { size: 30., min_size: 14., ..self.layout.rules.clone() };
        let laid = self.fonts.fit_rules_in(&paras, area, None, &spec, Face::Prompt);
        let on_light = !matches!(frame, Frame::Black | Frame::Blue | Frame::Red | Frame::Green);
        for (shaped, _, x, y) in &laid.paras {
            // Centre each line in the window.
            let left = x + (area.w - shaped.width()) / 2.;
            self.text(Face::Prompt, shaped, left, *y, on_light);
        }
    }

    /// Mana cost symbols right-aligned in the title bar, then the name in
    /// what's left.
    pub(crate) fn title(&mut self, card: &Card) {
        let spec = self.layout.cost.clone();
        let costs = mana::symbols(card.mana_cost.as_deref().unwrap_or(""));
        let n = costs.len() as f32;
        let cost_w = if costs.is_empty() { 0. } else { n * spec.diameter + (n - 1.) * spec.gap };
        let mut x = spec.right - cost_w;
        for symbol in &costs {
            self.symbol(symbol, x, spec.center_y - spec.diameter / 2., spec.diameter, true);
            x += spec.diameter + spec.gap;
        }
        let title = &self.layout.title;
        let mut text = title.text;
        if let Some(icon) = self.layout.face_icon_back.filter(|_| self.night) {
            // The back's mark at the right: the name starts as a regular
            // card's does.
            let x = self.template.regular.title.text.x;
            text = Box2 { x, w: icon.x - 10. - x, ..text };
        }
        let room = if costs.is_empty() { text.w } else { spec.right - cost_w - 12. - text.x };
        let name = crate::text::typographic(self.locale.name(card));
        let face = if title.small_caps { Face::TitleSc } else { Face::Title };
        let shaped = self.fonts.fit_line(&name, face, title.size, title.min_size, room);
        let x = if title.center { text.x + (room - shaped.width()).max(0.) / 2. } else { text.x };
        // A black token's name is light on its dark plate, as printed.
        let on_dark = face.style(self.template).on_dark.filter(|_| title.small_caps && card.frame() == Frame::Black);
        match on_dark {
            Some(color) if !self.night => {
                let baseline = text.center_y() + self.fonts.cap_height(face) * shaped.size / 2.;
                self.fonts.draw(self.canvas, &shaped, x, baseline - shaped.baseline(), color.rgb, color.alpha);
            }
            _ => self.line(face, &shaped, x, text),
        }
    }

    /// The set symbol at the right, then the type line (in the set's
    /// language).
    fn type_line(&mut self, card: &Card, set: &SetMeta, root: &Path) {
        let types = card.type_line.as_deref().unwrap_or("");
        let spec = &self.layout.type_line;
        let text = spec.text;
        let spec_symbol = &self.layout.set_symbol;
        let own = self.parts.get("setsymbol").and_then(|rel| {
            let room = Box2 {
                x: spec_symbol.right - spec_symbol.max_width,
                y: spec_symbol.center_y - spec_symbol.height / 2.,
                w: spec_symbol.max_width,
                h: spec_symbol.height,
            };
            parts::draw_contained(self.canvas, self.template, rel, room, true)
        });
        let left = match own {
            Some(b) => b.x,
            None => set_symbol::draw(self.canvas, self.template, spec_symbol, card, set, root),
        };
        // After a costless back's colour indicator.
        let indicator = self.layout.indicator.filter(|_| {
            self.night
                && card.mana_cost.as_deref().unwrap_or("").trim().is_empty()
                && !types.to_ascii_lowercase().contains("land")
        });
        let x = indicator.map_or(text.x, |b| b.right() + 12.);
        let room = left - 10. - x;
        let shown = self.locale.type_line(card);
        let types = crate::text::typographic(&shown.replace(" - ", " — "));
        let shaped = self.fonts.fit_line(&types, Face::Type, spec.size, spec.min_size, room);
        self.line(Face::Type, &shaped, x, text);
    }

    /// Rules and flavor text, fitted to the text box, with inline symbols,
    /// loyalty badges and the line before the flavor.
    pub(crate) fn rules(&mut self, card: &Card) {
        let layout = self.layout;
        let spec = &layout.rules;
        if let Some(symbol) = basic_land_symbol(card) {
            // As printed on basic lands: the colour's emblem, large, about
            // three quarters of the text box's height.
            let h = spec.panel.h * 0.76;
            let rect = Box2 { x: spec.panel.x, y: spec.panel.center_y() - h / 2., w: spec.panel.w, h };
            let own = self.parts.get("landsymbol").map(str::to_string);
            let rel = self.template.manifest.symbols.land.replace("{color}", &symbol.0.to_ascii_lowercase());
            let drawn = [own, Some(rel)]
                .into_iter()
                .flatten()
                .any(|rel| parts::draw_contained(self.canvas, self.template, &rel, rect, false).is_some());
            if !drawn {
                let d = h.min(120.);
                self.symbol(&symbol, rect.x + (rect.w - d) / 2., rect.center_y() - d / 2., d, false);
            }
            return;
        }
        if let Some(class) = layout.class.clone() {
            self.class_rules(card, &class);
            return;
        }
        if let Some(leveler) = layout.leveler.clone() {
            self.leveler_rules(card, &leveler);
            return;
        }
        let rules = self.locale.rules(card);
        let mut paras = paragraphs(rules, self.locale.flavor(card));
        if layout.saga.is_some() {
            crate::faces::chapters(&mut paras, rules);
        }
        if paras.is_empty() {
            return;
        }
        let area = spec.text.inset(spec.padding);
        let avoid = rules_avoid(card, layout);
        let laid = self.fonts.fit_rules(&paras, area, avoid, spec);
        // Planeswalker rows: shaded in turn, running the panel's width. A
        // saga's chapters are only ruled apart, as printed, with the spine
        // down the frame's edge behind their badges.
        let panel = spec.panel;
        if let Some(saga) = layout.saga.as_ref().filter(|_| laid.rows.len() > 1) {
            let first = laid.paras.iter().position(|(_, cost, _, _)| cost.is_some()).unwrap_or(1);
            let top = laid.rows.get(first).map_or(panel.y, |row| row.0);
            let rel = self.template.manifest.faces.saga_spine.clone();
            let w = saga.badge_size[0] * 0.55;
            let spine = Box2 { x: saga.badge_x - w / 2., y: top, w, h: panel.bottom() - 6. - top };
            match self.template.place(&rel, spine, [0., 8., 0., 30.], self.canvas.s) {
                Some(placed) => compose::blit(self.canvas, &placed, 1.),
                None => self.template.warn(format!("no {rel}")),
            }
        }
        for (i, &(top, bottom)) in laid.rows.iter().enumerate() {
            let top = if i == 0 { panel.y } else { top };
            let bottom = if i + 1 == laid.rows.len() { panel.bottom() } else { bottom };
            let row = Box2 { x: panel.x, y: top, w: panel.w, h: bottom - top };
            if i % 2 == 1 && layout.saga.is_none() {
                self.canvas.fill(&rounded(row, 0.), &solid(rgba(0x000000, 0.07)));
            }
            if i > 0 && layout.saga.is_some() {
                let rel = self.template.manifest.faces.flavor_bar.clone();
                let rule = Box2 { x: panel.x + 6., y: top - 2., w: panel.w - 12., h: 4. };
                if let Some(placed) = self.template.place(&rel, rule, [0.; 4], self.canvas.s) {
                    compose::blit(self.canvas, &placed, 0.6);
                }
            } else if i > 0 {
                let mut p = PathBuilder::new();
                p.move_to(panel.x + 2., top);
                p.line_to(panel.right() - 2., top);
                if let Some(path) = p.finish() {
                    self.canvas.stroke(&path, rgba(0x000000, 0.18), 1.);
                }
            }
        }
        for (i, (shaped, loyalty, x, y)) in laid.paras.iter().enumerate() {
            self.rich(shaped, *x, *y);
            let Some(cost) = loyalty else { continue };
            if let Some(saga) = &layout.saga {
                let (top, bottom) = laid.rows.get(i).copied().unwrap_or((*y, y + shaped.height()));
                self.chapter(saga, (top + bottom) / 2., cost);
                continue;
            }
            let (cx, cy, size, text) = match &layout.loyalty {
                Some(spec) => {
                    let (top, bottom) = laid.rows[i];
                    (spec.badge_x, (top + bottom) / 2., spec.badge_size, spec.badge_text)
                }
                None => (area.x + 22., y + shaped.height() / 2., [60., 42.], 27.),
            };
            let badge = self.badge(cx, cy, size, cost);
            let label = self.fonts.fit_line(cost, Face::Loyalty, text, 14., badge.w - 6.);
            self.line(Face::Loyalty, &label, badge.x + (badge.w - label.width()) / 2., badge);
        }
        if let Some(y) = laid.rule_y {
            // The template's bar, fading at both ends, across the text.
            let rel = self.template.manifest.faces.flavor_bar.clone();
            let bar = Box2 { x: area.x, y: y - 2., w: area.w, h: 4. };
            match self.template.place(&rel, bar, [0.; 4], self.canvas.s) {
                Some(placed) => compose::blit(self.canvas, &placed, 1.),
                None => self.template.warn(format!("no {rel}")),
            }
        }
    }

    /// A loyalty ability's cost badge centred on (`cx`, `cy`), the
    /// template's plus, minus or zero image; returns the box its text is
    /// centred in.
    fn badge(&mut self, cx: f32, cy: f32, [w, h]: [f32; 2], cost: &str) -> Box2 {
        let spec = &self.template.manifest.loyalty;
        let (file, part) = if cost.starts_with('+') {
            (&spec.plus, "loyaltyplus")
        } else if cost.starts_with('−') {
            (&spec.minus, "loyaltyminus")
        } else {
            (&spec.zero, "loyaltyzero")
        };
        let b = Box2 { x: cx - w / 2., y: cy - h / 2., w, h };
        let m = spec.badge_margin;
        let rect = Box2 { x: b.x - m[0], y: b.y - m[1], w: b.w + m[0] + m[2], h: b.h + m[1] + m[3] };
        let own = self.parts.get(part).and_then(|rel| parts::place(self.template, rel, rect, [0.; 4], self.canvas.s));
        match own.or_else(|| self.template.place(file, rect, [0.; 4], self.canvas.s)) {
            Some(placed) => compose::blit(self.canvas, &placed, 1.),
            None => self.template.warn(format!("no loyalty badge {file}")),
        }
        b
    }

    /// The P/T, starting loyalty or custom counter, on the plate or shield the
    /// template's layers drew.
    fn corner(&mut self, card: &Card) {
        let spec = &self.layout.pt;
        if let (Some(defense), Some(place)) = (card.defense.as_deref(), self.layout.defense) {
            let shield = Box2 { y: place.y + place.h * 0.08, h: place.h * 0.78, ..place };
            let label = self.fonts.fit_line(defense.trim(), Face::Loyalty, spec.size + 4., 16., shield.w - 20.);
            self.line(Face::Loyalty, &label, shield.x + (shield.w - label.width()) / 2., shield);
            return;
        }
        if let Some(value) = card.shield_value() {
            let place = self.layout.shield();
            let shield = Box2 { h: place.h * 0.8, ..place };
            let label = self.fonts.fit_line(value.trim(), Face::Loyalty, spec.size + 2., 16., shield.w - 16.);
            self.line(Face::Loyalty, &label, shield.x + (shield.w - label.width()) / 2., shield);
            return;
        }
        let plate = card.plate_value();
        if (plate.is_none() && !card.has_power_toughness()) || self.layout.leveler.is_some() {
            return;
        }
        let text = plate.unwrap_or_else(|| {
            format!("{}/{}", card.power.as_deref().unwrap_or("").trim(), card.toughness.as_deref().unwrap_or("").trim())
        });
        let label = self.fonts.fit_line(&text, Face::Pt, spec.size, 16., spec.text.w);
        let middle = spec.plate.x + spec.plate.w / 2.;
        let text_box = spec.text;
        self.line(Face::Pt, &label, middle - label.width() / 2., text_box);
    }

    /// The back face's P/T on a double-faced card's front, as printed.
    fn back_pt(&mut self, side: &Side) {
        let (Some(spec), Some(other)) = (self.layout.back_pt.clone(), side.other.as_ref()) else { return };
        if side.ix != 0 || !other.has_power_toughness() || side.kind == Some(card::CardLayout::Adventure) {
            return;
        }
        let pt = |v: &Option<String>| v.as_deref().unwrap_or("").trim().to_string();
        let text = format!("{}/{}", pt(&other.power), pt(&other.toughness));
        let label = self.fonts.fit_line(&text, Face::BackPt, spec.size, 12., spec.text.w);
        self.line(Face::BackPt, &label, spec.text.right() - label.width(), spec.text);
    }

    /// The collector line on the bottom border, as printed: the rarity's
    /// letter and the number (`U 0740`), then the set code and language
    /// (`FDN • EN`), a brush and the artist in small caps; the set's
    /// `copyright` at the right.
    pub(crate) fn collector(&mut self, card: &Card, set: &SetMeta) {
        let spec = self.layout.collector.clone();
        let area = spec.area;
        let rarity = match card.rarity() {
            Rarity::Common => "C",
            Rarity::Uncommon => "U",
            Rarity::Rare => "R",
            Rarity::Mythic => "M",
            Rarity::Special => "S",
        };
        let number = card.collector_number.as_deref().unwrap_or("").trim();
        // Numbers are four digits, as printed.
        let number = match number.parse::<u32>() {
            Ok(n) if number.chars().all(|c| c.is_ascii_digit()) => format!("{n:04}"),
            _ => number.to_string(),
        };
        // A card's own set code; a symbol file isn't one.
        let code = card
            .set_symbol
            .clone()
            .filter(|code| !code.to_ascii_lowercase().ends_with(".svg"))
            .unwrap_or_else(|| set.code.clone());
        let light = light_under_collector(card);
        let (first, second) = (area.y + area.h * 0.4, area.y + area.h * 0.92);
        let size = spec.size;
        let line1 = [rarity, number.as_str()].iter().filter(|p| !p.is_empty()).copied().collect::<Vec<_>>().join(" ");
        let shaped = self.fonts.fit_line(&line1, Face::Collector, size, 9., area.w);
        self.text(Face::Collector, &shaped, area.x, first - shaped.baseline(), light);
        let language = self.locale.collector_code(&set.language);
        let code = code.trim().to_ascii_uppercase();
        let line2 = if code.is_empty() { language } else { format!("{code} • {language}") };
        let shaped = self.fonts.fit_line(&line2, Face::Collector, size, 9., area.w);
        self.text(Face::Collector, &shaped, area.x, second - shaped.baseline(), light);
        let mut x = area.x + shaped.width() + size * 0.6;
        if let Some(artist) = card.artist.as_deref().filter(|a| !a.trim().is_empty()) {
            let cap = self.fonts.cap_height(Face::Collector) * size;
            let rel = self.template.manifest.faces.brush.clone();
            let brush = Box2 { x, y: second - cap * 1.05, w: cap * 2.2, h: cap * 1.1 };
            if let Some(b) = parts::draw_contained(self.canvas, self.template, &rel, brush, false) {
                x = b.right() + size * 0.3;
            }
            let room = area.right() - x;
            let name = self.fonts.fit_line(artist.trim(), Face::Artist, size * 1.12, 9., room);
            self.text(Face::Artist, &name, x, second - name.baseline(), light);
        }
        let legal = set.copyright.trim();
        if !legal.is_empty() {
            let right = self.layout.frame.right() - 18.;
            let shaped = self.fonts.fit_line(legal, Face::Legal, size * 1.05, 9., right - x - 20.);
            self.text(Face::Legal, &shaped, right - shaped.width(), second - shaped.baseline(), light);
        }
    }
}

/// A basic land whose text is only its mana ability's reminder (or
/// nothing): the symbol of the one colour it makes.
pub(crate) fn basic_land_symbol(card: &Card) -> Option<Symbol> {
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
