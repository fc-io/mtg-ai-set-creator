//! The empty places of a section in columns: a grid without an end, in line
//! with the cards' columns and rows in every direction. Nothing of it is
//! made ahead: [`Grid`] tells which column and row is where, and [`Slots`]
//! draws those in the section's frame, as outlines in one element, and finds
//! the one under the pointer for a drop.
//!
//! Columns left of the first and rows above it have numbers below 0. A card
//! dropped there puts as many empty ones before all others
//! (`card::deck_rows::open`), and the view goes along
//! ([`super::Eyes::landed`]): on the screen nothing else moves.
use super::At;
use super::columns::GAP;
use super::eye::{Area, Seen};
use crate::theme;
use anyhow::{Result, bail};
use card::deck_free::HEADING;
use card::deck_rows::{Cell, MAX_PER_ROW, MAX_ROWS};
use gpui_kit::*;
use std::cell::Cell as Shared;
use std::ops::RangeInclusive;
use std::rc::Rc;

/// How clear the empty places' outline is with nothing dragged.
const FAINT: f32 = 0.8;
/// From a column to the next, in points on the screen: with less the grid
/// would only be a haze, and isn't drawn.
const LEAST_STEP: f32 = 20.;

/// A row with cards, or an empty one the section keeps.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line {
    pub top: f32,
    pub height: f32,
    /// Which of its columns have cards: up to the last that does.
    pub cards: Vec<bool>,
}

/// Where the columns and rows are, in a section's points.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Grid {
    /// How wide a column is, and how high a row without cards.
    pub width: f32,
    pub empty: f32,
    /// The rows there are; those above and below are empty.
    pub lines: Vec<Line>,
}

impl Grid {
    fn step(&self) -> f32 {
        self.width + GAP
    }

    pub fn left(&self, column: i32) -> f32 {
        column as f32 * self.step()
    }

    /// Where the rows under the last one begin.
    fn below(&self) -> f32 {
        self.lines.last().map_or(0., |line| line.top + line.height + GAP)
    }

    fn line(&self, row: i32) -> Option<&Line> {
        self.lines.get(usize::try_from(row).ok()?)
    }

    /// The row's top and height.
    pub fn row(&self, row: i32) -> (f32, f32) {
        let empty = self.empty + GAP;
        match self.line(row) {
            Some(line) => (line.top, line.height),
            None if row < 0 => (row as f32 * empty, self.empty),
            None => (self.below() + (row - self.lines.len() as i32) as f32 * empty, self.empty),
        }
    }

    /// The column `x` is in, the gap after it too.
    fn column_at(&self, x: f32) -> i32 {
        (x / self.step()).floor() as i32
    }

    fn row_at(&self, y: f32) -> i32 {
        let empty = |from: f32| ((y - from) / (self.empty + GAP)).floor() as i32;
        match y {
            y if y < 0. => empty(0.),
            y if y >= self.below() => self.lines.len() as i32 + empty(self.below()),
            _ => self.lines.iter().rposition(|line| line.top <= y).unwrap_or(0) as i32,
        }
    }

    /// The rows and columns of which some may be in `area`.
    pub fn within(&self, area: Area) -> (RangeInclusive<i32>, RangeInclusive<i32>) {
        let rows = self.row_at(area.top)..=self.row_at(area.bottom);
        (rows, self.column_at(area.left)..=self.column_at(area.right))
    }

    pub fn has_cards(&self, row: i32, column: i32) -> bool {
        let line = self.line(row).zip(usize::try_from(column).ok());
        line.is_some_and(|(line, column)| line.cards.get(column) == Some(&true))
    }

    /// The outline of an empty place: under the headings in a row with cards.
    pub fn place(&self, row: i32, column: i32) -> Area {
        let (top, height) = self.row(row);
        let heading = if self.line(row).is_some_and(|line| !line.cards.is_empty()) { HEADING } else { 0. };
        let left = self.left(column);
        Area { left, top: top + heading, right: left + self.width, bottom: top + height }
    }

