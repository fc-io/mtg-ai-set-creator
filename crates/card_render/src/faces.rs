//! Cards with more faces and the layouts beyond M15 (`card::faces`): which
//! face is drawn and how ([`draw_card`]), split cards' two halves on one
//! sideways card, battles turned sideways, and the parts only these
//! layouts have: the face mark by the name, a modal double-faced card's
//! hint strip, an adventure's page, a saga's chapter badges. Their images
//! and boxes come from the template (`[faces]`, the layouts' `face_icon`,
//! `hint`, `adventure` and `saga`; `docs/templates.md`).

use std::path::Path;

use card::{Card, CardLayout, SetMeta};
use resvg::tiny_skia::Pixmap;

use crate::compose;
use crate::layout::{Box2, Saga};
use crate::render::{Draw, draw};
use crate::template::Template;
use crate::text::{Face, Para, Span, rich};

/// Which face is drawn, of what kind of card, and the face it is drawn
/// with or against: an adventurer's adventure, the other side of a
/// double-faced card.
#[derive(Clone, Debug, Default)]
pub struct Side {
    pub ix: usize,
    pub kind: Option<CardLayout>,
    pub other: Option<Card>,
}

impl Side {
    /// A transform card's, a battle's or a meld card's back: drawn darker
    /// (the template's `[faces.night]`). A modal double-faced card's
    /// isn't.
    pub fn night(&self) -> bool {
        self.ix > 0 && matches!(self.kind, Some(CardLayout::Transform | CardLayout::Battle | CardLayout::Meld))
    }
}

/// The art face `ix` of `card` shows: `art_override` (for the face the
/// options draw), else the face's `art`, else the image matching its name.
pub(crate) fn with_art(mut face: Card, root: &Path, art_override: Option<&str>) -> Card {
    face.art = match art_override {
        Some(art) => Some(art.to_string()),
        None => card::art_versions::primary_art(root, &face),
    };
    face
}

/// The face of `card` a render with `face` draws: that side of a
/// double-faced card (the last if there are fewer; a meld card's back is
/// 1 whether or not it holds the melded card), a flip card turned upside
/// down for 1, else the front.
pub fn drawn_face(card: &Card, face: usize) -> usize {
    match card.card_layout() {
        CardLayout::Meld | CardLayout::Flip => face.min(1),
        layout if layout.double_faced() => face.min(card.face_count() - 1),
        _ => 0,
    }
}

/// Every face's art as drawn, with `art_override` on face `face`: what a
/// render depends on besides the card's text.
pub fn arts(card: &Card, root: &Path, face: usize, art_override: Option<&str>) -> Vec<Option<String>> {
    let drawn = drawn_face(card, face);
    card.face_cards()
        .into_iter()
        .enumerate()
        .map(|(ix, f)| with_art(f, root, if ix == drawn { art_override } else { None }).art)
        .chain(meld_back(card, root, face).map(|melded| with_art(melded, root, None).art))
        .collect()
}

/// The melded card a render of side `face` of `card` draws half of, if
/// it's another card's face.
pub(crate) fn meld_back(card: &Card, root: &Path, face: usize) -> Option<Card> {
    let held_elsewhere = card.card_layout() == CardLayout::Meld && card.face_count() == 1;
    (held_elsewhere && drawn_face(card, face) == 1).then(|| card::faces::meld_result(root, card)).flatten().map(|r| r.0)
}

/// Draws face `face` of `card` (portrait, the canonical size at scale
/// `s`): a split card's halves side by side, turned sideways; a battle
/// turned sideways; any other face on its layout.
pub(crate) fn draw_card(
    card: &Card,
    set: &SetMeta,
    root: &Path,
    template: &Template,
    s: f32,
    face: usize,
    art_override: Option<&str>,
) -> Pixmap {
    let kind = card.card_layout();
    let ix = drawn_face(card, face);
    match kind {
        CardLayout::Split if card.face_count() > 1 => {
            return crate::split::split(card, set, root, template, s, art_override);
        }
        CardLayout::Flip => return crate::flip::flip(card, set, root, template, s, art_override, ix == 1),
        CardLayout::Meld if ix == 1 => return crate::flip::meld_back(card, set, root, template, s),
        _ => {}
    }
    let drawn = with_art(card.face(ix).unwrap_or_else(|| card.clone()), root, art_override);
    let other = card.face(if ix == 0 { 1 } else { 0 }).filter(|_| card.face_count() > 1);
    let side = Side { ix, kind: Some(kind), other };
    let pix = draw(&drawn, set, root, template, s, &side);
    if pix.width() <= pix.height() {
        return pix;
    }
    let collector = &template.layout_for(&drawn).collector;
    let upright = turn(&pix);
    if !collector.upright {
        return upright;
    }
    crate::render::with_upright_collector(upright, collector, &drawn, set, template, s)
}

