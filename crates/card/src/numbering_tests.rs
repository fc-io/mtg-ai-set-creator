use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::*;

fn card(name: &str, cost: &str, types: &str) -> Card {
    let mut card = Card::named(name);
    card.mana_cost = (!cost.is_empty()).then(|| cost.into());
    card.type_line = Some(types.into());
    card
}

fn numbers(cards: &[Card]) -> Vec<String> {
    let files: Vec<String> = cards.iter().map(|c| format!("{}.toml", c.name.to_lowercase())).collect();
    let keyed: Vec<(&str, &Card)> = files.iter().map(String::as_str).zip(cards).collect();
    assign(&keyed)
}

#[test]
fn sections_follow_the_frame_colour() {
    let section = |cost, types| Section::of(&card("X", cost, types));
    assert_eq!(section("{3}{W}", "Creature — Angel"), Section::White);
    assert_eq!(section("{W}{U}", "Instant"), Section::Multicolor);
    assert_eq!(section("{G/W}{G/W}", "Creature — Elf"), Section::Multicolor, "hybrid is multicolour");
    assert_eq!(section("{2/R}", "Sorcery"), Section::Red, "a single-colour hybrid is that colour");
    assert_eq!(section("{1}{W/P}", "Artifact"), Section::White, "a coloured artifact goes with its colour");
    assert_eq!(section("{3}", "Artifact — Equipment"), Section::Artifact);
    assert_eq!(section("{7}", "Creature — Eldrazi"), Section::Colorless);
    assert_eq!(section("", "Land"), Section::Land);
    assert_eq!(section("", "Artifact Land"), Section::Land);
    assert_eq!(section("", "Basic Land — Island"), Section::BasicLand);
    assert_eq!(section("", "Basic Snow Land — Forest"), Section::BasicLand);

    // An explicit `color` wins, except over a basic land.
    let mut devoid = card("Devoid", "{2}{B}", "Creature — Eldrazi");
    devoid.color = Some("colorless".into());
    assert_eq!(Section::of(&devoid), Section::Colorless);
    let mut gold = card("Gold", "{3}", "Artifact");
    gold.color = Some("gold".into());
    assert_eq!(Section::of(&gold), Section::Multicolor);
    // A coloured artifact frame goes with its colours.
    gold.color = Some("artifact, blue".into());
    assert_eq!(Section::of(&gold), Section::Blue);
    gold.color = Some("artifact, blue, red".into());
    assert_eq!(Section::of(&gold), Section::Multicolor);
    let mut basic = card("Plains", "", "Basic Land — Plains");
    basic.color = Some("white".into());
    assert_eq!(Section::of(&basic), Section::BasicLand);
}

#[test]
fn split_cards_count_both_halves_and_adventures_their_front() {
    let split = Card::from_toml(
        "name = \"Fire\"\nlayout = \"split\"\nmana_cost = \"{1}{R}\"\ntype_line = \"Instant\"\n\
         [[faces]]\nname = \"Ice\"\nmana_cost = \"{1}{U}\"\ntype_line = \"Instant\"\n",
    )
    .unwrap();
    assert_eq!(Section::of(&split), Section::Multicolor);
    let adventure = Card::from_toml(
        "name = \"Giant\"\nlayout = \"adventure\"\nmana_cost = \"{2}{R}\"\ntype_line = \"Creature — Giant\"\n\
         [[faces]]\nname = \"Stomp\"\nmana_cost = \"{1}{G}\"\ntype_line = \"Instant — Adventure\"\n",
    )
    .unwrap();
    assert_eq!(Section::of(&adventure), Section::Red);
}

#[test]
fn numbers_by_section_then_name() {
    let cards = [
        card("Island", "", "Basic Land — Island"),
        card("Ring", "{1}", "Artifact"),
        card("bolt", "{R}", "Instant"),
        card("Eldrazi", "{7}", "Creature — Eldrazi"),
        card("Angel", "{3}{W}", "Creature — Angel"),
        card("Charm", "{W}{U}", "Instant"),
        card("Ruins", "", "Land"),
        card("Blast", "{R}", "Instant"),
    ];
    assert_eq!(numbers(&cards), ["008", "006", "003", "005", "001", "004", "007", "002"]);
}

