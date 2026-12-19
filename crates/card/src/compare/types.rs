//! The Mana cost overview's summary of the type the filter picks
//! ("INSTANTS: Instants 12, goal 14"), or of the nonland cards when it
//! picks none: how many, their share of the cards shown with no type
//! filter, their average mana value and coloured pips per card, each for
//! the set beside the goal.

use super::mana_costs::ManaCostStats;
use super::{Comparison, Pair};
use crate::filter::OTHER_TYPE;
use crate::stats::CardType;

#[derive(Clone, Debug, PartialEq)]
pub struct TypeSummary {
    /// The panel's title: `"INSTANTS"`, `"NONLAND CARDS"`.
    pub heading: String,
    /// The count's label: `"Instants"`, `"Nonland cards"`.
    pub label: String,
    /// Whether a type is picked (a card of several types counts for each,
    /// as the filter matches it).
    pub typed: bool,
    /// The cards of the type (with no type, the nonland cards).
    pub count: Pair,
    /// Their share of the cards the filter shows with its type left out:
    /// each side's own.
    pub share: Pair,
    /// Over the nonland ones, which have a mana cost.
    pub average_mana_value: Pair,
    pub pips_per_card: Pair,
    /// How many of them have a mana cost (aren't lands).
    pub costed: Pair,
    /// Whether the goal's cards can be filtered by the type (a word that
    /// isn't a main type, such as "battle", only filters the set's).
    pub goal_known: bool,
}

impl TypeSummary {
    /// `shown`: the cards the filter shows; `untyped`: those it shows
    /// with its types left out; `types`: the filter's type words.
    pub fn of(shown: &Comparison, untyped: &Comparison, types: &[String]) -> TypeSummary {
        let costs = ManaCostStats::of(shown);
        let all = untyped.count(|_| true);
        let typed = !types.is_empty();
        let count = if typed { shown.count(|_| true) } else { costs.cards };
        let per_card = |n: f32, cards: f32| if cards > 0. { n / cards } else { 0. };
        let (heading, label) = if typed {
            let plurals: Vec<String> = types.iter().map(|word| plural(word)).collect();
            let label = plurals.join(" or ");
            (label.to_uppercase(), label)
        } else {
            ("NONLAND CARDS".into(), "Nonland cards".into())
        };
        TypeSummary {
            heading,
            label,
            typed,
            count,
            share: count.shares(all),
            average_mana_value: costs.average,
            pips_per_card: Pair {
                ours: per_card(costs.colored.ours, costs.cards.ours),
                goal: per_card(costs.colored.goal, costs.cards.goal),
            },
            costed: costs.cards,
            goal_known: types.iter().all(|word| word == OTHER_TYPE || CardType::from_key(word).is_some()),
        }
    }

    /// Whether only lands are picked: none of the cards has a mana cost.
    pub fn lands_only(&self) -> bool {
        self.typed && self.costed.ours == 0. && self.costed.goal == 0.
    }
}

/// `"instant"` is `"Instants"`, `"sorcery"` `"Sorceries"`, an unknown
/// word `"Token cards"`.
pub fn plural(word: &str) -> String {
    match CardType::from_key(word) {
        Some(CardType::Sorcery) => "Sorceries".into(),
        Some(CardType::Other) => "Other cards".into(),
        Some(kind) => format!("{}s", kind.label()),
        None if word == crate::filter::ALL_CUSTOM_TYPES => "All custom types".into(),
        None if word == "battle" => "Battles".into(),
        None => {
            let word = word.replace('_', " ");
            let mut chars = word.chars();
            let first = chars.next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default();
            format!("{first}{} cards", chars.as_str())
        }
    }
}
