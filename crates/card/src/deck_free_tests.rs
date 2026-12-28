//! Free placements made columns, by hand and at random: no card lost or
//! doubled, their order kept, and columns nobody touched the same again.
use super::*;
use crate::deck_rows;

/// Numbers that look random, the same each time.
struct Dice(u64);

impl Dice {
    fn next(&mut self, below: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % below.max(1) as u64) as usize
    }
    fn at(&mut self, from: f32, to: f32) -> f32 {
        from + (to - from) * self.next(10_000) as f32 / 10_000.
    }
}

const SIZES: [(f32, f32); 4] = [(165., 24.), (134., 20.), (112., 16.), (84., 15.)];

fn grid((width, line): (f32, f32)) -> Grid {
    CardSize::new(width, width * 1.397, line).into()
}

/// Where the cards of columns with so many each are drawn, in their order.
fn drawn(counts: &[usize], rows: &[usize], grid: Grid) -> Vec<(f32, f32)> {
    let tops = grid.places(counts, rows);
    let column = |(at, n): (&(f32, f32), &usize)| (0..*n).map(|i| grid.card(*at, i)).collect::<Vec<_>>();
    tops.iter().zip(counts).flat_map(column).collect()
}

fn counts(columns: &[Vec<usize>]) -> Vec<usize> {
    columns.iter().map(Vec::len).collect()
}

/// Every card once, within the limits, no needless empty places at the ends.
fn whole(places: &[(f32, f32)], (columns, rows): &(Vec<Vec<usize>>, Vec<usize>)) {
    let mut all: Vec<usize> = columns.iter().flatten().copied().collect();
    all.sort();
    assert_eq!(all, (0..places.len()).collect::<Vec<_>>());
    assert_eq!(rows.iter().sum::<usize>(), columns.len());
    assert!(rows.len() <= MAX_ROWS && rows.iter().all(|n| *n <= MAX_PER_ROW), "{rows:?}");
    assert_ne!(rows.last(), Some(&0));
    for (start, n) in starts(rows).zip(rows).filter(|(_, n)| **n > 0) {
        assert!(!columns[start + n - 1].is_empty());
    }
}

#[test]
fn columns_nobody_touched_come_back_as_they_were() {
    let mut dice = Dice(7);
    for round in 0..3000 {
        let grid = grid(SIZES[dice.next(SIZES.len())]);
        let rows = 1 + dice.next(5);
        let (mut columns, mut lengths) = (Vec::new(), Vec::new());
        for _ in 0..rows {
            let n = dice.next(9);
            lengths.push(n);
            columns.extend((0..n).map(|_| if dice.next(3) == 0 { vec![] } else { vec![(); 1 + dice.next(12)] }));
        }
        deck_rows::trim(&mut columns, &mut lengths, |_| false);
        let want: Vec<usize> = columns.iter().map(Vec::len).collect();
        // As a file has them, to a tenth of a point.
        let tenth = |n: f32| (n * 10.).round() / 10.;
        let places: Vec<_> = drawn(&want, &lengths, grid).iter().map(|(x, y)| (tenth(*x), tenth(*y))).collect();
        let snapped = snap(&places, grid);
        whole(&places, &snapped);
        assert_eq!((counts(&snapped.0), &snapped.1), (want, &lengths), "round {round}");
        // Each in its place, not only as many.
        assert_eq!(snapped.0.concat(), (0..places.len()).collect::<Vec<_>>(), "round {round}");
    }
}

#[test]
fn cards_lying_anywhere_are_all_kept_in_their_order() {
    let mut dice = Dice(99);
    for round in 0..3000 {
        let size = SIZES[dice.next(SIZES.len())];
        let grid = grid(size);
        let n = dice.next(if round % 50 == 0 { 400 } else { 70 });
        let far = [300., 1500., 20_000.][dice.next(3)];
        let from = if dice.next(2) == 0 { 0. } else { -far };
        let places: Vec<_> = (0..n).map(|_| (dice.at(from, far), dice.at(from, far))).collect();
        let snapped = snap(&places, grid);
        whole(&places, &snapped);
        let (columns, rows) = snapped;
        // From the top down in a column, always.
        for column in &columns {
            assert!(column.windows(2).all(|two| places[two[0]].1 <= places[two[1]].1), "round {round}");
        }
        if rows.len() == MAX_ROWS || rows.contains(&MAX_PER_ROW) {
            continue;
        }
        let middle = |column: &&Vec<usize>| middle(&places, column);
        let mut above: Option<f32> = None;
        for (start, n) in starts(&rows).zip(&rows) {
            let row = || columns[start..start + n].iter().filter(|column| !column.is_empty());
            // From left to right in a row.
            assert!(row().map(|c| middle(&c)).is_sorted(), "round {round}");
            // No column begins above one of a row over it.
            let tops: Vec<f32> = row().map(|column| places[column[0]].1).collect();
            if let Some(above) = above {
                assert!(tops.iter().all(|top| *top >= above), "round {round}");
            }
            above = tops.into_iter().reduce(f32::max).or(above);
        }
    }
}

