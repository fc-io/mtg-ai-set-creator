//! Whole sets side by side ([`Side`], [`table`]): size, colors, types, curve,
//! creatures and roles of the set and of real Magic sets, each as a count
//! and a share of its own cards, for the agent's `compare_sets`
//! (`docs/agent.md`, "Comparing with real sets"). Counted as the overviews count
//! ([`super`]): basic lands and tokens are left out.

use std::fmt::Write as _;

use super::{Sample, creatures};
use crate::Card;
use crate::card::Rarity;
use crate::presets::Preset;
use crate::reference::{self, Stat};
use crate::roles::{self, Role};
use crate::stats::{self, CURVE_MAX, CardType, ColorGroup};

/// A set to compare.
pub struct Side {
    pub name: String,
    samples: Vec<Sample>,
    /// Cards per role; `None` when only the cards' numbers are known, not
    /// their text.
    roles: Option<Vec<(Role, f32)>>,
}

impl Side {
    pub fn of_cards<'a>(name: &str, cards: impl IntoIterator<Item = &'a Card>) -> Side {
        let cards: Vec<&Card> = cards
            .into_iter()
            .filter(|card| !stats::is_basic_land(card) && !crate::game::setup::is_token(card))
            .collect();
        let of: Vec<Vec<Role>> = cards.iter().map(|card| roles::of(card)).collect();
        let count = |role: Role| of.iter().filter(|own| own.contains(&role)).count() as f32;
        Side {
            name: name.to_owned(),
            samples: cards.iter().enumerate().map(|(id, card)| Sample::of_card(id, card)).collect(),
            roles: Some(Role::ALL.into_iter().map(|role| (role, count(role))).collect()),
        }
    }

    /// One of the real sets the app has the numbers of.
    pub fn of_preset(preset: &Preset) -> Side {
        let cards = reference::cards(preset);
        Side {
            name: reference::goal_name(preset),
            samples: cards.into_iter().map(|(card, weight)| Sample::of_reference(card, weight)).collect(),
            roles: None,
        }
    }

    fn sum(&self, pick: impl Fn(&Sample) -> bool) -> f32 {
        self.samples
            .iter()
            .filter(|sample| pick(sample))
            .map(|sample| sample.weight)
            .fold(0., |sum, weight| sum + weight)
    }

    fn size(&self) -> f32 {
        self.sum(|_| true)
    }

    /// "31 (24%)".
    fn part(&self, n: f32) -> String {
        let share = if self.size() > 0. { n / self.size() * 100. } else { 0. };
        format!("{n:.0} ({share:.0}%)")
    }

    /// The mean of what `value` gives of the samples, those it gives nothing
    /// of left out.
    fn mean(&self, value: impl Fn(&Sample) -> Option<f32>) -> String {
        let (mut sum, mut weight) = (0., 0.);
        for sample in &self.samples {
            if let Some(value) = value(sample) {
                sum += value * sample.weight;
                weight += sample.weight;
            }
        }
        if weight > 0. { format!("{:.2}", sum / weight) } else { "none".into() }
    }
}

fn number(stat: Option<Stat>) -> Option<f32> {
    stat.and_then(Stat::fixed).map(|n| n as f32)
}

