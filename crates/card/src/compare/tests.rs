use super::creatures::{CreatureStats, VARIABLE, bucket};
use super::mana_costs::{ManaCostStats, generic_and_colored, has_x, intensity, shape};
use super::*;
use crate::presets;

fn card(cost: &str, types: &str, pt: Option<(&str, &str)>, rarity: &str) -> Card {
    let mut text = format!("name = \"X\"\ntype_line = \"{types}\"\nrarity = \"{rarity}\"\n");
    if !cost.is_empty() {
        text.push_str(&format!("mana_cost = \"{cost}\"\n"));
    }
    if let Some((p, t)) = pt {
        text.push_str(&format!("power = \"{p}\"\ntoughness = \"{t}\"\n"));
    }
    Card::from_toml(&text).unwrap()
}

fn set() -> Vec<Card> {
    vec![
        card("{1}{W}", "Creature — Soldier", Some(("2", "2")), "common"),
        card("{3}{W}{W}", "Creature — Angel", Some(("4", "4")), "rare"),
        card("{X}{G}", "Creature — Hydra", Some(("*", "*")), "rare"),
        card("{2}{R}", "Artifact Creature — Golem", Some(("3", "1")), "common"),
        card("{R}", "Instant", None, "common"),
        card("", "Land", None, "common"),
        card("", "Basic Land — Forest", None, "common"),
    ]
}

fn compare(cards: &[Card], filter: &CardFilter, preset: &str, size: u32) -> Comparison {
    let preset = presets::find(preset).unwrap();
    let ours = cards.iter().enumerate().filter(|(_, c)| filter.matches(c, Default::default()));
    Comparison::new(ours, filter, preset, size)
}

#[test]
fn the_goal_is_scaled_to_the_goals_size() {
    let zen = presets::find("zendikar").unwrap();
    let cmp = compare(&set(), &CardFilter::default(), "zendikar", 60);
    assert!((cmp.scale - 60. / zen.size as f32).abs() < 1e-6);
    assert_eq!(cmp.heading(), "Compared with Zendikar (ZEN), scaled to 60 cards");
    let all = cmp.count(|_| true);
    // The basic Forest isn't counted.
    assert_eq!(all.ours, 6.);
    assert!((all.goal - 60.).abs() < 0.01, "{}", all.goal);
    // Zendikar's 112 creatures, scaled to 60 cards.
    let creatures = cmp.count(Sample::is_creature);
    assert!((creatures.goal - 112. * 60. / 229.).abs() < 0.01);
    assert_eq!(creatures.ours, 4.);
    let shares = creatures.shares(all);
    assert!((shares.ours - 4. / 6.).abs() < 1e-6 && (shares.goal - 112. / 229.).abs() < 1e-4);
}

#[test]
fn the_filter_applies_to_both_sides() {
    let filter = CardFilter { colors: "W".into(), rarities: vec!["common".into()], ..Default::default() };
    let cmp = compare(&set(), &filter, "zendikar", 229);
    assert_eq!(cmp.ours.len(), 1);
    let zen = crate::reference::own_cards("zendikar");
    let white_commons = zen
        .iter()
        .filter(|c| {
            c.rarity == crate::Rarity::Common && crate::mana::colors(&c.cost).contains(&crate::mana::ManaColor::White)
        })
        .count();
    assert_eq!(cmp.goal.len(), white_commons);
    assert!(cmp.unfiltered.is_empty());
    // Types and mana value filter the goal too; the search doesn't.
    let filter =
        CardFilter { types: vec!["creature".into()], mana_min: Some(7), text: "angel".into(), ..Default::default() };
    let cmp = compare(&set(), &filter, "zendikar", 229);
    assert!(cmp.goal.iter().all(|s| s.is_creature() && crate::mana::mana_value(&s.cost) >= 7));
    assert_eq!(cmp.unfiltered, ["Search"]);
    let filter = CardFilter { types: vec!["token".into()], ..Default::default() };
    assert_eq!(filter.goal_unfiltered(), ["Card type: token"]);
}

#[test]
fn the_default_compares_with_a_typical_set() {
    let cmp = compare(&set(), &CardFilter::default(), "default", 261);
    assert!(cmp.typical);
    assert!((cmp.count(|_| true).goal - 261.).abs() < 0.01);
    assert!(cmp.heading().starts_with("Compared with a typical set"));
}

