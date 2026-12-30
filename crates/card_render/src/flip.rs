//! Cards whose faces share a side: a flip card's two halves, the second
//! upside down, and a meld card's back, half of the melded card.

use std::path::Path;

use card::{Card, CardLayout, MeldHalf, SetMeta};
use resvg::tiny_skia::{Mask, Pixmap};

use crate::canvas::{Canvas, rounded};
use crate::faces::{Side, turn, with_art};
use crate::layout::Box2;
use crate::render::{card_outline, draw, draw_on};
use crate::template::Template;

/// A flip card: the first face on the flip layout, then the second drawn
/// on it too and turned upside down about the art window's middle, over the
/// bottom from the art window to the frame's edge. `upside_down` turns
/// the whole card, as the preview's Flip does.
pub(crate) fn flip(
    card: &Card,
    set: &SetMeta,
    root: &Path,
    template: &Template,
    s: f32,
    art_override: Option<&str>,
    upside_down: bool,
) -> Pixmap {
    let layout = template.layout_named("flip");
    let first = with_art(card.face(0).unwrap_or_else(|| card.clone()), root, art_override);
    let side = |ix| Side { ix, kind: Some(CardLayout::Flip), ..Default::default() };
    let top = draw_on(layout, &first, set, root, template, s, &side(0));
    let mut canvas = Canvas { pix: top, s };
    if let Some(second) = card.face(1) {
        let bottom = draw_on(layout, &second, set, root, template, s, &side(1));
        let turned = rotate180(&bottom);
        // rotate180 turns about the card's middle; move it to the frame's.
        // Turned about the art window's middle, so the second face's
        // plates mirror the first's round the art, as printed.
        let art = layout.art.window;
        let dy = ((art.y + art.bottom() - layout.height as f32) * s).round() as i32;
        let from = layout.art.window.bottom();
        let area = Box2 { x: 0., y: from, w: layout.width as f32, h: layout.frame.bottom() - from };
        let mask: Mask = canvas.mask(&rounded(area, 0.));
        canvas.blit(&turned, 0, dy, Some(&mask));
    }
    if upside_down { rotate180(&canvas.pix) } else { canvas.pix }
}

fn rotate180(pix: &Pixmap) -> Pixmap {
    crate::art::to_pixmap(&image::imageops::rotate180(&crate::art::to_image(pix)))
}

/// A meld card's back: the melded card ([`card::faces::meld_result`])
/// drawn as a back, scaled to twice a card's size across two cards laid
/// sideways one above the other, and this card's half of it, turned a
/// quarter to the left as a split card is. With no melded card found, a
/// back named after `melds_into`.
pub(crate) fn meld_back(card: &Card, set: &SetMeta, root: &Path, template: &Template, s: f32) -> Pixmap {
    let (melded, half) = card::faces::meld_result(root, card).unwrap_or_else(|| {
        let name = card
            .melds_into
            .clone()
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| set.locale.text("melded_card", "Melded card").into());
        let placeholder = Card {
            name,
            layout: card.layout.clone(),
            color: Some(card.frame().name().to_string()),
            rarity: card.rarity.clone(),
            ..Default::default()
        };
        (placeholder, MeldHalf::Bottom)
    });
    let melded = with_art(melded, root, None);
    let side = Side { ix: 1, kind: Some(CardLayout::Meld), ..Default::default() };
    let whole = draw(&melded, set, root, template, s, &side);
    let portrait = template.layout_named("regular");
    let (w, h) = (portrait.height as f32, portrait.width as f32);
    let mut canvas = Canvas::new(w as u32, h as u32, s);
    crate::split::fill_border(&mut canvas, template, card, Box2 { x: 0., y: 0., w, h });
    // The melded card, as wide as a card is long: two cards' widths tall.
    let k = w / portrait.width as f32;
    let (bw, bh) = ((w * s).round() as u32, (portrait.height as f32 * k * s).round() as u32);
    let big = image::imageops::resize(&crate::art::to_image(&whole), bw, bh, image::imageops::FilterType::Lanczos3);
    let pad = (2. * h * s - bh as f32) / 2.;
    let y = match half {
        MeldHalf::Top => pad,
        MeldHalf::Bottom => pad - h * s,
    };
    canvas.blit(&crate::art::to_pixmap(&big), 0, y.round() as i32, None);
    let outline = crate::layout::Layout { width: w as u32, height: h as u32, ..portrait.clone() };
    let mask = canvas.mask(&card_outline(&outline));
    crate::over::apply_mask(&mut canvas.pix, &mask);
    turn(&canvas.pix)
}