#[test]
fn columns_laid_by_an_unsteady_hand_are_the_same_columns() {
    let mut dice = Dice(5);
    for round in 0..500 {
        let size = SIZES[dice.next(SIZES.len())];
        let grid = grid(size);
        let per_row = 2 + dice.next(6);
        let lengths = vec![per_row; 1 + dice.next(3)];
        let want: Vec<usize> = (0..per_row * lengths.len()).map(|_| 1 + dice.next(6)).collect();
        let off = size.0 * 0.12;
        let places: Vec<_> = drawn(&want, &lengths, grid)
            .iter()
            .map(|(x, y)| (x + dice.at(-off, off), y + dice.at(0., grid.line * 0.4)))
            .collect();
        let snapped = snap(&places, grid);
        whole(&places, &snapped);
        assert_eq!((counts(&snapped.0), snapped.1), (want, lengths), "round {round}");
    }
}

fn of(places: &[(f32, f32)]) -> (Vec<Vec<usize>>, Vec<usize>) {
    let snapped = snap(places, CardSize::of_width(100.).into());
    whole(places, &snapped);
    snapped
}

#[test]
fn what_lies_apart_by_hand_keeps_its_place() {
    assert_eq!(of(&[]), (vec![], vec![]));
    // Overlapping down: a column, though it leans and wasn't put in order.
    assert_eq!(of(&[(20., 60.), (0., 24.), (45., 100.)]), (vec![vec![1, 0, 2]], vec![1]));
    // Wider apart than drawn ones: no empty columns between.
    let wide = of(&[(0., 24.), (140., 24.), (280., 24.), (420., 24.), (560., 24.)]);
    assert_eq!(wide.1, [5]);
    // As wide as an empty column, and a card under the last stays under it.
    let gap = of(&[(0., 24.), (108., 24.), (324., 24.), (324., 230.)]);
    assert_eq!(gap, (vec![vec![0], vec![1], vec![], vec![2], vec![], vec![], vec![], vec![3]], vec![4, 4]));
    // Left of and above the beginning: all of it moves in.
    let out = of(&[(-216., -300.), (0., 24.), (108., 24.)]);
    assert_eq!(out, (vec![vec![0], vec![], vec![], vec![1], vec![2]], vec![1, 0, 4][..].to_vec()));
}

#[test]
fn a_tall_pile_beside_two_rows_leaves_them_two() {
    let mut places = vec![(0., 24.), (108., 24.), (0., 200.), (108., 200.)];
    places.extend((0..12).map(|i| (216., 24. + i as f32 * 15.)));
    let (columns, rows) = of(&places);
    assert_eq!(rows, [3, 2]);
    let few: Vec<_> = columns.iter().filter(|column| column.len() < 12).cloned().collect();
    assert_eq!((columns[2].len(), few), (12, vec![vec![0], vec![1], vec![2], vec![3]]));
}

#[test]
fn more_than_there_is_room_for_loses_its_gaps_first() {
    // Far apart: the gaps get smaller, the order stays.
    let far = of(&[(-20_000., -20_000.), (0., 0.), (20_000., 20_000.)]);
    assert_eq!(far.0.concat(), [0, 1, 2]);
    assert!(far.1.len() <= MAX_ROWS && far.1.contains(&0), "{:?}", far.1);
    // More columns than a row has, and more rows than an area has.
    let line: Vec<_> = (0..90).map(|i| (i as f32 * 108., 24.)).collect();
    let (columns, rows) = of(&line);
    assert_eq!((rows, columns[63].len()), (vec![64], 27));
    let down: Vec<_> = (0..50).map(|i| (0., i as f32 * 200.)).collect();
    let (columns, rows) = of(&down);
    assert_eq!((rows.len(), columns[31].clone()), (32, (31..50).collect()));
    assert_eq!(squeezed(&[2, 9, 10, 40], 12), [2, 6, 7, 11]);
    assert_eq!(squeezed(&[0, 5], 2), [0, 1]);
}

#[test]
fn rows_and_columns_never_lie_on_each_other_at_any_size() {
    for size in SIZES {
        let grid = grid(size);
        let places = grid.places(&[3, 1, 0, 9, 2], &[2, 0, 3]);
        assert_eq!(places[1].0 - places[0].0, size.0 + GAP, "beside, however wide a card is");
        let end = grid.card(places[0], 2).1 + grid.height;
        assert!(places[2].1 > end + grid.empty_row(), "an empty row between");
    }
}
