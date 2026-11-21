use super::*;
use crate::pickorder::limited::rarity_bucket;

fn card(name: &str, rarity: &str, cost: &str, types: &str) -> Card {
    Card {
        rarity: Some(rarity.into()),
        mana_cost: (!cost.is_empty()).then(|| cost.into()),
        type_line: Some(types.into()),
        ..Card::named(name)
    }
}

const COSTS: [&str; 7] = ["{W}", "{U}", "{B}", "{R}", "{G}", "{W}{U}", "{3}"];

/// A limited pool like a small set's: `commons` commons ×6, `uncommons`
/// ×2, `rares` ×1 and 2 mythics ×1, colours spread round WUBRG, gold and
/// colourless, and a basic land ×0.
fn pool(commons: usize, uncommons: usize, rares: usize) -> Vec<(u32, Card)> {
    let mut cards = Vec::new();
    let mut add = |n: usize, rarity: &str, count: u32| {
        for i in 0..n {
            let cost = COSTS[i % if n >= 7 { 7 } else { 5 }];
            cards.push((count, card(&format!("{rarity} {i}"), rarity, cost, "Creature")));
        }
    };
    add(2, "mythic", 1);
    add(rares, "rare", 1);
    add(uncommons, "uncommon", 2);
    add(commons, "common", 6);
    cards.push((0, card("Island", "common", "", "Basic Land — Island")));
    cards
}

fn items(pool: &[(u32, Card)]) -> Vec<(u32, Option<&Card>)> {
    pool.iter().map(|(count, card)| (*count, Some(card))).collect()
}

fn color(card: &Card) -> usize {
    ColorGroup::of(card).index()
}

/// The longest stretch of slots for which `key` is the same.
fn longest_run<T: PartialEq>(keys: &[T]) -> usize {
    let mut longest = 0;
    let mut run = 0;
    for (ix, key) in keys.iter().enumerate() {
        run = if ix > 0 && keys[ix - 1] == *key { run + 1 } else { 1 };
        longest = longest.max(run);
    }
    longest
}

#[test]
fn pick_order_prints_each_item_together() {
    let pool = pool(3, 2, 1);
    let mut items = items(&pool);
    items[1].1 = None; // a listed card with no file
    let slots = sequence(&items, PrintOrder::Pick, 7);
    assert_eq!(&slots[..6], &[0, 2, 3, 3, 4, 4]);
    assert_eq!(slots.iter().filter(|&&s| s == 5).count(), 6);
    assert!(!slots.contains(&1));
}

#[test]
fn the_same_seed_gives_the_same_order() {
    let pool = pool(20, 12, 8);
    let items = items(&pool);
    let a = sequence(&items, PrintOrder::Sheets, 42);
    assert_eq!(a, sequence(&items, PrintOrder::Sheets, 42));
    let b = sequence(&items, PrintOrder::Sheets, 43);
    assert_ne!(a, b, "another seed, another order");
}

#[test]
fn counts_are_kept_exactly() {
    for seed in 0..50 {
        let pool = pool(10 + seed as usize % 13, 5 + seed as usize % 7, 3 + seed as usize % 5);
        let mut items = items(&pool);
        items[2].1 = None;
        let slots = sequence(&items, PrintOrder::Sheets, seed);
        for (ix, (count, card)) in items.iter().enumerate() {
            let want = if card.is_some() { *count as usize } else { 0 };
            assert_eq!(slots.iter().filter(|&&s| s == ix).count(), want, "item {ix}, seed {seed}");
        }
    }
}

