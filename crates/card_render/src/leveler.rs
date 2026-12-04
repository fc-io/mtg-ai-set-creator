//! A leveler's text box (Rise of the Eldrazi's level up cards, as M15
//! prints them): bands, the card's own text in the first with its base
//! P/T box at the right, then each `LEVEL 2-6` level (`card::leveler`)
//! with its badge at the left, its abilities and its own P/T box. The
//! template's `level_band` layer shades each level's band, more for each
//! level, its `level_badge` layer is each badge and the P/T boxes are its
//! `pt` layer, each moved onto its band; its `level_shade` layer shades
//! each band's badge and P/T box as the band is shaded.
//! The bands keep the printed cards' proportions (`[leveler] bands`); the
//! text is set at one size for every band, the largest at which each
//! band's text fits its band; if that is smaller than the layout's
//! `fixed_min`, the bands whose text doesn't fit take room from the
//! others instead.

use std::sync::Arc;

use card::Card;
use card::leveler::{self, Level};
use resvg::tiny_skia::{BlendMode, Pixmap, PixmapPaint, Transform};

use crate::canvas::Canvas;
use crate::compose::Ctx;
use crate::layout::{Box2, Layout, Leveler};
use crate::render::Draw;
use crate::template::Placed;
use crate::template::manifest::LayerSpec;
use crate::text::{Face, Para, paragraphs};

