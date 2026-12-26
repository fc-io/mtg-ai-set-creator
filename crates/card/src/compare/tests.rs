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

/// Including and Each face, set out loud: what the tests about those two
/// choices judge by, whatever the defaults are.
fn by_face() -> CardFilter {
    CardFilter {
        color_mode: crate::filter::ColorMode::Including,
        costs: crate::filter::CostMode::EachFace,
        ..Default::default()
    }
}

fn compare(cards: &[Card], filter: &CardFilter, preset: &str) -> Comparison {
    let preset = presets::find(preset).unwrap();
    let ours = cards.iter().enumerate().filter(|(_, c)| filter.matches(c, Default::default()));
    Comparison::new(ours, filter, preset)
}

#[test]
fn the_goal_counts_are_real() {
    let cmp = compare(&set(), &CardFilter::default(), "zendikar");
    assert_eq!(cmp.size, 229);
    assert_eq!(cmp.heading(), "Compared with Zendikar (ZEN), 229 cards");
    let all = cmp.count(|_| true);
    // The basic Forest isn't counted.
    assert_eq!(all.ours, 6.);
    assert!((all.goal - 229.).abs() < 0.01, "{}", all.goal);
    // Zendikar's 112 creatures, not scaled.
    let creatures = cmp.count(Sample::is_creature);
    assert!((creatures.goal - 112.).abs() < 0.01);
    assert_eq!(creatures.ours, 4.);
    let shares = creatures.shares(all);
    assert!((shares.ours - 4. / 6.).abs() < 1e-6 && (shares.goal - 112. / 229.).abs() < 1e-4);
}

/// How many of Invasion's cards (a set with gold cards) have colors
/// that pass `colors` (a split card's halves together).
fn goal_with(colors: impl Fn(&[crate::mana::ManaColor]) -> bool) -> usize {
    crate::reference::own_cards("invasion").iter().filter(|c| colors(&c.colors())).count()
}

#[test]
fn the_goal_follows_the_colour_mode() {
    use crate::filter::ColorMode;
    use crate::mana::ManaColor::{Blue, White};
    let goal = |filter: &CardFilter| compare(&[], filter, "invasion").goal.len();
    // Including W: any card with white; Exactly W: mono-white.
    let mut filter = CardFilter { colors: "W".into(), ..by_face() };
    let including = goal(&filter);
    assert_eq!(including, goal_with(|c| c.contains(&White)));
    filter.color_mode = ColorMode::Exactly;
    let mono = goal(&filter);
    assert_eq!(mono, goal_with(|c| c == [White]));
    assert!(0 < mono && mono < including, "{mono} of {including}");
    // Including W+U: white or blue; Exactly W+U: white-blue only.
    let mut filter = CardFilter { colors: "WU".into(), ..by_face() };
    assert_eq!(goal(&filter), goal_with(|c| c.contains(&White) || c.contains(&Blue)));
    filter.color_mode = ColorMode::Exactly;
    let pair = goal(&filter);
    assert_eq!(pair, goal_with(|c| c.len() == 2 && c.contains(&White) && c.contains(&Blue)));
    assert!(pair > 0);
    // M and C add their cards whatever the mode, as on the set's side:
    // Exactly W + M is mono-white or any multicolor.
    filter = CardFilter { colors: "W".into(), color_mode: ColorMode::Exactly, multicolor: true, ..by_face() };
    assert_eq!(goal(&filter), goal_with(|c| c == [White] || c.len() > 1));
    filter.color_mode = ColorMode::Including;
    assert_eq!(goal(&filter), goal_with(|c| c.contains(&White) || c.len() > 1));
    // C alone: colorless nonlands, the same in either mode.
    let colorless = CardFilter { colorless: true, ..by_face() };
    let n = goal(&colorless);
    assert_eq!(n, goal(&CardFilter { color_mode: ColorMode::Exactly, ..colorless }));
    let inv = crate::reference::own_cards("invasion");
    let expected = inv
        .iter()
        .filter(|c| crate::mana::colors(&c.cost).is_empty() && !c.types.contains(&crate::stats::CardType::Land))
        .count();
    assert_eq!(n, expected);
    assert!(n > 0);
}