#[test]
fn tokens_are_numbered_apart() {
    let mut cards = [
        card("Spirit", "", "Token Creature — Spirit"),
        card("Angel", "{3}{W}", "Creature — Angel"),
        card("Clue", "", "Token Artifact — Clue"),
        card("Bolt", "{R}", "Instant"),
    ];
    cards[0].color = Some("white".into());
    assert_eq!(numbers(&cards), ["T1", "001", "T2", "002"]);
}

#[test]
fn ties_break_by_file_name_and_widths_grow() {
    let a = card("Bear", "{1}{G}", "Creature — Bear");
    let keyed = [("b.toml", &a), ("a.toml", &a)];
    assert_eq!(assign(&keyed), ["002", "001"]);
    let many: Vec<Card> = (0..1000).map(|n| card(&format!("C{n:04}"), "{W}", "Instant")).collect();
    let numbers = numbers(&many);
    assert_eq!((numbers[0].as_str(), numbers[999].as_str()), ("0001", "1000"));
}

fn texts(cards: &[(&str, &str)]) -> Vec<(PathBuf, String)> {
    cards.iter().map(|(file, text)| (PathBuf::from(format!("/set/card/{file}")), text.to_string())).collect()
}

#[test]
fn plans_only_the_lines_that_change() {
    let set = texts(&[
        (
            "bolt.toml",
            "# Burn\nname = \"Bolt\"\nmana_cost = \"{R}\"\ntype_line = \"Instant\"\ncollector_number = \"001\"\n",
        ),
        ("angel.toml", "name = \"Angel\"\nmana_cost = \"{W}\"\ntype_line = \"Creature\"\n"),
    ]);
    let Plan::Rewrite(rewrites) = plan_texts(&set) else { panic!("expected rewrites") };
    assert_eq!(rewrites.len(), 2);
    assert_eq!(
        rewrites[0].text,
        "# Burn\nname = \"Bolt\"\nmana_cost = \"{R}\"\ntype_line = \"Instant\"\ncollector_number = \"002\"\n"
    );
    assert!(rewrites[1].text.contains("collector_number = \"001\""));

    // Once written, nothing changes.
    let done: Vec<(PathBuf, String)> = rewrites.into_iter().map(|r| (r.path, r.text)).collect();
    assert_eq!(plan_texts(&done), Plan::InOrder);
    let broken = texts(&[("a.toml", "name = \"A")]);
    assert_eq!(plan_texts(&broken), Plan::Unparsable(PathBuf::from("/set/card/a.toml")));
}

#[test]
fn the_same_cards_get_the_same_numbers_in_any_order() {
    // Two collaborators list the files in different orders (or edit
    // different cards); the numbers each file gets must match.
    let set = texts(&[
        ("a.toml", "name = \"Zap\"\nmana_cost = \"{U}\"\ntype_line = \"Instant\"\n"),
        ("b.toml", "name = \"Bear\"\nmana_cost = \"{1}{G}\"\ntype_line = \"Creature — Bear\"\n"),
        ("c.toml", "name = \"bear\"\nmana_cost = \"{1}{G}\"\ntype_line = \"Creature — Bear\"\n"),
        ("d.toml", "name = \"Bear\"\nmana_cost = \"{1}{G}\"\ntype_line = \"Creature — Bear\"\n"),
        ("e.toml", "name = \"Spirit\"\nlayout = \"token\"\ntype_line = \"Token Creature — Spirit\"\n"),
    ]);
    let result = |texts: &[(PathBuf, String)]| {
        let Plan::Rewrite(mut rewrites) = plan_texts(texts) else { panic!() };
        rewrites.sort_by(|a, b| a.path.cmp(&b.path));
        rewrites
    };
    let forwards = result(&set);
    let mut reversed = set.clone();
    reversed.reverse();
    assert_eq!(result(&reversed), forwards);
    let numbers: Vec<String> =
        forwards.iter().map(|r| Card::from_toml(&r.text).unwrap().collector_number.unwrap()).collect();
    assert_eq!(numbers, ["001", "002", "004", "003", "T1"]);
}