#[test]
fn rarities_come_as_runs() {
    let mut pool = pool(12, 6, 5);
    pool.push((1, card("Promo", "special", "{W}", "Instant")));
    pool.push((3, card("Forest", "common", "", "Basic Land — Forest")));
    let items = items(&pool);
    let slots = sequence(&items, PrintOrder::Sheets, 1);
    let buckets: Vec<u8> = slots.iter().map(|&s| rarity_bucket(items[s].1.unwrap())).collect();
    assert!(buckets.is_sorted(), "rares and mythics, uncommons, commons, special, basics: {buckets:?}");
    // Mythics share the rares' run, as on the rare sheet.
    let mythics: Vec<usize> =
        (0..slots.len()).filter(|&ix| items[slots[ix]].1.unwrap().rarity() == crate::card::Rarity::Mythic).collect();
    assert!(mythics.iter().all(|&ix| ix < 7));
    assert_eq!(buckets.iter().filter(|&&b| b == 4).count(), 3, "basic lands printed when given copies");
}

#[test]
fn the_same_card_is_never_next_to_itself_when_avoidable() {
    for seed in 0..200 {
        let pool = pool(4 + seed as usize % 20, 2 + seed as usize % 9, 1 + seed as usize % 6);
        let items = items(&pool);
        let slots = sequence(&items, PrintOrder::Sheets, seed);
        assert!(slots.windows(2).all(|w| w[0] != w[1]), "seed {seed}: {slots:?}");
    }
    // Random counts too, as long as no card has more copies than all the
    // others of its rarity plus one.
    let mut rng = Rng::new(9);
    for seed in 0..200 {
        let cards: Vec<(u32, Card)> = (0..2 + rng.below(12))
            .map(|i| (1 + rng.below(6) as u32, card(&format!("c{i}"), "common", COSTS[rng.below(7)], "Creature")))
            .collect();
        let total: u32 = cards.iter().map(|c| c.0).sum();
        let most = cards.iter().map(|c| c.0).max().unwrap();
        if most > total - most + 1 {
            continue;
        }
        let slots = sequence(&items(&cards), PrintOrder::Sheets, seed);
        assert!(slots.windows(2).all(|w| w[0] != w[1]), "seed {seed}: {slots:?}");
    }
    // One card alone has no choice.
    let one = [(3, card("Lone", "rare", "{W}", "Creature"))];
    assert_eq!(sequence(&items(&one), PrintOrder::Sheets, 0), vec![0, 0, 0]);
}

#[test]
fn colours_are_striped() {
    // Colours spread evenly: no two of one colour side by side, even where
    // one rarity's run ends and the next begins.
    for seed in 0..100 {
        let pool = pool(21, 14, 7);
        let items = items(&pool);
        let slots = sequence(&items, PrintOrder::Sheets, seed);
        let colors: Vec<usize> = slots.iter().map(|&s| color(items[s].1.unwrap())).collect();
        assert_eq!(longest_run(&colors), 1, "seed {seed}");
    }
    // A colour with most of the copies: as few side by side as can be.
    let mut skewed: Vec<(u32, Card)> =
        (0..6).map(|i| (6, card(&format!("w{i}"), "common", "{W}", "Creature"))).collect();
    skewed.extend((0..2).map(|i| (6, card(&format!("u{i}"), "common", "{U}", "Creature"))));
    for seed in 0..50 {
        let items = items(&skewed);
        let slots = sequence(&items, PrintOrder::Sheets, seed);
        let colors: Vec<usize> = slots.iter().map(|&s| color(items[s].1.unwrap())).collect();
        // 36 white and 12 blue: at best 13 stretches of white, 3 long.
        assert!(longest_run(&colors) <= 3, "seed {seed}: {colors:?}");
        assert!(slots.windows(2).all(|w| w[0] != w[1]));
    }
}

