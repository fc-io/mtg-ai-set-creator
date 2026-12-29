//! A sorted or arranged section: its columns in rows ([`card::deck_rows`]),
//! each with its heading and count and a drop zone under it. Around them,
//! as far as shows in every direction, is the grid of empty places
//! ([`super::grid`]).
//!
//! Everything is laid out here, in numbers, not by GPUI: how high a row is,
//! where a column begins, how much each card shows. So the section's pan
//! and zoom ([`super::eye`]) only move and scale it, and what they put out
//! of its frame isn't drawn.
use super::eye::{Area, Frame, Seen, frame, scaled};
use super::grid::{Grid, Line, Slots};
use super::select::note_tiles;
use super::{At, Drag, Nth, Place, Sections, done, select, tile};
use crate::{theme, ui::note, zoom::pt};
use card::deck_columns::Sort;
pub(crate) use card::deck_free::GAP;
use card::deck_free::{FOOT, HEADING};
use card::deck_piles::splits;
use card::deck_rows::{Cell, MAX_PER_ROW, MAX_ROWS, starts, wrapped};
use gpui_kit::component::menu::{ContextMenuExt, PopupMenuItem};
use gpui_kit::*;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

/// The line saying how many copies aren't drawn, in points at 100%.
const MORE: f32 = 20.;
/// How much of the empty row under the last shows in the page, as a share of
/// a card's height: the main deck's, and the other sections'.
const SPARE: (f32, f32) = (0.6, 0.3);

/// How high a section without cards is in the page, in either layout, a card
/// being `full` high.
pub(super) fn empty_height(full: f32, main: bool) -> f32 {
    full * if main { 1. } else { SPARE.0 }
}

/// How many columns `width` wide fit in `room`.
pub(crate) fn fitting(room: f32, width: f32, zoom: f32) -> usize {
    let gap = GAP * zoom;
    (((room + gap) / (width + gap)).floor().max(1.) as usize).min(MAX_PER_ROW)
}

/// The columns the longest row of an area needs, an empty one more: what
/// the cards' width goes by.
pub(crate) fn columns_needed<S>(columns: &[Vec<S>], rows: Option<&Vec<usize>>) -> usize {
    match rows {
        Some(rows) => rows.iter().max().copied().unwrap_or(0) + 1,
        None => columns.len() + usize::from(columns.last().is_none_or(|col| !col.is_empty())),
    }
}

/// A row as drawn: its columns from the `first` of them all, `used` many
/// with cards or between those, from `top`, `height` high in all.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Row {
    first: usize,
    used: usize,
    top: f32,
    height: f32,
}

/// The page's row heights and the whole section's height. A shorter stack
/// must not move later rows, and losing a trailing row must not move the
/// next section. Nothing here becomes part of the deck's layout.
#[derive(Default)]
pub(super) struct Heights {
    room: (Size<Pixels>, f32, f32, f32),
    rows: Vec<f32>,
    bottom: f32,
    pub(super) moving: bool,
}

impl Heights {
    /// Keep a row's space with it when a drop adds rows above it or is undone.
    pub(super) fn prepend(&mut self, rows: i32) {
        if rows > 0 {
            self.rows.splice(..0, std::iter::repeat_n(0., rows as usize));
        } else if rows < 0 {
            self.rows.drain(..self.rows.len().min((-rows) as usize));
        }
    }

    fn begin(&mut self, room: (Size<Pixels>, f32, f32, f32), count: usize) {
        // Deleting the last card restores the usual empty target. Moving it
        // elsewhere keeps the space, including on subsequent redraws.
        if self.room != room || (count == 0 && !self.rows.is_empty() && !self.moving) {
            *self = Self { room, ..Self::default() };
        }
        self.moving = false;
        self.rows.resize(count, 0.);
    }
}

/// The space under a column's last card: a drop target that lights up while
/// a card is over it.
fn drop_zone<V: Sections>(id: impl Into<ElementId>, part: V::Part, cell: Cell, cx: &mut Context<V>) -> Stateful<Div> {
    let c = theme::colors(cx);
    let zone = div()
        .id(id)
        .rounded(pt(5.))
        .border_1()
        .border_color(transparent_black())
        .drag_over::<Drag<V::Slot, V::Part>>(move |s, _, _, _| s.bg(c.ghost_element_hover).border_color(c.text_accent))
        .on_drop(cx.listener(move |v, drag: &Drag<V::Slot, V::Part>, window, cx| {
            let result = v.drop_drag(drag, part, &At::Cell(cell), window, cx);
            done(v, result, cx);
        }));
    V::more_drops(zone, part, At::Cell(cell), cx)
}

