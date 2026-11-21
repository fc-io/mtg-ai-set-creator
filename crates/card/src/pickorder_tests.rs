use super::*;

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn reads_items_in_every_form() {
    assert_eq!(Entry::parse("4 counterspell"), Ok(Entry::new("counterspell", 4)));
    assert_eq!(Entry::parse(" 2x  serra_angel "), Ok(Entry::new("serra_angel", 2)));
    assert_eq!(Entry::parse("island"), Ok(Entry::new("island", DEFAULT_COUNT)));
    assert_eq!(Entry::parse("0 sol_ring.toml"), Ok(Entry::new("sol_ring", 0)));
    assert!(Entry::parse("").is_err());
    assert!(Entry::parse("four island").is_err());
    assert!(Entry::parse("4 serra angel").is_err());
    assert!(Entry::parse("-1 island").is_err());
    assert!(Entry::parse("1000 island").is_err());
    assert!(Entry::parse("1 ../set").is_err());
}

#[test]
fn parses_and_reports_bad_items_and_duplicates() {
    let text = "cards = [\n  \"4 a\",\n  \"x y z\",\n  3,\n  \"2 a\",\n  \"0 b\",\n]\n";
    let (order, warnings) = PickOrder::parse(text).unwrap();
    assert_eq!(order.entries, vec![Entry::new("a", 4), Entry::new("b", 0)]);
    assert_eq!(order.total(), 4);
    assert_eq!(warnings.len(), 3, "{warnings:?}");
    assert!(matches!(&warnings[0], Warning::Invalid { item, .. } if item == "x y z"));
    assert!(matches!(&warnings[1], Warning::Invalid { reason, .. } if reason == "not a string"));
    assert_eq!(warnings[2], Warning::Duplicate("a".into()));
    assert!(PickOrder::parse("cards = \"a\"").is_err());
    assert!(PickOrder::parse("cards = [").is_err());
    assert_eq!(PickOrder::parse("").unwrap().0, PickOrder::default());
}

#[test]
fn checks_missing_and_unlisted_cards() {
    let order = PickOrder { entries: vec![Entry::new("a", 4), Entry::new("gone", 1)], ..Default::default() };
    assert_eq!(order.check(&names(&["a", "b"])), vec![Warning::Missing("gone".into()), Warning::Unlisted("b".into())]);
}

#[test]
fn print_settings_read_and_fall_back() {
    let text = "[print]\npaper = \"letter\"\nbleed_mm = 3\ncrop_marks = false\ngap_mm = 1.5\nbacks = true\norder = \"packs\"\nseed = 7\npacks = 16\n";
    let (order, warnings) = PickOrder::parse(text).unwrap();
    assert!(warnings.is_empty());
    assert_eq!(
        order.print,
        PrintSettings {
            paper: Paper::Letter,
            bleed_mm: 3.,
            crop_marks: false,
            gap_mm: 1.5,
            backs: true,
            order: PrintOrder::Packs,
            seed: 7,
            packs: 16,
        }
    );
    let (order, warnings) =
        PickOrder::parse("[print]\npaper = \"a3\"\nbleed_mm = 9\nsize = 1\norder = \"random\"\nseed = -1\npacks = 0\n")
            .unwrap();
    assert_eq!(order.print, PrintSettings::default());
    assert_eq!(warnings.len(), 6);
}

#[test]
fn the_default_round_trips() {
    let order = PickOrder::default_for(&names(&["counterspell", "island"]));
    assert_eq!(order.entries, vec![Entry::new("counterspell", 4), Entry::new("island", 4)]);
    let text = order.to_toml();
    assert!(text.starts_with("# Pick order"), "{text}");
    let (back, warnings) = PickOrder::parse(&text).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(back, order);
}

