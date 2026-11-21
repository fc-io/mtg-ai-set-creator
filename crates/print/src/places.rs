//! What each place on the front pages shows, and what goes behind it: the
//! one rule for the PDF ([`crate::Plan`]), the Pick Order tab's List and
//! Print preview and the `print`/`pickorder` summaries, so their counts
//! and pages always agree.
//!
//! Every copy of an item prints its front. A double-faced card's back
//! ([`card::Card::sides`]) goes behind its front on the back page when
//! backs are printed ([`duplex`]); without them it is a card of its own,
//! right after each copy.

use std::path::Path;

use card::Card;
use card::pickorder::{PrintOrder, PrintSettings, sheets};

use crate::layout::PER_PAGE;

/// One place on the front pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// The item printed: its index in the items given to [`places`].
    pub item: usize,
    /// Which copy of the item (from 0); copies cycle through the printed
    /// art ([`card::art_versions::art_for_copy`]).
    pub copy: usize,
    /// The side shown: 0 the front, 1 a double-faced card's back printed
    /// as a card of its own.
    pub side: usize,
    /// With duplex backs, the side printed behind it (a double-faced
    /// card's back); `None` for the card back, or with no back pages.
    pub back: Option<usize>,
}

/// The places on the front pages for `items` (each a count and its card,
/// `None` for one that can't be printed) in `order`: the print order
/// ([`sheets::sequence`]), each copy followed by its other sides unless
/// `duplex`.
pub fn places(items: &[(u32, Option<&Card>)], order: PrintOrder, seed: u64, duplex: bool) -> Vec<Place> {
    let slots = sheets::sequence(items, order, seed);
    let copies = sheets::copy_numbers(&slots);
    let mut places = Vec::with_capacity(slots.len());
    for (&item, copy) in slots.iter().zip(copies) {
        let sides = items[item].1.map_or(1, Card::sides);
        places.push(Place { item, copy, side: 0, back: (duplex && sides > 1).then_some(1) });
        if !duplex {
            places.extend((1..sides).map(|side| Place { item, copy, side, back: None }));
        }
    }
    places
}

/// Pages of fronts for `places` places, nine to a page.
pub fn front_pages(places: usize) -> usize {
    places.div_ceil(PER_PAGE)
}

/// Pages in the PDF: the fronts, and with duplex backs a back page behind
/// each.
pub fn page_count(places: usize, duplex: bool) -> usize {
    front_pages(places) * if duplex { 2 } else { 1 }
}

/// Whether backs print on back pages: `backs` is on and the set has a card
/// back ([`crate::find_back`]).
pub fn duplex(root: &Path, settings: &PrintSettings) -> bool {
    settings.backs && crate::find_back(root).is_some()
}

/// The art printed on each side of `card` ([`card::art_versions::printed_art`]):
/// the front's versions, then each back's.
pub fn side_arts(root: &Path, card: &Card) -> Vec<Vec<String>> {
    (0..card.sides())
        .map(|side| card.face(side).map(|face| card::art_versions::printed_art(root, &face)).unwrap_or_default())
        .collect()
}

/// What a list of places prints, for the summaries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    /// Copies of cards (their fronts).
    pub copies: usize,
    /// Double-faced cards' backs: behind their fronts with duplex backs,
    /// else cards of their own.
    pub backs: usize,
    /// Places on the front pages.
    pub places: usize,
    pub duplex: bool,
}

impl Totals {
    pub fn of(places: &[Place], duplex: bool) -> Totals {
        let copies = places.iter().filter(|p| p.side == 0).count();
        let backs = places.iter().filter(|p| p.side > 0 || p.back.is_some()).count();
        Totals { copies, backs, places: places.len(), duplex }
    }

    /// Pages in the PDF ([`page_count`]).
    pub fn pages(&self) -> usize {
        page_count(self.places, self.duplex)
    }

