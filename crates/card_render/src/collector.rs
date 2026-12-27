//! The collector line along a card's bottom border: its number, set and
//! language, artist and the set's copyright.

use card::{Card, SetMeta};

use crate::layout::Box2;
use crate::parts;
use crate::render::{Draw, light_under_collector};
use crate::text::Face;

/// Where the artist and the copyright were put: both have to be readable.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Credits {
    pub artist: Option<Box2>,
    pub legal: Option<Box2>,
}

/// The least room between the artist and the copyright on one line.
const GAP: f32 = 14.;

/// Whether the card has a box in its bottom right corner, over the end of
/// the number's row: power and toughness, loyalty or defense.
fn has_corner_box(card: &Card) -> bool {
    card.has_power_toughness() || card.loyalty.is_some() || card.defense.is_some()
}

impl Draw<'_> {
    /// The collector line on the bottom border, as printed: the rarity's
    /// letter and the number (`U 0740`), then the set code and language
    /// (`FDN • EN`), a brush and the artist in small caps; the set's
    /// `copyright` at the right, on the number's row when the artist leaves it
    /// no room.
    pub(crate) fn collector(&mut self, card: &Card, set: &SetMeta) -> Credits {
        let spec = self.layout.collector.clone();
        let area = spec.area;
        let rarity = card.rarity().letter();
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
        let mut credits = Credits::default();
        let mut artist_at = None;
        let mut x = area.x + shaped.width() + size * 0.6;
        if let Some(artist) = card.artist.as_deref().filter(|a| !a.trim().is_empty()) {
            let cap = self.fonts.cap_height(Face::Collector) * size;
            let rel = self.template.manifest.faces.brush.clone();
            let brush = Box2 { x, y: second - cap * 1.05, w: cap * 2.2, h: cap * 1.1 };
            if let Some(b) = parts::draw_contained(self.canvas, self.template, &rel, brush, false) {
                x = b.right() + size * 0.3;
            }
            artist_at = Some((artist.trim().to_owned(), x));
        }
        let legal = set.copyright.trim();
        let right = self.layout.frame.right() - 18.;
        // Sizes as printed, unless the two would touch.
        let (mut artist_size, mut legal_size, mut legal_line) = (size * 1.12, size * 1.05, second);
        if let (Some((artist, x)), false) = (&artist_at, legal.is_empty()) {
            let name = self.fonts.fit_line(artist, Face::Artist, artist_size, 9., area.right() - x).width();
            let line = self.fonts.fit_line(legal, Face::Legal, legal_size, 9., right - x - 20.).width();
            let room = right - x - GAP;
            if name + line > room {
                if has_corner_box(card) {
                    // The box is over the end of the number's row: both
                    // smaller, by as much.
                    let scale = room / (name + line);
                    (artist_size, legal_size) = (artist_size * scale, legal_size * scale);
                } else {
                    legal_line = first;
                }
            }
        }
        if let Some((artist, x)) = &artist_at {
            let name = self.fonts.fit_line(artist, Face::Artist, artist_size, 9., area.right() - x);
            let at = Box2 { x: *x, y: second - name.baseline(), w: name.width(), h: name.baseline() };
            self.text(Face::Artist, &name, at.x, at.y, light);
            credits.artist = Some(at);
        }
        if !legal.is_empty() {
            let room = right - x - 20.;
            let shaped = self.fonts.fit_line(legal, Face::Legal, legal_size, 9., room);
            let at = Box2 {
                x: right - shaped.width(),
                y: legal_line - shaped.baseline(),
                w: shaped.width(),
                h: shaped.baseline(),
            };
            self.text(Face::Legal, &shaped, at.x, at.y, light);
            credits.legal = Some(at);
        }
        credits
    }
}

#[cfg(test)]
#[path = "collector_tests.rs"]
mod tests;
