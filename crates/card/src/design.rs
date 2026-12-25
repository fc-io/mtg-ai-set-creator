//! A set against its goals: actual vs goal counts for rarities, colors,
//! the color × rarity skeleton, card types, the mana curve, each color's
//! common curve and the creature share at common; how each archetype is
//! doing; and the biggest gaps, for the overview and the agent's prompt.
//! Basic lands count toward no goal, as presets leave them out.

use crate::card::{Card, Rarity};
use crate::mana;
use crate::project::SetMeta;
use crate::stats::{self, CURVE_MAX, CardType, ColorGroup};
use crate::targets::{self, Resolved};

/// The rarities targets count: common, uncommon, rare, mythic.
pub const TARGET_RARITIES: [Rarity; 4] = [Rarity::Common, Rarity::Uncommon, Rarity::Rare, Rarity::Mythic];

#[derive(Clone, Debug, PartialEq)]
pub struct ArchetypeStatus {
    pub pair: String,
    pub name: String,
    pub description: String,
    /// The names of uncommons costing exactly the pair's colors.
    pub signposts: Vec<String>,
    /// Commons tagged `archetype = [pair]`.
    pub commons: usize,
    /// Cards of any rarity tagged for it.
    pub tagged: usize,
}

/// One shortfall or excess, for a list of what to do next.
#[derive(Clone, Debug, PartialEq)]
pub struct Gap {
    /// `"Red common"`, `"WU signpost uncommon"`, `"Creatures at common"`.
    pub what: String,
    pub actual: i64,
    pub target: i64,
}

