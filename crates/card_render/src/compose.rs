//! The frame from the template's layers, bottom to top: each layer's
//! image placed on its layout box, in the card's look (`look.rs`). Two
//! colours blend through the template's masks: a gold frame's pinlines
//! through each layer's `pinline_mask` and the split mask, a hybrid
//! frame's every layer through the split mask; a land's colour shows over
//! the land frame at the layer's `land_tint`.

use std::sync::Arc;

use card::{Border, Card};
use resvg::tiny_skia::{Pixmap, PixmapPaint, Transform};

use crate::canvas::Canvas;
use crate::layout::{Box2, Layout};
use crate::look::{Look, Scheme};
use crate::parts::Parts;
use crate::template::manifest::{LayerSpec, When};
use crate::template::{Placed, Template, border_key};

/// What a layer is drawn for.
pub(crate) struct Ctx<'a> {
    pub template: &'a Template,
    pub layout: &'a Layout,
    pub card: &'a Card,
    pub scheme: Scheme,
    pub s: f32,
    /// The card's part overrides; a layer named after one draws it.
    pub parts: Parts,
    /// A transform or meld card's back: layers darkened as the template's
    /// `[faces.night]` says.
    pub night: bool,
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
        }
    }

    /// Whether `layer` is drawn on this card.
    pub fn wants(&self, layer: &LayerSpec) -> bool {
        let card = self.card;
        let types = card.type_line.as_deref().unwrap_or("").to_ascii_lowercase();
        match layer.when {
            When::Always => true,
            When::Bordered => card.border() != Border::Borderless,
            When::Borderless => card.border() == Border::Borderless,
            When::Legendary => types.contains("legendary"),
            When::Pt => card.has_power_toughness() && card.loyalty.is_none(),
            When::Loyalty => card.loyalty.is_some(),
            When::Defense => card.defense.is_some() && self.layout.defense.is_some(),
            When::Adventure => self.layout.adventure.is_some(),
            When::Hint => self.layout.hint.is_some(),
            When::Text => {
                self.layout.textless.is_none()
                    || !card.rules_text.as_deref().unwrap_or("").trim().is_empty()
                    || !card.flavor_text.as_deref().unwrap_or("").trim().is_empty()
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

    /// The split mask over the whole card.
    fn split(&self) -> Option<Placed> {
        let card = Box2 { x: 0., y: 0., w: self.layout.width as f32, h: self.layout.height as f32 };
        self.template.place(&self.template.manifest.frames.split_mask, card, [0.; 4], self.s)
    }

    /// Draws one image layer, darkened on a night side.
    pub fn draw_layer(&self, canvas: &mut Canvas, layer: &LayerSpec) {
        let brightness = self.night.then(|| self.template.manifest.faces.night.layers.get(&layer.name)).flatten();
        let Some(&k) = brightness.filter(|&&k| k < 1.) else {
            self.draw_layer_lit(canvas, layer);
            return;
        };
        let mut lit =
            Canvas { pix: Pixmap::new(canvas.pix.width(), canvas.pix.height()).expect("same size"), s: canvas.s };
        self.draw_layer_lit(&mut lit, layer);
        darken(&mut lit.pix, k);
        draw(&mut canvas.pix, &lit.pix, 0, 0, 1.);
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
        let Some(file) = layer.file.as_deref() else {
            return;
        };
        let file = file.replace("{border}", border_key(self.card.border()));
        if !file.contains("{frame}") {
            if let Some(placed) = self.place(layer, &file) {
                blit(canvas, &placed, 1.);
            }
            return;
        }
        let of = |key: &str| file.replace("{frame}", key);
        let pinline = || layer.pinline_mask.as_deref().and_then(|mask| self.place(layer, mask));
        match self.scheme {
            Scheme::One(look) => {
                if let Some(placed) = self.look(layer, &file, look) {
                    blit(canvas, &placed, 1.);
                }
            }
            Scheme::Gold { left, right } => {
                if let Some(placed) = self.place(layer, &of("gold")) {
                    blit(canvas, &placed, 1.);
                }
                // The pinline: the left colour's, then the right's
                // fading in across the middle.
                if let Some(mask) = pinline() {
                    let split = self.split();
                    if let Some(placed) = self.place(layer, &of(left)) {
                        blit(canvas, &masked(&placed, Some(&mask), None), 1.);
                    }
                    if let Some(placed) = self.place(layer, &of(right)) {
                        blit(canvas, &masked(&placed, Some(&mask), split.as_ref()), 1.);
                    }
                }
            }
            Scheme::Split { left, right } => {
                if let Some(placed) = self.look(layer, &file, left) {
                    blit(canvas, &placed, 1.);
                }
                if let (Some(placed), Some(split)) = (self.look(layer, &file, right), self.split()) {
                    blit(canvas, &masked(&placed, None, Some(&split)), 1.);
                }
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
                    draw(&mut pix, &masked(&over, Some(&mask), None).pix, dx, dy, 1.);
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

/// `placed` with its alpha multiplied by `mask`'s and `split`'s (both
/// placed on the card too).
fn masked(placed: &Placed, mask: Option<&Placed>, split: Option<&Placed>) -> Placed {
    let mut pix = (*placed.pix).clone();
    let (w, h) = (pix.width() as i32, pix.height() as i32);
    let alpha_at = |m: &Placed, x: i32, y: i32| -> u32 {
        let (mx, my) = (placed.x + x - m.x, placed.y + y - m.y);
        if mx < 0 || my < 0 || mx >= m.pix.width() as i32 || my >= m.pix.height() as i32 {
            return 0;
        }
        m.pix.data()[((my * m.pix.width() as i32 + mx) * 4 + 3) as usize] as u32
    };
    let data = pix.data_mut();
    for y in 0..h {
        for x in 0..w {
            let mut k = 255u32;
            if let Some(m) = mask {
                k = k * alpha_at(m, x, y) / 255;
            }
            if let Some(m) = split {
                k = k * alpha_at(m, x, y) / 255;
            }
            if k == 255 {
                continue;
            }
            let at = ((y * w + x) * 4) as usize;
            for c in &mut data[at..at + 4] {
                *c = ((*c as u32 * k + 127) / 255) as u8;
            }
        }
    }
    Placed { pix: Arc::new(pix), ..placed.clone() }
}