/// The text box's bands, top to bottom: `want` tall (in proportion,
/// filling the panel), but each at least `need` tall, the bands that
/// need more taking it from the others in proportion.
pub(crate) fn bands(panel: Box2, want: &[f32], need: &[f32]) -> Vec<Box2> {
    let total: f32 = want.iter().sum();
    let mut heights: Vec<f32> = want.iter().map(|w| w * panel.h / total).collect();
    let mut grown = vec![false; want.len()];
    // Each round fixes the bands that need more than their share; at most
    // one round per band.
    for _ in 0..want.len() {
        let fixed: f32 = need.iter().zip(&grown).filter(|(_, g)| **g).map(|(n, _)| n).sum();
        let free: f32 = want.iter().zip(&grown).filter(|(_, g)| !**g).map(|(w, _)| w).sum();
        let room = (panel.h - fixed).max(0.);
        let mut changed = false;
        for i in 0..want.len() {
            heights[i] = if grown[i] { need[i] } else { want[i] * room / free.max(f32::EPSILON) };
            if !grown[i] && heights[i] < need[i] {
                grown[i] = true;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let mut y = panel.y;
    heights
        .iter()
        .map(|h| {
            let band = Box2 { y, h: *h, ..panel };
            y += h;
            band
        })
        .collect()
}

/// Text sizes from `from` down to `to` in steps of 0.5.
fn sizes(from: f32, to: f32) -> impl Iterator<Item = f32> {
    let steps = ((from - to) / 0.5).floor().max(0.) as usize;
    (0..=steps).map(move |i| from - i as f32 * 0.5)
}

/// The proportions of a card's bands with `levels` levels, from the
/// layout's heights of a two-level card.
fn proportions(spec: &Leveler, levels: usize) -> Vec<f32> {
    let [first, level, last] = spec.bands;
    let middle = levels.saturating_sub(1);
    std::iter::once(first).chain(std::iter::repeat_n(level, middle)).chain((levels > 0).then_some(last)).collect()
}

/// How a leveler's text box is laid out: its bands, each band's text
/// (and where it goes in its band, but for the height), P/T and the text
/// size.
struct Plan {
    bands: Vec<Box2>,
    paras: Vec<Vec<Para>>,
    areas: Vec<Box2>,
    pts: Vec<Option<String>>,
    levels: Vec<Level>,
    size: f32,
}

/// Each band's P/T, `None` for a band without one.
fn pts(card: &Card, levels: &[Level]) -> Vec<Option<String>> {
    let pt = |power: Option<&str>, toughness: Option<&str>| {
        (power.is_some() || toughness.is_some())
            .then(|| format!("{}/{}", power.unwrap_or("").trim(), toughness.unwrap_or("").trim()))
    };
    std::iter::once(pt(card.power.as_deref(), card.toughness.as_deref()))
        .chain(levels.iter().map(|level| pt(level.power.as_deref(), level.toughness.as_deref())))
        .collect()
}

/// The P/T box in `band`: the layout's `[pt]` plate at its x and size,
/// centred in the band; and its text box moved with it.
fn pt_boxes(layout: &Layout, band: Box2) -> (Box2, Box2) {
    let plate = layout.pt.plate;
    let dy = band.center_y() - plate.center_y();
    (Box2 { y: plate.y + dy, ..plate }, Box2 { y: layout.pt.text.y + dy, ..layout.pt.text })
}

/// The levels of the rules text drawn, its LEVEL lines in English or in
/// the language drawn.
fn levels_of(card: &Card, locale: &card::lang::Locale) -> leveler::Leveler {
    leveler::parse_with(locale.rules(card), locale.text("level", "LEVEL"))
}

impl Draw<'_> {
    /// The bands and the one text size (the module's doc says how), each
    /// band at least as tall as its badge and P/T box.
    fn plan(&mut self, card: &Card, spec: &Leveler) -> Plan {
        let rules = self.layout.rules.clone();
        let panel = rules.panel;
        let parsed = levels_of(card, self.locale);
        let last = parsed.levels.len();
        let flavor = self.locale.flavor(card);
        let texts = std::iter::once(parsed.base.as_str()).chain(parsed.levels.iter().map(|l| l.text.as_str()));
        let paras: Vec<Vec<Para>> =
            texts.enumerate().map(|(i, text)| paragraphs(text, if i == last { flavor } else { "" })).collect();
        let pts = pts(card, &parsed.levels);
        // Each band's text: from the text box's left (or after the badge)
        // to before the P/T box.
        let pad = rules.padding;
        let widths: Vec<Box2> = pts
            .iter()
            .enumerate()
            .map(|(i, pt)| {
                let left = if i == 0 { rules.text.x + pad } else { spec.text_x };
                let right = if pt.is_some() { self.layout.pt.plate.x - spec.pt_gap } else { panel.right() - pad };
                Box2 { x: left, y: panel.y, w: right - left, h: 0. }
            })
            .collect();
        let least: Vec<f32> = pts
            .iter()
            .enumerate()
            .map(|(i, pt)| {
                let badge = if i == 0 { 0. } else { spec.badge_size[1] };
                let plate = if pt.is_some() { self.layout.pt.plate.h } else { 0. };
                // A little room above and below; the text has its padding.
                badge.max(plate) + 4.
            })
            .collect();
        let want = proportions(spec, last);
        let printed = bands(panel, &want, &vec![0.; want.len()]);
        let need_at = |this: &mut Self, size: f32| -> Vec<f32> {
            paras
                .iter()
                .zip(&widths)
                .zip(&least)
                .map(|((p, area), least)| (this.height(p, *area, &rules, size) + 2. * pad).max(*least))
                .collect()
        };
        // The largest size, down to `fixed_min`, at which each band's text
        // fits its printed band, as printed levelers set less text larger;
        // else the largest at which all of it fits, the bands that need
        // more taking it from the others.
        let fixed = sizes(rules.size, spec.fixed_min.max(rules.min_size)).find_map(|size| {
            let need = need_at(self, size);
            need.iter().zip(&printed).all(|(need, band)| *need <= band.h + 0.01).then_some((size, need))
        });
        let (size, need) = fixed.unwrap_or_else(|| {
            let mut found = None;
            for size in sizes(rules.size, rules.min_size) {
                let need = need_at(self, size);
                let fits = need.iter().sum::<f32>() <= panel.h;
                found = Some((size, need));
                if fits {
                    break;
                }
            }
            found.expect("at least one size")
        });
        let bands = bands(panel, &want, &need);
        let areas = widths.iter().zip(&bands).map(|(w, band)| Box2 { y: band.y + pad, h: band.h - 2. * pad, ..*w });
        Plan { areas: areas.collect(), bands, paras, pts, levels: parsed.levels, size }
    }

    /// A `level_band` or `level_badge` layer on each level's band: the
    /// layout's text box moved to the band. The band's shading is drawn
    /// more strongly for each level, 1/n … n/n of it for n levels, and
    /// each badge is shaded as its band is. The `level_shade` layer is
    /// drawn only over the badges and P/T boxes.
    pub(crate) fn leveler_layer(&mut self, card: &Card, spec: &Leveler, ctx: &Ctx, layer: &LayerSpec) {
        if layer.area.as_deref() == Some("level_shade") {
            return;
        }
        let plan = self.plan(card, spec);
        let n = plan.levels.len();
        let shade = layer.area.as_deref() == Some("level_band");
        for (i, band) in plan.bands[1..].iter().enumerate() {
            let strength = (i + 1) as f32 / n as f32;
            let mut moved = self.layout.clone();
            moved.rules.panel = *band;
            let ctx = Ctx { layout: &moved, parts: ctx.parts.clone(), scheme: ctx.scheme.clone(), ..*ctx };
            let mut lit = self.blank();
            ctx.draw_layer(&mut lit, layer);
            if !shade {
                self.shade_box(&mut lit, &ctx, strength);
            }
            let placed = Placed { pix: Arc::new(lit.pix), x: 0, y: 0 };
            crate::compose::blit(self.canvas, &placed, if shade { strength } else { 1. });
        }
    }

    /// A clear canvas the card's size.
    fn blank(&self) -> Canvas {
        let (w, h) = (self.canvas.pix.width(), self.canvas.pix.height());
        Canvas { pix: Pixmap::new(w, h).expect("the card's size"), s: self.canvas.s }
    }

    /// The template's `level_shade` layer over what `lit` holds (a badge
    /// or P/T box on the band `ctx`'s text box is moved to), at
    /// `strength` of its opacity.
    fn shade_box(&self, lit: &mut Canvas, ctx: &Ctx, strength: f32) {
        let Some(layer) = self.template.manifest.layers.iter().find(|l| l.area.as_deref() == Some("level_shade"))
        else {
            return;
        };
        if !ctx.wants(layer) || strength <= 0. {
            return;
        }
        let mut shade = self.blank();
        ctx.draw_layer(&mut shade, layer);
        let atop = PixmapPaint { opacity: strength.min(1.), blend_mode: BlendMode::SourceAtop, ..Default::default() };
        lit.pix.draw_pixmap(0, 0, shade.pix.as_ref(), &atop, Transform::identity(), None);
    }

    /// `LEVEL` over `2-6` on a level's badge, each centred on the layout's
    /// `badge_text_x` at its baseline.
    fn badge_text(&mut self, spec: &Leveler, level: &Level, band: Box2) {
        let badge = spec.badge(band);
        // Up to the point.
        let room = 2. * (spec.badge_text_x - badge.x - 4.);
        let word = self.locale.text("level", "LEVEL").to_string();
        let label = self.fonts.fit_line(&word, Face::Pt, spec.badge_label, 8., room);
        let baseline = band.center_y() + spec.label_baseline;
        self.text(Face::Pt, &label, spec.badge_text_x - label.width() / 2., baseline - label.baseline(), false);
        let text = self.fonts.fit_line(&level.label, Face::Pt, spec.badge_text, 12., room);
        let baseline = band.center_y() + spec.text_baseline;
        self.text(Face::Pt, &text, spec.badge_text_x - text.width() / 2., baseline - text.baseline(), false);
    }

    /// The template's `pt` layer on each band that has a P/T, each level's
    /// shaded as its band is.
    pub(crate) fn leveler_plates(&mut self, card: &Card, spec: &Leveler, ctx: &Ctx, layer: &LayerSpec) {
        let plan = self.plan(card, spec);
        let n = plan.levels.len();
        for (i, (band, pt)) in plan.bands.iter().zip(&plan.pts).enumerate() {
            if pt.is_none() {
                continue;
            }
            let mut moved = self.layout.clone();
            (moved.pt.plate, moved.pt.text) = pt_boxes(self.layout, *band);
            moved.rules.panel = *band;
            let ctx = Ctx { layout: &moved, parts: ctx.parts.clone(), scheme: ctx.scheme.clone(), ..*ctx };
            let mut lit = self.blank();
            ctx.draw_layer(&mut lit, layer);
            if i > 0 {
                self.shade_box(&mut lit, &ctx, i as f32 / n as f32);
            }
            let placed = Placed { pix: Arc::new(lit.pix), x: 0, y: 0 };
            crate::compose::blit(self.canvas, &placed, 1.);
        }
    }

    /// Each band's text, badge text and P/T; the flavor text, if any,
    /// after the last.
    pub(crate) fn leveler_rules(&mut self, card: &Card, spec: &Leveler) {
        let rules = self.layout.rules.clone();
        let plan = self.plan(card, spec);
        for (level, band) in plan.levels.iter().zip(&plan.bands[1..]) {
            self.badge_text(spec, level, *band);
        }
        for (i, band) in plan.bands.iter().enumerate() {
            let (paras, area) = (&plan.paras[i], plan.areas[i]);
            if !paras.is_empty() {
                let laid = self.fonts.layout_rules(paras, area, None, &rules, plan.size, Face::Rules);
                self.draw_laid(&laid, area);
            }
            if let Some(pt) = &plan.pts[i] {
                let (plate, text_box) = pt_boxes(self.layout, *band);
                let label = self.fonts.fit_line(pt, Face::Pt, self.layout.pt.size, 16., text_box.w);
                self.line(Face::Pt, &label, plate.x + plate.w / 2. - label.width() / 2., text_box);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bands_split_the_text_box() {
        let layout = crate::layout::builtin_layout("leveler").unwrap();
        let panel = layout.rules.panel;
        // The room left over is shared; a band that needs more gets it.
        let spec = layout.leveler.as_ref().unwrap();
        // Two levels: the printed bands, when their text fits.
        let want = proportions(spec, 2);
        assert_eq!(want, spec.bands.to_vec());
        let bands = bands(panel, &want, &[60., 60., 60.]);
        assert_eq!(bands.len(), 3);
        assert_eq!(bands[0].y, panel.y);
        assert!((bands[2].bottom() - panel.bottom()).abs() < 0.01);
        let total: f32 = want.iter().sum();
        for (band, want) in bands.iter().zip(&want) {
            assert!((band.h - want * panel.h / total).abs() < 0.01);
        }
        // A band whose text needs more takes it from the others.
        let bands = super::bands(panel, &want, &[60., 160., 60.]);
        assert!((bands[1].h - 160.).abs() < 0.01);
        assert!((bands[2].bottom() - panel.bottom()).abs() < 0.01);
        assert!(bands[0].h / bands[2].h - want[0] / want[2] < 0.01);
        // One level, and three: the first band, middle levels and last.
        assert_eq!(proportions(spec, 1), vec![spec.bands[0], spec.bands[2]]);
        assert_eq!(proportions(spec, 3), vec![spec.bands[0], spec.bands[1], spec.bands[1], spec.bands[2]]);
        // The P/T box is centred in its band.
        let (plate, _) = pt_boxes(&layout, bands[1]);
        assert!((plate.center_y() - bands[1].center_y()).abs() < 0.01);
        // Four bands of the badge's height still fit.
        assert!(4. * (spec.badge_size[1] + 4.) <= panel.h);
    }

    #[test]
    fn each_band_has_its_pt() {
        let card = Card::from_toml(
            "name = \"x\"\npower = \"1\"\ntoughness = \"1\"\nrules_text = \"Level up {W}\\nLEVEL 2-6\\n3/3\\nLEVEL 7+\\nFlying\"",
        )
        .unwrap();
        let levels = levels_of(&card, &card::lang::Locale::english()).levels;
        assert_eq!(pts(&card, &levels), vec![Some("1/1".into()), Some("3/3".into()), None]);
    }
}
