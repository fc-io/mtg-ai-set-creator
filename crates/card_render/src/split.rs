//! Split cards on one card with one border and one collector line: the
//! two halves side by side, sideways (a fuse card's fuse bar under them),
//! or an aftermath's first half on top and its second turned a quarter on
//! the bottom. Each half is drawn on its own layout (`split`, or
//! `aftermath` and `aftermath_turned`) and its frame, inside its border,
//! fitted into the layout's `[halves]` box (`docs/templates.md`).

use std::path::Path;

use card::{Card, CardLayout, SetMeta, SplitKind};
use resvg::tiny_skia::{IntRect, Pixmap};

use crate::canvas::{Canvas, rgba, solid};
use crate::faces::{Side, turn, turn_right, with_art};
use crate::layout::{Box2, Halves, Layout};
use crate::render::{Draw, card_outline, draw_on, with_upright_collector};
use crate::template::Template;
use crate::text::Face;

/// Draws a split card: its halves, the bar of a fuse card, the shared
/// border and collector line; upright.
pub(crate) fn split(
    card: &Card,
    set: &SetMeta,
    root: &Path,
    template: &Template,
    s: f32,
    art_override: Option<&str>,
) -> Pixmap {
    let kind = card.split_kind();
    let (first, second) = match kind {
        SplitKind::Aftermath => ("aftermath", "aftermath_turned"),
        _ => ("split", "split"),
    };
    let layouts = [template.layout_named(first), template.layout_named(second)];
    let halves = halves(layouts[0], first);
    let mut canvas = Canvas::new(halves.width, halves.height, s);
    let whole = Box2 { x: 0., y: 0., w: halves.width as f32, h: halves.height as f32 };
    // The border under the halves: each half's frame, cut out of its own
    // border, sits on it.
    fill_border(&mut canvas, template, card, whole);
    let fuse = halves.fuse.as_ref().filter(|_| kind == SplitKind::Fuse);
    for (ix, layout) in layouts.into_iter().enumerate() {
        let Some(mut face) = card.face(ix) else { continue };
        face = with_art(face, root, if ix == 0 { art_override } else { None });
        if fuse.is_some() {
            let word = set.locale.text("fuse", "Fuse");
            face.rules_text = face.rules_text.map(|text| without_fuse(&text, word));
            for own in face.lang.values_mut() {
                own.rules_text = own.rules_text.take().map(|text| without_fuse(&text, word));
            }
        }
        let mut slot = if ix == 0 { halves.first } else { halves.second };
        if let Some(fuse) = fuse {
            slot.h = fuse.plate.y - 8. - slot.y;
        }
        let turned = ix == 1 && halves.turned;
        // A slot squatter than the half's frame (a fuse card's): a shorter
        // art window, rather than a smaller half.
        let (sw, sh) = if turned { (slot.h, slot.w) } else { (slot.w, slot.h) };
        let bounds = layout.frame_bounds();
        let layout = shortened(layout, bounds.h - bounds.w * sh / sw);
        let side = Side { ix, kind: Some(CardLayout::Split), ..Default::default() };
        let pix = draw_on(&layout, &face, set, root, template, s, &side);
        let mut frame = crop(&pix, layout.frame_bounds(), s);
        if turned {
            // Read by turning the card a quarter to the left, as printed
            // aftermath halves are.
            frame = turn_right(&frame);
        }
        fit_into(&mut canvas, &frame, slot);
    }
    let layout = Layout {
        width: halves.width,
        height: halves.height,
        collector: halves.collector.clone(),
        ..layouts[0].clone()
    };
    let mut fonts = crate::text::fonts();
    fonts.use_template(template);
    let parts = crate::parts::Parts::default();
    let locale = &set.locale;
    let mut t =
        Draw { canvas: &mut canvas, fonts: &mut fonts, template, layout: &layout, parts: &parts, night: false, locale };
    if let Some(fuse) = fuse {
        t.fuse_bar(fuse);
    }
    let artists: Vec<String> = card.face_cards().iter().filter_map(|face| face.artist.clone()).collect();
    let mut credit = card.clone();
    credit.artist = Some(artists.iter().fold(Vec::<&str>::new(), |mut all, a| {
        if !all.contains(&a.trim()) {
            all.push(a.trim());
        }
        all
    }))
    .map(|all| all.join(" & "))
    .filter(|all| !all.is_empty());
    let sideways = layout.landscape();
    if !sideways {
        t.collector(&credit, set);
    }
    drop(fonts);
    let mask = canvas.mask(&card_outline(&layout));
    crate::over::apply_mask(&mut canvas.pix, &mask);
    if !sideways {
        return canvas.pix;
    }
    // Along the bottom of the card turned upright, as printed.
    with_upright_collector(turn(&canvas.pix), &halves.collector, &credit, set, template, s)
}

/// The `[halves]` of layout `name`, or the default's if a set's layout
/// file has none.
fn halves(layout: &Layout, name: &str) -> Halves {
    layout
        .halves
        .clone()
        .or_else(|| crate::layout::builtin_layout(name).and_then(|layout| layout.halves))
        .expect("the default split and aftermath layouts have [halves]")
}