#[test]
fn the_colour_mode_filters_both_sides_alike() {
    use crate::filter::ColorMode;
    let cards = vec![
        card("{W}", "Creature — Soldier", Some(("1", "1")), "common"),
        card("{W}{U}", "Creature — Bird", Some(("1", "1")), "common"),
        card("{U}{B}", "Instant", None, "common"),
    ];
    let mut filter = CardFilter { colors: "WU".into(), ..by_face() };
    let both = |filter: &CardFilter| {
        let cmp = compare(&cards, filter, "zendikar");
        (cmp.ours.len(), cmp.goal.len())
    };
    let (ours, goal) = both(&filter);
    assert_eq!(ours, 3);
    filter.color_mode = ColorMode::Exactly;
    let (ours_exactly, goal_exactly) = both(&filter);
    assert_eq!(ours_exactly, 1, "only {{W}}{{U}}");
    assert!(goal_exactly < goal);
}

#[test]
fn the_filter_applies_to_both_sides() {
    let filter = CardFilter { colors: "W".into(), rarities: vec!["common".into()], ..Default::default() };
    let cmp = compare(&set(), &filter, "zendikar");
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
    let cmp = compare(&set(), &filter, "zendikar");
    assert!(cmp.goal.iter().all(|s| s.is_creature() && crate::mana::mana_value(&s.cost) >= 7));
    assert_eq!(cmp.unfiltered, ["Search"]);
    let filter = CardFilter { types: vec!["token".into()], ..Default::default() };
    assert_eq!(filter.goal_unfiltered(), ["Card type: token"]);
}

#[test]
fn the_default_compares_with_a_typical_set() {
    let cmp = compare(&set(), &CardFilter::default(), "default");
    assert!(cmp.typical);
    // The real sets' average, not scaled to the goals' size.
    let real: Vec<usize> =
        presets::all().iter().map(|p| crate::reference::own_cards(&p.id).len()).filter(|&n| n > 0).collect();
    let average = real.iter().sum::<usize>() as f32 / real.len() as f32;
    assert!((cmp.count(|_| true).goal - average).abs() < 0.01);
    assert_eq!(cmp.size, average.round() as u32);
    assert!(cmp.heading().starts_with("Compared with a typical set"));
    assert!(cmp.heading().ends_with(&format!(", {} cards", cmp.size)));
}

#[test]
fn creature_stats() {
    let cmp = compare(&set(), &CardFilter::default(), "zendikar");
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
    let cmp = compare(&[], &CardFilter::default(), "zendikar");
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
    let cmp = compare(&set(), &CardFilter::default(), "zendikar");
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
    let cmp = compare(&set(), &CardFilter::default(), "zendikar");
    assert_eq!(Selection::Cell(2, 2).ours(&cmp), [0]);
    assert_eq!(Selection::Power(VARIABLE).ours(&cmp), [2]);
    assert_eq!(Selection::CreatureMv(1).ours(&cmp), [2]);
    // The curve's column: nonland cards of any type, the lands left out.
    assert_eq!(Selection::ManaValue(1).ours(&cmp), [2, 4]);
    assert_eq!(Selection::ManaValue(0).ours(&cmp), Vec::<usize>::new());
    assert_eq!(Selection::ManaValue(5).ours(&cmp), [1]);
    assert_eq!(
        Selection::ManaValue(crate::stats::CURVE_MAX).label(),
        format!("Mana value {}+", crate::stats::CURVE_MAX)
    );
    assert_eq!(Selection::Pips(2).ours(&cmp), [1]);
    assert_eq!(Selection::X.ours(&cmp), [2]);
    assert_eq!(Selection::Shape(ColorGroup::Red, "R".into()).ours(&cmp), [4]);
    assert_eq!(Selection::Cell(2, 2).label(), "2/2 creatures");
}

fn creature(id: Option<usize>, p: Stat, t: Stat) -> Sample {
    Sample {
        id,
        rarity: Rarity::Common,
        group: ColorGroup::Green,
        types: vec![CardType::Creature],
        mana_value: 2,
        cost: "{1}{G}".into(),
        power: Some(p),
        toughness: Some(t),
        weight: 1.,
    }
}