/// A landscape image turned a quarter to the left, so the printed card is
/// read by turning it clockwise.
pub(crate) fn turn(pix: &Pixmap) -> Pixmap {
    crate::art::to_pixmap(&image::imageops::rotate270(&crate::art::to_image(pix)))
}

/// An image turned a quarter to the right.
pub(crate) fn turn_right(pix: &Pixmap) -> Pixmap {
    crate::art::to_pixmap(&image::imageops::rotate90(&crate::art::to_image(pix)))
}

/// A saga's chapter lines, `I — …` or `II, III — …`: their numerals as
/// the paragraph's badge, the text after the dash as its text. `rules` is
/// the text `paras` was made from ([`paragraphs`]).
pub(crate) fn chapters(paras: &mut [Para], rules: &str) {
    let lines = rules.lines().map(str::trim).filter(|line| !line.is_empty());
    for (para, line) in paras.iter_mut().zip(lines) {
        if let Some((numerals, rest)) = chapter(line) {
            para.loyalty = Some(numerals);
            para.spans = rich(rest);
        }
    }
}

/// `II, III — Draw a card.` → (`II, III`, `Draw a card.`).
pub fn chapter(line: &str) -> Option<(String, &str)> {
    let (head, rest) = line.split_once(" — ").or_else(|| line.split_once(" - "))?;
    let numerals: Vec<&str> = head.split(',').map(str::trim).collect();
    let roman = |n: &str| !n.is_empty() && n.len() <= 4 && n.chars().all(|ch| matches!(ch, 'I' | 'V' | 'X'));
    numerals.iter().all(|n| roman(n)).then(|| (numerals.join(", "), rest.trim_start()))
}