#[test]
fn creature_stats() {
    let cmp = compare(&set(), &CardFilter::default(), "zendikar", 60);
    let stats = CreatureStats::of(&cmp);
    assert_eq!(stats.creatures.ours, 4.);
    assert_eq!(stats.power[2].ours, 1.);
    assert_eq!(stats.power[VARIABLE].ours, 1.);
    assert_eq!(stats.grid[4][4].ours, 1.);
    assert_eq!(stats.grid[3][1].ours, 1.);
    // The hydra's stats vary: out of the averages.
    assert_eq!(stats.average.power.ours, Some(3.));
    assert_eq!(stats.average.sum.ours, Some((4. + 8. + 4.) / 3.));
    assert_eq!(stats.by_mv[5].power.ours, Some(4.));
    // {X}{G} is mana value 1: the hydra is counted there, without numbers.
    assert_eq!(stats.by_mv[1].count.ours, 1.);
    assert_eq!(stats.by_mv[1].power.ours, None);
    assert_eq!(stats.by_mv[2].power.ours, Some(2.));
}

#[test]
fn creature_goal_numbers_add_up() {
    let cmp = compare(&[], &CardFilter::default(), "zendikar", 229);
    let stats = CreatureStats::of(&cmp);
    assert!((stats.creatures.goal - 112.).abs() < 0.01);
    let by_power: f32 = stats.power.iter().map(|p| p.goal).sum();
    assert!((by_power - 112.).abs() < 0.01);
    let grid: f32 = stats.grid.iter().flatten().map(|p| p.goal).sum();
    assert!((grid - (112. - stats.power[VARIABLE].goal.max(stats.toughness[VARIABLE].goal))).abs() < 1.01);
    let avg = stats.average.power.goal.unwrap();
    assert!((1.0..4.0).contains(&avg), "{avg}");
    assert_eq!(stats.average.power.ours, None);
    // Bigger creatures cost more.
    assert!(stats.by_mv[5].sum.goal.unwrap() > stats.by_mv[2].sum.goal.unwrap());
}

#[test]
fn mana_cost_stats() {
    let cmp = compare(&set(), &CardFilter::default(), "zendikar", 229);
    let stats = ManaCostStats::of(&cmp);
    // Five nonland cards; the land isn't counted.
    assert_eq!(stats.cards.ours, 5.);
    assert_eq!((stats.curve[1].ours, stats.curve[2].ours), (2., 1.));
    assert_eq!(stats.intensity[1].ours, 4.);
    assert_eq!(stats.intensity[2].ours, 1.);
    assert_eq!(stats.x.ours, 1.);
    assert_eq!((stats.generic.ours, stats.colored.ours), (6., 6.));
    assert!((stats.colored_share().ours - 0.5).abs() < 1e-6);
    assert!((stats.cards.goal - 209.).abs() < 0.01, "{}", stats.cards.goal);
    let curve: f32 = stats.curve.iter().map(|p| p.goal).sum();
    assert!((curve - 209.).abs() < 0.01);
    let red: Vec<_> = stats.shapes_of(ColorGroup::Red).collect();
    assert!(red.iter().any(|r| r.shape == "2R" && r.count.ours == 1.));
    // Groups in order: white first.
    assert_eq!(stats.shapes[0].group, ColorGroup::White);
}

#[test]
fn cost_helpers() {
    assert_eq!(intensity("{1}{W}{W}"), 2);
    assert_eq!(intensity("{2}{W}{U}"), 1);
    assert_eq!(intensity("{B}{B}{B}{B}"), 3);
    assert_eq!(intensity("{4}"), 0);
    assert_eq!(intensity("{W/U}{W/U}"), 2);
    assert!(has_x("{X}{R}") && !has_x("{3}"));
    assert_eq!(generic_and_colored("{3}{C}{G}{2/W}"), (4, 2));
    assert_eq!(shape("{2}{W}{W}"), "2WW");
    assert_eq!(shape("{1}{W/U}"), "1(W/U)");
    assert_eq!(shape(""), "—");
    assert_eq!(bucket(Some(crate::reference::Stat::Fixed(9))), Some(7));
}

#[test]
fn a_selection_lists_its_cards() {
    let cmp = compare(&set(), &CardFilter::default(), "zendikar", 60);
    assert_eq!(Selection::Cell(2, 2).ours(&cmp), [0]);
    assert_eq!(Selection::Power(VARIABLE).ours(&cmp), [2]);
    assert_eq!(Selection::CreatureMv(1).ours(&cmp), [2]);
    assert_eq!(Selection::Pips(2).ours(&cmp), [1]);
    assert_eq!(Selection::X.ours(&cmp), [2]);
    assert_eq!(Selection::Shape(ColorGroup::Red, "R".into()).ours(&cmp), [4]);
    assert_eq!(Selection::Cell(2, 2).label(), "2/2 creatures");
}
