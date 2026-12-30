//! Cards with more faces and the layouts beyond M15 (`card::faces`): which
//! face is drawn and how ([`draw_card`]), split cards' two halves on one
//! sideways card, battles turned sideways, and the parts only these
//! layouts have: the face mark by the name, a modal double-faced card's
//! hint strip, an adventure's page, a saga's chapter badges. Their images
//! and boxes come from the template (`[faces]`, the layouts' `face_icon`,
//! `hint`, `adventure` and `saga`; `docs/templates.md`).

use std::path::Path;

use card::art_match::ArtFolders;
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
    /// Which built-in landscape to draw if this is a basic in Play Mode.
    pub basic: Option<usize>,
}

impl Side {
    /// A double-faced card's back (transform, modal double-faced, battle
    /// or meld): its plates, P/T box and text box in night colors, the
    /// title, type line and P/T in light text (the template's
    /// `[faces.night]`), as printed.
    pub fn night(&self) -> bool {
        self.ix > 0
            && matches!(
                self.kind,
                Some(CardLayout::Transform | CardLayout::Battle | CardLayout::Meld | CardLayout::ModalDfc)
            )
    }
}

/// The art face `ix` of `card` shows: `art_override` (for the face the
/// options draw), else the face's `art`, else the image matching its name.
pub(crate) fn with_art(face: Card, root: &Path, art_override: Option<&str>) -> Card {
    with_art_in(face, &ArtFolders::new(root), art_override)
}

