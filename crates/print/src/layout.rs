//! Where things go on a sheet, in millimetres from the page's top-left
//! corner: nine cards, 3 × 3, centred, each [`CARD_W`] × [`CARD_H`]; how
//! far each card's image may run past its cut line (its bleed, cut back
//! between cards so neighbours never overlap); crop marks in the margins
//! on every cut line; the footer.

use card::pickorder::PrintSettings;

pub const CARD_W: f32 = 63.;
pub const CARD_H: f32 = 88.;
pub const COLUMNS: usize = 3;
pub const ROWS: usize = 3;
pub const PER_PAGE: usize = COLUMNS * ROWS;
/// Crop marks start this far outside the bleed, so they don't print on it.
pub const MARK_OFFSET: f32 = 1.;
/// The longest crop mark.
pub const MARK_LEN: f32 = 5.;
/// Crop marks stop this short of the paper's edge.
pub const MARK_EDGE: f32 = 1.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    /// This rectangle mirrored left to right on a page `page_w` wide: where
    /// a card's back goes, for duplex printing flipped on the long edge.
    pub fn mirrored(&self, page_w: f32) -> Rect {
        Rect { x: page_w - self.right(), ..*self }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub page_w: f32,
    pub page_h: f32,
    /// Each slot's cut line, row by row.
    pub cards: Vec<Rect>,
    /// What each slot's image may cover: its cut line plus bleed.
    pub bleeds: Vec<Rect>,
    /// The bleed each image is drawn with (it is clipped to [`Self::bleeds`]).
    pub bleed: f32,
    pub crop_marks: Vec<Line>,
    /// The footer's baseline.
    pub footer_y: f32,
}

impl Sheet {
    /// The sheet for `settings`, or why it doesn't fit on the paper.
    pub fn new(settings: &PrintSettings) -> Result<Sheet, String> {
        let (page_w, page_h) = settings.paper.size_mm();
        let (gap, bleed) = (settings.gap_mm.max(0.), settings.bleed_mm.max(0.));
        let grid_w = COLUMNS as f32 * CARD_W + (COLUMNS - 1) as f32 * gap;
        let grid_h = ROWS as f32 * CARD_H + (ROWS - 1) as f32 * gap;
        let (left, top) = ((page_w - grid_w) / 2., (page_h - grid_h) / 2.);
        if left < bleed || top < bleed {
            return Err(format!(
                "9 cards with {gap} mm gaps and {bleed} mm bleed don't fit on {}",
                settings.paper.label()
            ));
        }
        let inner = bleed.min(gap / 2.);
        let mut cards = Vec::with_capacity(PER_PAGE);
        let mut bleeds = Vec::with_capacity(PER_PAGE);
        for row in 0..ROWS {
            for column in 0..COLUMNS {
                let card = Rect {
                    x: left + column as f32 * (CARD_W + gap),
                    y: top + row as f32 * (CARD_H + gap),
                    w: CARD_W,
                    h: CARD_H,
                };
                let side = |first: bool| if first { bleed } else { inner };
                let (l, r) = (side(column == 0), side(column == COLUMNS - 1));
                let (t, b) = (side(row == 0), side(row == ROWS - 1));
                bleeds.push(Rect {
                    x: card.x - l,
                    y: card.y - t,
                    w: card.w + l + r,
                    h: card.h + t + b,
                });
                cards.push(card);
            }
        }
        let crop_marks = if settings.crop_marks {
            crop_marks(&cards, page_w, page_h, bleed)
        } else {
            Vec::new()
        };
        // The footer sits in the middle of the bottom margin, below any
        // crop marks' ends when there is room.
        let bottom = top + grid_h + bleed;
        let footer_y = (bottom + (page_h - bottom) / 2. + 1.2).min(page_h - 2.);
        Ok(Sheet { page_w, page_h, cards, bleeds, bleed, crop_marks, footer_y })
    }
}

