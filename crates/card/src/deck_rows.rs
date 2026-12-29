//! A deck area's columns in rows. The columns stay one list, left to
//! right, row after row, which everything that finds, takes and puts cards
//! works on ([`crate::deck_columns`]); the rows say how many columns each
//! has. An area without rows (a sorted one, or one arranged before rows
//! were kept) wraps to the width it is drawn at.
//!
//! In a row the empty columns between others are kept, those after its last
//! card are not: an area always draws more to drop on. So are empty rows
//! between others, and not those after the last card.
use crate::deck_columns::MAX_COLUMNS;

/// The most columns a row keeps, more than the widest screen shows, and the
/// most rows; what a longer file has more joins the last.
pub const MAX_PER_ROW: usize = 64;
pub const MAX_ROWS: usize = 32;

/// A place in the rows, as drawn: before card `index` of column `column` of
/// row `row` (past the end: at the bottom), either of them empty or not
/// there yet: below 0, so many columns left of the first or rows above it
/// ([`Cell::before`]). An area without rows is drawn with `per_row` to a
/// row, and keeps those.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub row: i32,
    pub column: i32,
    pub index: usize,
    pub per_row: usize,
}

impl Cell {
    /// How many columns and rows come before the first ones for there to be
    /// this place: everything else is that much further on.
    pub fn before(&self) -> (usize, usize) {
        let before = |at: i32| if at < 0 { at.unsigned_abs() as usize } else { 0 };
        (before(self.column), before(self.row))
    }
}

/// A place in an area's columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    /// Before position `.1` of column `.0` of them all (past the last: a new
    /// one).
    Flat(usize, usize),
    Cell(Cell),
}

impl From<(usize, usize)> for Spot {
    fn from((column, index): (usize, usize)) -> Self {
        Spot::Flat(column, index)
    }
}

impl From<Cell> for Spot {
    fn from(cell: Cell) -> Self {
        Spot::Cell(cell)
    }
}

/// The rows of `columns` columns, `per_row` in each.
pub fn wrapped(columns: usize, per_row: usize) -> Vec<usize> {
    let per_row = per_row.clamp(1, MAX_PER_ROW);
    (0..columns.div_ceil(per_row)).map(|row| per_row.min(columns - row * per_row)).collect()
}

/// `rows`, as a file has them, for `columns` columns: columns they don't
/// count join the last row, and rows past the last column go.
pub fn fitted(rows: &[usize], columns: usize) -> Vec<usize> {
    let mut left = columns;
    let mut out = Vec::new();
    for &row in rows.iter().take(MAX_ROWS) {
        out.push(row.min(MAX_PER_ROW).min(left));
        left -= out[out.len() - 1];
    }
    while left > 0 {
        let last = out.last().copied().unwrap_or(MAX_PER_ROW);
        if last == MAX_PER_ROW && out.len() < MAX_ROWS {
            out.push(0);
            continue;
        }
        // The last row there may be takes all that is left.
        let more = if last < MAX_PER_ROW { left.min(MAX_PER_ROW - last) } else { left };
        if let Some(last) = out.last_mut() {
            *last += more;
        }
        left -= more;
    }
    while out.last() == Some(&0) {
        out.pop();
    }
    out
}

/// The first column of each row, in the list of them all.
pub fn starts(rows: &[usize]) -> impl Iterator<Item = usize> + '_ {
    rows.iter().scan(0, |next, n| {
        *next += n;
        Some(*next - n)
    })
}

/// How many columns an area keeps at most.
pub fn most(rows: Option<&Vec<usize>>) -> usize {
    if rows.is_some() { MAX_PER_ROW * MAX_ROWS } else { MAX_COLUMNS }
}

/// Adds an empty column at the end, in the last row; whether there was
/// room.
pub fn push<S>(columns: &mut Vec<Vec<S>>, rows: &mut Option<Vec<usize>>) -> bool {
    match rows {
        None if columns.len() >= MAX_COLUMNS => return false,
        None => {}
        Some(rows) => match rows.len().checked_sub(1) {
            Some(last) if rows[last] < MAX_PER_ROW => rows[last] += 1,
            _ if rows.len() < MAX_ROWS => rows.push(1),
            _ => return false,
        },
    }
    columns.push(Vec::new());
    true
}