fn hand_made(ours: &[(Stat, Stat)], goal: &[(Stat, Stat)]) -> Comparison {
    Comparison {
        ours: ours.iter().enumerate().map(|(i, &(p, t))| creature(Some(i), p, t)).collect(),
        goal: goal.iter().map(|&(p, t)| creature(None, p, t)).collect(),
        size: 7,
        goal_name: "Test".into(),
        typical: false,
        unfiltered: vec![],
    }
}

#[test]
fn pt_combos_fold_six_and_up() {
    use super::creatures::{COMBO_TOP, COMBO_VARIABLE, combo_label, combo_value};
    use Stat::{Fixed as F, Variable as V};
    assert_eq!(combo_value(Some(F(5))), Some(5));
    assert_eq!(combo_value(Some(F(6))), Some(COMBO_TOP));
    assert_eq!(combo_value(Some(F(11))), Some(COMBO_TOP));
    assert_eq!(combo_value(Some(V)), Some(COMBO_VARIABLE));
    assert_eq!(combo_value(None), None);
    assert_eq!(combo_label((6, 3)), "6+/3");
    assert_eq!(combo_label((COMBO_VARIABLE, 3)), "*/3");
    let cmp = hand_made(&[], &[(F(7), F(7)), (F(6), F(8)), (F(6), F(3))]);
    let bars = super::creatures::combos(&cmp);
    let labels: Vec<String> = bars.iter().map(|b| combo_label(b.combo)).collect();
    assert_eq!(labels, ["6+/3", "6+/6+"]);
    assert_eq!(bars[1].count.goal, 2.);
}

#[test]
fn pt_combos_are_the_goals_plus_ours_sorted() {
    use super::creatures::{combo_label, combos};
    use Stat::{Fixed as F, Variable as V};
    let goal = [(F(2), F(2)), (F(2), F(2)), (V, F(3)), (F(1), F(4)), (V, V), (F(10), F(1)), (F(2), V)];
    // 3/3 isn't the goal's; 1/1 isn't anyone's and gets no bar.
    let ours = [(F(3), F(3)), (F(2), F(2)), (V, V)];
    let cmp = hand_made(&ours, &goal);
    let bars = combos(&cmp);
    let labels: Vec<String> = bars.iter().map(|b| combo_label(b.combo)).collect();
    assert_eq!(labels, ["1/4", "2/2", "3/3", "6+/1", "2/*", "*/3", "*/*"]);
    let at = |l: &str| bars[labels.iter().position(|x| x == l).unwrap()].count;
    assert_eq!(at("2/2"), Pair { ours: 1., goal: 2. });
    assert_eq!(at("3/3"), Pair { ours: 1., goal: 0. });
    assert_eq!(at("3/3").verdict(0.5), Verdict::Over);
    assert_eq!(at("*/*"), Pair { ours: 1., goal: 1. });
    let sel = Selection::Combo(bars[2].combo.0, bars[2].combo.1);
    assert_eq!(sel.ours(&cmp), vec![0]);
    assert_eq!(sel.label(), "3/3 creatures");
}

/// The type summary with the filter's type words `types`, and the
/// comparison the summary's numbers come from.
fn summary(types: &[&str]) -> (super::types::TypeSummary, Comparison) {
    let filter = CardFilter { types: types.iter().map(|t| t.to_string()).collect(), ..Default::default() };
    let shown = compare(&set(), &filter, "zendikar");
    let untyped = compare(&set(), &CardFilter::default(), "zendikar");
    (super::types::TypeSummary::of(&shown, &untyped, &filter.types), untyped)
}

