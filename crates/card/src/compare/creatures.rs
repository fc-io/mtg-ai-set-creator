//! The Creature overview's numbers: power, toughness and the P/T grid,
//! average stats, and stats by mana value (the "vanilla test"), for the
//! set's creatures beside the goal's ([`super::Comparison`]).

use super::{Comparison, Pair, Sample};
use crate::reference::Stat;
use crate::stats::CURVE_MAX;

/// Power and toughness buckets: 0 to 6, 7+, and `*` (any variable stat).
pub const BUCKETS: usize = 9;
/// The `*` bucket.
pub const VARIABLE: usize = 8;
/// The P/T grid's buckets: the numbers only, 0 to 7+.
pub const GRID: usize = 8;

/// A stat's bucket: its number (7 and up in one), or [`VARIABLE`].
pub fn bucket(stat: Option<Stat>) -> Option<usize> {
    Some(match stat? {
        Stat::Fixed(n) => (n as usize).min(GRID - 1),
        Stat::Variable => VARIABLE,
    })
}

/// `"3"`, `"7+"`, `"*"`.
pub fn bucket_label(bucket: usize) -> String {
    match bucket {
        VARIABLE => "*".into(),
        b if b == GRID - 1 => format!("{b}+"),
        b => b.to_string(),
    }
}

/// A creature's mana value column: 0 to [`CURVE_MAX`]+.
pub fn mv_column(sample: &Sample) -> usize {
    (sample.mana_value as usize).min(CURVE_MAX)
}

/// An average for the set and the goal's; none for a side without a
/// creature with numbers to average.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Average {
    pub ours: Option<f32>,
    pub goal: Option<f32>,
}

/// One mana value's creatures.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MvRow {
    pub count: Pair,
    pub power: Average,
    pub toughness: Average,
    /// Power plus toughness.
    pub sum: Average,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CreatureStats {
    /// How many creatures (the goal's scaled).
    pub creatures: Pair,
    /// Per [`bucket`].
    pub power: [Pair; BUCKETS],
    pub toughness: [Pair; BUCKETS],
    /// `grid[power][toughness]`, numeric stats only.
    pub grid: [[Pair; GRID]; GRID],
    pub average: MvRow,
    /// Per mana value 0 to [`CURVE_MAX`]+.
    pub by_mv: [MvRow; CURVE_MAX + 1],
}

impl CreatureStats {
    pub fn of(comparison: &Comparison) -> CreatureStats {
        let mut stats = CreatureStats::default();
        let ours: Vec<(&Sample, f32)> = comparison.ours.iter().map(|s| (s, s.weight)).collect();
        let goal: Vec<(&Sample, f32)> = comparison.goal.iter().map(|s| (s, comparison.goal_weight(s))).collect();
        for (side, samples) in [(Side::Ours, &ours), (Side::Goal, &goal)] {
            for &(s, w) in samples.iter().filter(|(s, _)| s.is_creature()) {
                *side.of(&mut stats.creatures) += w;
                if let Some(p) = bucket(s.power) {
                    *side.of(&mut stats.power[p]) += w;
                }
                if let Some(t) = bucket(s.toughness) {
                    *side.of(&mut stats.toughness[t]) += w;
                }
                if let (Some(Stat::Fixed(_)), Some(Stat::Fixed(_))) = (s.power, s.toughness) {
                    let (p, t) = (bucket(s.power).unwrap(), bucket(s.toughness).unwrap());
                    *side.of(&mut stats.grid[p][t]) += w;
                }
                *side.of(&mut stats.by_mv[mv_column(s)].count) += w;
            }
            let creatures: Vec<(&Sample, f32)> = samples.iter().copied().filter(|(s, _)| s.is_creature()).collect();
            side.average(&mut stats.average, &creatures);
            for (v, row) in stats.by_mv.iter_mut().enumerate() {
                let at: Vec<(&Sample, f32)> = creatures.iter().copied().filter(|(s, _)| mv_column(s) == v).collect();
                side.average(row, &at);
            }
        }
        stats
    }

    /// The tallest count of a power or toughness bar, either side.
    pub fn tallest(bars: &[Pair]) -> f32 {
        bars.iter().map(|p| p.ours.max(p.goal)).fold(0., f32::max)
    }
}

#[derive(Clone, Copy)]
enum Side {
    Ours,
    Goal,
}

impl Side {
    fn of(self, pair: &mut Pair) -> &mut f32 {
        match self {
            Side::Ours => &mut pair.ours,
            Side::Goal => &mut pair.goal,
        }
    }

    fn avg(self, average: &mut Average) -> &mut Option<f32> {
        match self {
            Side::Ours => &mut average.ours,
            Side::Goal => &mut average.goal,
        }
    }

    /// Fills this side's averages of `row` from `creatures`; a stat that
    /// varies is left out of its average (and out of the sum's).
    fn average(self, row: &mut MvRow, creatures: &[(&Sample, f32)]) {
        let mean = |pick: &dyn Fn(&Sample) -> Option<u32>| {
            let (sum, weight) = creatures
                .iter()
                .filter_map(|(s, w)| pick(s).map(|n| (n as f32 * w, *w)))
                .fold((0., 0.), |(a, b), (n, w)| (a + n, b + w));
            (weight > 0.).then(|| sum / weight)
        };
        let power = |s: &Sample| s.power.and_then(Stat::fixed);
        let toughness = |s: &Sample| s.toughness.and_then(Stat::fixed);
        *self.avg(&mut row.power) = mean(&power);
        *self.avg(&mut row.toughness) = mean(&toughness);
        *self.avg(&mut row.sum) = mean(&|s: &Sample| Some(power(s)? + toughness(s)?));
    }
}