impl Draw<'_> {
    /// The template's image `rel` on `rect`, if it loads.
    fn place(&mut self, rel: &str, rect: Box2) {
        match self.template.place(rel, rect, [0.; 4], self.canvas.s) {
            Some(placed) => compose::blit(self.canvas, &placed, 1.),
            None => self.template.warn(format!("no {rel}")),
        }
    }

    /// A double-faced card's mark by the name: a transform card's sun or
    /// moon, a modal double-faced card's triangle.
    pub(crate) fn face_icon(&mut self, side: &Side) {
        let Some(rect) = self.layout.face_icon else { return };
        let spec = &self.template.manifest.faces;
        let rel = match (side.kind, side.ix) {
            (Some(CardLayout::ModalDfc), 0) => spec.mdfc_front.clone(),
            (Some(CardLayout::ModalDfc), _) => spec.mdfc_back.clone(),
            (_, 0) => spec.sun.clone(),
            _ => spec.moon.clone(),
        };
        self.place(&rel, rect);
    }

    /// A chapter badge on the saga layout's edge, centred on `cy`, with
    /// its numerals.
    pub(crate) fn chapter(&mut self, saga: &Saga, cy: f32, numerals: &str) {
        let [w, h] = saga.badge_size;
        // One badge per numeral, stacked when a line has several.
        let numerals: Vec<&str> = numerals.split(',').map(str::trim).collect();
        let gap = 4.;
        let total = numerals.len() as f32 * h + (numerals.len() as f32 - 1.) * gap;
        let rel = self.template.manifest.faces.chapter.clone();
        for (i, numeral) in numerals.iter().enumerate() {
            let b = Box2 { x: saga.badge_x - w / 2., y: cy - total / 2. + i as f32 * (h + gap), w, h };
            self.place(&rel, b);
            let label = self.fonts.fit_line(numeral, Face::Loyalty, saga.badge_text, 12., w - 10.);
            self.line(Face::Loyalty, &label, b.x + (b.w - label.width()) / 2., b);
        }
    }

    /// An adventurer's adventure on its page: name and cost, type line,
    /// text.
    pub(crate) fn adventure(&mut self, side: &Side) {
        let (Some(spec), Some(adventure)) = (self.layout.adventure.clone(), side.other.as_ref()) else { return };
        let page = crate::layout::Layout {
            title: spec.title.clone(),
            cost: spec.cost.clone(),
            rules: spec.rules.clone(),
            ..self.layout.clone()
        };
        let mut t = Draw {
            canvas: &mut *self.canvas,
            fonts: &mut *self.fonts,
            template: self.template,
            layout: &page,
            parts: self.parts,
            night: self.night,
        };
        t.title(adventure);
        let types = adventure.type_line.as_deref().unwrap_or("").replace(" - ", " — ");
        let line = &spec.type_line;
        let shaped = t.fonts.fit_line(&types, Face::Type, line.size, line.min_size, line.text.w);
        t.line(Face::Type, &shaped, line.text.x, line.text);
        let text = Card { power: None, toughness: None, loyalty: None, defense: None, ..adventure.clone() };
        t.rules(&text);
    }

    /// A modal double-faced card's strip naming the other side: its mark,
    /// its name, and its mana cost (or, for a land, its mana ability).
    pub(crate) fn hint(&mut self, side: &Side) {
        let (Some(spec), Some(other)) = (self.layout.hint.clone(), side.other.as_ref()) else { return };
        let faces = &self.template.manifest.faces;
        let rel = if side.ix == 0 { faces.mdfc_back.clone() } else { faces.mdfc_front.clone() };
        let d = spec.text.h * 0.8;
        self.place(&rel, Box2 { x: spec.plate.x + 10., y: spec.plate.center_y() - d / 2., w: d, h: d });
        let cost = other.mana_cost.as_deref().unwrap_or("");
        let right: Vec<Span> = if !card::mana::symbols(cost).is_empty() {
            rich(cost)
        } else if let Some(ability) =
            other.rules_text.as_deref().unwrap_or("").lines().find(|line| line.contains("Add {"))
        {
            rich(ability.trim())
        } else {
            vec![Span::Text { text: other.type_line.clone().unwrap_or_default(), italic: false }]
        };
        // Symbols as big as the bold strip text's, ringed light to read on
        // the dark plate.
        let shaped = self.fonts.shape_scaled(&right, Face::Loyalty, spec.size, spec.size * 1.1, None, 1.2);
        let right_x = spec.text.right() - shaped.width();
        let top = spec.text.center_y() - shaped.height() / 2.;
        self.rich_ringed(Face::Loyalty, &shaped, right_x, top, Some((0xe9e4da, 1.5)));
        let room = right_x - 12. - spec.text.x;
        let name = self.fonts.fit_line(other.name.trim(), Face::Loyalty, spec.size, 12., room);
        self.line(Face::Loyalty, &name, spec.text.x, spec.text);
    }
}

/// A face's paragraphs, for tests.
#[cfg(test)]
pub(crate) fn saga_paragraphs(rules: &str) -> Vec<Para> {
    let mut paras = crate::text::paragraphs(rules, "");
    chapters(&mut paras, rules);
    paras
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_chapters() {
        assert_eq!(chapter("II, III — Draw a card."), Some(("II, III".into(), "Draw a card.")));
        assert_eq!(chapter("I - Scry 2."), Some(("I".into(), "Scry 2.")));
        assert_eq!(chapter("Flying — not a chapter"), None);
        let paras = saga_paragraphs("(Reminder.)\nI — One.\nII — Two.");
        assert_eq!(paras[0].loyalty, None);
        assert_eq!(paras[2].loyalty.as_deref(), Some("II"));
    }

    #[test]
    fn picks_the_face_drawn() {
        let dfc = Card::from_toml("name = \"a\"\nlayout = \"transform\"\n\n[[faces]]\nname = \"b\"\n").unwrap();
        assert_eq!((drawn_face(&dfc, 1), drawn_face(&dfc, 5)), (1, 1));
        let split = Card::from_toml("name = \"a\"\nlayout = \"split\"\n\n[[faces]]\nname = \"b\"\n").unwrap();
        assert_eq!(drawn_face(&split, 1), 0);
    }
}