#[test]
fn type_summary_counts_each_type_on_both_sides() {
    use crate::stats::CardType;
    let close = |a: f32, b: f32| (a - b).abs() < 1e-3;
    for (word, kind, ours) in [
        ("creature", CardType::Creature, 4.),
        ("instant", CardType::Instant, 1.),
        ("sorcery", CardType::Sorcery, 0.),
        ("artifact", CardType::Artifact, 1.),
        ("enchantment", CardType::Enchantment, 0.),
        ("planeswalker", CardType::Planeswalker, 0.),
        ("land", CardType::Land, 1.),
    ] {
        let (s, untyped) = summary(&[word]);
        let goal = untyped.count(|x| x.types.contains(&kind));
        assert!(s.typed && s.goal_known, "{word}");
        assert_eq!(s.count.ours, ours, "{word}");
        // The goal follows the same filter, at its real count.
        assert!(goal.goal > 0. && close(s.count.goal, goal.goal), "{word}: {} vs {}", s.count.goal, goal.goal);
        let all = untyped.count(|_| true);
        assert!(close(s.share.ours, ours / 6.) && close(s.share.goal, goal.goal / all.goal), "{word}");
    }
    let (s, _) = summary(&["sorcery"]);
    assert_eq!((s.heading.as_str(), s.label.as_str()), ("SORCERIES", "Sorceries"));
}

#[test]
fn type_summary_averages_the_costed_cards() {
    let (s, untyped) = summary(&["instant"]);
    assert_eq!((s.heading.as_str(), s.label.as_str()), ("INSTANTS", "Instants"));
    // Our one instant is {R}.
    assert_eq!((s.average_mana_value.ours, s.pips_per_card.ours), (1., 1.));
    let instants: Vec<&Sample> =
        untyped.goal.iter().filter(|x| x.types.contains(&crate::stats::CardType::Instant)).collect();
    let weight: f32 = instants.iter().map(|x| x.weight).sum();
    let mv: f32 = instants.iter().map(|x| x.mana_value as f32 * x.weight).sum::<f32>() / weight;
    let pips: f32 = instants.iter().map(|x| generic_and_colored(&x.cost).1 as f32 * x.weight).sum::<f32>() / weight;
    assert!((s.average_mana_value.goal - mv).abs() < 1e-3 && (s.pips_per_card.goal - pips).abs() < 1e-3);
    // The Golem counts as an artifact and as a creature.
    let (artifacts, _) = summary(&["artifact"]);
    assert_eq!((artifacts.count.ours, artifacts.average_mana_value.ours), (1., 3.));
}

#[test]
fn type_summary_without_a_type_is_the_nonland_cards() {
    let (s, untyped) = summary(&[]);
    assert!(!s.typed && !s.lands_only());
    assert_eq!((s.heading.as_str(), s.label.as_str()), ("NONLAND CARDS", "Nonland cards"));
    let nonland = untyped.count(|x| !x.is_land());
    assert_eq!(s.count.ours, 5.);
    assert!((s.count.goal - nonland.goal).abs() < 1e-3);
    assert!((s.share.ours - 5. / 6.).abs() < 1e-6);
    // {1}{W}, {3}{W}{W}, {X}{G}, {2}{R}, {R}: 2+5+1+3+1 over 5; 6 pips.
    assert!((s.average_mana_value.ours - 12. / 5.).abs() < 1e-6 && (s.pips_per_card.ours - 6. / 5.).abs() < 1e-6);
}

#[test]
fn type_summary_of_lands_and_unknown_types() {
    let (lands, _) = summary(&["land"]);
    assert!(lands.lands_only());
    assert_eq!((lands.heading.as_str(), lands.costed.ours), ("LANDS", 0.));
    // A battle can't be told apart among the goal's cards.
    let (battles, _) = summary(&["battle"]);
    assert!(!battles.goal_known);
    assert_eq!((battles.label.as_str(), battles.count.ours), ("Battles", 0.));
    assert_eq!(super::types::plural("token"), "Token cards");
    let (two, _) = summary(&["creature", "land"]);
    assert_eq!((two.heading.as_str(), two.count.ours), ("CREATURES OR LANDS", 5.));
}

const BONECRUSHER: &str = "name = \"Bonecrusher Giant\"\nlayout = \"adventure\"\nmana_cost = \"{2}{R}\"\n\
    type_line = \"Creature — Giant\"\nrarity = \"rare\"\npower = \"4\"\ntoughness = \"3\"\n\
    [[faces]]\nname = \"Stomp\"\nmana_cost = \"{1}{R}\"\ntype_line = \"Instant — Adventure\"\n";
