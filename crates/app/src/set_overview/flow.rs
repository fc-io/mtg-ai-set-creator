//! The overview's panels in flowing columns: as many columns as the pane
//! has room for (in points at 100%, so the zoom counts), the panels
//! shared out so the columns come out as even as they can, each column
//! keeping the panels' order, and each panel stretched to its column's
//! width. The last panel of each column grows to the bottom of
//! the tallest, so the columns end level.
//!
//! The heights placement goes by are estimates ([`lines`]): a panel's
//! real height is known only once it is laid out, and an estimate keeps
//! the placement steady from one frame to the next.

use crate::zoom::pt;
use gpui_kit::*;

/// The gap between panels and between columns, in points.
pub(super) const GAP: f32 = 12.;

/// How many columns of the compact panels (cards, rarity, colours, card
/// types, creatures, mana curve) fit across a pane `width` points wide.
pub(super) fn columns(width: f32) -> usize {
    match width {
        w if w < 520. => 1,
        w if w < 900. => 2,
        w if w < 1300. => 3,
        _ => 4,
    }
}

/// How many columns of the wide panels (the skeleton, the common curve,
/// the archetypes) fit: each needs about 400 points.
pub(super) fn wide_columns(width: f32) -> usize {
    match width {
        w if w < 820. => 1,
        w if w < 1300. => 2,
        _ => 3,
    }
}

/// A panel's estimated height in points: its padding and title, and
/// `n` rows of small text (measured: 25.6 points a row).
pub(super) fn lines(n: f32) -> f32 {
    40. + n * 25.6
}

/// The most ways of sharing panels out that [`place`] tries; past it, each
/// panel goes in the shortest column so far.
const MOST_TRIED: usize = 1 << 16;

/// Which panels go in which column, each column's in their order: of every
/// way to share them out with no column empty, the one whose tallest
/// column is least, then whose columns differ least (the first found of
/// equals). The same heights and columns always give the same placement.
pub(super) fn place(heights: &[f32], columns: usize) -> Vec<Vec<usize>> {
    let n = heights.len();
    let columns = columns.max(1).min(n.max(1));
    let tries = (columns as u64).checked_pow(n as u32).filter(|&t| t <= MOST_TRIED as u64);
    let Some(tries) = tries else {
        return shortest_first(heights, columns);
    };
    let mut best: Option<((f32, f32), Vec<usize>)> = None;
    let mut choice = vec![0usize; n];
    for code in 0..tries {
        let mut rest = code;
        // The first panel changes slowest: of equals, the first found reads
        // in order, the first panels across the top.
        for slot in choice.iter_mut().rev() {
            *slot = (rest % columns as u64) as usize;
            rest /= columns as u64;
        }
        let mut filled = vec![0f32; columns];
        let mut count = vec![0usize; columns];
        for (ix, &column) in choice.iter().enumerate() {
            filled[column] += heights[ix] + GAP;
            count[column] += 1;
        }
        if count.contains(&0) {
            continue;
        }
        let tallest = filled.iter().copied().fold(0., f32::max);
        let spread = tallest - filled.iter().copied().fold(f32::MAX, f32::min);
        // A hair's difference isn't better: keep the first found.
        let better =
            best.as_ref().is_none_or(|((t, s), _)| tallest < t - 0.5 || (tallest < t + 0.5 && spread < s - 0.5));
        if better {
            best = Some(((tallest, spread), choice.clone()));
        }
    }
    let Some((_, choice)) = best else {
        return shortest_first(heights, columns);
    };
    let mut placed = vec![Vec::new(); columns];
    for (ix, column) in choice.into_iter().enumerate() {
        placed[column].push(ix);
    }
    placed
}

/// Each panel, in order, into the column whose estimated height is least
/// (the leftmost of equals).
fn shortest_first(heights: &[f32], columns: usize) -> Vec<Vec<usize>> {
    let mut placed = vec![Vec::new(); columns];
    let mut filled = vec![0f32; columns];
    for (ix, height) in heights.iter().enumerate() {
        let shortest = (0..columns).min_by(|a, b| filled[*a].total_cmp(&filled[*b])).unwrap_or(0);
        placed[shortest].push(ix);
        filled[shortest] += height + GAP;
    }
    placed
}