/// The columns side by side that go on under one heading, column `c` among
/// them: a sorted section's lands in piles.
fn under_one(columns: &[(Option<String>, usize)], c: usize) -> Range<usize> {
    let name = &columns[c].0;
    let same = |(other, _): &&(Option<String>, usize)| name.is_some() && other == name;
    let before = columns[..c].iter().rev().take_while(same).count();
    let after = columns[c + 1..].iter().take_while(same).count();
    c - before..c + after + 1
}

/// What each column's heading says, `columns` being their names and counts:
/// both. One heading over several has the count of them all over the first,
/// and only the name where a row begins.
fn headings(columns: &[(Option<String>, usize)], begins: impl Fn(usize) -> bool) -> Vec<String> {
    let label = |(c, (name, count)): (usize, &(Option<String>, usize))| {
        let Some(name) = name else { return count.to_string() };
        let all = under_one(columns, c);
        match (all.start == c, begins(c)) {
            (true, _) => format!("{name}  ·  {}", columns[all].iter().map(|(_, n)| n).sum::<usize>()),
            (false, true) => name.clone(),
            (false, false) => String::new(),
        }
    };
    columns.iter().enumerate().map(label).collect()
}

/// A column's heading and count; right-click has Select Column, `place`
/// being its first copy among the section's and how many it has (all the
/// columns' under one heading), and Split
/// into Piles when it has more of a card than a pile (`splits`).
fn column_label<V: Sections>(
    id: SharedString,
    (part, column, place): (V::Part, usize, (usize, usize)),
    (label, splits): (String, bool),
    zoom: f32,
    cx: &mut Context<V>,
) -> AnyElement {
    let this = cx.entity().downgrade();
    let label = scaled(note(label, cx).whitespace_nowrap(), zoom, cx);
    let heading = div().id((id, column)).w_full().flex_none().h(px(HEADING * zoom)).child(label).test_support();
    let heading = heading.context_menu(move |menu, _, _| {
        let choose = select::act(&this, move |v, cx| {
            select::select_column(v, part, place, cx);
            Ok(())
        });
        let menu = menu.item(PopupMenuItem::new("Select Column").on_click(choose));
        if !splits {
            return menu;
        }
        let split = select::act(&this, move |v, cx| {
            v.acting();
            v.split_column(part, column, cx)
        });
        menu.item(PopupMenuItem::new("Split into Piles").on_click(split))
    });
    heading.into_any_element()
}

