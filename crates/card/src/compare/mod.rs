//! The set's cards against its goal preset's real cards, for the Creature
//! overview ([`creatures`]) and the Mana cost overview ([`mana_costs`]).
//!
//! Both sides are [`Sample`]s: the set's cards that pass the main card
//! filter, and the preset's cards ([`crate::reference`]) that pass the
//! parts of it a preset's cards can be filtered by (colour, rarity, main
//! type, mana value; [`CardFilter::matches_sample`]). The goal's counts
//! are scaled to the goals' size ([`Comparison::scale`]: a 229-card
//! Zendikar against a 60-card goal counts each of its cards as 60/229),
//! so the two sides' counts compare; each side's shares are its own.
//!
//! Faces count as the set page's numbers do (`crate::stats`): the
//! colour group is [`ColorGroup::of`] (a split or adventure card's costs
//! together), the types and the power and toughness are the front's, the
//! mana value is [`Card::mana_value`] (a split card's halves added up) and
//! the cost's symbols are the front face's mana cost.

pub mod creatures;
pub mod mana_costs;

use crate::Card;
use crate::card::Rarity;
use crate::filter::CardFilter;
use crate::presets::Preset;
use crate::reference::{self, Stat};
use crate::stats::{CardType, ColorGroup};

/// One card, of the set or of the goal preset.
#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    /// The set card's index in what the caller passed; none for the goal's.
    pub id: Option<usize>,
    pub rarity: Rarity,
    pub group: ColorGroup,
    pub types: Vec<CardType>,
    pub mana_value: u32,
    /// The front face's mana cost.
    pub cost: String,
    /// For a creature.
    pub power: Option<Stat>,
    pub toughness: Option<Stat>,
    /// How much it counts: 1 for the set's cards; a typical set's card
    /// less ([`reference::cards`]).
    pub weight: f32,
}

impl Sample {
    /// The set's card `card`, the caller's `id`.
    pub fn of_card(id: usize, card: &Card) -> Sample {
        let types = CardType::all_of(card);
        let creature = types.contains(&CardType::Creature);
        let stat = |value: &Option<String>| {
            creature.then(|| Stat::parse(value.as_deref().unwrap_or("")).unwrap_or(Stat::Variable))
        };
        Sample {
            id: Some(id),
            rarity: card.rarity(),
            group: ColorGroup::of(card),
            mana_value: card.mana_value(),
            cost: card.mana_cost.clone().unwrap_or_default(),
            power: stat(&card.power),
            toughness: stat(&card.toughness),
            types,
            weight: 1.,
        }
    }

    pub fn of_reference(card: &reference::RefCard, weight: f32) -> Sample {
        Sample {
            id: None,
            rarity: card.rarity,
            group: card.group,
            types: card.types.clone(),
            mana_value: card.mana_value,
            cost: card.cost.clone(),
            power: card.power,
            toughness: card.toughness,
            weight,
        }
    }

    pub fn is_creature(&self) -> bool {
        self.types.contains(&CardType::Creature)
    }

    pub fn is_land(&self) -> bool {
        self.types.contains(&CardType::Land) || self.group == ColorGroup::Land
    }
}

/// The set's filtered cards beside the goal's.
#[derive(Clone, Debug)]
pub struct Comparison {
    pub ours: Vec<Sample>,
    pub goal: Vec<Sample>,
    /// What the goal's counts are multiplied by: the goals' size over the
    /// goal preset's (its weights summed).
    pub scale: f32,
    /// The goals' size, which the goal is scaled to.
    pub size: u32,
    /// `"Zendikar (ZEN)"` ([`reference::goal_name`]).
    pub goal_name: String,
    /// Whether the goal is the typical set (the default preset).
    pub typical: bool,
    /// The filter's parts the goal isn't filtered by
    /// ([`CardFilter::goal_unfiltered`]).
    pub unfiltered: Vec<String>,
}

impl Comparison {
    /// `ours`: the set's cards that pass the filter (basic lands are
    /// left out here), each with the
    /// caller's id; `preset` and `size`: the resolved goals'.
    pub fn new<'a>(
        ours: impl IntoIterator<Item = (usize, &'a Card)>,
        filter: &CardFilter,
        preset: &Preset,
        size: u32,
    ) -> Comparison {
        let pool = reference::cards(preset);
        let pool_size: f32 = pool.iter().map(|(_, w)| w).sum();
        let goal = pool
            .into_iter()
            .map(|(card, weight)| Sample::of_reference(card, weight))
            .filter(|sample| filter.matches_sample(sample))
            .collect();
        Comparison {
            // Basic lands are left out, as the goals leave them out.
            ours: ours
                .into_iter()
                .filter(|(_, card)| !crate::stats::is_basic_land(card))
                .map(|(id, card)| Sample::of_card(id, card))
                .collect(),
            goal,
            scale: if pool_size > 0. { size as f32 / pool_size } else { 0. },
            size,
            goal_name: reference::goal_name(preset),
            typical: reference::is_typical(preset),
            unfiltered: filter.goal_unfiltered(),
        }
    }

