//! The frame from the template's layers, bottom to top: each layer's
//! image placed on its layout box, in the card's look (`look.rs`). A
//! card's colours blend (`blend.rs`): a hybrid frame's every layer, a
//! gold frame's pinlines (through each layer's `pinline_mask`), a
//! coloured artifact's plates and its trim layers' pinlines; a land's
//! colour shows over the land frame at the layer's `land_tint`.

use std::sync::Arc;

use card::frame_color::Blend;
use card::{Border, Card};
use resvg::tiny_skia::{Pixmap, PixmapPaint, Transform};

use crate::blend::{self, Masks};
use crate::canvas::Canvas;
use crate::layout::{Box2, Layout};
use crate::look::{Look, Scheme};
use crate::parts::Parts;
use crate::template::manifest::{LayerSpec, When};
use crate::template::{Placed, Template};

/// What a layer is drawn for.
pub(crate) struct Ctx<'a> {
    pub template: &'a Template,
    pub layout: &'a Layout,
    pub card: &'a Card,
    pub scheme: Scheme,
    pub s: f32,
    /// The card's part overrides; a layer named after one draws it.
    pub parts: Parts,
    /// A double-faced card's back: layers drawn from the template's
    /// `[faces.night]` images.
    pub night: bool,
    /// A double-faced card's front whose back has power and toughness.
    pub back_pt: bool,
    /// The card's type line says legendary, and land.
    pub legendary: bool,
    pub land: bool,
}

impl Ctx<'_> {
    /// The card's frame effect, if the template draws it.
    pub fn effect(&self) -> Option<&crate::template::manifest::EffectSpec> {
        self.template.manifest.effects.get(self.card.frame_effect()?.name())
    }

    /// Whether the art fills the card under a see-through frame: the
    /// effect says so and draws the frame (not the layout's own or a
    /// back's), on a bordered card.
    pub fn full_art(&self) -> bool {
        let night = self.night && self.template.manifest.faces.night.files.contains_key("frame");
        self.effect().is_some_and(|effect| {
            effect.full_art && (effect.files.contains_key("frame") || effect.opacity.contains_key("frame"))
        }) && !night
            && !self.layout.layer_files.contains_key("frame")
            && self.card.border() != Border::Borderless
    }
}

impl<'a> Ctx<'a> {
    /// For drawing `card` with `template` at scale `s`, without overrides.
    pub fn new(template: &'a Template, card: &'a Card, s: f32) -> Self {
        Ctx {
            template,
            layout: template.layout_for(card),
            card,
            scheme: crate::look::scheme(card),
            s,
            parts: Parts::default(),
            night: false,
            back_pt: false,
            legendary: card.type_line.as_deref().unwrap_or("").to_ascii_lowercase().contains("legendary"),
            land: card::stats::is_land(card),
        }
    }

    /// Whether `layer` is drawn on this card.
    pub fn wants(&self, layer: &LayerSpec) -> bool {
        let card = self.card;
        match layer.when {
            When::Always => true,
            When::Bordered => card.border() != Border::Borderless,
            When::Borderless => card.border() == Border::Borderless,
            // Printed planeswalker frames have no crown.
            When::Legendary => self.legendary && self.layout.loyalty.is_none(),
            When::Pt => (card.has_power_toughness() || card.plate_value().is_some()) && card.shield_value().is_none(),
            When::Loyalty => card.shield_value().is_some(),
            When::Defense => card.defense.is_some() && self.layout.defense.is_some(),
            When::Adventure => self.layout.adventure.is_some(),
            When::Hint => self.layout.hint.is_some(),
            When::Text => {
                self.layout.textless.as_ref().is_none_or(|t| t.panel.is_some())
                    || !card.rules_text.as_deref().unwrap_or("").trim().is_empty()
                    || !card.flavor_text.as_deref().unwrap_or("").trim().is_empty()
            }
            When::Leveler => self.layout.leveler.is_some(),
            When::Indicator => {
                self.night
                    && self.layout.indicator.is_some()
                    && card.mana_cost.as_deref().unwrap_or("").trim().is_empty()
                    && !self.land
            }
            When::Backpt => self.back_pt && self.layout.back_pt_notch.is_some(),
            When::Rare => {
                self.layout.stamp.is_some() && matches!(card.rarity(), card::Rarity::Rare | card::Rarity::Mythic)
            }
        }
    }

    /// The canonical rectangle `layer`'s image covers.
    pub(crate) fn rect(&self, layer: &LayerSpec) -> Option<Box2> {
        let name = layer.area.as_deref().unwrap_or("card");
        let Some(area) = self.layout.named_box(name) else {
            self.template.warn(format!("layer {}: no layout box {name:?}", layer.name));
            return None;
        };
        let m = layer.margin;
        Some(Box2 { x: area.x - m[0], y: area.y - m[1], w: area.w + m[0] + m[2], h: area.h + m[1] + m[3] })
    }

    /// `rel` placed for `layer`.
    fn place(&self, layer: &LayerSpec, rel: &str) -> Option<Placed> {
        let placed = self.template.place(rel, self.rect(layer)?, layer.slice, self.s);
        if placed.is_none() && !self.template.has(rel) {
            self.template.warn(format!("layer {}: no {rel}", layer.name));
        }
        placed
    }