impl Gap {
    /// Positive when cards are missing, negative when there are too many.
    pub fn missing(&self) -> i64 {
        self.target - self.actual
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub targets: Resolved,
    /// Whether `set.toml` has a `[targets]` table; without one the
    /// targets are defaults for the set's current size.
    pub has_targets: bool,
    pub cards: usize,
    /// Basic lands, left out of everything below.
    pub basics: usize,
    /// Per [`TARGET_RARITIES`].
    pub rarities: [u32; 4],
    /// Per [`ColorGroup::ALL`].
    pub colors: [u32; 8],
    /// Per [`CardType::ALL`].
    pub types: [u32; 8],
    /// Nonland cards per mana value 0 to 7+.
    pub curve: [u32; CURVE_MAX + 1],
    /// `[color][rarity]`, as [`ColorGroup::ALL`] × [`TARGET_RARITIES`].
    pub skeleton: [[u32; 4]; 8],
    pub skeleton_targets: [[u32; 4]; 8],
    /// Each mono color's commons by mana value 0 to 6+ (lands left out).
    pub common_curve: [[u32; CURVE_MAX]; 5],
    pub commons: u32,
    pub common_creatures: u32,
    pub archetypes: Vec<ArchetypeStatus>,
}

fn rarity_index(rarity: Rarity) -> Option<usize> {
    TARGET_RARITIES.iter().position(|r| *r == rarity)
}

fn group_index(card: &Card) -> usize {
    ColorGroup::of(card).index()
}

/// Whether `card` is tagged for `pair` (letters in any order).
pub fn tagged_for(card: &Card, pair: &str) -> bool {
    let want = targets::pair_colors(pair);
    want.is_some() && card.archetype.iter().any(|tag| targets::pair_colors(tag) == want)
}

/// Each of the set's archetypes against `cards`: its signpost uncommons
/// (exactly its two colors) and the cards tagged for it. Each card's
/// rarity, colors and tags are worked out once, not once per archetype.
fn archetypes(set: &SetMeta, cards: &[&Card]) -> Vec<ArchetypeStatus> {
    if set.archetypes.is_empty() {
        return Vec::new();
    }
    struct Seen {
        rarity: Rarity,
        /// An uncommon's colors, for signposts.
        colors: Option<Vec<mana::ManaColor>>,
        /// The pairs it's tagged for (`None` for a tag that isn't one).
        pairs: Vec<Option<[mana::ManaColor; 2]>>,
    }
    let seen: Vec<Seen> = cards
        .iter()
        .map(|card| {
            let rarity = card.rarity();
            Seen {
                rarity,
                colors: (rarity == Rarity::Uncommon).then(|| mana::colors(&card.colour_costs())),
                pairs: card.archetype.iter().map(|tag| targets::pair_colors(tag)).collect(),
            }
        })
        .collect();
    set.archetypes
        .iter()
        .map(|archetype| {
            let colors = archetype.colors();
            let signposts = cards
                .iter()
                .zip(&seen)
                .filter(|(_, seen)| seen.colors.as_ref().is_some_and(|have| colors.is_some_and(|pair| *have == pair)))
                .map(|(card, _)| card.name.clone())
                .collect();
            let tagged: Vec<&Seen> =
                seen.iter().filter(|seen| colors.is_some() && seen.pairs.contains(&colors)).collect();
            ArchetypeStatus {
                pair: archetype.pair.trim().to_uppercase(),
                name: archetype.name.clone(),
                description: archetype.description.clone(),
                signposts,
                commons: tagged.iter().filter(|seen| seen.rarity == Rarity::Common).count(),
                tagged: tagged.len(),
            }
        })
        .collect()
}

impl Report {
    pub fn of<'a>(set: &SetMeta, cards: impl IntoIterator<Item = &'a Card>) -> Report {
        let cards: Vec<&Card> = cards.into_iter().collect();
        let targets = set.targets.clone().unwrap_or_default().resolve();
        let mut report = Report {
            skeleton_targets: skeleton_targets(&targets),
            targets,
            has_targets: set.targets.is_some(),
            cards: cards.len(),
            basics: 0,
            rarities: [0; 4],
            colors: [0; 8],
            types: [0; 8],
            curve: [0; CURVE_MAX + 1],
            skeleton: [[0; 4]; 8],
            common_curve: [[0; CURVE_MAX]; 5],
            commons: 0,
            common_creatures: 0,
            archetypes: Vec::new(),
        };
        for card in &cards {
            if stats::is_basic_land(card) {
                report.basics += 1;
                continue;
            }
            let group = group_index(card);
            report.colors[group] += 1;
            for kind in CardType::all_of(card) {
                report.types[kind.index()] += 1;
            }
            if !stats::is_land(card) {
                let value = card.mana_value() as usize;
                report.curve[value.min(CURVE_MAX)] += 1;
            }
            let Some(rarity) = rarity_index(card.rarity()) else { continue };
            report.rarities[rarity] += 1;
            report.skeleton[group][rarity] += 1;
            if rarity == 0 {
                report.commons += 1;
                if stats::is_creature(card) {
                    report.common_creatures += 1;
                }
                if group < 5 && !stats::is_land(card) {
                    let value = card.mana_value() as usize;
                    report.common_curve[group][value.min(CURVE_MAX - 1)] += 1;
                }
            }
        }
        report.archetypes = archetypes(set, &cards);
        report
    }

    /// The creature share among commons, 0 to 1.
    pub fn creature_share(&self) -> f32 {
        if self.commons == 0 { 0. } else { self.common_creatures as f32 / self.commons as f32 }
    }

    /// The creatures at common the target asks for, given the commons.
    pub fn creature_target(&self) -> u32 {
        (self.targets.rarities[0] as f32 * self.targets.creature_share).round() as u32
    }

