//! The set's cards against its goal preset's real cards, for the Creature
//! overview ([`creatures`]) and the Mana cost overview ([`mana_costs`], its
//! type summary [`types`]).
//!
//! Both sides are [`Sample`]s: the set's cards that pass the main card
//! filter, and the preset's cards ([`crate::reference`]) that pass the
//! parts of it a preset's cards can be filtered by (colour, rarity, main
//! type, mana value; [`CardFilter::matches_sample`]). The goal's counts
//! are its real ones, not scaled to the goals' size: the aim is a set
//! that looks like the goal set, and real counts are easier to reason
//! about (a typical set's are the real sets' average). Each side's
//! shares are its own.
//!
//! What a card counts as depends on the filter's type words
//! ([`Sample::entries_of_card`]). With none (Type: All), one entry per
//! card, as the set page's numbers count (`crate::stats`): the colour
//! group is [`ColorGroup::of`] (a split or adventure card's costs
//! together), the types and the power and toughness are the front's, the
//! mana value is [`Card::mana_value`] as the rules count it (a split
//! card's halves added up, an adventure card's the creature's) and the
//! cost's symbols are the front face's mana cost. With type words, one
//! entry per face that has one of them, each with its own cost, mana
//! value, colour group, types and power and toughness: under Instant an
//! adventure card is its adventure (Stomp's {1}{R}), under Creature its
//! creature, and each half of a split card or face of a modal
//! double-faced card counts for its own type. The faces counted are
//! those cast or played from the hand ([`counted_faces`]); a transform
//! or flip card's back, which has no cost, is left out. A card whose
//! filter match comes from no counted face's type line (a layout word
//! such as "split", a type only a transform card's back has) counts as the
//! whole card. The goal's cards count the same way, from their face rows
//! ([`crate::reference`]).

pub mod creatures;
pub mod mana_costs;
pub mod types;

use crate::Card;
use crate::card::Rarity;
use crate::faces::CardLayout;
use crate::filter::{self, CardFilter};
use crate::mana;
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
    /// The front face's mana cost (a face's own, for a face's entry).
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

    /// What the set's card counts as with the filter's type words
    /// `words` (module docs): the whole card with none, else each counted
    /// face that has one of them, or the whole card when none does.
    pub fn entries_of_card(id: usize, card: &Card, words: &[String]) -> Vec<Sample> {
        if words.is_empty() || card.faces.is_empty() {
            return vec![Sample::of_card(id, card)];
        }
        let faces: Vec<Sample> = counted_faces(card)
            .into_iter()
            .filter_map(|ix| card.face(ix))
            .filter(|face| words.iter().any(|word| filter::face_has_type(face, word)))
            .map(|face| Sample::of_card(id, &face))
            .collect();
        if faces.is_empty() { vec![Sample::of_card(id, card)] } else { faces }
    }

    /// The same for a goal preset's card: its face rows are its counted
    /// faces after the front. A word that isn't a main type can't pick a
    /// face of the goal's, so it counts the whole card.
    pub fn entries_of_reference(card: &reference::RefCard, weight: f32, words: &[String]) -> Vec<Sample> {
        let whole = Sample::of_reference(card, weight);
        if words.is_empty() || card.faces.is_empty() {
            return vec![whole];
        }
        let front = reference::RefCard { mana_value: mana::mana_value(&card.cost), faces: Vec::new(), ..card.clone() };
        let faces: Vec<Sample> = std::iter::once(&front)
            .chain(&card.faces)
            .map(|face| Sample::of_reference(face, weight))
            .filter(|face| words.iter().any(|word| face.has_main_type(word)))
            .collect();
        if faces.is_empty() { vec![whole] } else { faces }
    }

    /// Whether `word` is a main type (or [`filter::OTHER_TYPE`]) the
    /// entry has; another word, never.
    fn has_main_type(&self, word: &str) -> bool {
        if word == filter::OTHER_TYPE {
            return self.types == [CardType::Other];
        }
        CardType::from_key(word).is_some_and(|kind| kind != CardType::Other && self.types.contains(&kind))
    }

    pub fn is_creature(&self) -> bool {
        self.types.contains(&CardType::Creature)
    }

    pub fn is_land(&self) -> bool {
        self.types.contains(&CardType::Land) || self.group == ColorGroup::Land
    }
}

