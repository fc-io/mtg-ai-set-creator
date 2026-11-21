use super::*;

fn card(name: &str, rarity: &str, cost: &str, types: &str) -> Card {
    Card {
        rarity: Some(rarity.into()),
        mana_cost: (!cost.is_empty()).then(|| cost.into()),
        type_line: Some(types.into()),
        ..Card::named(name)
    }
}

fn set() -> Vec<(String, Option<Card>)> {
    [
        ("bear", card("Bear", "common", "{1}{G}", "Creature — Bear")),
        ("bolt", card("Bolt", "common", "{R}", "Instant")),
        ("angel", card("Angel", "uncommon", "{3}{W}{W}", "Creature — Angel")),
        ("dragon", card("Dragon", "mythic", "{4}{R}{R}", "Creature — Dragon")),
        ("signet", card("Signet", "uncommon", "{2}", "Artifact")),
        ("guildgate", card("Guildgate", "common", "", "Land — Gate")),
        ("island", card("Island", "common", "", "Basic Land — Island")),
        ("niv", card("Niv", "rare", "{2}{U}{R}", "Legendary Creature — Dragon")),
        ("drake", card("Drake", "rare", "{3}{U}", "Creature — Drake")),
        ("promo", card("Promo", "special", "{W}", "Instant")),
    ]
    .into_iter()
    .map(|(file, card)| (file.to_string(), Some(card)))
    .chain([("broken".to_string(), None)])
    .collect()
}

fn order(entries: &[Entry]) -> Vec<(&str, u32)> {
    entries.iter().map(|e| (e.card.as_str(), e.count)).collect()
}

#[test]
fn copies_by_rarity_and_basic_lands_apart() {
    let counts = LimitedCounts::default();
    let [bear, _, angel, dragon, _, guildgate, island, niv, ..] = &set()[..] else { panic!() };
    let of = |c: &(String, Option<Card>)| counts.of(c.1.as_ref().unwrap());
    assert_eq!((of(bear), of(angel), of(niv), of(dragon)), (6, 2, 1, 1));
    assert_eq!(of(guildgate), 6, "a non-basic land is its rarity");
    assert_eq!(of(island), 0, "basic lands are supplied apart");
    assert!(is_basic_land(&card("Snow-Covered Forest", "common", "", "Basic Snow Land — Forest")));
    assert!(!is_basic_land(&card("Basic Instinct", "common", "{G}", "Instant")));
}

#[test]
fn orders_by_rarity_then_colour_then_name() {
    let entries = limited_entries(&set(), &LimitedCounts::default());
    assert_eq!(
        order(&entries),
        vec![
            ("dragon", 1),
            ("drake", 1),
            ("niv", 1),
            ("angel", 2),
            ("signet", 2),
            ("bolt", 6),
            ("bear", 6),
            ("guildgate", 6),
            ("promo", 1),
            ("island", 0),
            ("broken", 0),
        ]
    );
}

#[test]
fn summary_counts_copies_and_pages() {
    let summary = LimitedSummary::new(LimitedCounts::default(), limited_entries(&set(), &LimitedCounts::default()));
    assert_eq!((summary.cards, summary.printed, summary.copies), (11, 9, 26));
    assert_eq!((summary.pages, summary.spare), (3, 1));
    assert_eq!(summary.line(), "11 cards (9 printed) · 26 copies · 3 pages (1 slot spare on the last)");
    assert_eq!(LimitedCounts::default().label(), "1R · 2U · 6C");
    let counts = LimitedCounts { mythic: 0, ..Default::default() };
    assert_eq!(counts.label(), "0M · 1R · 2U · 6C");
}

#[test]
fn reads_the_limited_table() {
    let text = "[limited]\nuncommon = 3\ncommon = 7\nbasic_land = 5\n";
    let (order, warnings) = PickOrder::parse(text).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(order.limited, LimitedCounts { uncommon: 3, common: 7, basic_land: 5, ..Default::default() });

    let (order, warnings) = PickOrder::parse("[limited]\nrare = -1\ncommon = \"six\"\ntoken = 1\n").unwrap();
    assert_eq!(order.limited, LimitedCounts::default());
    assert_eq!(warnings.len(), 3, "{warnings:?}");
    assert_eq!(warnings[2].to_string(), "limited.token: unknown setting");
}

#[test]
fn apply_keeps_comments_and_adds_the_table() {
    let text = "# top\ncards = [\n  # the best\n  \"4 niv\",\n  \"4 gone\", # old\n]\n\n[print]\npaper = \"letter\"\n";
    let summary = plan(text, &set()).unwrap();
    let new = apply(text, &summary).unwrap();
    assert!(new.starts_with("# top\n"), "{new}");
    assert!(new.contains("  # the best\n  \"1 niv\","), "{new}");
    assert!(!new.contains("gone"), "{new}");
    assert!(new.contains("paper = \"letter\""));
    assert!(new.contains("[limited]\nmythic = 1\nrare = 1\nuncommon = 2\ncommon = 6\n"), "{new}");
    let (order, warnings) = PickOrder::parse(&new).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(order.entries, summary.entries);

    // With a table, its numbers are used and it isn't added again.
    let custom = new.replace("uncommon = 2", "uncommon = 3");
    let summary = plan(&custom, &set()).unwrap();
    assert_eq!(summary.counts.uncommon, 3);
    let again = apply(&custom, &summary).unwrap();
    assert_eq!(again.matches("[limited]").count(), 1);
    assert!(again.contains("\"3 angel\""));
}