    /// What's missing or over, biggest shortfall first: skeleton cells,
    /// signpost uncommons, creatures at common, card types, the mana curve
    /// and common curve slots short of their goal, then skeleton cells
    /// over it. Only cells off by at least one.
    pub fn gaps(&self) -> Vec<Gap> {
        let mut gaps = Vec::new();
        for (g, group) in ColorGroup::ALL.iter().enumerate() {
            for (r, rarity) in TARGET_RARITIES.iter().enumerate() {
                let (actual, target) = (self.skeleton[g][r], self.skeleton_targets[g][r]);
                if actual != target {
                    gaps.push(Gap {
                        what: format!("{} {}", group.label(), rarity.name()),
                        actual: actual as i64,
                        target: target as i64,
                    });
                }
            }
        }
        for archetype in &self.archetypes {
            if archetype.signposts.is_empty() {
                gaps.push(Gap {
                    what: format!("{} signpost uncommon ({})", archetype.pair, archetype.name),
                    actual: 0,
                    target: 1,
                });
            }
        }
        let creatures = self.creature_target();
        if self.common_creatures != creatures {
            gaps.push(Gap {
                what: "Creatures at common".into(),
                actual: self.common_creatures as i64,
                target: creatures as i64,
            });
        }
        for (t, kind) in CardType::ALL.iter().enumerate() {
            let (actual, target) = (self.types[t], self.targets.types[t]);
            if actual < target {
                gaps.push(Gap { what: format!("{}s", kind.label()), actual: actual as i64, target: target as i64 });
            }
        }
        for (value, (&actual, &target)) in self.curve.iter().zip(&self.targets.curve).enumerate() {
            if actual < target {
                let mv = if value == CURVE_MAX { format!("{value}+") } else { value.to_string() };
                gaps.push(Gap {
                    what: format!("Nonland cards at mana value {mv}"),
                    actual: actual as i64,
                    target: target as i64,
                });
            }
        }
        for (g, curve) in self.common_curve.iter().enumerate() {
            for (value, &actual) in curve.iter().enumerate() {
                let target = self.targets.common_curve[g][value];
                if actual < target {
                    let mv = if value == CURVE_MAX - 1 { format!("{value}+") } else { value.to_string() };
                    gaps.push(Gap {
                        what: format!("{} common at mana value {mv}", ColorGroup::ALL[g].label()),
                        actual: actual as i64,
                        target: target as i64,
                    });
                }
            }
        }
        gaps.sort_by_key(|gap| std::cmp::Reverse(gap.missing()));
        gaps
    }
}

/// A rarity's target times each color's share, rounded so each rarity's
/// cells add up to its target.
fn skeleton_targets(targets: &Resolved) -> [[u32; 4]; 8] {
    let mut out = [[0; 4]; 8];
    for (r, &count) in targets.rarities.iter().enumerate() {
        let column: [u32; 8] = targets::split(&targets.color_shares, count);
        for (g, n) in column.into_iter().enumerate() {
            out[g][r] = n;
        }
    }
    out
}

/// The goals in a few lines, for a prompt: where they come from, then
/// rarities, colors, types and the curve as counts.
pub fn goals_summary(goals: &Resolved) -> String {
    let source = if goals.custom {
        format!("custom goals based on {}", goals.preset.label())
    } else {
        format!("goals based on {}", goals.preset.label())
    };
    let join = |parts: Vec<String>| parts.join(", ");
    let rarities = join(TARGET_RARITIES.iter().zip(goals.rarities).map(|(r, n)| format!("{n} {}", r.name())).collect());
    let colors = join(
        ColorGroup::ALL.iter().zip(goals.colors).map(|(g, n)| format!("{n} {}", g.label().to_lowercase())).collect(),
    );
    let types = join(
        CardType::ALL
            .iter()
            .zip(goals.types)
            .filter(|(_, n)| *n > 0)
            .map(|(t, n)| format!("{n} {}", t.key()))
            .collect(),
    );
    let curve = goals.curve.map(|n| n.to_string()).join(" / ");
    format!(
        "- {} cards ({source}), basic lands apart\n- Rarity: {rarities}\n- Color: {colors}\n- Type (a card counts once per type it has, so an artifact creature is in both): {types}\n- Nonland curve, mana value 0 to 7+: {curve}\n- Creatures at common: {:.0}%",
        goals.size,
        goals.creature_share * 100.
    )
}