/// Lines in the margins on every cut line: above and below the grid for
/// each card's left and right edge, left and right of it for each top and
/// bottom edge. None where the margin is too narrow.
fn crop_marks(cards: &[Rect], page_w: f32, page_h: f32, bleed: f32) -> Vec<Line> {
    let mut xs: Vec<f32> = cards.iter().flat_map(|c| [c.x, c.right()]).collect();
    let mut ys: Vec<f32> = cards.iter().flat_map(|c| [c.y, c.bottom()]).collect();
    for list in [&mut xs, &mut ys] {
        list.sort_by(f32::total_cmp);
        list.dedup_by(|a, b| (*a - *b).abs() < 0.001);
    }
    let (left, right) = (xs[0], xs[xs.len() - 1]);
    let (top, bottom) = (ys[0], ys[ys.len() - 1]);
    // From the grid's edge outward: start and end of a mark, if it fits.
    let span = |edge_gap: f32| -> Option<(f32, f32)> {
        let start = bleed + MARK_OFFSET;
        let len = (edge_gap - start - MARK_EDGE).min(MARK_LEN);
        (len >= 1.).then_some((start, start + len))
    };
    let mut lines = Vec::new();
    if let Some((a, b)) = span(top) {
        lines.extend(xs.iter().map(|&x| Line { x1: x, y1: top - a, x2: x, y2: top - b }));
    }
    if let Some((a, b)) = span(page_h - bottom) {
        lines.extend(xs.iter().map(|&x| Line { x1: x, y1: bottom + a, x2: x, y2: bottom + b }));
    }
    if let Some((a, b)) = span(left) {
        lines.extend(ys.iter().map(|&y| Line { x1: left - a, y1: y, x2: left - b, y2: y }));
    }
    if let Some((a, b)) = span(page_w - right) {
        lines.extend(ys.iter().map(|&y| Line { x1: right + a, y1: y, x2: right + b, y2: y }));
    }
    lines
}

/// Each printed copy in print order, as the index of its item: item `i`
/// `counts[i]` times. Pages are [`PER_PAGE`] of these at a time
/// ([`pages`]), placed row by row as [`Sheet::cards`].
pub fn slots(counts: impl IntoIterator<Item = u32>) -> Vec<usize> {
    counts
        .into_iter()
        .enumerate()
        .flat_map(|(ix, count)| std::iter::repeat_n(ix, count as usize))
        .collect()
}

/// `slots` page by page.
pub fn pages(slots: &[usize]) -> Vec<&[usize]> {
    slots.chunks(PER_PAGE).collect()
}

/// Where a slot (its index in [`slots`]) is printed: its page, row and
/// column.
pub fn place(slot: usize) -> (usize, usize, usize) {
    let on_page = slot % PER_PAGE;
    (slot / PER_PAGE, on_page / COLUMNS, on_page % COLUMNS)
}

/// Where a card dropped on `slot` goes, as the item it lands before
/// (for [`card::pickorder::move_before`]): on the left half of a copy,
/// before that copy's item; on the right half, after it. Every copy of an
/// item moves with it, so a drop anywhere on an item's copies means the
/// item's start or end. `None` past the last slot.
pub fn drop_before(slots: &[usize], slot: usize, right_half: bool) -> Option<usize> {
    let item = *slots.get(slot)?;
    Some(if right_half { item + 1 } else { item })
}

pub fn mm_to_pt(mm: f32) -> f32 {
    mm * 72. / 25.4
}