#[test]
fn loads_the_default_without_a_file_and_creates_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir(root.join("cards")).unwrap();
    for card in ["b_card", "a_card", "c_card"] {
        std::fs::write(root.join(format!("cards/{card}.toml")), "name = \"x\"\n").unwrap();
    }
    let effective = load(root).unwrap();
    assert!(!effective.exists);
    let cards: Vec<_> = effective.order.entries.iter().map(|e| (e.card.as_str(), e.count)).collect();
    assert_eq!(cards, [("a_card", 4), ("b_card", 4), ("c_card", 4)]);

    let path = create(root).unwrap();
    std::fs::write(&path, "cards = [\"1 c_card\", \"2 gone\"]\n").unwrap();
    create(root).unwrap();
    let effective = load(root).unwrap();
    assert!(effective.exists, "create leaves an existing file alone");
    assert_eq!(effective.order.total(), 3);
    assert!(effective.warnings.contains(&Warning::Missing("gone".into())));
    assert!(effective.warnings.contains(&Warning::Unlisted("a_card".into())));
}

const HAND: &str = "\
# My pick order
cards = [
  # bombs first
  \"2 shivan_dragon\",
  \"4 counterspell\", # always
  \"4 island\",
]

[print]
paper = \"letter\" # US
";

#[test]
fn sync_appends_new_cards_keeping_comments() {
    let text = sync(HAND, &names(&["counterspell", "island", "new_card", "shivan_dragon"])).unwrap();
    assert_eq!(text, HAND.replace("  \"4 island\",\n", "  \"4 island\",\n  \"4 new_card\",\n"));
    assert_eq!(sync(&text, &names(&["island"])), None, "missing cards stay");
}

#[test]
fn edits_move_comments_with_their_cards() {
    let text = edit(HAND, |entries| {
        entries.swap(0, 2);
        entries[1].count = 1;
    })
    .unwrap();
    assert_eq!(
        text,
        "# My pick order\ncards = [\n  \"4 island\",\n  \"1 counterspell\", # always\n  # bombs first\n  \"2 shivan_dragon\",\n]\n\n[print]\npaper = \"letter\" # US\n"
    );
    let empty = edit(HAND, |entries| entries.clear()).unwrap();
    assert_eq!(PickOrder::parse(&empty).unwrap().0.entries, vec![]);
    let added = edit("", |entries| entries.push(Entry::new("a", 2))).unwrap();
    assert_eq!(PickOrder::parse(&added).unwrap().0.entries, vec![Entry::new("a", 2)]);
}

#[test]
fn renames_and_removes_entries() {
    let text = rename(HAND, "counterspell", "mana_leak").unwrap();
    assert!(text.contains("  \"4 mana_leak\", # always\n"), "{text}");
    assert_eq!(rename(HAND, "nope", "x"), None);
    // The watcher may have appended the new name already: one item stays.
    let appended = sync(HAND, &names(&["mana_leak"])).unwrap();
    let text = rename(&appended, "counterspell", "mana_leak").unwrap();
    let (order, _) = PickOrder::parse(&text).unwrap();
    assert_eq!(order.entries.iter().filter(|e| e.card == "mana_leak").count(), 1);
    assert_eq!(order.entries[1].card, "mana_leak", "in the old card's place");

    let text = remove(HAND, "island").unwrap();
    assert!(!text.contains("island"));
    assert_eq!(remove(HAND, "island_2"), None);
}

#[test]
fn sets_print_settings_in_place() {
    let print = PrintSettings { paper: Paper::A4, bleed_mm: 1., ..Default::default() };
    let text = set_print(HAND, &print).unwrap();
    assert!(text.contains("paper = \"a4\" # US\n"), "{text}");
    assert!(text.contains("bleed_mm = 1\n"));
    assert_eq!(PickOrder::parse(&text).unwrap().0.print, print);
    let fresh = set_print("cards = []\n", &PrintSettings::default()).unwrap();
    assert_eq!(PickOrder::parse(&fresh).unwrap().0.print, PrintSettings::default());
    assert!(!fresh.contains("seed"), "no seed while it doesn't matter: {fresh}");
}