/// `layout` with its art window `by` shorter and everything under it
/// moved up, if `by` is more than a few pixels (at most half the art).
fn shortened(layout: &Layout, by: f32) -> Layout {
    let by = by.min(layout.art.window.h / 2.);
    let mut layout = layout.clone();
    if by < 4. {
        return layout;
    }
    let below = layout.art.window.bottom();
    let up = |b: &mut Box2| {
        if b.y >= below - 1. {
            b.y -= by;
        }
    };
    up(&mut layout.type_line.plate);
    up(&mut layout.type_line.text);
    up(&mut layout.rules.panel);
    up(&mut layout.rules.text);
    up(&mut layout.pt.plate);
    up(&mut layout.pt.text);
    up(&mut layout.collector.area);
    if let Some(tab) = layout.frame_tab.as_mut() {
        up(tab);
    }
    layout.set_symbol.center_y -= by;
    layout.art.window.h -= by;
    layout.art.borderless.h -= by;
    layout.frame.h -= by;
    layout.height -= by.round() as u32;
    layout
}

/// `text` without its `Fuse …` lines (or `word …`, the language's): the
/// fuse bar says it once.
fn without_fuse(text: &str, word: &str) -> String {
    let fuse = |line: &str| {
        let line = line.trim_start();
        line.starts_with("Fuse") || (!word.trim().is_empty() && line.starts_with(word.trim()))
    };
    text.lines().filter(|line| !fuse(line)).collect::<Vec<_>>().join("\n")
}

/// The part of `pix` in canonical `b`.
pub(crate) fn crop(pix: &Pixmap, b: Box2, s: f32) -> Pixmap {
    let (x, y) = ((b.x * s).round() as i32, (b.y * s).round() as i32);
    let (w, h) = ((b.w * s).round() as u32, (b.h * s).round() as u32);
    IntRect::from_xywh(x, y, w, h).and_then(|rect| pix.clone_rect(rect)).unwrap_or_else(|| pix.clone())
}

/// `pix` (physical) scaled to fit canonical `slot`, centered in it.
pub(crate) fn fit_into(canvas: &mut Canvas, pix: &Pixmap, slot: Box2) {
    let s = canvas.s;
    let k = (slot.w * s / pix.width() as f32).min(slot.h * s / pix.height() as f32);
    let (w, h) = ((pix.width() as f32 * k).round() as u32, (pix.height() as f32 * k).round() as u32);
    let image = crate::art::to_image(pix);
    let small = if (w, h) == image.dimensions() {
        image
    } else {
        image::imageops::resize(&image, w, h, image::imageops::FilterType::Lanczos3)
    };
    let x = (slot.x * s + (slot.w * s - w as f32) / 2.).round() as i32;
    let y = (slot.y * s + (slot.h * s - h as f32) / 2.).round() as i32;
    canvas.blit(&crate::art::to_pixmap(&small), x, y, None);
}

/// Fills `whole` with the color of the card's border (the template's
/// border image, sampled at its left edge), under the halves.
pub(crate) fn fill_border(canvas: &mut Canvas, template: &Template, card: &Card, whole: Box2) {
    let border = format!("borders/{}.png", card.border().name());
    let colour = template.place(&border, whole, [60., 60., 60., 90.], canvas.s).and_then(|placed| {
        let (x, y) = ((6. * canvas.s) as u32, placed.pix.height() / 2);
        placed.pix.pixel(x, y).map(|c| c.demultiply())
    });
    let (r, g, b) = colour.map_or((12, 12, 12), |c| (c.red(), c.green(), c.blue()));
    let hex = (r as u32) << 16 | (g as u32) << 8 | b as u32;
    canvas.fill(&crate::canvas::rounded(whole, 0.), &solid(rgba(hex, 1.)));
}

impl Draw<'_> {
    /// A fuse card's bar: the template's fuse bar with "Fuse" at its
    /// start, as printed.
    fn fuse_bar(&mut self, spec: &crate::layout::Line) {
        let rel = self.template.manifest.faces.fuse.clone();
        let rect = Box2 { x: spec.plate.x - 2., y: spec.plate.y - 2., w: spec.plate.w + 4., h: spec.plate.h + 8. };
        match self.template.place(&rel, rect, [28., 14., 28., 14.], self.canvas.s) {
            Some(placed) => crate::compose::blit(self.canvas, &placed, 1.),
            None => self.template.warn(format!("no {rel}")),
        }
        let fuse = self.locale.text("fuse", "Fuse").to_string();
        let word = self.fonts.fit_line(&fuse, Face::Type, spec.size, spec.min_size, spec.text.w);
        self.line(Face::Type, &word, spec.text.x, spec.text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuse_lines_go() {
        assert_eq!(without_fuse("Turn deals 3.\nFuse (You may cast…)", "Fuse"), "Turn deals 3.");
        assert_eq!(without_fuse("Vänd.\nSammanfoga (Du får…)", "Sammanfoga"), "Vänd.");
    }
}
