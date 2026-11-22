//! What each place on the front pages shows, and what goes behind it: the
//! one rule for the PDF ([`crate::Plan`]), the Print Run tab's preview and
//! the CLI's summaries, so their counts and pages always agree.
//!
//! Every copy of an item prints its front. A double-faced card's back
//! ([`card::Card::sides`]) goes behind its front on the back page when
//! backs are printed ([`duplex`]); without them it is a card of its own,
//! right after each copy.

use std::path::Path;

use card::Card;
use card::pickorder::packs::Slot;
use card::pickorder::{PrintOrder, PrintSettings, packs, sheets};

use crate::layout::PER_PAGE;

/// One place on the front pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// The card printed: its index in [`crate::Plan::cards`] (or in the
    /// items given to [`legacy_places`]).
    pub item: usize,
    /// The copy: its index in [`crate::Plan::copies`] (for
    /// [`legacy_places`], which copy of the item, from 0).
    pub copy: usize,
    /// The side shown: 0 the front, 1 a double-faced card's back printed
    /// as a card of its own.
    pub side: usize,
    /// With duplex backs, the side printed behind it (a double-faced
    /// card's back); `None` for the card back, or with no back pages.
    pub back: Option<usize>,
    /// In a booster run, the booster it belongs to (from 0).
    pub group: Option<usize>,
    /// Marked foil (printed like any other card).
    pub foil: bool,
}

/// The places on the front pages for `plan`'s copies, in order, each
/// followed by its other sides unless `duplex`.
pub fn places(plan: &crate::Plan, duplex: bool) -> Vec<Place> {
    let mut places = Vec::with_capacity(plan.copies.len());
    for (copy, c) in plan.copies.iter().enumerate() {
        let sides = plan.cards[c.card].card.sides();
        let group = plan.boosters.then_some(c.group);
        let place =
            Place { item: c.card, copy, side: 0, back: (duplex && sides > 1).then_some(1), group, foil: c.foil };
        places.push(place);
        if !duplex {
            places.extend((1..sides).map(|side| Place { side, back: None, ..place }));
        }
    }
    places
}

/// The pick order's places, until the Pick Order tab goes: for `items` (each a count and its card,
/// `None` for one that can't be printed) as `print` orders them: the print
/// order ([`sheets::sequence`], or with `order = "packs"` the packs one
/// after another, [`packs::packs`]), each copy followed by its other sides
/// unless `duplex`.
pub fn legacy_places(items: &[(u32, Option<&Card>)], print: &PrintSettings, duplex: bool) -> Vec<Place> {
    // Each printed card, with its pack and whether it is a foil wildcard.
    let slots: Vec<(usize, Option<usize>, bool)> = match print.order {
        PrintOrder::Packs => packs::packs(items, print.packs, print.seed)
            .into_iter()
            .enumerate()
            .flat_map(|(pack, picks)| {
                picks.into_iter().map(move |pick| (pick.item, Some(pack), pick.slot == Slot::FoilWildcard))
            })
            .collect(),
        order => sheets::sequence(items, order, print.seed).into_iter().map(|item| (item, None, false)).collect(),
    };
    let items_only: Vec<usize> = slots.iter().map(|slot| slot.0).collect();
    let copies = sheets::copy_numbers(&items_only);
    let mut places = Vec::with_capacity(slots.len());
    for (&(item, pack, foil), copy) in slots.iter().zip(copies) {
        let sides = items[item].1.map_or(1, Card::sides);
        places.push(Place { item, copy, side: 0, back: (duplex && sides > 1).then_some(1), group: pack, foil });
        if !duplex {
            places.extend((1..sides).map(|side| Place { item, copy, side, back: None, group: pack, foil }));
        }
    }
    places
}

/// The boosters that start on each page of fronts (from 0), with the
/// slot on the page where each starts: what the preview labels and the
/// PDF's footer names.
pub fn group_starts(places: &[Place]) -> Vec<Vec<(usize, usize)>> {
    let mut pages = vec![Vec::new(); front_pages(places.len())];
    let mut last = None;
    for (ix, place) in places.iter().enumerate() {
        if let Some(group) = place.group
            && place.group != last
        {
            pages[ix / PER_PAGE].push((group, ix % PER_PAGE));
        }
        last = place.group;
    }
    pages
}