const FIRE_ICE: &str = "name = \"Fire\"\nlayout = \"split\"\nmana_cost = \"{1}{R}\"\ntype_line = \"Instant\"\n\
    rarity = \"uncommon\"\n[[faces]]\nname = \"Ice\"\nmana_cost = \"{1}{U}\"\ntype_line = \"Instant\"\n";
const MDFC: &str = "name = \"Spikefield Hazard\"\nlayout = \"modal_dfc\"\nmana_cost = \"{R}\"\ntype_line = \"Instant\"\n\
    rarity = \"uncommon\"\n[[faces]]\nname = \"Spikefield Cave\"\ntype_line = \"Land\"\n";
const DELVER: &str = "name = \"Delver of Secrets\"\nlayout = \"transform\"\nmana_cost = \"{U}\"\n\
    type_line = \"Creature — Human Wizard\"\nrarity = \"common\"\npower = \"1\"\ntoughness = \"1\"\n\
    [[faces]]\nname = \"Insectile Aberration\"\ntype_line = \"Creature — Human Insect\"\npower = \"3\"\ntoughness = \"2\"\n";

/// The set's entries for `text` with the type words `types`.
fn entries(text: &str, types: &[&str]) -> Vec<Sample> {
    let card = Card::from_toml(text).unwrap();
    let filter = CardFilter { types: types.iter().map(|t| t.to_string()).collect(), ..by_face() };
    assert!(filter.matches(&card, Default::default()), "{types:?}");
    compare(&[card], &filter, "zendikar").ours
}

#[test]
fn an_adventure_counts_its_adventure_under_instant() {
    let instant = entries(BONECRUSHER, &["instant"]);
    assert_eq!(instant.len(), 1);
    assert_eq!((instant[0].cost.as_str(), instant[0].mana_value), ("{1}{R}", 2));
    assert_eq!((instant[0].types.as_slice(), instant[0].power), (&[crate::stats::CardType::Instant][..], None));
    let creature = entries(BONECRUSHER, &["creature"]);
    assert_eq!((creature.len(), creature[0].cost.as_str(), creature[0].mana_value), (1, "{2}{R}", 3));
    assert_eq!(creature[0].power, Some(Stat::Fixed(4)));
    // Type: All: the card once, its mana value the creature's.
    let all = entries(BONECRUSHER, &[]);
    assert_eq!((all.len(), all[0].cost.as_str(), all[0].mana_value), (1, "{2}{R}", 3));
    // Both: each face once, so the Mana cost overview has 2 + 3.
    let both = entries(BONECRUSHER, &["creature", "instant"]);
    assert_eq!(both.iter().map(|s| s.mana_value).collect::<Vec<_>>(), [3, 2]);
    // "Adventure" is Stomp's subtype; a layout word that no type line
    // has picks no face: the whole card.
    assert_eq!(entries(BONECRUSHER, &["adventure"])[0].cost, "{1}{R}");
    let split = entries(FIRE_ICE, &["split"]);
    assert_eq!((split.len(), split[0].mana_value), (1, 4));
    // The type summary follows it.
    let card = Card::from_toml(BONECRUSHER).unwrap();
    let filter = CardFilter { types: vec!["instant".into()], ..by_face() };
    let shown = compare(std::slice::from_ref(&card), &filter, "zendikar");
    let untyped = compare(&[card], &CardFilter::default(), "zendikar");
    let s = super::types::TypeSummary::of(&shown, &untyped, &filter.types);
    assert_eq!((s.count.ours, s.average_mana_value.ours, s.pips_per_card.ours), (1., 2., 1.));
    assert_eq!(ManaCostStats::of(&shown).shapes_of(crate::stats::ColorGroup::Red).next().unwrap().shape, "1R");
}