/// `panels` (each with its estimated height) in `columns` flowing columns.
pub(super) fn flow(panels: Vec<(Div, f32)>, columns: usize) -> Div {
    let heights: Vec<f32> = panels.iter().map(|(_, height)| *height).collect();
    let placement = place(&heights, columns);
    let mut panels: Vec<Option<Div>> = panels.into_iter().map(|(panel, _)| Some(panel)).collect();
    div().flex().flex_row().items_stretch().gap(pt(GAP)).children(placement.into_iter().map(|column| {
        let last = column.len().saturating_sub(1);
        div().flex_1().min_w_0().flex().flex_col().gap(pt(GAP)).children(
            column.into_iter().enumerate().filter_map(|(at, ix)| {
                panels[ix].take().map(|panel| if at == last { panel.flex_grow(1.) } else { panel })
            }),
        )
    }))
}

#[cfg(test)]
mod tests {
    use super::{columns, place, shortest_first, wide_columns};

    #[test]
    fn columns_follow_the_width() {
        assert_eq!(columns(300.), 1);
        assert_eq!(columns(519.), 1);
        assert_eq!(columns(520.), 2);
        assert_eq!(columns(899.), 2);
        assert_eq!(columns(900.), 3);
        assert_eq!(columns(1299.), 3);
        assert_eq!(columns(1300.), 4);
        assert_eq!(columns(3000.), 4);
        assert_eq!(wide_columns(700.), 1);
        assert_eq!(wide_columns(820.), 2);
        assert_eq!(wide_columns(1400.), 3);
    }

    #[test]
    fn the_zoom_narrows_the_pane() {
        // A 1200-point pane at 150% has the room of 800 points at 100%.
        let (width, zoom) = (1200., 1.5);
        assert_eq!(columns(width), 3);
        assert_eq!(columns(width / zoom), 2);
        assert_eq!(wide_columns(width / zoom), 1);
    }

    /// The tallest column's height, gaps included.
    fn tallest(heights: &[f32], placed: &[Vec<usize>]) -> f32 {
        placed.iter().map(|column| column.iter().map(|&ix| heights[ix] + super::GAP).sum::<f32>()).fold(0., f32::max)
    }

    #[test]
    fn the_columns_come_out_even() {
        let heights = [100., 100., 200., 180., 120., 140.];
        assert_eq!(place(&heights, 4), [vec![0, 4], vec![1, 5], vec![2], vec![3]]);
        assert_eq!(place(&heights, 2), [vec![0, 2, 4], vec![1, 3, 5]]);
        assert_eq!(place(&heights, 1), [vec![0, 1, 2, 3, 4, 5]]);
        // Shortest-first leaves a short column under a tall one; sharing
        // them out evenly doesn't.
        let kpis = [142., 142., 258., 245., 127., 163.];
        assert_eq!(shortest_first(&kpis, 3), [vec![0, 3], vec![1, 4], vec![2, 5]]);
        assert!(tallest(&kpis, &place(&kpis, 3)) < tallest(&kpis, &shortest_first(&kpis, 3)));
        assert!(tallest(&kpis, &place(&kpis, 3)) < 415.);
        // Never more columns than panels, nor none, nor an empty one.
        assert_eq!(place(&[100., 50.], 4), [vec![0], vec![1]]);
        assert_eq!(place(&[100.], 0), [vec![0]]);
        assert!(place(&[500., 10., 10., 10.], 3).iter().all(|column| !column.is_empty()));
        // Too many to try them all: shortest first.
        let many = [50.; 20];
        assert_eq!(place(&many, 4), shortest_first(&many, 4));
    }

    #[test]
    fn placement_is_deterministic_and_keeps_the_order() {
        let heights = [130., 130., 230., 200., 120., 140., 90.];
        let first = place(&heights, 3);
        for _ in 0..10 {
            assert_eq!(place(&heights, 3), first);
        }
        // Each column lists its panels in their order.
        for column in &first {
            assert!(column.windows(2).all(|pair| pair[0] < pair[1]));
        }
        let mut all: Vec<usize> = first.concat();
        all.sort();
        assert_eq!(all, (0..heights.len()).collect::<Vec<_>>());
    }
}