/// A section's columns, `width` wide, in `room`; `rows` as its layout
/// keeps them, else wrapped to the room.
#[allow(clippy::too_many_arguments)] // The section, its layout, the room, and GPUI's window and context.
pub(crate) fn columns<V: Sections>(
    v: &V,
    columns: &[Vec<V::Slot>],
    rows: Option<&Vec<usize>>,
    sort: Sort,
    part: V::Part,
    (room, width): (f32, f32),
    window: &mut Window,
    cx: &mut Context<V>,
) -> AnyElement {
    let pid = V::part_id(part);
    let zoom = crate::zoom::get(cx);
    let (gap, heading) = (GAP * zoom, HEADING * zoom);
    let line = v.name_line(width, zoom);
    let full = f32::from(crate::card_image::height_for(px(width)));
    // How many copies of each card are drawn: of a list too long to draw
    // whole its last one stands for the rest.
    let mut drawn: HashMap<&V::Slot, usize> = HashMap::new();
    columns.iter().flatten().for_each(|slot| *drawn.entry(slot).or_default() += 1);
    let mut nth = Nth(HashMap::new());
    let nths: Vec<Vec<usize>> = columns.iter().map(|col| col.iter().map(|slot| nth.next(slot)).collect()).collect();
    let left = |c: usize, i: usize| match drawn[&columns[c][i]] {
        all if nths[c][i] + 1 == all => v.held(part, &columns[c][i]).saturating_sub(all),
        _ => 0,
    };
    let high = |c: usize| {
        let more = (0..columns[c].len()).filter(|&i| left(c, i) > 0).count() as f32 * MORE * zoom;
        heading + columns[c].len().saturating_sub(1) as f32 * line + full + more + line * FOOT
    };

    // The rows; one without cards is as high as with one, so that a card
    // dropped in it lies where it was let go.
    let per_row = fitting(room, width, zoom);
    let lines = rows.cloned().unwrap_or_else(|| wrapped(columns.len(), per_row));
    let count = |c: usize| (0..columns[c].len()).map(|i| 1 + left(c, i)).sum::<usize>();
    let named = |(c, col): (usize, &Vec<V::Slot>)| (col.first().and_then(|first| v.heading(sort, first)), count(c));
    let begins: Vec<usize> = starts(&lines).collect();
    let named: Vec<(Option<String>, usize)> = columns.iter().enumerate().map(named).collect();
    let labels = headings(&named, |c| begins.contains(&c));
    let bare = heading + full + line * FOOT;
    // Filling the window has its own frame and card size. It must neither
    // use nor overwrite the space reserved on the page.
    let whole = v.eyes().filling(part).map(|expanded| expanded.height(zoom, cx));
    let mut page = v.eyes().columns.borrow_mut();
    let mut filled = Heights::default();
    let heights = if whole.is_some() { &mut filled } else { page.entry(part).or_default() };
    heights.begin((window.viewport_size(), room, width, zoom), lines.len());
    let mut top = 0.;
    let mut laid: Vec<Row> = Vec::with_capacity(lines.len() + 1);
    for ((first, &used), held) in starts(&lines).zip(&lines).zip(&mut heights.rows) {
        let height = (first..first + used).map(high).fold(bare.max(*held), f32::max);
        *held = height;
        laid.push(Row { first, used, top, height });
        top += height + gap;
    }
    let main = part == V::PARTS[0];
    // The page shows some of the row under them.
    let mut bottom = top - gap;
    if laid.len() < MAX_ROWS {
        let height = match v.eyes().filling(part) {
            Some(_) => bare,
            // An empty section's only row is the one to drop on.
            None if laid.is_empty() => empty_height(full, main),
            None => full * if main { SPARE.0 } else { SPARE.1 },
        };
        bottom = top + height;
    }
    bottom = bottom.max(heights.bottom);
    heights.bottom = bottom;
    drop(page);
    let step = width + gap;
    let longest = lines.iter().max().copied().unwrap_or(0);

    // Seen from where the section is panned and zoomed to.
    let used = laid.iter().rfind(|row| row.used > 0).map_or(0., |row| row.top + row.height);
    let above = laid.iter().find(|row| row.used > 0).map_or(0., |row| row.top);
    let points = |right: f32, bottom: f32| Area { left: 0., top: 0., right: right / zoom, bottom: bottom / zoom };
    let before = |row: &Row| columns[row.first..row.first + row.used].iter().position(|col| !col.is_empty());
    let before = laid.iter().filter_map(before).min().unwrap_or(0) as f32 * step;
    let cards = points((longest as f32 * step - gap).max(0.), used);
    let cards = Area { left: before / zoom, top: above / zoom, ..cards };
    let reach = points((longest + 1) as f32 * step - gap, bottom);
    let has_cards = |row: &Row| columns[row.first..row.first + row.used].iter().map(|col| !col.is_empty()).collect();
    let rows = laid.iter().map(|row| Line { top: row.top / zoom, height: row.height / zoom, cards: has_cards(row) });
    let grid = Rc::new(Grid { width: width / zoom, empty: bare / zoom, lines: rows.collect() });
    let size = (room / zoom, whole.unwrap_or(bottom) / zoom);
    let framed = Frame { size, cards, reach, columns: true };
    v.eyes().follow(part, &grid, framed);
    let seen = Seen::new(v, part, framed, width, cx);
    let (close, scale) = (seen.eye.zoom, seen.scale);
    let slots = Slots::new(grid, seen.clone(), per_row);
    let (at, lit) = (At::Slots(slots.clone()), slots.lit());
    let field = div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .drag_over::<Drag<V::Slot, V::Part>>(move |style, _, _, _| lit(style))
        .on_drop(cx.listener({
            let at = at.clone();
            move |v, drag: &Drag<V::Slot, V::Part>, window, cx| {
                let result = at.now(window).and_then(|at| v.drop_drag(drag, part, &at, window, cx));
                done(v, result, cx);
            }
        }));
    let mut field = V::more_drops(field, part, at, cx).child(slots.drawing(cx));
    #[cfg(test)]
    {
        field = field.children(named_places::<V>(part, &slots, &laid, (room, step)));
    }
    for (r, row) in laid.iter().enumerate() {
        for column in 0..row.used {
            let (x, y) = (column as f32 * step / zoom, row.top / zoom);
            if !seen.shows(Area { left: x, top: y, right: x + width / zoom, bottom: y + row.height / zoom }) {
                continue;
            }
            let (left_edge, top_edge) = seen.at(x, y);
            let place = div().absolute().left(left_edge).top(top_edge).w(px(width * close));
            let place = place.h(px(row.height * close)).flex().flex_col();
            let c = row.first + column;
            let cards = columns[c].as_slice();
            if cards.is_empty() {
                continue;
            }
            let cell = |index: usize| Cell { row: r as i32, column: column as i32, index, per_row };
            let label = (labels[c].clone(), sort == Sort::Custom && splits(cards));
            let all = under_one(&named, c);
            let from = (columns[..all.start].iter().map(Vec::len).sum(), columns[all].iter().map(Vec::len).sum());
            let label = column_label(SharedString::from(format!("{pid}-heading")), (part, c, from), label, scale, cx);
            let mut pile = place.child(label);
            // What each child is, to know where the cards are drawn.
            let mut copies = vec![None];
            for (index, slot) in cards.iter().enumerate() {
                let strip = (index + 1 < cards.len()).then_some(line * close);
                let place = Place { at: At::Cell(cell(index)), nth: nths[c][index], strip, zoom: scale };
                pile = pile.child(tile(v, part, slot, place, width * close, window, cx));
                copies.push(Some((part, slot.clone(), nths[c][index])));
                if left(c, index) > 0 {
                    let more = note(format!("and {} more", left(c, index)), cx);
                    pile = pile.child(div().w_full().flex_none().h(px(MORE * scale)).child(scaled(more, scale, cx)));
                    copies.push(None);
                }
            }
            let end = (SharedString::from(format!("{pid}-end")), c);
            let zone = drop_zone::<V>(end, part, cell(cards.len()), cx).flex_1();
            field = field.child(note_tiles(v, pile.child(zone.test_support()), copies, seen.bounds.clone()));
        }
    }
    if lines.is_empty() {
        let words = note("Drop cards here", cx);
        let words = div().absolute().inset_0().flex().items_center().justify_center().child(words);
        field = field.child(words);
    }
    frame(v, part, &seen, field, whole.unwrap_or(bottom), cx)
}