/// The faces of `card` the overviews count with a type filter: the
/// front, and the others of a split, adventure or modal double-faced
/// card (each is cast or played from the hand), but a back with no cost
/// unless it is a land. A transform, flip or meld card's back isn't.
pub fn counted_faces(card: &Card) -> Vec<usize> {
    let backs = matches!(card.card_layout(), CardLayout::Split | CardLayout::Adventure | CardLayout::ModalDfc);
    let counted = |face: &crate::faces::Face| {
        let costed = face.mana_cost.as_deref().is_some_and(|cost| !mana::symbols(cost).is_empty());
        costed || face.type_line.as_deref().unwrap_or("").to_ascii_lowercase().contains("land")
    };
    let others = card.faces.iter().enumerate().filter(|(_, face)| backs && counted(face)).map(|(ix, _)| ix + 1);
    std::iter::once(0).chain(others).collect()
}

/// The set's filtered cards beside the goal's.
#[derive(Clone, Debug)]
pub struct Comparison {
    pub ours: Vec<Sample>,
    pub goal: Vec<Sample>,
    /// The goal set's size: its cards' weights summed (basic lands are
    /// left out, as the presets count them).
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
    /// caller's id; `preset`: the resolved goals'.
    pub fn new<'a>(
        ours: impl IntoIterator<Item = (usize, &'a Card)>,
        filter: &CardFilter,
        preset: &Preset,
    ) -> Comparison {
        let pool = reference::cards(preset);
        let pool_size: f32 = pool.iter().map(|(_, w)| w).sum();
        let words = &filter.types;
        // A goal card passes the type filter when any face has the type,
        // as a set card does; then it counts by face, as the set's do.
        let goal = pool
            .into_iter()
            .filter(|(card, weight)| {
                filter.matches_sample(&Sample { types: card.all_types(), ..Sample::of_reference(card, *weight) })
            })
            .flat_map(|(card, weight)| Sample::entries_of_reference(card, weight, words))
            .collect();
        Comparison {
            // Basic lands are left out, as the goals leave them out.
            ours: ours
                .into_iter()
                .filter(|(_, card)| !crate::stats::is_basic_land(card))
                .flat_map(|(id, card)| Sample::entries_of_card(id, card, words))
                .collect(),
            goal,
            size: pool_size.round() as u32,
            goal_name: reference::goal_name(preset),
            typical: reference::is_typical(preset),
            unfiltered: filter.goal_unfiltered(),
        }
    }

    /// "Compared with Zendikar (ZEN), 229 cards".
    pub fn heading(&self) -> String {
        format!("Compared with {}, {} cards", self.goal_name, self.size)
    }

    /// The set's count and the goal's of the cards `pick` takes.
    pub fn count(&self, pick: impl Fn(&Sample) -> bool) -> Pair {
        Pair {
            ours: self.ours.iter().filter(|s| pick(s)).map(|s| s.weight).sum(),
            goal: self.goal.iter().filter(|s| pick(s)).map(|s| s.weight).sum(),
        }
    }
}

/// A number for the set and the goal's.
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

    /// The set's cards it stands for: their ids, each once (both halves
    /// of a split card can match).
    pub fn ours(&self, comparison: &Comparison) -> Vec<usize> {
        let mut ids: Vec<usize> = Vec::new();
        for id in comparison.ours.iter().filter(|s| self.matches(s)).filter_map(|s| s.id) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        ids
    }
}

#[cfg(test)]
mod tests;