#[test]
fn a_types_share_counts_faces_both_above_and_below() {
    // Fire // Ice under Instant: two instants out of the cards shown, not
    // two out of one card (200%).
    let cards = [Card::from_toml(FIRE_ICE).unwrap(), Card::from_toml(BONECRUSHER).unwrap()];
    let filter = CardFilter { types: vec!["instant".into()], ..by_face() };
    let untyped = filter.untyped();
    let shown = compare(&cards, &filter, "zendikar");
    let all = compare(&cards, &untyped, "zendikar");
    let s = super::types::TypeSummary::of(&shown, &all, &filter.types);
    // Fire, Ice, Stomp of Fire, Ice, Stomp and the Giant.
    assert_eq!((s.count.ours, s.share.ours), (3., 0.75));
    assert!(s.share.goal <= 1.);
    // Card's mana cost only: a card once, as before.
    let card_only = CardFilter { costs: super::super::filter::CostMode::Card, ..filter };
    assert!(card_only.untyped().types.is_empty());
}

#[test]
fn a_split_card_counts_each_half() {
    use crate::stats::ColorGroup;
    let halves = entries(FIRE_ICE, &["instant"]);
    let costs: Vec<(&str, u32, ColorGroup)> = halves.iter().map(|s| (s.cost.as_str(), s.mana_value, s.group)).collect();
    assert_eq!(costs, [("{1}{R}", 2, ColorGroup::Red), ("{1}{U}", 2, ColorGroup::Blue)]);
    // Listed once, though both halves match.
    let cmp = compare(
        &[Card::from_toml(FIRE_ICE).unwrap()],
        &CardFilter { types: vec!["instant".into()], ..by_face() },
        "zendikar",
    );
    assert_eq!(Selection::Pips(1).ours(&cmp), [0]);
    // Type: All: one multicolored entry at the halves' mana value.
    let all = entries(FIRE_ICE, &[]);
    assert_eq!((all.len(), all[0].mana_value, all[0].group), (1, 4, ColorGroup::Multicolor));
}

#[test]
fn a_double_faced_card_counts_its_faces() {
    use crate::stats::CardType;
    // A modal DFC: the instant under Instant, the costless land under Land.
    let instant = entries(MDFC, &["instant"]);
    assert_eq!((instant.len(), instant[0].cost.as_str()), (1, "{R}"));
    let land = entries(MDFC, &["land"]);
    assert_eq!((land.len(), land[0].types.as_slice(), land[0].is_land()), (1, &[CardType::Land][..], true));
    assert_eq!(
        ManaCostStats::of(&compare(
            &[Card::from_toml(MDFC).unwrap()],
            &CardFilter { types: vec!["land".into()], ..by_face() },
            "zendikar"
        ))
        .cards
        .ours,
        0.
    );
    // A transform card's back isn't counted: Delver is its front.
    let delver = entries(DELVER, &["creature"]);
    assert_eq!((delver.len(), delver[0].cost.as_str(), delver[0].power), (1, "{U}", Some(Stat::Fixed(1))));
}

#[test]
fn the_goal_counts_its_face_rows() {
    use crate::stats::CardType;
    let text = "h\nr,R,C,3,{2}{R},4,3\n+,R,I,2,{1}{R},,\nu,M,I,4,{1}{R},,\n+,U,I,2,{1}{U},,\nc,G,C,1,{G},1,1\n";
    let cards = crate::reference::parse(text).unwrap();
    let words = |w: &[&str]| w.iter().map(|t| t.to_string()).collect::<Vec<_>>();
    let typed = |w: &[&str]| CardFilter { types: words(w), ..by_face() };
    let instant = Sample::entries_of_reference(&cards[0], 1., &typed(&["instant"]));
    assert_eq!((instant.len(), instant[0].cost.as_str(), instant[0].mana_value), (1, "{1}{R}", 2));
    let creature = Sample::entries_of_reference(&cards[0], 1., &typed(&["creature"]));
    assert_eq!(
        (creature[0].cost.as_str(), creature[0].mana_value, creature[0].power),
        ("{2}{R}", 3, Some(Stat::Fixed(4)))
    );
    let all = Sample::entries_of_reference(&cards[0], 1., &CardFilter::default());
    assert_eq!((all.len(), all[0].mana_value, all[0].types.as_slice()), (1, 3, &[CardType::Creature][..]));
    // A split card: each half at its own mana value.
    let halves = Sample::entries_of_reference(&cards[1], 0.5, &typed(&["instant"]));
    assert_eq!(halves.iter().map(|s| (s.mana_value, s.weight)).collect::<Vec<_>>(), [(2, 0.5), (2, 0.5)]);
    // A word that isn't a main type counts the whole card.
    assert_eq!(Sample::entries_of_reference(&cards[0], 1., &typed(&["token"])).len(), 1);
    // Invasion's five split cards have face rows: under Instant or
    // Sorcery each half counts at its own mana value.
    let inv = crate::reference::own_cards("invasion");
    assert_eq!(inv.iter().filter(|c| !c.faces.is_empty()).count(), 5);
    let filter = CardFilter { types: words(&["instant", "sorcery"]), ..by_face() };
    let goal = compare(&[], &filter, "invasion").goal;
    let spells =
        inv.iter().filter(|c| c.all_types().iter().any(|t| matches!(t, CardType::Instant | CardType::Sorcery)));
    assert_eq!(goal.len(), spells.count() + 5);
    assert!(goal.iter().all(|s| s.mana_value == crate::mana::mana_value(&s.cost)));
}