    /// "Compared with Zendikar (ZEN), scaled to 60 cards".
    pub fn heading(&self) -> String {
        format!("Compared with {}, scaled to {} cards", self.goal_name, self.size)
    }

    /// A goal card's count once scaled.
    pub fn goal_weight(&self, sample: &Sample) -> f32 {
        sample.weight * self.scale
    }

    /// The set's count and the goal's (scaled) of the cards `pick` takes.
    pub fn count(&self, pick: impl Fn(&Sample) -> bool) -> Pair {
        Pair {
            ours: self.ours.iter().filter(|s| pick(s)).map(|s| s.weight).sum(),
            goal: self.goal.iter().filter(|s| pick(s)).map(|s| self.goal_weight(s)).sum(),
        }
    }
}

/// A number for the set and the goal's, scaled.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pair {
    pub ours: f32,
    pub goal: f32,
}

impl Pair {
    /// Each side as a share of its own total.
    pub fn shares(self, total: Pair) -> Pair {
        let share = |n: f32, of: f32| if of > 0. { n / of } else { 0. };
        Pair { ours: share(self.ours, total.ours), goal: share(self.goal, total.goal) }
    }

    /// How far the set is from the goal, in the side's own unit: `Over`
    /// when more than `slack` above, `Under` when more than `slack` below.
    pub fn verdict(self, slack: f32) -> Verdict {
        if self.ours > self.goal + slack {
            Verdict::Over
        } else if self.ours < self.goal - slack {
            Verdict::Under
        } else {
            Verdict::On
        }
    }
}

/// Over, on or under the goal, as the set page colours it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Under,
    On,
    Over,
}

/// The cards a chart's bar or cell stands for, to list them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Selection {
    /// Creatures of this power bucket ([`creatures::bucket`]).
    Power(usize),
    Toughness(usize),
    /// A P/T grid cell: power and toughness buckets.
    Cell(usize, usize),
    /// Creatures of this folded P/T combination ([`creatures::combo`]).
    Combo(u32, u32),
    /// Creatures of this mana value (the last counts it and up).
    CreatureMv(usize),
    /// Nonland cards whose most pips of one colour are this many
    /// ([`mana_costs::intensity`]).
    Pips(usize),
    /// Nonland cards with X in their cost.
    X,
    /// Nonland cards of this colour group and cost shape
    /// ([`mana_costs::shape`]).
    Shape(ColorGroup, String),
}

impl Selection {
    pub fn matches(&self, s: &Sample) -> bool {
        use creatures::bucket;
        match self {
            Selection::Power(p) => s.is_creature() && bucket(s.power) == Some(*p),
            Selection::Toughness(t) => s.is_creature() && bucket(s.toughness) == Some(*t),
            Selection::Cell(p, t) => s.is_creature() && bucket(s.power) == Some(*p) && bucket(s.toughness) == Some(*t),
            Selection::Combo(p, t) => s.is_creature() && creatures::combo(s) == Some((*p, *t)),
            Selection::CreatureMv(v) => s.is_creature() && creatures::mv_column(s) == *v,
            Selection::Pips(n) => !s.is_land() && mana_costs::intensity(&s.cost) == *n,
            Selection::X => !s.is_land() && mana_costs::has_x(&s.cost),
            Selection::Shape(group, shape) => !s.is_land() && s.group == *group && mana_costs::shape(&s.cost) == *shape,
        }
    }

    /// What the list under the chart says it is: "Power 3", "2/2".
    pub fn label(&self) -> String {
        let n = |b: usize| creatures::bucket_label(b);
        match self {
            Selection::Power(p) => format!("Power {}", n(*p)),
            Selection::Toughness(t) => format!("Toughness {}", n(*t)),
            Selection::Cell(p, t) => format!("{}/{} creatures", n(*p), n(*t)),
            Selection::Combo(p, t) => format!("{} creatures", creatures::combo_label((*p, *t))),
            Selection::CreatureMv(v) => format!("Creatures at mana value {}", mana_costs::mv_label(*v)),
            Selection::Pips(k) => mana_costs::INTENSITY[*k].to_string(),
            Selection::X => "X costs".into(),
            Selection::Shape(group, shape) => format!("{} {}", group.letter(), shape),
        }
    }

    /// The set's cards it stands for: their ids.
    pub fn ours(&self, comparison: &Comparison) -> Vec<usize> {
        comparison.ours.iter().filter(|s| self.matches(s)).filter_map(|s| s.id).collect()
    }
}

#[cfg(test)]
mod tests;