/// The empty places in the frame, as much of each as shows, as elements that
/// tests find by name, which do nothing: `main-end` in a column between others, `main-new` where the
/// first card after all others goes, else `main-empty-<row>-<column>`.
#[cfg(test)]
fn named_places<V: Sections>(part: V::Part, slots: &Slots, laid: &[Row], (room, step): (f32, f32)) -> Vec<AnyElement> {
    let pid = V::part_id(part);
    let across = ((room / step + 0.6).floor().max(1.) as usize).min(MAX_PER_ROW);
    let last = laid.last().filter(|row| row.used < across);
    let new = last.map_or((laid.len() as i32, 0), |row| (laid.len() as i32 - 1, row.used as i32));
    let frame = slots.frame();
    let name = |(row, column, area): (i32, i32, Area)| {
        let kept = laid.get(row as usize).filter(|row| (0..row.used as i32).contains(&column));
        let id: ElementId = match kept {
            Some(row) => (SharedString::from(format!("{pid}-end")), row.first + column as usize).into(),
            None if (row, column) == new => SharedString::from(format!("{pid}-new")).into(),
            None => SharedString::from(format!("{pid}-empty-{row}-{column}")).into(),
        };
        let ((left, top), (right, bottom)) = (
            slots.at(area.left.max(frame.left), area.top.max(frame.top)),
            slots.at(area.right.min(frame.right), area.bottom.min(frame.bottom)),
        );
        div().id(id).absolute().left(left).top(top).w(right - left).h(bottom - top).test_support().into_any_element()
    };
    slots.shown().map(name).collect()
}

#[cfg(test)]
mod tests {
    use super::{columns_needed, fitting, headings, under_one};

    #[test]
    fn columns_that_go_on_have_one_heading() {
        let named = |name: &str, n: usize| (Some(name.to_owned()), n);
        let columns = vec![named("1", 9), named("Lands", 8), named("Lands", 8), named("Lands", 4)];
        assert_eq!(headings(&columns, |c| c == 0), ["1  ·  9", "Lands  ·  20", "", ""]);
        assert_eq!(headings(&columns, |c| c % 3 == 0), ["1  ·  9", "Lands  ·  20", "", "Lands"], "on the next row");
        assert_eq!(headings(&[(None, 8), (None, 4)], |_| false), ["8", "4"], "arranged by hand");
        assert_eq!((under_one(&columns, 0), under_one(&columns, 2)), (0..1, 1..4));
        assert_eq!(under_one(&[(None, 8), (None, 4)], 1), 1..2);
    }

    #[test]
    fn as_many_columns_as_fit() {
        assert_eq!((fitting(1000., 165., 1.), fitting(1030., 165., 1.)), (5, 6));
        assert_eq!((fitting(10., 165., 1.), fitting(1e6, 40., 1.)), (1, 64));
        let columns = [vec![1], vec![], vec![2]];
        assert_eq!((columns_needed(&columns, None), columns_needed(&columns, Some(&vec![1, 2]))), (4, 3));
        assert_eq!(columns_needed::<i32>(&[], None), 1);
    }
}