#[test]
fn sets_the_print_order_alone() {
    let text = set_print_order(HAND, PrintOrder::Sheets, Some(1234)).unwrap();
    let (order, warnings) = PickOrder::parse(&text).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!((order.print.order, order.print.seed), (PrintOrder::Sheets, 1234));
    assert!(text.contains("paper = \"letter\" # US\n"), "the rest as it was: {text}");
    // Back to the pick order: the seed stays, for switching back.
    let back = set_print_order(&text, PrintOrder::Pick, None).unwrap();
    let print = PickOrder::parse(&back).unwrap().0.print;
    assert_eq!((print.order, print.seed), (PrintOrder::Pick, 1234));
    let written = PickOrder {
        print: PrintSettings { order: PrintOrder::Sheets, seed: 5, ..Default::default() },
        ..Default::default()
    };
    assert_eq!(PickOrder::parse(&written.to_toml()).unwrap().0, written);
}

#[test]
fn a_one_line_array_becomes_one_item_per_line() {
    let text = edit("cards = [\"4 a\", \"2 b\"] # all\n", |entries| entries.reverse()).unwrap();
    assert_eq!(text, "cards = [\n  \"2 b\",\n  \"4 a\",\n] # all\n");
}

#[test]
fn a_new_sets_empty_list_takes_its_first_cards() {
    let empty = PickOrder::default_for(&[]).to_toml();
    assert!(empty.contains("cards = [\n]\n"), "{empty}");
    let text = sync(&empty, &names(&["first"])).unwrap();
    assert!(text.contains("cards = [\n  \"4 first\",\n]\n"), "{text}");
}

#[test]
fn moving_an_item_before_another() {
    let cards = |entries: &[Entry]| entries.iter().map(|e| e.card.as_str()).collect::<Vec<_>>().join(" ");
    let start: Vec<Entry> = ["a", "b", "c", "d"].iter().map(|c| Entry::new(*c, 2)).collect();
    let moved = |from, before| {
        let mut entries = start.clone();
        let changed = move_before(&mut entries, from, before);
        (changed, cards(&entries))
    };
    assert_eq!(moved(0, 2), (true, "b a c d".into()));
    assert_eq!(moved(0, 4), (true, "b c d a".into()));
    assert_eq!(moved(3, 0), (true, "d a b c".into()));
    assert_eq!(moved(2, 1), (true, "a c b d".into()));
    // Before itself or the next item: where it is already.
    assert_eq!(moved(1, 1), (false, "a b c d".into()));
    assert_eq!(moved(1, 2), (false, "a b c d".into()));
    assert_eq!(moved(9, 0), (false, "a b c d".into()));
    assert_eq!(moved(0, 9), (false, "a b c d".into()));
}

#[test]
fn packs_mode_writes_its_count_and_keeps_the_rest() {
    let text = "cards = [\"4 bolt\"]\n\n[print]\npaper = \"letter\" # mine\n";
    let new = set_print_run(text, PrintOrder::Packs, Some(9), Some(16)).unwrap();
    assert!(new.contains("paper = \"letter\" # mine"));
    let (order, warnings) = PickOrder::parse(&new).unwrap();
    assert!(warnings.is_empty());
    assert_eq!((order.print.order, order.print.seed, order.print.packs), (PrintOrder::Packs, 9, 16));
    // Back to the pick order: the count stays, unused.
    let back = set_print_order(&new, PrintOrder::Pick, None).unwrap();
    let (order, _) = PickOrder::parse(&back).unwrap();
    assert_eq!((order.print.order, order.print.packs), (PrintOrder::Pick, 16));
    // A fresh file in packs mode says how many.
    let mut fresh = PickOrder::default_for(&["bolt".into()]);
    fresh.print.order = PrintOrder::Packs;
    assert!(fresh.to_toml().contains("packs = 24"));
    assert_eq!(PickOrder::parse(&fresh.to_toml()).unwrap().0.print.packs, packs::DEFAULT_PACKS);
}
