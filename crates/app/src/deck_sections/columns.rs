//! A sorted or arranged section: its columns in rows ([`card::deck_rows`]),
//! each with its heading and count and a drop zone under it. Empty columns
//! fill each row to the section's right edge, and an empty row is always
//! under the last: faint until something is dragged.
//!
//! Everything is laid out here, in numbers, not by GPUI: how high a row is,
//! where a column begins, how much each card shows. So the section's pan
//! and zoom ([`super::eye`]) only move and scale it, and what they put out
//! of its frame isn't drawn.
use super::eye::{Area, Frame, Seen, frame, scaled};
use super::select::note_tiles;
use super::{At, Drag, Nth, Place, Sections, done, select, tile};
use crate::{theme, ui::note, zoom::pt};
use card::deck_columns::Sort;
use card::deck_piles::splits;
use card::deck_rows::{Cell, MAX_PER_ROW, MAX_ROWS, starts, wrapped};
use gpui_kit::component::menu::{ContextMenuExt, PopupMenuItem};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::HashMap;
use std::ops::Range;

/// Between columns, and between rows, in points at 100%.
pub(crate) const GAP: f32 = 8.;
/// A column's heading, in points at 100%.
const HEADING: f32 = 24.;
/// The line saying how many copies aren't drawn, in points at 100%.
const MORE: f32 = 20.;
/// A column is drawn at the right edge if this share of it shows.
const PARTLY: f32 = 0.4;
/// How much of a card's height the empty row under the last is high: the
/// main deck's, and the other sections'.
const SPARE: (f32, f32) = (0.6, 0.3);
/// How clear the empty places' outline is with nothing dragged.
const FAINT: f32 = 0.8;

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

/// The space under a column's last card, and an empty column: drop
/// targets that light up while a card is over them.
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

/// An empty place's look: clearer while something is dragged.
fn empty(zone: Stateful<Div>, cx: &App) -> Stateful<Div> {
    let c = theme::colors(cx);
    match cx.has_active_drag() {
        true => zone.border_color(c.border).bg(c.ghost_element_hover.opacity(0.35)),
        false => zone.border_color(c.border_variant.opacity(FAINT)),
    }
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
        heading + columns[c].len().saturating_sub(1) as f32 * line + full + more + line * 0.75
    };

    // The rows, and an empty one under the last.
    let per_row = fitting(room, width, zoom);
    let lines = rows.cloned().unwrap_or_else(|| wrapped(columns.len(), per_row));
    let count = |c: usize| (0..columns[c].len()).map(|i| 1 + left(c, i)).sum::<usize>();
    let named = |(c, col): (usize, &Vec<V::Slot>)| (col.first().and_then(|first| v.heading(sort, first)), count(c));
    let begins: Vec<usize> = starts(&lines).collect();
    let named: Vec<(Option<String>, usize)> = columns.iter().enumerate().map(named).collect();
    let labels = headings(&named, |c| begins.contains(&c));
    let mut top = 0.;
    let mut laid: Vec<Row> = Vec::with_capacity(lines.len() + 1);
    for (first, &used) in starts(&lines).zip(&lines) {
        let height = (first..first + used).map(high).fold(heading + full * SPARE.0, f32::max);
        laid.push(Row { first, used, top, height });
        top += height + gap;
    }
    let main = part == V::PARTS[0];
    if laid.len() < MAX_ROWS {
        // An empty section's only row is the one to drop on.
        let share = match (laid.is_empty(), main) {
            (true, true) => 1.,
            (true, false) | (false, true) => SPARE.0,
            (false, false) => SPARE.1,
        };
        let height = match v.eyes().filling(part) {
            Some(_) => heading + full * share.max(SPARE.0),
            None => full * share,
        };
        laid.push(Row { first: columns.len(), used: 0, top, height });
    }
    let mut bottom = laid.last().map_or(0., |row| row.top + row.height);
    let step = width + gap;
    let longest = lines.iter().max().copied().unwrap_or(0);

    // Seen from where the section is panned and zoomed to.
    let used = laid.iter().rfind(|row| row.used > 0).map_or(0., |row| row.top + row.height);
    let points = |right: f32, bottom: f32| Area { left: 0., top: 0., right: right / zoom, bottom: bottom / zoom };
    let cards = points((longest as f32 * step - gap).max(0.), used);
    let reach = points((longest + 1) as f32 * step - gap, bottom);
    let whole = v.eyes().filling(part).map(|expanded| expanded.height(zoom, cx));
    let size = (room / zoom, whole.unwrap_or(bottom) / zoom);
    let seen = Seen::new(v, part, Frame { size, cards, reach, columns: true }, width, cx);
    let (close, scale) = (seen.eye.zoom, seen.scale);
    // To the right edge, a column that shows in part too.
    let edge = room / close - seen.eye.pan.0 * zoom;
    let across = ((edge / step + 1. - PARTLY).floor().max(1.) as usize).min(MAX_PER_ROW);

    let mut field = div().absolute().top_0().left_0().size_full();
    // Where the first card after all others goes.
    let new = laid.iter().rposition(|row| row.used > 0 && row.used < across).unwrap_or(laid.len() - 1);
    let new = if laid.len() > 1 { new.max(laid.len() - 2) } else { new };
    if let Some(high) = whole {
        // Empty rows down to the lower edge, as high as one is once it
        // has cards under it, so that a card lies where it was dropped.
        let row = heading + full * SPARE.0;
        let edge = high / close - seen.eye.pan.1 * zoom;
        while bottom + gap < edge && laid.len() < MAX_ROWS {
            laid.push(Row { first: columns.len(), used: 0, top: bottom + gap, height: row });
            bottom += gap + row;
        }
    }
    for (r, row) in laid.iter().enumerate() {
        for column in 0..across.max(row.used) {
            let (x, y) = (column as f32 * step / zoom, row.top / zoom);
            if !seen.shows(Area { left: x, top: y, right: x + width / zoom, bottom: y + row.height / zoom }) {
                continue;
            }
            let (left_edge, top_edge) = seen.at(x, y);
            let place = div().absolute().left(left_edge).top(top_edge).w(px(width * close));
            let place = place.h(px(row.height * close)).flex().flex_col();
            let c = row.first + column;
            let cell = |index: usize| Cell { row: r, column, index, per_row };
            let cards = if column < row.used { columns[c].as_slice() } else { &[] };
            if cards.is_empty() {
                let id: ElementId = match column < row.used {
                    true => (SharedString::from(format!("{pid}-end")), c).into(),
                    false if (r, column) == (new, laid[new].used) => SharedString::from(format!("{pid}-new")).into(),
                    false => SharedString::from(format!("{pid}-empty-{r}-{column}")).into(),
                };
                let zone = empty(drop_zone::<V>(id, part, cell(0), cx), cx).flex_1().test_support();
                field = field
                    .child(place.when(!lines.is_empty() && row.used > 0, |el| el.pt(px(heading * close))).child(zone));
                continue;
            }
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