/// Makes `spot` a place there is: its column and position, the column in
/// the list of them all, and where each column there was is now.
pub fn open<S>(columns: &mut Vec<Vec<S>>, rows: &mut Option<Vec<usize>>, spot: Spot) -> (usize, usize, Vec<usize>) {
    let same = (0..columns.len()).collect();
    let cell = match spot {
        Spot::Flat(column, index) => {
            if column >= columns.len() {
                push(columns, rows);
            }
            return (column.min(columns.len().saturating_sub(1)), index, same);
        }
        Spot::Cell(cell) => cell,
    };
    let rows = rows.get_or_insert_with(|| wrapped(columns.len(), cell.per_row));
    let same = put_before(columns, rows, cell.before());
    let place = |at: i32, most: usize| (at.max(0) as usize).min(most - 1);
    let (row, column) = (place(cell.row, MAX_ROWS), place(cell.column, MAX_PER_ROW));
    // An area drawn high has several empty rows: those above stay empty.
    if row >= rows.len() {
        rows.resize(row + 1, 0);
    }
    let start: usize = rows[..row].iter().sum();
    let (end, more) = (start + rows[row], (column + 1).saturating_sub(rows[row]));
    rows[row] += more;
    columns.splice(end..end, (0..more).map(|_| Vec::new()));
    (start + column, cell.index, same.into_iter().map(|c: usize| if c < end { c } else { c + more }).collect())
}

/// Puts `left` empty columns first in every row with columns, so that all stay
/// in line, and `above` empty rows over them, no more than there is room
/// for; where each column there was is now.
fn put_before<S>(columns: &mut Vec<Vec<S>>, rows: &mut Vec<usize>, (left, above): (usize, usize)) -> Vec<usize> {
    let longest = rows.iter().max().copied().unwrap_or(0);
    let left = left.min(MAX_PER_ROW.saturating_sub(longest));
    let above = above.min(MAX_ROWS.saturating_sub(rows.len()));
    let mut now = Vec::with_capacity(columns.len());
    let mut old = std::mem::take(columns).into_iter();
    for row in rows.iter_mut().filter(|row| **row > 0) {
        columns.extend((0..left).map(|_| Vec::new()));
        for column in old.by_ref().take(*row) {
            now.push(columns.len());
            columns.push(column);
        }
        *row += left;
    }
    rows.splice(0..0, std::iter::repeat_n(0, above));
    now
}

/// Takes the empty columns after each row's last card out, but those that
/// `holds` something else, and the empty rows after the last; where each
/// column is now (one taken out: where it was).
pub fn trim<S>(columns: &mut Vec<Vec<S>>, rows: &mut Vec<usize>, holds: impl Fn(usize) -> bool) -> Vec<usize> {
    let mut now: Vec<usize> = Vec::with_capacity(columns.len());
    let mut kept = Vec::with_capacity(columns.len());
    let mut old = std::mem::take(columns).into_iter();
    for row in rows.iter_mut() {
        let start = now.len();
        let mut line: Vec<Vec<S>> = old.by_ref().take(*row).collect();
        let used = line.iter().enumerate().rposition(|(i, column)| !column.is_empty() || holds(start + i));
        now.extend((0..line.len()).map(|i| kept.len() + i));
        line.truncate(used.map_or(0, |last| last + 1));
        *row = line.len();
        kept.extend(line);
    }
    while rows.last() == Some(&0) {
        rows.pop();
    }
    *columns = kept;
    now
}

#[cfg(test)]
mod tests {
    use super::*;

    fn columns(cards: &[&str]) -> Vec<Vec<char>> {
        cards.iter().map(|column| column.chars().collect()).collect()
    }

    #[test]
    fn rows_wrap_and_fit_what_there_is() {
        assert_eq!(wrapped(9, 4), [4, 4, 1]);
        assert_eq!((wrapped(0, 4), wrapped(3, 0)), (vec![], vec![1, 1, 1]));
        assert_eq!(fitted(&[5, 3], 8), [5, 3]);
        assert_eq!(fitted(&[5, 3], 10), [5, 5], "more columns than an older version knew rows for");
        assert_eq!(fitted(&[5, 3], 6), [5, 1]);
        assert_eq!(fitted(&[2, 0, 1, 0], 3), [2, 0, 1], "an empty row between others stays");
        assert_eq!(fitted(&[], 3), [3]);
        // Nonsense in a file.
        assert_eq!(fitted(&[usize::MAX, usize::MAX], 70), [64, 6]);
        assert_eq!(fitted(&vec![0; 1_000_000], 2).len(), MAX_ROWS);
        assert_eq!(fitted(&vec![64; 40], MAX_PER_ROW * MAX_ROWS), vec![64; 32]);
        assert_eq!(starts(&[5, 0, 3]).collect::<Vec<_>>(), [0, 5, 5]);
    }