/// The sides as a Markdown table, a column each.
pub fn table(sides: &[Side]) -> String {
    let mut out = String::new();
    let mut row = |label: &str, cell: &dyn Fn(&Side) -> String| {
        let cells: Vec<String> = sides.iter().map(cell).collect();
        let _ = writeln!(out, "| {label} | {} |", cells.join(" | "));
    };
    row("", &|side| side.name.clone());
    row("---", &|_| "---".into());
    row("Cards", &|side| format!("{:.0}", side.size()));
    let rarities = [
        ("Common", Rarity::Common),
        ("Uncommon", Rarity::Uncommon),
        ("Rare", Rarity::Rare),
        ("Mythic", Rarity::Mythic),
    ];
    for (label, rarity) in rarities {
        row(label, &|side| side.part(side.sum(|s| s.rarity == rarity)));
    }
    for group in ColorGroup::ALL {
        row(group.label(), &|side| side.part(side.sum(|s| s.group == group)));
    }
    for kind in CardType::ALL {
        row(kind.label(), &|side| side.part(side.sum(|s| s.types.contains(&kind))));
    }
    row("Creatures among commons", &|side| {
        let commons = side.sum(|s| s.rarity == Rarity::Common);
        let creatures = side.sum(|s| s.rarity == Rarity::Common && s.is_creature());
        if commons > 0. { format!("{creatures:.0} ({:.0}%)", creatures / commons * 100.) } else { "none".into() }
    });
    row("Mean mana value of spells", &|side| side.mean(|s| (!s.is_land()).then_some(s.mana_value as f32)));
    for value in 0..=CURVE_MAX {
        let label = format!("Spells of mana value {value}{}", if value == CURVE_MAX { "+" } else { "" });
        row(&label, &|side| side.part(side.sum(|s| !s.is_land() && creatures::mv_column(s) == value)));
    }
    row("Mean power / toughness", &|side| {
        let creature = |s: &Sample, stat: Option<Stat>| s.is_creature().then(|| number(stat)).flatten();
        format!("{} / {}", side.mean(|s| creature(s, s.power)), side.mean(|s| creature(s, s.toughness)))
    });
    if sides.iter().any(|side| side.roles.is_some()) {
        for (ix, role) in Role::ALL.into_iter().enumerate() {
            let label = format!("Cards with {}", role.label());
            row(&label, &|side| side.roles.as_ref().map_or("not known".into(), |roles| side.part(roles[ix].1)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets;

    fn card(name: &str, cost: &str, types: &str, rules: &str) -> Card {
        let mut card = Card { name: name.into(), type_line: Some(types.into()), ..Default::default() };
        (card.mana_cost, card.rules_text) = (Some(cost.into()), Some(rules.into()));
        card.rarity = Some("common".into());
        if types.contains("Creature") {
            (card.power, card.toughness) = (Some("2".into()), Some("3".into()));
        }
        card
    }

    #[test]
    fn a_set_and_a_real_one_side_by_side() {
        let cards = [
            card("Shock", "{R}", "Instant", "Shock deals 2 damage to any target."),
            card("Bear", "{1}{G}", "Creature — Bear", ""),
            card("Wurm", "{6}{G}{G}", "Creature — Wurm", "Trample"),
            card("Grove", "", "Land", "{T}: Add {G}."),
            card("Forest", "", "Basic Land — Forest", ""),
            card("Elf", "", "Token Creature — Elf", ""),
        ];
        let zendikar = Side::of_preset(presets::find("zendikar").unwrap());
        let text = table(&[Side::of_cards("Mine", &cards), zendikar]);
        assert!(text.starts_with("|  | Mine | Zendikar (ZEN) |\n| --- | --- | --- |\n| Cards | 4 | 229 |\n"), "{text}");
        assert!(text.contains("| Common | 4 (100%) | "), "{text}");
        assert!(text.contains("| Creatures among commons | 2 (50%) | "), "{text}");
        assert!(text.contains("| Mean mana value of spells | 3.67 | "), "{text}");
        assert!(text.contains("| Spells of mana value 7+ | 1 (25%) | "), "{text}");
        assert!(text.contains("| Mean power / toughness | 2.00 / 3.00 | "), "{text}");
        assert!(text.contains("| Cards with removal | 1 (25%) | not known |"), "{text}");
    }

    #[test]
    fn an_empty_set_has_no_shares() {
        let text = table(&[Side::of_cards("Mine", &[])]);
        assert!(
            text.contains("| Common | 0 (0%) |") && text.contains("| Mean mana value of spells | none |"),
            "{text}"
        );
    }
}