/// The biggest shortfalls in one line each, for a prompt: at most `max`.
pub fn gap_summary(gaps: &[Gap], max: usize) -> String {
    gaps.iter()
        .filter(|gap| gap.missing() > 0)
        .take(max)
        .map(|gap| format!("- {}: {} of {} (need {})", gap.what, gap.actual, gap.target, gap.missing()))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::targets::{Archetype, Targets};

    fn card(name: &str, cost: &str, types: &str, rarity: &str) -> Card {
        let mut card = Card::named(name);
        card.mana_cost = Some(cost.into());
        card.type_line = Some(types.into());
        card.rarity = Some(rarity.into());
        card
    }

    fn set() -> SetMeta {
        SetMeta {
            targets: Some(Targets { size: Some(20), ..Default::default() }),
            archetypes: vec![
                Archetype { pair: "WU".into(), name: "Skies".into(), ..Default::default() },
                Archetype { pair: "RG".into(), name: "Stompy".into(), ..Default::default() },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn counts_against_targets() {
        let mut flier = card("Flier", "{1}{W}", "Creature — Bird", "common");
        flier.archetype = vec!["UW".into()];
        let cards = [
            flier,
            card("Bolt", "{R}", "Instant", "common"),
            card("Sky Signpost", "{W}{U}", "Creature — Spirit", "uncommon"),
            card("Dragon", "{4}{R}{R}", "Creature — Dragon", "mythic"),
        ];
        let report = Report::of(&set(), &cards);
        assert_eq!(report.targets.size, 20);
        assert_eq!(report.rarities, [2, 1, 0, 1]);
        assert_eq!(report.skeleton[0][0], 1);
        assert_eq!(report.skeleton[5][1], 1);
        assert_eq!(report.common_curve[0][2], 1);
        assert_eq!((report.commons, report.common_creatures), (2, 1));
        let skies = &report.archetypes[0];
        assert_eq!(skies.signposts, ["Sky Signpost"]);
        assert_eq!((skies.commons, skies.tagged), (1, 1));
        assert!(report.archetypes[1].signposts.is_empty());
        assert_eq!(report.types[0], 3);
        assert_eq!(report.curve[2], 2);
        for r in 0..4 {
            let column: u32 = (0..8).map(|g| report.skeleton_targets[g][r]).sum();
            assert_eq!(column, report.targets.rarities[r]);
        }
    }

    /// Each archetype's status as `Report::of` worked it out at first, card
    /// by card for each archetype: what the faster version must match.
    fn archetypes_card_by_card(set: &SetMeta, cards: &[Card]) -> Vec<ArchetypeStatus> {
        set.archetypes
            .iter()
            .map(|archetype| {
                let colors = archetype.colors();
                let signposts = cards
                    .iter()
                    .filter(|card| {
                        card.rarity() == Rarity::Uncommon
                            && colors.is_some_and(|pair| mana::colors(&card.colour_costs()) == pair)
                    })
                    .map(|card| card.name.clone())
                    .collect();
                let tagged: Vec<&Card> = cards.iter().filter(|card| tagged_for(card, &archetype.pair)).collect();
                ArchetypeStatus {
                    pair: archetype.pair.trim().to_uppercase(),
                    name: archetype.name.clone(),
                    description: archetype.description.clone(),
                    signposts,
                    commons: tagged.iter().filter(|card| card.rarity() == Rarity::Common).count(),
                    tagged: tagged.len(),
                }
            })
            .collect()
    }

    #[test]
    fn archetypes_count_signposts_and_tagged_cards_of_every_shape() {
        let pairs = ["WU", "uw", " GW ", "RG", "BR", "WUB", "W", "WW", "", "xy", "GU", "wb"];
        let set = SetMeta {
            archetypes: pairs
                .iter()
                .map(|pair| Archetype {
                    pair: pair.to_string(),
                    name: format!("Arch {pair}"),
                    description: format!("About {pair}"),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let costs = ["{W}{U}", "{1}{U}{W}", "{G}{W}", "{W/U}", "{R}", "", "{2}", "{W}{U}{B}", "{G/P}{W}", "{B}{R}{R}"];
        let rarities = ["common", "uncommon", "Uncommon", "rare", "mythic", "special", ""];
        let tags: [&[&str]; 7] = [&[], &["WU"], &["uw", "GW"], &["WUB"], &["wg"], &["br", "BR"], &["W"]];
        let mut cards = Vec::new();
        for (c, cost) in costs.iter().enumerate() {
            for (r, rarity) in rarities.iter().enumerate() {
                for (t, tagged) in tags.iter().enumerate() {
                    let mut made = card(&format!("Card {c}-{r}-{t}"), cost, "Creature — Elf", rarity);
                    if rarity.is_empty() {
                        made.rarity = None;
                    }
                    made.archetype = tagged.iter().map(|tag| tag.to_string()).collect();
                    cards.push(made);
                }
            }
        }
        // A back face's cost counts toward the colors, as on the card.
        let mut split = card("Split", "{W}", "Instant", "uncommon");
        split.faces =
            vec![crate::faces::Face { name: "Back".into(), mana_cost: Some("{U}".into()), ..Default::default() }];
        cards.push(split);
        let report = Report::of(&set, &cards);
        let expected = archetypes_card_by_card(&set, &cards);
        assert_eq!(report.archetypes, expected);
        // Not a trivial match: some signposts and tagged cards in each kind.
        let wu = &report.archetypes[0];
        let uw = &report.archetypes[1];
        assert_eq!((&wu.signposts, wu.tagged, wu.commons), (&uw.signposts, uw.tagged, uw.commons), "any order");
        assert!(wu.signposts.len() > 3 && wu.tagged > 10 && wu.commons > 3, "{wu:?}");
        assert!(report.archetypes[2].tagged > 0 && !report.archetypes[2].signposts.is_empty());
        for invalid in [5, 6, 7, 8, 9] {
            assert!(report.archetypes[invalid].signposts.is_empty() && report.archetypes[invalid].tagged == 0);
        }
    }

    #[test]
    fn basics_count_toward_no_goal() {
        let cards = [card("Forest", "", "Basic Land — Forest", "common"), card("Ruins", "", "Land", "common")];
        let report = Report::of(&set(), &cards);
        assert_eq!(report.basics, 1);
        assert_eq!(report.rarities, [1, 0, 0, 0]);
        assert_eq!(report.colors[ColorGroup::Land.index()], 1);
        assert_eq!(report.types[CardType::Land.index()], 1);
        assert_eq!(report.curve.iter().sum::<u32>(), 0);
    }

    #[test]
    fn gaps_put_the_biggest_first() {
        let report = Report::of(&set(), &[card("Bolt", "{R}", "Instant", "common")]);
        let gaps = report.gaps();
        assert!(gaps.windows(2).all(|w| w[0].missing() >= w[1].missing()));
        assert!(gaps.iter().any(|gap| gap.what == "RG signpost uncommon (Stompy)"));
        let goals = goals_summary(&report.targets);
        assert!(
            goals.starts_with("- 20 cards (goals based on Default), basic lands apart\n- Rarity: 101 common"),
            "{goals}"
        );
        let summary = gap_summary(&gaps, 3);
        assert_eq!(summary.lines().count(), 3);
        assert!(summary.starts_with("- "));
    }

    /// The set's views work the report out again after every save, on the
    /// UI thread: 400 cards and the ten pairs take well under a few ms.
    /// `cargo test --release -p card --lib time_a_report -- --ignored --nocapture`
    #[test]
    #[ignore = "timing; run in release"]
    fn time_a_report_of_400_cards_with_ten_archetypes() {
        let set = SetMeta {
            archetypes: targets::PAIRS
                .iter()
                .map(|pair| Archetype { pair: pair.to_string(), name: pair.to_string(), ..Default::default() })
                .collect(),
            ..Default::default()
        };
        let costs = ["{W}{U}", "{1}{U}", "{B}{R}", "{2}{G}", "{R}{W}", "{3}", "{G}{U}{U}", "{1}{B}"];
        let rarities = ["common", "common", "uncommon", "rare", "common", "mythic"];
        let cards: Vec<Card> = (0..400)
            .map(|n| {
                let mut made = card(&format!("Card {n}"), costs[n % 8], "Creature — Elf", rarities[n % 6]);
                made.archetype = vec![targets::PAIRS[n % 10].to_string(), targets::PAIRS[(n + 3) % 10].to_string()];
                made
            })
            .collect();
        let runs = 50;
        let start = std::time::Instant::now();
        for _ in 0..runs {
            std::hint::black_box(Report::of(&set, &cards));
        }
        let each = start.elapsed() / runs;
        println!("a report of 400 cards with 10 archetypes: {each:?}");
        assert!(each < std::time::Duration::from_millis(3), "{each:?}");
    }
}
