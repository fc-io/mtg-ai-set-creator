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

/// A row of cards: how many each side has of it, and of how many.
struct Share {
    label: String,
    counts: Vec<f32>,
    of: Vec<f32>,
}

impl Share {
    fn percent(&self, side: usize) -> f32 {
        if self.of[side] > 0. { self.counts[side] / self.of[side] * 100. } else { 0. }
    }

    /// How far the first side, the open set, is from the others at the most, in
    /// points of its share.
    fn apart(&self) -> f32 {
        (0..self.counts.len()).map(|side| (self.percent(side) - self.percent(0)).abs()).fold(0., f32::max)
    }
}

/// The sides whose cards' text isn't known, so that what cards do can't be
/// compared with them.
pub fn without_text(sides: &[Side]) -> Vec<&str> {
    sides.iter().filter(|side| side.roles.is_none()).map(|side| side.name.as_str()).collect()
}

/// Every share the sides can be compared by, those they differ most in first;
/// what none has any of is left out, and what cards do when a side's text isn't
/// known.
fn shares(sides: &[Side]) -> Vec<Share> {
    let mut out: Vec<Share> = Vec::new();
    let all: Vec<f32> = sides.iter().map(Side::size).collect();
    let mut share = |label: String, count: &dyn Fn(&Side) -> f32| {
        out.push(Share { label, counts: sides.iter().map(count).collect(), of: all.clone() });
    };
    let rarities = [
        ("Commons", Rarity::Common),
        ("Uncommons", Rarity::Uncommon),
        ("Rares", Rarity::Rare),
        ("Mythics", Rarity::Mythic),
    ];
    for (label, rarity) in rarities {
        share(label.into(), &|side| side.sum(|s| s.rarity == rarity));
    }
    for group in ColorGroup::ALL.into_iter().filter(|group| *group != ColorGroup::Land) {
        share(format!("{} cards", group.label()), &|side| side.sum(|s| s.group == group));
    }
    for kind in CardType::ALL {
        let label = match kind {
            CardType::Sorcery => "Sorceries".to_owned(),
            CardType::Other => "Other types".to_owned(),
            kind => format!("{}s", kind.label()),
        };
        share(label, &|side| side.sum(|s| s.types.contains(&kind)));
    }
    for value in 0..=CURVE_MAX {
        let label = format!("Mana value {value}{}", if value == CURVE_MAX { "+" } else { "" });
        share(label, &|side| side.sum(|s| !s.is_land() && creatures::mv_column(s) == value));
    }
    if without_text(sides).is_empty() {
        for (ix, role) in Role::ALL.into_iter().enumerate() {
            share(role.cards().to_owned(), &|side| side.roles.as_ref().map_or(0., |roles| roles[ix].1));
        }
    }
    let common = |s: &Sample| s.rarity == Rarity::Common;
    out.push(Share {
        label: "Creatures among commons".into(),
        counts: sides.iter().map(|side| side.sum(|s| common(s) && s.is_creature())).collect(),
        of: sides.iter().map(|side| side.sum(common)).collect(),
    });
    out.retain(|share| share.counts.iter().any(|n| *n > 0.));
    out.sort_by(|a, b| b.apart().total_cmp(&a.apart()));
    out
}