/// The set's entries for `text` under `filter`, none when it fails.
fn entries_under(text: &str, filter: &CardFilter) -> Vec<Sample> {
    compare(&[Card::from_toml(text).unwrap()], filter, "zendikar").ours
}

#[test]
fn costs_decide_which_faces_pass_and_count() {
    use crate::filter::CostMode;
    let instant_mv2 = CardFilter { types: vec!["instant".into()], mana_min: Some(2), mana_max: Some(2), ..by_face() };
    // Each face: Stomp passes MV 2 under Instant and counts at {1}{R}.
    let card = Card::from_toml(BONECRUSHER).unwrap();
    assert!(instant_mv2.matches(&card, Default::default()));
    let stomp = entries_under(BONECRUSHER, &instant_mv2);
    assert_eq!((stomp.len(), stomp[0].cost.as_str(), stomp[0].mana_value), (1, "{1}{R}", 2));
    // Card's mana cost only: Bonecrusher is a creature at MV 3, no instant.
    let card_only = CardFilter { costs: CostMode::Card, ..instant_mv2.clone() };
    assert!(!card_only.matches(&card, Default::default()));
    assert!(entries_under(BONECRUSHER, &card_only).is_empty());
    let creature_mv3 = CardFilter {
        types: vec!["creature".into()],
        mana_min: Some(3),
        mana_max: Some(3),
        costs: CostMode::Card,
        ..by_face()
    };
    let whole = entries_under(BONECRUSHER, &creature_mv3);
    assert_eq!((whole.len(), whole[0].cost.as_str()), (1, "{2}{R}"));
    // A split card under Card's mana cost only: once, at the halves' MV 4.
    let split = CardFilter { types: vec!["instant".into()], costs: CostMode::Card, ..by_face() };
    let fire_ice = entries_under(FIRE_ICE, &split);
    assert_eq!((fire_ice.len(), fire_ice[0].mana_value), (1, 4));
    assert!(entries_under(FIRE_ICE, &CardFilter { mana_max: Some(2), ..split.clone() }).is_empty());
    // Each face: only the blue half passes blue, and only it counts.
    let blue = CardFilter { types: vec!["instant".into()], colors: "U".into(), ..by_face() };
    let ice = entries_under(FIRE_ICE, &blue);
    assert_eq!(ice.iter().map(|s| s.cost.as_str()).collect::<Vec<_>>(), ["{1}{U}"]);
    // Exactly blue: Ice's half is mono-blue; the whole card isn't.
    let exactly = CardFilter { color_mode: crate::filter::ColorMode::Exactly, ..blue.clone() };
    assert_eq!(entries_under(FIRE_ICE, &exactly).len(), 1);
    assert!(entries_under(FIRE_ICE, &CardFilter { costs: CostMode::Card, ..exactly }).is_empty());
    // Type: All counts the card once, whatever the costs setting.
    for costs in [CostMode::EachFace, CostMode::Card] {
        let all = entries_under(BONECRUSHER, &CardFilter { costs, ..by_face() });
        assert_eq!((all.len(), all[0].mana_value), (1, 3));
    }
}

