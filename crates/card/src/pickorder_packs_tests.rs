use std::collections::HashSet;

use super::*;
use crate::card::Card;

fn card(rarity: &str, type_line: &str) -> Card {
    Card::from_toml(&format!("name = \"x\"\ntype_line = \"{type_line}\"\nrarity = \"{rarity}\"\n")).unwrap()
}

/// A play-booster-sized set: 81 C, 100 U, 60 R, 20 M, 5 basics.
fn play_booster_set() -> Vec<Card> {
    let mut cards = Vec::new();
    for (n, rarity) in [(81, "common"), (100, "uncommon"), (60, "rare"), (20, "mythic")] {
        cards.extend((0..n).map(|_| card(rarity, "Creature — Bear")));
    }
    cards.extend((0..5).map(|_| card("common", "Basic Land — Island")));
    cards
}

fn items(cards: &[Card]) -> Vec<(u32, Option<&Card>)> {
    cards.iter().map(|card| (0, Some(card))).collect()
}

#[test]
fn a_pack_has_the_play_booster_slots() {
    let cards = play_booster_set();
    let items = items(&cards);
    let packs = packs(&items, 24, 7);
    assert_eq!(packs.len(), 24);
    for pack in &packs {
        assert_eq!(pack.len(), PACK_SIZE);
        let slots: Vec<Slot> = pack.iter().map(|pick| pick.slot).collect();
        assert_eq!(slots, SLOTS);
        let rarity = |pick: &Pick| cards[pick.item].rarity();
        assert!(matches!(rarity(&pack[0]), Rarity::Rare | Rarity::Mythic));
        assert!(pack[1..4].iter().all(|p| rarity(p) == Rarity::Uncommon));
        assert!(pack[4..11].iter().all(|p| rarity(p) == Rarity::Common && !is_basic_land(&cards[p.item])));
        assert!(is_basic_land(&cards[pack[11].item]));
    }
}

#[test]
fn no_card_twice_in_a_pack() {
    let cards = play_booster_set();
    let items = items(&cards);
    for pack in packs(&items, 500, 3) {
        let distinct: HashSet<usize> = pack.iter().map(|pick| pick.item).collect();
        assert_eq!(distinct.len(), pack.len());
    }
    // A pool too small for 14 different cards makes shorter packs, still
    // without duplicates, the slots falling back to other rarities.
    let small: Vec<Card> = (0..3).map(|_| card("common", "Instant")).chain([card("rare", "Instant")]).collect();
    let small_items: Vec<(u32, Option<&Card>)> = small.iter().map(|card| (0, Some(card))).collect();
    for pack in packs(&small_items, 10, 1) {
        assert_eq!(pack.len(), 4);
        assert_eq!(pack.iter().map(|p| p.item).collect::<HashSet<_>>().len(), 4);
    }
}

#[test]
fn a_mythic_in_about_one_pack_in_seven() {
    let cards = play_booster_set();
    let items = items(&cards);
    let n = 7000;
    let mythics = packs(&items, n, 11).iter().filter(|pack| cards[pack[0].item].rarity() == Rarity::Mythic).count();
    let rate = mythics as f64 / n as f64;
    assert!((rate - 1. / 7.).abs() < 0.015, "mythic rate {rate}");
}

#[test]
fn wildcards_follow_the_odds() {
    let cards = play_booster_set();
    let items = items(&cards);
    let n = 6000;
    let wild: Vec<Rarity> =
        packs(&items, n, 5).iter().flat_map(|pack| pack[12..].to_vec()).map(|p| cards[p.item].rarity()).collect();
    let share = |want: &[Rarity]| wild.iter().filter(|r| want.contains(r)).count() as f64 / wild.len() as f64;
    assert!((share(&[Rarity::Common]) - 8. / 24.).abs() < 0.02);
    assert!((share(&[Rarity::Uncommon]) - 13. / 24.).abs() < 0.02);
    assert!((share(&[Rarity::Rare, Rarity::Mythic]) - 3. / 24.).abs() < 0.02);
}

#[test]
fn the_same_seed_gives_the_same_packs() {
    let cards = play_booster_set();
    let items = items(&cards);
    assert_eq!(packs(&items, 24, 42), packs(&items, 24, 42));
    assert_ne!(sequence(&items, 24, 42), sequence(&items, 24, 43));
    assert_eq!(sequence(&items, 24, 42).len(), 24 * PACK_SIZE);
}

#[test]
fn counts_are_ignored_and_tokens_and_unreadable_cards_left_out() {
    let token = card("common", "Token Creature — Soldier");
    let bolt = card("common", "Instant");
    let items = vec![(9, Some(&token)), (0, Some(&bolt)), (4, None)];
    for pack in packs(&items, 5, 1) {
        assert_eq!(pack.iter().map(|p| p.item).collect::<Vec<_>>(), vec![1]);
    }
    assert!(packs(&[(4, Some(&token))], 5, 1).is_empty());
}

#[test]
fn without_basics_the_land_slot_takes_a_common_land() {
    let mut cards: Vec<Card> = (0..20).map(|_| card("common", "Instant")).collect();
    cards.push(card("common", "Land"));
    let items = items(&cards);
    for pack in packs(&items, 20, 2) {
        assert_eq!(pack[11].slot, Slot::Land);
        assert_eq!(pack[11].item, 20);
    }
}

#[test]
fn a_special_guest_now_and_then() {
    let mut cards = play_booster_set();
    cards.push(card("special", "Creature — Guest"));
    let guest = cards.len() - 1;
    let items = items(&cards);
    let n = 4000;
    let guests = packs(&items, n, 9).iter().filter(|pack| pack[10].item == guest).count();
    let rate = guests as f64 / n as f64;
    assert!((0.008..0.025).contains(&rate), "guest rate {rate}");
}