/// The sides as a Markdown table, a column each: their sizes and averages, then
/// the shares they differ most in first, `most` of them. `label` writes each
/// row's name.
pub fn table(sides: &[Side], most: usize, label: &dyn Fn(&str) -> String) -> String {
    let mut out = String::new();
    let mut row = |name: &str, cells: Vec<String>| {
        let name = if name.is_empty() || name == "---" { name.to_owned() } else { label(name) };
        let _ = writeln!(out, "| {name} | {} |", cells.join(" | "));
    };
    let of = |cell: &dyn Fn(&Side) -> String| sides.iter().map(cell).collect::<Vec<_>>();
    row("", of(&|side| side.name.clone()));
    row("---", of(&|_| "---".into()));
    row("Cards", of(&|side| format!("{:.0}", side.size())));
    row("Average mana value", of(&|side| side.mean(|s| (!s.is_land()).then_some(s.mana_value as f32))));
    row(
        "Average creature",
        of(&|side| {
            let creature = |s: &Sample, stat: Option<Stat>| s.is_creature().then(|| number(stat)).flatten();
            format!("{} / {}", side.mean(|s| creature(s, s.power)), side.mean(|s| creature(s, s.toughness)))
        }),
    );
    for share in shares(sides).into_iter().take(most) {
        let cell = |side: usize| format!("{:.0} ({:.0}%)", share.counts[side], share.percent(side));
        row(&share.label, (0..sides.len()).map(cell).collect());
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

    fn mine() -> Vec<Card> {
        vec![
            card("Shock", "{R}", "Instant", "Shock deals 2 damage to any target."),
            card("Bear", "{1}{G}", "Creature — Bear", ""),
            card("Wurm", "{6}{G}{G}", "Creature — Wurm", "Trample"),
            card("Grove", "", "Land", "{T}: Add {G}."),
            card("Forest", "", "Basic Land — Forest", ""),
            card("Elf", "", "Token Creature — Elf", ""),
        ]
    }

    fn whole(sides: &[Side]) -> String {
        table(sides, usize::MAX, &str::to_owned)
    }

    #[test]
    fn a_set_and_a_real_one_side_by_side_the_greatest_differences_first() {
        let zendikar = Side::of_preset(presets::find("zendikar").unwrap());
        let sides = [Side::of_cards("Mine", &mine()), zendikar];
        let text = whole(&sides);
        assert!(text.starts_with("|  | Mine | Zendikar (ZEN) |\n| --- | --- | --- |\n| Cards | 4 | 229 |\n"), "{text}");
        assert!(
            text.contains("| Average mana value | 3.67 | ") && text.contains("| Average creature | 2.00 / 3.00 | "),
            "{text}"
        );
        assert!(
            text.contains("| Commons | 4 (100%) | ") && text.contains("| Creatures among commons | 2 (50%) | "),
            "{text}"
        );
        assert!(text.contains("| Mana value 7+ | 1 (25%) | "), "{text}");
        let apart = |line: &str| {
            let shares: Vec<f32> =
                line.split('(').skip(1).filter_map(|part| part.split('%').next()?.parse().ok()).collect();
            (shares.len() == 2).then(|| (shares[0] - shares[1]).abs())
        };
        let apart: Vec<f32> = text.lines().skip(5).filter_map(apart).collect();
        assert!(apart.len() > 10 && apart.windows(2).all(|pair| pair[0] >= pair[1] - 1.), "{apart:?}");
        // What isn't known of a side isn't a row.
        assert_eq!(without_text(&sides), ["Zendikar (ZEN)"]);
        assert!(!text.contains("Removal") && !text.contains("known"), "{text}");
        assert_eq!(table(&sides, 3, &str::to_owned).lines().count(), 8);
    }

    #[test]
    fn what_cards_do_is_compared_when_both_texts_are_known() {
        let both =
            [Side::of_cards("Mine", &mine()), Side::of_cards("Yours", &[card("Bear", "{1}{G}", "Creature", "")])];
        assert!(without_text(&both).is_empty());
        let text = whole(&both);
        assert!(
            text.contains("| Removal | 1 (25%) | 0 (0%) |")
                && text.contains("| Evasive creatures | 1 (25%) | 0 (0%) |"),
            "{text}"
        );
        assert!(!text.contains("Counterspells"), "neither has one: {text}");
    }

    #[test]
    fn an_empty_set_has_no_shares() {
        let text = whole(&[Side::of_cards("Mine", &[])]);
        assert_eq!(text.lines().count(), 5, "{text}");
        assert!(text.contains("| Average mana value | none |"), "{text}");
    }
}