/// [`with_art`] with the set's art folders read once for every face.
pub(crate) fn with_art_in(mut face: Card, art: &ArtFolders, art_override: Option<&str>) -> Card {
    face.art = match art_override {
        Some(art) => Some(art.to_string()),
        None => card::art_versions::primary_art_in(art, &face),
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
/// render depends on besides the card's text. `melded` is [`meld_back`].
pub(crate) fn arts_in(
    card: &Card,
    art: &ArtFolders,
    face: usize,
    art_override: Option<&str>,
    melded: Option<&Card>,
) -> Vec<Option<String>> {
    let drawn = drawn_face(card, face);
    card.face_cards()
        .into_iter()
        .enumerate()
        .map(|(ix, f)| with_art_in(f, art, if ix == drawn { art_override } else { None }).art)
        .chain(melded.map(|melded| with_art_in(melded.clone(), art, None).art))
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
    opts: &crate::RenderOptions,
) -> Pixmap {
    let face = opts.face;
    let art_override = opts.art_override.as_deref();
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
    let basic = (card.face_count() == 1).then(|| crate::basic_lands::fallback(&drawn, set, opts)).flatten();
    let side = Side { ix, kind: Some(kind), other, basic };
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
    /// moon, a modal double-faced card's triangle (`{frame}` in its file:
    /// the card's frame key, a one-color land's its color's; the mark in
    /// the frame's colors).
    pub(crate) fn face_icon(&mut self, card: &Card, side: &Side) {
        let back = side.ix > 0 && side.kind != Some(CardLayout::ModalDfc);
        let rect = if back { self.layout.face_icon_back.or(self.layout.face_icon) } else { self.layout.face_icon };
        let Some(rect) = rect else { return };
        let spec = &self.template.manifest.faces;
        let rel = match (side.kind, side.ix) {
            (Some(CardLayout::ModalDfc), 0) => spec.mdfc_front.clone(),
            (Some(CardLayout::ModalDfc), _) => spec.mdfc_back.clone(),
            (_, 0) => spec.sun.clone(),
            _ => spec.moon.clone(),
        };
        // A land of one color (Valakut Stoneforge) has that color's.
        let frame = match (card.frame(), crate::look::land_colors(card).as_deref()) {
            (card::Frame::Land, Some([color])) => card::frame_color::frame_of(*color),
            (frame, _) => frame,
        };
        let rel = rel.replace("{frame}", crate::template::frame_key(frame));
        self.place(&rel, rect);
    }

    /// A chapter badge on the saga layout's edge, centered on `cy`, with
    /// its numerals.
    pub(crate) fn chapter(&mut self, saga: &Saga, cy: f32, numerals: &str) {
        let [w, h] = saga.badge_size;
        // One badge per numeral, stacked when a line has several.
        let numerals: Vec<&str> = numerals.split(',').map(str::trim).collect();
        let gap = saga.badge_gap;
        let total = numerals.len() as f32 * h + (numerals.len() as f32 - 1.) * gap;
        let rel = self.template.manifest.faces.chapter.clone();
        for (i, numeral) in numerals.iter().enumerate() {
            let b = Box2 { x: saga.badge_x - w / 2., y: cy - total / 2. + i as f32 * (h + gap), w, h };
            self.place(&rel, b);
            let label = self.fonts.fit_line(numeral, Face::Type, saga.badge_text, 12., w - 10.);
            self.line(Face::Type, &label, b.x + (b.w - label.width()) / 2., b);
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
            locale: self.locale,
        };
        // The name and type line light on the page's bars, as a back's.
        t.night = true;
        t.title(adventure);
        let types = crate::text::typographic(&t.locale.type_line(adventure).replace(" - ", " — "));
        let line = &spec.type_line;
        let shaped = t.fonts.fit_line(&types, Face::Type, line.size, line.min_size, line.text.w);
        t.line(Face::Type, &shaped, line.text.x, line.text);
        t.night = false;
        let text = Card { power: None, toughness: None, loyalty: None, defense: None, ..adventure.clone() };
        t.rules(&text);
    }

    /// A modal double-faced card's hint banner, as printed: the other
    /// side's card type at the left, and its mana cost (or, for a land,
    /// its mana ability) at the right; light text on the front's dark
    /// banner, dark on the back's light one.
    pub(crate) fn hint(&mut self, side: &Side) {
        let (Some(spec), Some(other)) = (self.layout.hint.clone(), side.other.as_ref()) else { return };
        let face = if side.ix == 0 { Face::Loyalty } else { Face::Type };
        let cost = other.mana_cost.as_deref().unwrap_or("");
        let right: Vec<Span> = if !card::mana::symbols(cost).is_empty() {
            rich(cost)
        } else if let Some(ability) = mana_ability(other, self.locale) {
            rich(ability.trim())
        } else {
            Vec::new()
        };
        let shaped = self.fonts.shape_scaled(&right, Face::Hint, spec.size, spec.size * 1.1, None, 1.1);
        let right_x = spec.text.right() - shaped.width();
        let top = spec.text.center_y() - shaped.height() / 2.;
        self.rich_light(Face::Hint, &shaped, right_x, top, side.ix > 0);
        let room = right_x - 12. - spec.text.x;
        let kind = card_type(other.type_line.as_deref().unwrap_or(""));
        let kind = if self.locale.is_english() { kind } else { self.locale.dict.type_line(&kind) };
        let name = self.fonts.fit_line(&kind, face, spec.size, 12., room);
        // Dark on the back's light banner, not in the back's light text.
        let night = std::mem::replace(&mut self.night, false);
        self.line(face, &name, spec.text.x, spec.text);
        self.night = night;
    }
}

/// A land's mana ability, for a modal double-faced card's hint: its
/// English line with "Add {", or the line at the same place in the
/// language drawn when that has a symbol too.
fn mana_ability<'a>(card: &'a Card, locale: &'a card::lang::Locale) -> Option<&'a str> {
    let english = card.rules_text.as_deref().unwrap_or("");
    let at = english.lines().position(|line| line.contains("Add {"))?;
    let shown = locale.rules(card).lines().nth(at).filter(|line| line.contains('{'));
    shown.or_else(|| english.lines().nth(at))
}

/// A type line's card types, without supertypes or subtypes: what a
/// modal double-faced card's hint banner names (`Legendary Creature —
/// Elf` → `Creature`).
pub(crate) fn card_type(type_line: &str) -> String {
    let types = type_line.split(['—', '-']).next().unwrap_or("");
    let supertypes = ["legendary", "basic", "snow", "world", "token", "ongoing", "elite", "host"];
    types
        .split_whitespace()
        .filter(|word| !supertypes.contains(&word.to_ascii_lowercase().as_str()))
        .collect::<Vec<_>>()
        .join(" ")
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
    fn hints_name_the_card_type() {
        assert_eq!(card_type("Legendary Creature — Elf Druid"), "Creature");
        assert_eq!(card_type("Land"), "Land");
        assert_eq!(card_type("Artifact Creature - Golem"), "Artifact Creature");
    }

    #[test]
    fn picks_the_face_drawn() {
        let dfc = Card::from_toml("name = \"a\"\nlayout = \"transform\"\n\n[[faces]]\nname = \"b\"\n").unwrap();
        assert_eq!((drawn_face(&dfc, 1), drawn_face(&dfc, 5)), (1, 1));
        let split = Card::from_toml("name = \"a\"\nlayout = \"split\"\n\n[[faces]]\nname = \"b\"\n").unwrap();
        assert_eq!(drawn_face(&split, 1), 0);
    }
}