    /// `23 copies · 3 pages (4 slots spare on the last)`; with backs
    /// `12 copies + 4 backs = 16 cards · 2 pages`, or with duplex backs
    /// `12 copies (4 with their back behind) · 4 pages (2 fronts, 2 backs; 6
    /// slots spare on the last)`.
    pub fn line(&self) -> String {
        let s = |n: usize| if n == 1 { "" } else { "s" };
        let copies = format!("{} cop{}", self.copies, if self.copies == 1 { "y" } else { "ies" });
        let cards = match (self.backs, self.duplex) {
            (0, _) => copies,
            (backs, true) => {
                format!("{copies} ({backs} with {} back behind)", if backs == 1 { "its" } else { "their" })
            }
            (backs, false) => format!("{copies} + {backs} back{} = {} cards", s(backs), self.places),
        };
        let pages = self.pages();
        let mut line = format!("{cards} · {pages} page{}", s(pages));
        let mut notes = Vec::new();
        if self.duplex && pages > 0 {
            let fronts = front_pages(self.places);
            notes.push(format!("{fronts} front{}, {fronts} back{}", s(fronts), s(fronts)));
        }
        let spare = front_pages(self.places) * PER_PAGE - self.places;
        if spare > 0 {
            notes.push(format!("{spare} slot{} spare on the last", s(spare)));
        }
        if !notes.is_empty() {
            line.push_str(&format!(" ({})", notes.join("; ")));
        }
        line
    }
}

/// The [`Totals`] of printing `entries` of the set at `root` with
/// `settings`, reading the cards from `cards/` (one that doesn't read
/// isn't printed, as in the PDF).
pub fn totals(root: &Path, entries: &[card::pickorder::Entry], settings: &PrintSettings) -> Totals {
    let cards: Vec<Option<Card>> = entries
        .iter()
        .map(|entry| {
            let path = root.join(card::project::CARDS_DIR).join(format!("{}.toml", entry.card));
            Card::from_toml(&std::fs::read_to_string(path).ok()?).ok()
        })
        .collect();
    let items: Vec<(u32, Option<&Card>)> = entries.iter().zip(&cards).map(|(e, c)| (e.count, c.as_ref())).collect();
    let duplex = duplex(root, settings);
    Totals::of(&places(&items, settings.order, settings.seed, duplex), duplex)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dfc() -> Card {
        Card::from_toml("name = \"Delver\"\nlayout = \"transform\"\n\n[[faces]]\nname = \"Aberration\"\n").unwrap()
    }

    #[test]
    fn backs_follow_their_fronts_or_go_behind_them() {
        let (delver, bolt) = (dfc(), Card::named("Bolt"));
        let items = [(2, Some(&delver)), (1, None), (1, Some(&bolt))];
        let separate = places(&items, PrintOrder::Pick, 0, false);
        let shown: Vec<_> = separate.iter().map(|p| (p.item, p.copy, p.side, p.back)).collect();
        assert_eq!(shown, [(0, 0, 0, None), (0, 0, 1, None), (0, 1, 0, None), (0, 1, 1, None), (2, 0, 0, None)]);
        assert_eq!(page_count(separate.len(), false), 1);
        let duplex = places(&items, PrintOrder::Pick, 0, true);
        let shown: Vec<_> = duplex.iter().map(|p| (p.item, p.copy, p.side, p.back)).collect();
        assert_eq!(shown, [(0, 0, 0, Some(1)), (0, 1, 0, Some(1)), (2, 0, 0, None)]);
        assert_eq!(page_count(duplex.len(), true), 2);
        assert_eq!((front_pages(9), front_pages(10), page_count(10, true)), (1, 2, 4));
        assert_eq!(
            Totals::of(&separate, false).line(),
            "3 copies + 2 backs = 5 cards · 1 page (4 slots spare on the last)"
        );
        assert_eq!(
            Totals::of(&duplex, true).line(),
            "3 copies (2 with their back behind) · 2 pages (1 front, 1 back; 6 slots spare on the last)"
        );
        let plain = places(&[(9, Some(&bolt))], PrintOrder::Pick, 0, false);
        assert_eq!(Totals::of(&plain, false).line(), "9 copies · 1 page");
    }
}