#[test]
fn neighbours_on_a_page_differ_across_and_down() {
    // Three commons of three colours, as the sample set has: a plain
    // R, B, G cycle would put each card under itself on a 3-wide page.
    let three: Vec<(u32, Card)> = [("bolt", "{R}"), ("ritual", "{B}"), ("elves", "{G}")]
        .iter()
        .map(|(name, cost)| (6, card(name, "common", cost, "Instant")))
        .collect();
    for seed in 0..100 {
        let slots = sequence(&items(&three), PrintOrder::Sheets, seed);
        for (ix, &item) in slots.iter().enumerate() {
            if ix % COLUMNS > 0 {
                assert_ne!(slots[ix - 1], item, "seed {seed}: left of {ix} in {slots:?}");
            }
            if ix % PER_PAGE >= COLUMNS {
                assert_ne!(slots[ix - COLUMNS], item, "seed {seed}: above {ix} in {slots:?}");
            }
        }
    }
    // A set's worth: the card above is another colour too, across runs.
    for seed in 0..50 {
        let pool = pool(25, 15, 10);
        let items = items(&pool);
        let slots = sequence(&items, PrintOrder::Sheets, seed);
        let colors: Vec<usize> = slots.iter().map(|&s| color(items[s].1.unwrap())).collect();
        let same_above = (0..slots.len())
            .filter(|&ix| ix % PER_PAGE >= COLUMNS && colors[ix - COLUMNS] == colors[ix])
            .count();
        assert_eq!(same_above, 0, "seed {seed}");
    }
}

#[test]
fn the_sample_sets_pages_have_no_like_neighbours() {
    // The sample set's limited default: 2 mythics and 3 rares (3 blue),
    // 4 uncommons ×2 and 3 commons ×6, red, black and green.
    let cards = [
        ("jace", "mythic", "{2}{U}{U}", 1),
        ("tezzeret", "mythic", "{3}{U}", 1),
        ("constable", "rare", "{1}{U}", 1),
        ("shivan", "rare", "{4}{R}{R}", 1),
        ("niv", "rare", "{2}{U}{R}", 1),
        ("serra", "uncommon", "{3}{W}", 2),
        ("counterspell", "uncommon", "{U}{U}", 2),
        ("riders", "uncommon", "{3}{R}", 2),
        ("sol_ring", "uncommon", "{1}", 2),
        ("bolt", "common", "{R}", 6),
        ("ritual", "common", "{B}", 6),
        ("elves", "common", "{G}", 6),
    ];
    let pool: Vec<(u32, Card)> =
        cards.iter().map(|(name, rarity, cost, count)| (*count, card(name, rarity, cost, "Creature"))).collect();
    for seed in 0..200 {
        let items = items(&pool);
        let slots = sequence(&items, PrintOrder::Sheets, seed);
        let colors: Vec<usize> = slots.iter().map(|&s| color(items[s].1.unwrap())).collect();
        for at in 0..slots.len() {
            let slot = at % PER_PAGE;
            if slot % COLUMNS > 0 {
                assert_ne!(colors[at - 1], colors[at], "seed {seed}: beside {at}");
            }
            if slot >= COLUMNS {
                assert_ne!(slots[at - COLUMNS], slots[at], "seed {seed}: card above {at}");
            }
        }
    }
}

#[test]
fn a_packs_worth_of_commons_has_no_duplicates() {
    // Ten commons in a row, as a draft booster's, are ten different cards
    // when the set has enough commons to spread them over.
    for seed in 0..50 {
        let pool = pool(30, 10, 5);
        let items = items(&pool);
        let slots = sequence(&items, PrintOrder::Sheets, seed);
        let commons: Vec<usize> =
            slots.iter().copied().filter(|&s| rarity_bucket(items[s].1.unwrap()) == 2).collect();
        assert_eq!(commons.len(), 180);
        for window in commons.windows(10) {
            let distinct: std::collections::HashSet<_> = window.iter().collect();
            assert_eq!(distinct.len(), 10, "seed {seed}: {window:?}");
        }
    }
}

#[test]
fn copies_are_numbered_in_print_order() {
    assert_eq!(copy_numbers(&[3, 1, 3, 3, 1]), vec![0, 0, 1, 2, 1]);
}

#[test]
fn orders_read_and_write() {
    assert_eq!(PrintOrder::parse("Sheets"), Some(PrintOrder::Sheets));
    assert_eq!(PrintOrder::parse("pick"), Some(PrintOrder::Pick));
    assert_eq!(PrintOrder::parse("random"), None);
    assert!(fresh_seed() <= MAX_FRESH_SEED);
}