    /// Whether a section keeps a card there, with all its others.
    fn has_room(&self, cell: &Cell) -> bool {
        let (left, above) = cell.before();
        let longest = self.lines.iter().map(|line| line.cards.len()).max().unwrap_or(0);
        longest.saturating_add(left) <= MAX_PER_ROW
            && self.lines.len().saturating_add(above) <= MAX_ROWS
            && cell.column < MAX_PER_ROW as i32
            && cell.row < MAX_ROWS as i32
    }
}

/// A section's empty places as drawn once.
#[derive(Clone)]
pub(crate) struct Slots {
    grid: Rc<Grid>,
    seen: Seen,
    /// The columns it wraps to, if it does.
    per_row: usize,
    /// Something to drop there is over the section.
    over: Rc<Shared<bool>>,
}

impl Slots {
    pub fn new(grid: Rc<Grid>, seen: Seen, per_row: usize) -> Self {
        Self { grid, seen, per_row, over: Default::default() }
    }

    /// The empty places in the frame.
    pub fn shown(&self) -> impl Iterator<Item = (i32, i32, Area)> + '_ {
        let drawn = self.grid.step() * self.seen.scale >= LEAST_STEP;
        let (rows, columns) = self.grid.within(self.seen.area());
        let all = rows.filter(move |_| drawn).flat_map(move |row| columns.clone().map(move |column| (row, column)));
        all.filter(|(row, column)| !self.grid.has_cards(*row, *column))
            .map(|(row, column)| (row, column, self.grid.place(row, column)))
            .filter(|(.., area)| self.seen.shows(*area))
    }

    #[cfg(test)]
    pub fn frame(&self) -> Area {
        self.seen.area()
    }

    #[cfg(test)]
    pub fn at(&self, x: f32, y: f32) -> (Pixels, Pixels) {
        self.seen.at(x, y)
    }

    /// Where the pointer drops a card: in an empty place, else on the
    /// section itself (beside a column's cards, or on its heading). An error
    /// where a section has no room for it.
    fn under(&self, window: &Window) -> Result<At> {
        let (x, y) = self.seen.point(window.mouse_position());
        let (row, column) = (self.grid.row_at(y), self.grid.column_at(x));
        let cell = Cell { row, column, index: 0, per_row: self.per_row };
        if self.grid.has_cards(row, column) {
            return Ok(At::Section);
        }
        if !self.grid.has_room(&cell) {
            bail!(
                "That is too far from the other cards: a section has room for {MAX_PER_ROW} columns in a row and \
                 {MAX_ROWS} rows."
            );
        }
        Ok(At::Cell(cell))
    }

    /// A drag that can be dropped is over the section, as its style is asked
    /// for: before [`Self::drawing`] is painted.
    pub fn lit(&self) -> impl Fn(StyleRefinement) -> StyleRefinement + 'static {
        let over = self.over.clone();
        move |style| {
            over.set(true);
            style
        }
    }

    /// All of them: faint until something is dragged, the one under it lit.
    pub fn drawing(&self, cx: &App) -> impl IntoElement + use<> {
        let c = theme::colors(cx);
        let (faint, dragged) = (c.border_variant.opacity(FAINT), (c.border, c.ghost_element_hover.opacity(0.35)));
        let lit = (c.text_accent, c.ghost_element_hover);
        let (slots, radius) = (self.clone(), px(5. * crate::zoom::get(cx)));
        let paint = move |bounds: Bounds<Pixels>, _: (), window: &mut Window, cx: &mut App| {
            let under = slots.over.replace(false).then(|| slots.under(window).ok()).flatten();
            let drags = cx.has_active_drag();
            for (row, column, area) in slots.shown() {
                let is_under = matches!(&under, Some(At::Cell(cell)) if (cell.row, cell.column) == (row, column));
                let (border, fill) = match (is_under, drags) {
                    (true, _) => lit,
                    (false, true) => dragged,
                    (false, false) => (faint, transparent_black()),
                };
                let at = |x: f32, y: f32| {
                    let (x, y) = slots.seen.at(x, y);
                    bounds.origin + point(x, y)
                };
                let outline = Bounds::from_corners(at(area.left, area.top), at(area.right, area.bottom));
                let outline = window.pixel_snap_bounds(outline);
                window.paint_quad(quad(outline, radius, fill, px(1.), border, BorderStyle::default()));
            }
        };
        canvas(|_, _, _| (), paint).absolute().top_0().left_0().size_full()
    }
}