#[test]
fn changes_to_cards_are_relevant() {
    let root = std::path::Path::new("/set");
    let relevant = |path: &str| is_relevant(root, &[PathBuf::from(path)]);
    assert!(relevant("/set/card/bolt.toml"));
    assert!(!relevant("/set/set.toml"));
    assert!(relevant("/set/card"));
    assert!(!relevant("/set/card art/bolt.png"));
    assert!(!relevant("/set/print runs/first.toml"));
    assert!(!relevant("/set/lore/world.md"));
}

#[test]
fn renumbers_once_the_set_is_still() {
    let start = Instant::now();
    let ms = |n| start + Duration::from_millis(n);
    let mut still = Stillness::default();
    assert_eq!(still.wait(start), None);
    assert!(!still.take_due(ms(5000)));
    still.changed(ms(0));
    assert_eq!(still.wait(ms(500)), Some(Duration::from_millis(1000)));
    // Typing: each autosave starts the wait again.
    still.changed(ms(1000));
    assert!(!still.take_due(ms(1600)));
    still.changed(ms(2000));
    assert_eq!(still.wait(ms(2000)), Some(DELAY));
    // An event that arrives late doesn't shorten it.
    still.changed(ms(1200));
    assert!(!still.take_due(ms(3400)));
    assert!(still.take_due(ms(3500)));
    assert_eq!(still.wait(ms(3500)), None, "taken");
}

#[test]
fn writes_only_the_files_unchanged_since_the_plan() {
    let dir = tempfile::tempdir().unwrap();
    let cards = dir.path().join(crate::folders::CARDS_DIR);
    std::fs::create_dir_all(&cards).unwrap();
    for (file, name, number) in [("a.toml", "Zebra", "001"), ("b.toml", "Aardvark", "003"), ("c.toml", "Mole", "002")] {
        let text = format!("name = \"{name}\"\ntype_line = \"Creature\"\ncollector_number = \"{number}\"\n");
        std::fs::write(cards.join(file), text).unwrap();
    }
    let texts = card_texts(dir.path()).unwrap();
    assert_eq!(texts.len(), 3);
    let Plan::Rewrite(rewrites) = plan_texts(&texts) else { panic!("expected rewrites") };
    let mut planned: Vec<_> = rewrites.iter().map(|rewrite| rewrite.path.clone()).collect();
    planned.sort();
    assert_eq!(planned, [cards.join("a.toml"), cards.join("b.toml")]);
    // An edit to a.toml is written while the plan is made.
    let edited = "name = \"Zebra\"\ntype_line = \"Creature\"\ncollector_number = \"001\"\npower = \"2\"\n";
    std::fs::write(cards.join("a.toml"), edited).unwrap();
    let done = write(&rewrites, &texts);
    assert_eq!(done.written, [cards.join("b.toml")]);
    assert_eq!(done.skipped, [cards.join("a.toml")]);
    assert!(done.failed.is_empty());
    assert_eq!(std::fs::read_to_string(cards.join("a.toml")).unwrap(), edited, "the edit is kept");
    assert!(std::fs::read_to_string(cards.join("b.toml")).unwrap().contains("collector_number = \"001\""));
    // The next renumbering numbers it.
    let Plan::Rewrite(rewrites) = plan(dir.path()) else { panic!("a.toml still to number") };
    assert_eq!(rewrites.iter().map(|rewrite| rewrite.path.clone()).collect::<Vec<_>>(), [cards.join("a.toml")]);
}
