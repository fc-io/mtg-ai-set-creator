use super::*;
use crate::SetMeta;
use crate::targets::Targets;

fn card(name: &str, cost: &str, types: &str, rarity: &str) -> Card {
    let mut card = Card::named(name);
    card.mana_cost = Some(cost.into());
    card.type_line = Some(types.into());
    card.rarity = Some(rarity.into());
    card
}

#[test]
fn counts_only_the_type_in_each_cell() {
    let cards = [
        card("Bear", "{1}{G}", "Creature — Bear", "common"),
        card("Giant Growth", "{G}", "Instant", "common"),
        card("Elf Lord", "{G}{G}", "Creature — Elf", "rare"),
        card("Sky Knight", "{W}{U}", "Creature — Human Knight", "uncommon"),
        card("Island", "", "Basic Land — Island", "common"),
        card("Tower", "", "Land", "uncommon"),
    ];
    let creatures = counts(&cards, CardType::Creature);
    assert_eq!(creatures[4], [1, 0, 1, 0]);
    assert_eq!(creatures[5], [0, 1, 0, 0]);
    assert_eq!(creatures.iter().flatten().sum::<u32>(), 3);
    assert_eq!(counts(&cards, CardType::Instant)[4], [1, 0, 0, 0]);
    // Basic lands count toward nothing; other lands are in the Land row.
    let lands = counts(&cards, CardType::Land);
    assert_eq!(lands[7], [0, 1, 0, 0]);
    assert_eq!(lands.iter().flatten().sum::<u32>(), 1);
}

#[test]
fn a_type_goal_is_apportioned_by_the_cells_goals() {
    let mut skeleton = [[0; 4]; 8];
    skeleton[0] = [10, 5, 0, 0];
    skeleton[1] = [10, 5, 0, 0];
    skeleton[7] = [4, 0, 0, 0];
    let creatures = targets(&skeleton, CardType::Creature, 15);
    // 15 of 30: 5 and 2.5 per row; one row's uncommons take the half.
    assert_eq!((creatures[0][0], creatures[1][0]), (5, 5));
    assert_eq!(creatures[0][1] + creatures[1][1], 5);
    assert_eq!(creatures.iter().flatten().sum::<u32>(), 15);
    // Never in the Land row, never in a cell with no goal.
    assert_eq!(creatures[7], [0; 4]);
    assert_eq!(creatures[0][2] + creatures[1][3], 0);
    // Lands only in the Land row.
    let lands = targets(&skeleton, CardType::Land, 3);
    assert_eq!(lands[7], [3, 0, 0, 0]);
    assert_eq!(lands.iter().flatten().sum::<u32>(), 3);
    // No goal, nothing to apportion.
    assert_eq!(targets(&skeleton, CardType::Artifact, 0), [[0; 4]; 8]);
}

#[test]
fn gaps_for_a_type_name_the_cell_and_the_type() {
    let set = SetMeta { targets: Some(Targets { size: Some(40), ..Default::default() }), ..Default::default() };
    let cards = [card("Bear", "{1}{G}", "Creature — Bear", "common")];
    let refs: Vec<&Card> = cards.iter().collect();
    let report = Report::of(&set, refs.iter().copied());
    let gaps = gaps(&report, &refs, CardType::Creature);
    assert!(!gaps.is_empty());
    assert!(gaps[0].missing() >= gaps.last().unwrap().missing());
    assert!(gaps.iter().all(|gap| gap.what.ends_with(" creature")));
    assert!(gaps.iter().all(|gap| !gap.what.starts_with("Land ")));
}