#[cfg(test)]
mod tests {
    use super::*;
    use card::pickorder::Paper;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.001
    }

    fn settings(paper: Paper, bleed: f32, gap: f32, crop_marks: bool) -> PrintSettings {
        PrintSettings { paper, bleed_mm: bleed, gap_mm: gap, crop_marks, backs: false, ..Default::default() }
    }

    #[test]
    fn nine_up_on_a4() {
        let sheet = Sheet::new(&settings(Paper::A4, 0., 0., false)).unwrap();
        assert_eq!((sheet.page_w, sheet.page_h), (210., 297.));
        assert_eq!(sheet.cards.len(), 9);
        // (210 - 189) / 2 and (297 - 264) / 2.
        assert_eq!(sheet.cards[0], Rect { x: 10.5, y: 16.5, w: 63., h: 88. });
        assert_eq!(sheet.cards[1].x, 73.5);
        assert_eq!(sheet.cards[3].y, 104.5);
        assert_eq!(sheet.cards[8], Rect { x: 136.5, y: 192.5, w: 63., h: 88. });
        assert_eq!(sheet.bleeds, sheet.cards);
        assert!(sheet.crop_marks.is_empty());
        assert!(sheet.footer_y > 280.5 && sheet.footer_y < 297.);
    }

    #[test]
    fn nine_up_on_letter() {
        let sheet = Sheet::new(&settings(Paper::Letter, 0., 0., false)).unwrap();
        assert!(close(sheet.cards[0].x, (215.9 - 189.) / 2.));
        assert!(close(sheet.cards[0].y, (279.4 - 264.) / 2.));
        assert!(close(sheet.cards[8].right(), 215.9 - 13.45));
        assert!(close(sheet.cards[8].bottom(), 279.4 - 7.7));
    }

    #[test]
    fn gaps_spread_the_cards() {
        let sheet = Sheet::new(&settings(Paper::A4, 0., 3., false)).unwrap();
        assert_eq!(sheet.cards[0].x, (210. - 195.) / 2.);
        assert_eq!(sheet.cards[1].x - sheet.cards[0].right(), 3.);
        assert_eq!(sheet.cards[3].y - sheet.cards[0].bottom(), 3.);
    }

    #[test]
    fn bleed_runs_outward_and_is_cut_back_between_cards() {
        let sheet = Sheet::new(&settings(Paper::A4, 3., 0., false)).unwrap();
        assert_eq!(sheet.bleed, 3.);
        // Top-left card: 3 mm out on the left and top, none inside.
        assert_eq!(sheet.bleeds[0], Rect { x: 7.5, y: 13.5, w: 66., h: 91. });
        // The centre card has none.
        assert_eq!(sheet.bleeds[4], sheet.cards[4]);
        assert_eq!(sheet.bleeds[8].right(), 199.5 + 3.);
        // With a 4 mm gap, 2 mm of bleed between cards.
        let sheet = Sheet::new(&settings(Paper::A4, 3., 4., false)).unwrap();
        let (card, bleed) = (sheet.cards[4], sheet.bleeds[4]);
        assert_eq!((card.x - bleed.x, bleed.right() - card.right()), (2., 2.));
        assert!(sheet.bleeds[0].right() <= sheet.bleeds[1].x);
    }

    #[test]
    fn crop_marks_on_every_cut_line() {
        let sheet = Sheet::new(&settings(Paper::A4, 0., 0., true)).unwrap();
        // Four x cut lines above and below, four y cut lines either side.
        assert_eq!(sheet.crop_marks.len(), 16);
        let first = sheet.crop_marks[0];
        assert_eq!(first, Line { x1: 10.5, y1: 15.5, x2: 10.5, y2: 10.5 });
        // With a gap, each card edge is a cut line of its own.
        let sheet = Sheet::new(&settings(Paper::A4, 1., 2., true)).unwrap();
        assert_eq!(sheet.crop_marks.len(), 24, "six cut lines each way");
        for line in &sheet.crop_marks {
            for (x, y) in [(line.x1, line.y1), (line.x2, line.y2)] {
                assert!(x >= MARK_EDGE - 0.001 && x <= sheet.page_w - MARK_EDGE + 0.001);
                assert!(y >= MARK_EDGE - 0.001 && y <= sheet.page_h - MARK_EDGE + 0.001);
            }
            // Never on a card or its bleed.
            for b in &sheet.bleeds {
                let inside = |x: f32, y: f32| x > b.x && x < b.right() && y > b.y && y < b.bottom();
                assert!(!inside(line.x1, line.y1) && !inside(line.x2, line.y2));
            }
        }
        // Letter with 3 mm bleed: 4.7 mm above and below, enough for short marks.
        let sheet = Sheet::new(&settings(Paper::Letter, 3., 0., true)).unwrap();
        let top = sheet.crop_marks.iter().find(|l| l.x1 == l.x2).unwrap();
        assert!(close(top.y1, 7.7 - 4.) && top.y2 >= MARK_EDGE - 0.001, "{top:?}");
    }

    #[test]
    fn too_much_gap_doesnt_fit() {
        assert!(Sheet::new(&settings(Paper::A4, 1., 10., false)).is_err());
        assert!(Sheet::new(&settings(Paper::Letter, 5., 3., false)).is_err());
    }

    #[test]
    fn slots_fill_pages_row_by_row() {
        let slots = slots([2, 0, 4, 5]);
        assert_eq!(slots, vec![0, 0, 2, 2, 2, 2, 3, 3, 3, 3, 3]);
        let pages = pages(&slots);
        assert_eq!(pages.len(), 2);
        assert_eq!(pages[0].len(), 9);
        assert_eq!(pages[1], &[3, 3]);
        assert_eq!(place(0), (0, 0, 0));
        assert_eq!(place(4), (0, 1, 1));
        assert_eq!(place(8), (0, 2, 2));
        assert_eq!(place(10), (1, 0, 1));
        // The PDF draws page slot `i` in `Sheet::cards[i]`, row by row.
        let sheet = Sheet::new(&settings(Paper::A4, 0., 0., false)).unwrap();
        let (_, row, column) = place(5);
        assert_eq!(sheet.cards[5], Rect { x: sheet.cards[column].x, y: sheet.cards[row * COLUMNS].y, w: CARD_W, h: CARD_H });
    }

    #[test]
    fn a_drop_on_a_copy_lands_before_or_after_its_item() {
        // Items 0 (2 copies), 2 (4) and 3 (3); item 1 isn't printed.
        let slots = slots([2, 0, 4, 3]);
        assert_eq!(drop_before(&slots, 0, false), Some(0));
        assert_eq!(drop_before(&slots, 1, true), Some(1));
        // Any copy of item 2: before it (2) or after it (3).
        assert_eq!(drop_before(&slots, 3, false), Some(2));
        assert_eq!(drop_before(&slots, 5, true), Some(3));
        assert_eq!(drop_before(&slots, 8, true), Some(4));
        assert_eq!(drop_before(&slots, 9, false), None);
        // Dragging item 3 onto the left of item 0's second copy puts it first.
        let mut entries: Vec<card::pickorder::Entry> =
            ["a", "b", "c", "d"].iter().map(|c| card::pickorder::Entry::new(*c, 1)).collect();
        assert!(card::pickorder::move_before(&mut entries, 3, drop_before(&slots, 1, false).unwrap()));
        assert_eq!(entries[0].card, "d");
    }

    #[test]
    fn print_sheets_stripe_the_same_grid() {
        // `card::pickorder::sheets` keeps neighbours apart on this page grid.
        assert_eq!((card::pickorder::sheets::COLUMNS, card::pickorder::sheets::PER_PAGE), (COLUMNS, PER_PAGE));
    }

    #[test]
    fn backs_mirror_left_to_right() {
        let sheet = Sheet::new(&settings(Paper::A4, 0., 0., false)).unwrap();
        assert_eq!(sheet.cards[0].mirrored(210.), sheet.cards[2]);
        assert_eq!(sheet.cards[4].mirrored(210.), sheet.cards[4]);
        assert!(close(mm_to_pt(25.4), 72.));
    }
}