    /// The whole-card masks two colours blend through.
    fn masks(&self) -> Masks {
        let card = Box2 { x: 0., y: 0., w: self.layout.width as f32, h: self.layout.height as f32 };
        let frames = &self.template.manifest.frames;
        let mask = |rel: &str| self.template.place(rel, card, [0.; 4], self.s);
        Masks {
            split: mask(&frames.split_mask),
            vertical: mask(&frames.vertical_mask),
            size: ((card.w * self.s).round(), (card.h * self.s).round()),
        }
    }

    /// Where the art may show: everywhere but under the border (the
    /// border layer's image, as this card draws it), so a frame of any
    /// shape clips the art.
    pub fn art_clip(&self, canvas: &Canvas) -> Option<resvg::tiny_skia::Mask> {
        let layer = self.template.manifest.layers.iter().find(|l| l.name == "border" && self.wants(l))?;
        let own = self.layout.layer_files.get(&layer.name).map(String::as_str);
        let file = own.or(layer.file.as_deref())?.replace("{border}", self.card.border().name());
        let placed = self.place(layer, &file)?;
        let mut mask = resvg::tiny_skia::Mask::new(canvas.pix.width(), canvas.pix.height())?;
        let w = canvas.pix.width() as usize;
        let data = mask.data_mut();
        // Clear outside the border's image, its alpha's inverse inside.
        data.fill(255);
        for (row, line) in data.chunks_exact_mut(w).enumerate() {
            for (m, a) in line.iter_mut().zip(blend::alpha_row(&placed, 0, row as i32, w)) {
                *m = 255 - a;
            }
        }
        Some(mask)
    }

    /// Draws one image layer, darkened on a night side, see-through as
    /// the frame effect has it.
    pub fn draw_layer(&self, canvas: &mut Canvas, layer: &LayerSpec) {
        let brightness = self.night.then(|| self.template.manifest.faces.night.layers.get(&layer.name)).flatten();
        let brightness = brightness.copied().filter(|&k| k < 1.);
        let opacity = self.effect().and_then(|effect| effect.opacity.get(&layer.name)).copied().filter(|&k| k < 1.);
        if brightness.is_none() && opacity.is_none() {
            self.draw_layer_lit(canvas, layer);
            return;
        }
        let mut lit =
            Canvas { pix: Pixmap::new(canvas.pix.width(), canvas.pix.height()).expect("same size"), s: canvas.s };
        self.draw_layer_lit(&mut lit, layer);
        if let Some(k) = brightness {
            darken(&mut lit.pix, k);
        }
        draw(&mut canvas.pix, &lit.pix, 0, 0, opacity.unwrap_or(1.));
    }

    fn draw_layer_lit(&self, canvas: &mut Canvas, layer: &LayerSpec) {
        if let Some(rel) = self.parts.get(&layer.name) {
            // The card's own: as it is, in no colour scheme.
            if let Some(placed) =
                self.rect(layer).and_then(|rect| crate::parts::place(self.template, rel, rect, layer.slice, self.s))
            {
                blit(canvas, &placed, 1.);
                return;
            }
            self.template.warn(format!("layer {}: {rel} doesn't load", layer.name));
        }
        // The layout's own image for the layer, else a back's, else the
        // frame effect's, else the layer's.
        let own = self.layout.layer_files.get(&layer.name).map(String::as_str);
        // (A modal double-faced card's back, whose layout has a hint
        // banner, has images of its own.)
        let spec = &self.template.manifest.faces.night;
        let mdfc = self.layout.hint.is_some().then(|| spec.mdfc.get(&layer.name)).flatten();
        let night = self.night.then(|| mdfc.or(spec.files.get(&layer.name))).flatten();
        let effect = self.effect().and_then(|effect| effect.files.get(&layer.name));
        // An empty file: the layer isn't drawn on this layout.
        let Some(file) = own
            .or(night.map(String::as_str))
            .or(effect.map(String::as_str))
            .or(layer.file.as_deref())
            .filter(|file| !file.is_empty())
        else {
            return;
        };
        let file = file.replace("{border}", self.card.border().name());
        if !file.contains("{frame}") {
            if let Some(placed) = self.place(layer, &file) {
                blit(canvas, &placed, 1.);
            }
            return;
        }
        let of = |key: &str| file.replace("{frame}", key);
        let pinline = || layer.pinline_mask.as_deref().and_then(|mask| self.place(layer, mask));
        let scheme = &self.scheme;
        // A coloured artifact's trim, gold (or plain land) plates, or a
        // hybrid's neutral plates: that frame's image with the colours
        // only in its pinline. A two-colour gold card's text box and crown
        // are its colours' own, blended.
        let blended = layer.gold_split && scheme.looks.len() > 1;
        let under = scheme
            .trim
            .filter(|_| layer.is_trim())
            .or(scheme.plates.filter(|_| !blended))
            .or(scheme.neutral.filter(|_| layer.neutral));
        let Some(under) = under else {
            if let Some(placed) = self.colors(layer, &file) {
                blit(canvas, &placed, 1.);
            }
            return;
        };
        if let Some(placed) = self.place(layer, &of(under)) {
            blit(canvas, &placed, 1.);
        }
        if let (Some(mask), Some(colors)) = (pinline(), self.colors(layer, &file)) {
            blit(canvas, &masked(&colors, &mask), 1.);
        }
    }