    #[test]
    fn a_place_not_there_yet_is_made() {
        // Three columns drawn in a row of eight: the fifth.
        let (mut cards, mut rows) = (columns(&["a", "b", "c"]), None);
        let cell = |row, column| Spot::Cell(Cell { row, column, index: 0, per_row: 8 });
        let (at, _, now) = open(&mut cards, &mut rows, cell(0, 4));
        assert_eq!((at, cards.len(), rows.clone(), now), (4, 5, Some(vec![5]), vec![0, 1, 2]));
        cards[at].push('x');
        // The second column of a second row; the first row stays.
        let (at, ..) = open(&mut cards, &mut rows, cell(1, 1));
        assert_eq!((at, rows.clone()), (6, Some(vec![5, 2])));
        cards[at].push('y');
        // A longer first row moves the second along.
        let (at, _, now) = open(&mut cards, &mut rows, cell(0, 6));
        assert_eq!((at, rows.clone(), now), (6, Some(vec![7, 2]), vec![0, 1, 2, 3, 4, 7, 8]));
        assert_eq!(cards[8], ['y']);
        // No farther than a row and an area go.
        let (at, ..) = open(&mut cards, &mut rows, cell(90, 900));
        let far = [vec![7, 2], vec![0; MAX_ROWS - 3], vec![MAX_PER_ROW]].concat();
        assert_eq!((rows.clone().unwrap(), at), (far, 72));
        // An empty row between, as it was drawn.
        let (mut cards, mut rows) = (columns(&["a"]), Some(vec![1]));
        let (at, ..) = open(&mut cards, &mut rows, cell(3, 1));
        assert_eq!((at, rows), (2, Some(vec![1, 0, 0, 2])));
        // Drawn wrapped, it keeps the rows it was drawn in.
        let (mut cards, mut rows) = (columns(&["a", "b", "c", "d", "e"]), None);
        let (at, ..) = open(&mut cards, &mut rows, Spot::Cell(Cell { row: 1, column: 0, index: 1, per_row: 3 }));
        assert_eq!((at, rows), (3, Some(vec![3, 2])));
    }

    #[test]
    fn a_place_before_the_first_moves_all_others_alike() {
        let cell = |row, column| Spot::Cell(Cell { row, column, index: 0, per_row: 2 });
        // Two columns left of the first, in the second row; all rows stay in line.
        let (mut cards, mut rows) = (columns(&["a", "b", "c"]), None);
        let (at, _, now) = open(&mut cards, &mut rows, cell(1, -2));
        assert_eq!((cards, rows), (columns(&["", "", "a", "b", "", "", "c"]), Some(vec![4, 3])));
        assert_eq!((at, now), (4, vec![2, 3, 6]));
        // Above, and both; an empty row between stays empty.
        let (mut cards, mut rows) = (columns(&["a", "b"]), Some(vec![1, 0, 1]));
        let (at, _, now) = open(&mut cards, &mut rows, cell(-2, -1));
        assert_eq!((cards, rows), (columns(&["", "", "a", "", "b"]), Some(vec![1, 0, 2, 0, 2])));
        assert_eq!((at, now), (0, vec![2, 4]));
        let (mut cards, mut rows) = (columns(&["a"]), Some(vec![1]));
        assert_eq!(open(&mut cards, &mut rows, cell(-1, 3)).0, 3);
        assert_eq!((cards, rows), (columns(&["", "", "", "", "a"]), Some(vec![4, 1])));
        // In an area with nothing in it.
        let (mut cards, mut rows) = (columns(&[]), None);
        assert_eq!(open(&mut cards, &mut rows, cell(-1, -1)).0, 0);
        assert_eq!((cards.len(), rows), (1, Some(vec![1])));
        // No more than there is room for, and no card is lost.
        let (mut cards, mut rows) = (columns(&["a", "b"]), Some(vec![1, 1]));
        open(&mut cards, &mut rows, cell(i32::MIN, i32::MIN));
        let rows = rows.unwrap();
        assert_eq!((rows.len(), rows.iter().max()), (MAX_ROWS, Some(&MAX_PER_ROW)));
        assert_eq!(cards.iter().flatten().collect::<String>(), "ab");
        assert_eq!(rows.iter().sum::<usize>(), cards.len());
    }

    #[test]
    fn what_is_empty_after_a_rows_last_card_goes() {
        let (mut cards, mut rows) = (columns(&["a", "", "b", "", "", "", "c", "", ""]), vec![5, 0, 3, 1]);
        let now = trim(&mut cards, &mut rows, |_| false);
        assert_eq!((cards, rows), (columns(&["a", "", "b", "", "c"]), vec![3, 0, 2]));
        assert_eq!((now[0], now[2], now[6]), (0, 2, 4));
        // One holding what this version doesn't know stays.
        let (mut cards, mut rows) = (columns(&["a", "", ""]), vec![3]);
        trim(&mut cards, &mut rows, |c| c == 1);
        assert_eq!((cards.len(), rows), (2, vec![2]));
        let (mut cards, mut rows) = (columns(&["", ""]), vec![1, 1]);
        trim(&mut cards, &mut rows, |_| false);
        assert!(cards.is_empty() && rows.is_empty());
    }

    #[test]
    fn a_new_column_goes_in_the_last_row() {
        let (mut cards, mut rows) = (columns(&["a", "b"]), Some(vec![1, 1]));
        assert!(push(&mut cards, &mut rows));
        assert_eq!((cards.len(), rows), (3, Some(vec![1, 2])));
        let (mut cards, mut rows) = (vec![Vec::<char>::new(); MAX_COLUMNS], None);
        assert!(!push(&mut cards, &mut rows), "a wrapped area has as many as ever");
    }
}