/// The boosters with a card on page `page` (from 0), first and last, for
/// the footer: `None` outside booster runs.
pub fn groups_on_page(places: &[Place], page: usize) -> Option<(usize, usize)> {
    let on_page = places.iter().skip(page * PER_PAGE).take(PER_PAGE).filter_map(|place| place.group);
    let (mut first, mut last) = (None, None);
    for pack in on_page {
        first = first.or(Some(pack));
        last = Some(pack);
    }
    Some((first?, last?))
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
pub fn duplex(root: &Path, settings: &card::print_run::PrintSettings) -> bool {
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
    /// Boosters printed, in a booster run (else 0).
    pub packs: usize,
}

impl Totals {
    pub fn of(places: &[Place], duplex: bool) -> Totals {
        let copies = places.iter().filter(|p| p.side == 0).count();
        let backs = places.iter().filter(|p| p.side > 0 || p.back.is_some()).count();
        let packs = places.iter().filter_map(|p| p.group).max().map_or(0, |last| last + 1);
        Totals { copies, backs, places: places.len(), duplex, packs }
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
        if self.packs > 0 {
            line = format!("{} booster{} · {line}", self.packs, s(self.packs));
        }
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
/// `settings`, reading the cards from `card/` (one that doesn't read
/// isn't printed, as in the PDF).
pub fn totals(root: &Path, entries: &[card::pickorder::Entry], settings: &PrintSettings) -> Totals {
    let cards: Vec<Option<Card>> = entries
        .iter()
        .map(|entry| {
            let path = card::folders::cards_dir(root).join(format!("{}.toml", entry.card));
            Card::from_toml(&std::fs::read_to_string(path).ok()?).ok()
        })
        .collect();
    let items: Vec<(u32, Option<&Card>)> = entries.iter().zip(&cards).map(|(e, c)| (e.count, c.as_ref())).collect();
    let duplex = settings.backs && crate::find_back(root).is_some();
    Totals::of(&legacy_places(&items, settings, duplex), duplex)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dfc() -> Card {
        Card::from_toml("name = \"Delver\"\nlayout = \"transform\"\n\n[[faces]]\nname = \"Aberration\"\n").unwrap()
    }

    fn order(order: PrintOrder) -> PrintSettings {
        PrintSettings { order, ..PrintSettings::default() }
    }

    #[test]
    fn backs_follow_their_fronts_or_go_behind_them() {
        let (delver, bolt) = (dfc(), Card::named("Bolt"));
        let items = [(2, Some(&delver)), (1, None), (1, Some(&bolt))];
        let separate = legacy_places(&items, &order(PrintOrder::Pick), false);
        let shown: Vec<_> = separate.iter().map(|p| (p.item, p.copy, p.side, p.back)).collect();
        assert_eq!(shown, [(0, 0, 0, None), (0, 0, 1, None), (0, 1, 0, None), (0, 1, 1, None), (2, 0, 0, None)]);
        assert_eq!(page_count(separate.len(), false), 1);
        let duplex = legacy_places(&items, &order(PrintOrder::Pick), true);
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
        let plain = legacy_places(&[(9, Some(&bolt))], &order(PrintOrder::Pick), false);
        assert_eq!(Totals::of(&plain, false).line(), "9 copies · 1 page");
    }

    #[test]
    fn packs_print_one_after_another_with_their_starts_marked() {
        let cards: Vec<Card> = (0..30)
            .map(|n| {
                let rarity = ["common", "common", "uncommon", "rare"][n % 4];
                Card::from_toml(&format!("name = \"C{n}\"\ntype_line = \"Instant\"\nrarity = \"{rarity}\"\n")).unwrap()
            })
            .collect();
        // Counts are ignored in packs mode.
        let items: Vec<(u32, Option<&Card>)> = cards.iter().map(|c| (0, Some(c))).collect();
        let print = PrintSettings { order: PrintOrder::Packs, packs: 3, seed: 5, ..PrintSettings::default() };
        let placed = legacy_places(&items, &print, false);
        assert_eq!(placed.len(), 3 * packs::PACK_SIZE);
        let packs_of: Vec<usize> = placed.iter().map(|p| p.group.unwrap()).collect();
        assert!(packs_of.windows(2).all(|w| w[0] <= w[1]));
        assert_eq!(placed.iter().filter(|p| p.foil).count(), 3);
        assert!(placed[13].foil);
        // 42 cards on 5 pages: pack 1 from page 1's first slot, pack 2 from
        // page 2's sixth (14 = 9 + 5), pack 3 from page 4's second (28).
        assert_eq!(group_starts(&placed), vec![vec![(0, 0)], vec![(1, 5)], vec![], vec![(2, 1)], vec![]]);
        assert_eq!(groups_on_page(&placed, 1), Some((0, 1)));
        assert_eq!(groups_on_page(&placed, 4), Some((2, 2)));
        assert_eq!(Totals::of(&placed, false).line(), "3 boosters · 42 copies · 5 pages (3 slots spare on the last)");
        // Outside packs, no packs.
        assert_eq!(groups_on_page(&legacy_places(&items, &order(PrintOrder::Pick), false), 0), None);
    }
}