    /// `file`'s image in the scheme's looks, blended; made once per
    /// layer, file, looks, box and scale with the template.
    fn colors(&self, layer: &LayerSpec, file: &str) -> Option<Placed> {
        let scheme = &self.scheme;
        let key = format!(
            "{file}\n{layer:?}\n{:?}\n{:?} {:?} {:?}\n{} {} {}",
            self.rect(layer),
            scheme.looks,
            scheme.blend,
            scheme.plates,
            self.layout.width,
            self.layout.height,
            self.s
        );
        self.template.made(key, || self.blend_colors(layer, file))
    }

    fn blend_colors(&self, layer: &LayerSpec, file: &str) -> Option<Placed> {
        let looks = &self.scheme.looks;
        // A hybrid's P/T box: its last colour's.
        let looks = if layer.one_color { &looks[looks.len().saturating_sub(1)..] } else { looks };
        // A gold card's two colours' own images blended: their split
        // images, if any (a hybrid's halves are the colours' own).
        let gold = self.scheme.plates == Some("gold");
        let split = layer.split_file.as_deref().filter(|_| gold && looks.len() > 1);
        let images: Vec<Placed> = looks
            .iter()
            .filter_map(|look| match (look, split) {
                (Look::Plain(key), Some(split)) if self.template.has(&split.replace("{frame}", key)) => {
                    self.look(layer, split, *look)
                }
                _ => self.look(layer, file, *look),
            })
            .collect();
        match images.as_slice() {
            [] => None,
            [one] => Some(one.clone()),
            [a, b] if self.scheme.blend == Blend::Overlay => Some(blend::overlay(a, b)),
            _ => {
                let masks = self.masks();
                let tree = blend::tree(self.scheme.blend, images.len(), &masks);
                Some(blend::mix_images(&images, &tree, masks.size))
            }
        }
    }

    /// `file`'s image in `look`: a frame's own, or the land frame's with
    /// the colour's over it at `land_tint` and the colour's pinline.
    fn look(&self, layer: &LayerSpec, file: &str, look: Look) -> Option<Placed> {
        let of = |key: &str| file.replace("{frame}", key);
        match look {
            Look::Plain(key) => self.place(layer, &of(key)),
            Look::Land(color) => {
                // The template's land in the colour, if it has one.
                let own = of(crate::look::land_key(color));
                if self.template.has(&own) {
                    return self.place(layer, &own);
                }
                let land = self.place(layer, &of("land"))?;
                let Some(over) = self.place(layer, &of(color)) else {
                    return Some(land);
                };
                let mut pix = (*land.pix).clone();
                let (dx, dy) = (over.x - land.x, over.y - land.y);
                if layer.land_tint > 0. {
                    draw(&mut pix, &over.pix, dx, dy, layer.land_tint);
                }
                if let Some(mask) = layer.pinline_mask.as_deref().and_then(|m| self.place(layer, m)) {
                    draw(&mut pix, &masked(&over, &mask).pix, dx, dy, 1.);
                }
                Some(Placed { pix: Arc::new(pix), ..land })
            }
        }
    }
}

/// `pix`'s colours times `k`, its alpha as it is.
fn darken(pix: &mut Pixmap, k: f32) {
    let k = (k.clamp(0., 1.) * 256.) as u32;
    for px in pix.data_mut().as_chunks_mut::<4>().0 {
        for c in &mut px[..3] {
            *c = ((*c as u32 * k) >> 8) as u8;
        }
    }
}

fn draw(dst: &mut Pixmap, src: &Pixmap, x: i32, y: i32, opacity: f32) {
    let paint = PixmapPaint { opacity, ..Default::default() };
    dst.draw_pixmap(x, y, src.as_ref(), &paint, Transform::identity(), None);
}

pub(crate) fn blit(canvas: &mut Canvas, placed: &Placed, opacity: f32) {
    draw(&mut canvas.pix, &placed.pix, placed.x, placed.y, opacity);
}

/// `placed` with its alpha multiplied by `mask`'s (placed on the card
/// too).
fn masked(placed: &Placed, mask: &Placed) -> Placed {
    let mut pix = (*placed.pix).clone();
    let w = pix.width() as usize;
    for (y, line) in pix.data_mut().chunks_exact_mut(w * 4).enumerate() {
        let alphas = blend::alpha_row(mask, placed.x, placed.y + y as i32, w);
        for (px, k) in line.as_chunks_mut::<4>().0.iter_mut().zip(alphas) {
            if k == 255 {
                continue;
            }
            for c in px {
                *c = ((*c as u32 * k as u32 + 127) / 255) as u8;
            }
        }
    }
    Placed { pix: Arc::new(pix), ..placed.clone() }
}