impl At {
    /// The place itself, for one the pointer decides.
    pub fn now(&self, window: &Window) -> Result<At> {
        match self {
            At::Slots(slots) => slots.under(window),
            at => Ok(at.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Area, Cell, GAP, Grid, HEADING, Line};

    /// Two rows, 100 and 60 high, an empty one of 40 between.
    fn grid() -> Grid {
        let line = |top: f32, height: f32, cards: &[bool]| Line { top, height, cards: cards.to_vec() };
        let lines = vec![line(0., 100., &[true, false, true]), line(108., 40., &[]), line(156., 60., &[true])];
        Grid { width: 42., empty: 40., lines }
    }

    #[test]
    fn every_place_is_found_where_it_is() {
        let empty = Grid { lines: Vec::new(), ..grid() };
        for grid in [grid(), empty] {
            for row in -9..12 {
                let (top, height) = grid.row(row);
                assert_eq!(grid.row(row + 1).0, top + height + GAP, "row {row} and the next");
                for y in [top, top + height / 2., top + height + GAP - 0.1] {
                    assert_eq!(grid.row_at(y), row, "{y}");
                }
            }
            for column in -9..12 {
                let left = grid.left(column);
                assert!([left, left + 49.9].into_iter().all(|x| grid.column_at(x) == column), "{column}");
            }
        }
    }

    #[test]
    fn whatever_is_looked_at_is_covered() {
        let grid = grid();
        // Panned left and above, in the middle, far away; near and zoomed out; odd sizes.
        for (left, top) in [(0., 0.), (-731., -612.5), (-20., 90.), (333.3, 401.), (9000., -7000.)] {
            for (wide, tall) in [(50., 48.), (801., 333.), (5300., 4100.), (1., 1.)] {
                let area = Area { left, top, right: left + wide, bottom: top + tall };
                let (rows, columns) = grid.within(area);
                // To every edge, and no farther than one past it.
                assert!(grid.row(*rows.start()).0 <= area.top && grid.row(rows.end() + 1).0 > area.bottom);
                assert!(grid.row(rows.start() + 1).0 > area.top && grid.row(*rows.end()).0 <= area.bottom);
                assert!(grid.left(*columns.start()) <= left && grid.left(columns.end() + 1) > area.right);
                assert!(grid.left(columns.start() + 1) > left && grid.left(*columns.end()) <= area.right);
            }
        }
    }

    #[test]
    fn places_lie_beside_the_cards() {
        let grid = grid();
        assert!(grid.has_cards(0, 0) && grid.has_cards(0, 2) && grid.has_cards(2, 0));
        assert!([(0, 1), (0, 3), (0, -1), (1, 0), (-1, 0), (3, 0)].iter().all(|at| !grid.has_cards(at.0, at.1)));
        // In a row with cards, under the headings; else the whole row.
        assert_eq!(grid.place(0, -1), Area { left: -50., top: HEADING, right: -8., bottom: 100. });
        assert_eq!(grid.place(-1, 1), Area { left: 50., top: -48., right: 92., bottom: -8. });
        assert_eq!(grid.place(1, 0).top, 108.);
    }

    #[test]
    fn there_is_room_for_so_many() {
        let grid = grid();
        let room = |row, column| grid.has_room(&Cell { row, column, index: 0, per_row: 8 });
        assert!(room(0, 63) && !room(0, 64) && room(31, 0) && !room(32, 0));
        // Three columns and rows there are.
        assert!(room(0, -61) && !room(0, -62) && room(-29, 0) && !room(-30, 0));
        assert!(!room(i32::MIN, i32::MIN));
    }
}
