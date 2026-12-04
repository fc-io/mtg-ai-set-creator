//! The Mana cost overview's numbers, for the set's nonland cards beside
//! the goal's ([`super::Comparison`]): the mana value curve, coloured pip
//! intensity (the most pips of one colour: `2W` single, `1WW` double),
//! generic against coloured mana, X costs, and each colour group's cost
//! shapes (`2W`, `1WW`).

use super::{Comparison, Pair};
use crate::mana::{self, ManaColor, SymbolKind};
use crate::stats::{CURVE_MAX, ColorGroup};

/// [`intensity`]'s labels.
pub const INTENSITY: [&str; 4] = ["No coloured pips", "Single pip (2W)", "Double pips (1WW)", "Triple+ pips (WWW)"];

/// The colour groups whose cost shapes are listed: WUBRG, multicolour,
/// colourless (lands have no cost).
pub const SHAPE_GROUPS: [ColorGroup; 7] = [
    ColorGroup::White,
    ColorGroup::Blue,
    ColorGroup::Black,
    ColorGroup::Red,
    ColorGroup::Green,
    ColorGroup::Multicolor,
    ColorGroup::Colorless,
];

/// `"3"`, `"7+"`.
pub fn mv_label(v: usize) -> String {
    if v == CURVE_MAX { format!("{v}+") } else { v.to_string() }
}

/// The colours a symbol's pips count for: `{W}`, `{W/P}` and `{2/W}`
/// white, a hybrid both its colours.
fn pip_colors(kind: &SymbolKind) -> Vec<ManaColor> {
    match kind {
        SymbolKind::Color(c) | SymbolKind::TwoHybrid(c) | SymbolKind::Phyrexian(c) => vec![*c],
        SymbolKind::Hybrid(a, b) | SymbolKind::PhyrexianHybrid(a, b) => vec![*a, *b],
        _ => Vec::new(),
    }
}

/// The most pips of one colour in `cost`, 3 for three or more: `{1}{W}{W}`
/// is 2, `{2}{W}{U}` 1, `{4}` 0.
pub fn intensity(cost: &str) -> usize {
    let mut counts = [0usize; 5];
    for symbol in mana::symbols(cost) {
        for color in pip_colors(&symbol.kind()) {
            counts[color as usize] += 1;
        }
    }
    counts.into_iter().max().unwrap_or(0).min(3)
}

pub fn has_x(cost: &str) -> bool {
    mana::symbols(cost).iter().any(|s| matches!(s.kind(), SymbolKind::Variable(_)))
}

/// The generic (and `{C}`) mana in `cost`, and its coloured pips (a
/// hybrid or `{2/W}` is one pip).
pub fn generic_and_colored(cost: &str) -> (u32, u32) {
    mana::symbols(cost).iter().fold((0, 0), |(generic, colored), symbol| match symbol.kind() {
        SymbolKind::Generic(n) => (generic + n, colored),
        SymbolKind::Colorless => (generic + 1, colored),
        kind if !pip_colors(&kind).is_empty() => (generic, colored + 1),
        _ => (generic, colored),
    })
}

/// A cost's shape, its symbols without braces: `{2}{W}{W}` is `2WW`, a
/// hybrid `(W/U)`; none is `—`.
pub fn shape(cost: &str) -> String {
    let shape: String = mana::symbols(cost)
        .iter()
        .map(|s| if s.0.contains('/') { format!("({})", s.0) } else { s.0.clone() })
        .collect();
    if shape.is_empty() { "—".into() } else { shape }
}

/// One cost shape of a colour group.
#[derive(Clone, Debug, PartialEq)]
pub struct ShapeRow {
    pub group: ColorGroup,
    pub shape: String,
    pub count: Pair,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ManaCostStats {
    /// Nonland cards (the goal's scaled).
    pub cards: Pair,
    /// Nonland cards by mana value 0 to [`CURVE_MAX`]+.
    pub curve: [Pair; CURVE_MAX + 1],
    /// Average mana value.
    pub average: Pair,
    /// Per [`INTENSITY`].
    pub intensity: [Pair; 4],
    /// Generic mana summed over the cards, and coloured pips.
    pub generic: Pair,
    pub colored: Pair,
    /// Cards with X in the cost.
    pub x: Pair,
    /// Every shape either side has, by group in [`SHAPE_GROUPS`] order,
    /// then the most cards (either side) first.
    pub shapes: Vec<ShapeRow>,
}

impl ManaCostStats {
    pub fn of(comparison: &Comparison) -> ManaCostStats {
        let mut stats = ManaCostStats::default();
        let mut shapes: Vec<ShapeRow> = Vec::new();
        let ours = comparison.ours.iter().map(|s| (s, s.weight, true));
        let goal = comparison.goal.iter().map(|s| (s, comparison.goal_weight(s), false));
        let mut value_sum = Pair::default();
        for (s, w, is_ours) in ours.chain(goal).filter(|(s, _, _)| !s.is_land()) {
            let add = |pair: &mut Pair, n: f32| *if is_ours { &mut pair.ours } else { &mut pair.goal } += n;
            add(&mut stats.cards, w);
            add(&mut stats.curve[(s.mana_value as usize).min(CURVE_MAX)], w);
            add(&mut value_sum, s.mana_value as f32 * w);
            add(&mut stats.intensity[intensity(&s.cost)], w);
            let (generic, colored) = generic_and_colored(&s.cost);
            add(&mut stats.generic, generic as f32 * w);
            add(&mut stats.colored, colored as f32 * w);
            if has_x(&s.cost) {
                add(&mut stats.x, w);
            }
            let shape = shape(&s.cost);
            let row = match shapes.iter().position(|r| r.group == s.group && r.shape == shape) {
                Some(ix) => &mut shapes[ix],
                None => {
                    shapes.push(ShapeRow { group: s.group, shape, count: Pair::default() });
                    shapes.last_mut().unwrap()
                }
            };
            add(&mut row.count, w);
        }
        let mean = |sum: f32, n: f32| if n > 0. { sum / n } else { 0. };
        stats.average =
            Pair { ours: mean(value_sum.ours, stats.cards.ours), goal: mean(value_sum.goal, stats.cards.goal) };
        let group_ix = |g: ColorGroup| SHAPE_GROUPS.iter().position(|x| *x == g).unwrap_or(SHAPE_GROUPS.len());
        shapes.sort_by(|a, b| {
            group_ix(a.group)
                .cmp(&group_ix(b.group))
                .then(b.count.ours.max(b.count.goal).total_cmp(&a.count.ours.max(a.count.goal)))
                .then(a.shape.cmp(&b.shape))
        });
        stats.shapes = shapes;
        stats
    }

    /// The coloured pips' share of all mana in the costs, each side's own.
    pub fn colored_share(&self) -> Pair {
        let share = |c: f32, g: f32| if c + g > 0. { c / (c + g) } else { 0. };
        Pair { ours: share(self.colored.ours, self.generic.ours), goal: share(self.colored.goal, self.generic.goal) }
    }

    /// A group's shapes, most cards first.
    pub fn shapes_of(&self, group: ColorGroup) -> impl Iterator<Item = &ShapeRow> {
        self.shapes.iter().filter(move |r| r.group == group)
    }
}