#[test]
fn the_goal_follows_the_costs_setting() {
    use crate::filter::CostMode;
    let text = "h\nr,R,C,3,{2}{R},4,3\n+,R,I,2,{1}{R},,\nu,M,I,4,{1}{R},,\n+,U,I,2,{1}{U},,\n";
    let cards = crate::reference::parse(text).unwrap();
    let instant_mv2 = CardFilter { types: vec!["instant".into()], mana_max: Some(2), ..by_face() };
    let each = Sample::entries_of_reference(&cards[0], 1., &instant_mv2);
    assert_eq!((each.len(), each[0].cost.as_str()), (1, "{1}{R}"));
    let card_only = CardFilter { costs: CostMode::Card, ..instant_mv2.clone() };
    assert!(Sample::entries_of_reference(&cards[0], 1., &card_only).is_empty());
    // The split card: each half at MV 2, or once at MV 4 by its card cost.
    assert_eq!(Sample::entries_of_reference(&cards[1], 1., &instant_mv2).len(), 2);
    assert!(Sample::entries_of_reference(&cards[1], 1., &card_only).is_empty());
    let whole = CardFilter { mana_max: None, ..card_only };
    assert_eq!(Sample::entries_of_reference(&cards[1], 1., &whole)[0].mana_value, 4);
    // Blue: only Ice by face; the whole split card by both halves' colors.
    let blue = CardFilter { types: vec!["instant".into()], colors: "U".into(), ..by_face() };
    let ice = Sample::entries_of_reference(&cards[1], 1., &blue);
    assert_eq!(ice.iter().map(|s| s.cost.as_str()).collect::<Vec<_>>(), ["{1}{U}"]);
    let blue_card = CardFilter { costs: CostMode::Card, ..blue };
    assert_eq!(Sample::entries_of_reference(&cards[1], 1., &blue_card).len(), 1);
    assert!(Sample::entries_of_reference(&cards[0], 1., &blue_card).is_empty());
    // Type: All: once, in both modes.
    for costs in [CostMode::EachFace, CostMode::Card] {
        let all = Sample::entries_of_reference(&cards[0], 1., &CardFilter { costs, ..by_face() });
        assert_eq!((all.len(), all[0].mana_value), (1, 3));
    }
}

/// With no color, type or mana value picked, the two modes count alike, so
/// an unfiltered overview shows the same numbers in either: the curve, the
/// colors, the creature table, on both sides.
#[test]
fn an_unfiltered_overview_counts_the_same_in_every_mode() {
    use super::creatures::CreatureStats;
    use crate::filter::{ColorMode, CostMode};
    let mut cards = set();
    cards.extend([BONECRUSHER, FIRE_ICE].map(|text| Card::from_toml(text).unwrap()));
    for preset in ["zendikar", "invasion", "default"] {
        let old = compare(&cards, &by_face(), preset);
        assert_eq!(old.ours.len(), cards.len() - 1, "each card once, the basic land left out");
        for color_mode in [ColorMode::Including, ColorMode::Exactly] {
            for costs in [CostMode::EachFace, CostMode::Card] {
                let new = compare(&cards, &CardFilter { color_mode, costs, ..Default::default() }, preset);
                assert_eq!((&new.ours, &new.goal), (&old.ours, &old.goal), "{preset} {color_mode:?} {costs:?}");
                let stats = |cmp: &Comparison| format!("{:?} {:?}", CreatureStats::of(cmp), ManaCostStats::of(cmp));
                assert_eq!(stats(&new), stats(&old));
            }
        }
    }
}

#[test]
fn the_note_says_how_the_cards_are_counted() {
    // Type: All counts each card once in both modes: nothing to say.
    assert_eq!(counting_note(&CardFilter::default()), None);
    assert_eq!(counting_note(&by_face()), None);
    let types = vec!["instant".to_string()];
    let card = counting_note(&CardFilter { types: types.clone(), ..Default::default() }).unwrap();
    assert!(card.starts_with("Card cost: each card counts once"), "{card}");
    let face = counting_note(&CardFilter { types, ..by_face() }).unwrap();
    assert!(face.starts_with("Each face: "), "{face}");
}
