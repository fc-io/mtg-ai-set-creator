//! A leveler's text box (Rise of the Eldrazi's level up cards): bands,
//! the card's own text in the first with its base P/T box
//! at the right, then each `LEVEL 2-6` level (`card::leveler`) with its
//! badge at the left, its abilities and its own P/T box. The bands are
//! shaded with the template's `faces.level_band`, more for each level,
//! and the P/T boxes are the template's `pt` layer moved onto each band.
//! The text is fitted at one size for every band, each band at least
//! as tall as its badge and P/T box, and the room left over shared.

use card::Card;
use card::leveler::{self, Level};

use crate::compose::Ctx;
use crate::layout::{Box2, Layout, Leveler};
use crate::render::Draw;
use crate::template::manifest::LayerSpec;
use crate::text::{Face, Para, paragraphs};

/// The text box's bands, top to bottom, `need` tall each at least, the
/// room left over shared between them.
pub(crate) fn bands(panel: Box2, need: &[f32]) -> Vec<Box2> {
    let extra = ((panel.h - need.iter().sum::<f32>()) / need.len() as f32).max(0.);
    let mut y = panel.y;
    need.iter()
        .map(|h| {
            let band = Box2 { y, h: h + extra, ..panel };
            y += h + extra;
            band
        })
        .collect()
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

fn levels_of(card: &Card) -> leveler::Leveler {
    leveler::parse(card.rules_text.as_deref().unwrap_or(""))
}

impl Draw<'_> {
    /// The bands and the one text size: the largest at which every band's
    /// text, and its badge and P/T box, fit the text box.
    fn plan(&mut self, card: &Card, spec: &Leveler) -> Plan {
        let rules = self.layout.rules.clone();
        let panel = rules.panel;
        let parsed = levels_of(card);
        let last = parsed.levels.len();
        let texts = std::iter::once(parsed.base.as_str()).chain(parsed.levels.iter().map(|l| l.text.as_str()));
        let paras: Vec<Vec<Para>> = texts
            .enumerate()
            .map(|(i, text)| paragraphs(text, if i == last { card.flavor_text.as_deref().unwrap_or("") } else { "" }))
            .collect();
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
        let mut size = rules.size;
        let need = loop {
            let need: Vec<f32> = paras
                .iter()
                .zip(&widths)
                .zip(&least)
                .map(|((p, area), least)| (self.height(p, *area, &rules, size) + 2. * pad).max(*least))
                .collect();
            if need.iter().sum::<f32>() <= panel.h || size <= rules.min_size {
                break need;
            }
            size -= 0.5;
        };
        let bands = bands(panel, &need);
        let areas = widths.iter().zip(&bands).map(|(w, band)| Box2 { y: band.y + pad, h: band.h - 2. * pad, ..*w });
        Plan { areas: areas.collect(), bands, paras, pts, levels: parsed.levels, size }
    }

    /// The shading over each level's band, darker for each, and its badge.
    pub(crate) fn leveler_bands(&mut self, card: &Card, spec: &Leveler) {
        let plan = self.plan(card, spec);
        let n = plan.levels.len();
        let band_file = self.template.manifest.faces.level_band.clone();
        let badge_file = self.template.manifest.faces.level_badge.clone();
        for (i, (level, band)) in plan.levels.iter().zip(&plan.bands[1..]).enumerate() {
            match self.template.place(&band_file, *band, [0., 6., 0., 2.], self.canvas.s) {
                Some(placed) => crate::compose::blit(self.canvas, &placed, (i + 1) as f32 / n as f32),
                None => self.template.warn(format!("no {band_file}")),
            }
            let [w, h] = spec.badge_size;
            let badge = Box2 { x: spec.badge_x, y: band.center_y() - h / 2., w, h };
            match self.template.place(&badge_file, badge, [0.; 4], self.canvas.s) {
                Some(placed) => crate::compose::blit(self.canvas, &placed, 1.),
                None => self.template.warn(format!("no {badge_file}")),
            }
            // `LEVEL` over `2-6`, centred left of the badge's point.
            let room = w * 0.66;
            let middle = badge.x + 6. + room / 2.;
            let top = Box2 { y: badge.y + h * 0.1, h: h * 0.26, ..badge };
            let label = self.fonts.fit_line("LEVEL", Face::Pt, spec.badge_label, 8., room);
            self.line(Face::Pt, &label, middle - label.width() / 2., top);
            let bottom = Box2 { y: badge.y + h * 0.38, h: h * 0.52, ..badge };
            let text = self.fonts.fit_line(&level.label, Face::Pt, spec.badge_text, 12., room);
            self.line(Face::Pt, &text, middle - text.width() / 2., bottom);
        }
    }

    /// The template's `pt` layer on each band that has a P/T.
    pub(crate) fn leveler_plates(&mut self, card: &Card, spec: &Leveler, ctx: &Ctx, layer: &LayerSpec) {
        let plan = self.plan(card, spec);
        for (band, pt) in plan.bands.iter().zip(&plan.pts) {
            if pt.is_none() {
                continue;
            }
            let mut moved = self.layout.clone();
            (moved.pt.plate, moved.pt.text) = pt_boxes(self.layout, *band);
            let ctx = Ctx { layout: &moved, parts: ctx.parts.clone(), scheme: ctx.scheme.clone(), ..*ctx };
            ctx.draw_layer(self.canvas, layer);
        }
    }

    /// Each band's text and P/T; the flavor text, if any, after the last.
    pub(crate) fn leveler_rules(&mut self, card: &Card, spec: &Leveler) {
        let rules = self.layout.rules.clone();
        let plan = self.plan(card, spec);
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
        let bands = bands(panel, &[60., 120., 60.]);
        assert_eq!(bands.len(), 3);
        assert_eq!(bands[0].y, panel.y);
        assert!((bands[2].bottom() - panel.bottom()).abs() < 0.01);
        assert!((bands[1].h - bands[0].h - 60.).abs() < 0.01);
        // The P/T box is centred in its band.
        let (plate, _) = pt_boxes(&layout, bands[1]);
        assert!((plate.center_y() - bands[1].center_y()).abs() < 0.01);
        // Four bands of the badge's height still fit.
        let spec = layout.leveler.as_ref().unwrap();
        assert!(4. * (spec.badge_size[1] + 4.) <= panel.h);
    }

    #[test]
    fn each_band_has_its_pt() {
        let card = Card::from_toml(
            "name = \"x\"\npower = \"1\"\ntoughness = \"1\"\nrules_text = \"Level up {W}\\nLEVEL 2-6\\n3/3\\nLEVEL 7+\\nFlying\"",
        )
        .unwrap();
        let levels = levels_of(&card).levels;
        assert_eq!(pts(&card, &levels), vec![Some("1/1".into()), Some("3/3".into()), None]);
    }
}
