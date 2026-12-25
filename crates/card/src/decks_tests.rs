use super::*;

fn card(name: &str, types: &str) -> Card {
    Card { type_line: Some(types.into()), ..Card::named(name) }
}

fn cards() -> BTreeMap<String, Card> {
    BTreeMap::from([
        ("shock".to_owned(), card("Shock", "Instant")),
        ("red/bolt".to_owned(), card("Bolt", "Instant")),
        ("peak".to_owned(), card("Snowy Peak", "Basic Land — Mountain")),
        ("goblin".to_owned(), card("Goblin", "Token Creature — Goblin")),
        ("SWE:troll".to_owned(), card("Troll", "Creature — Troll")),
    ])
}

#[test]
fn a_line_is_a_count_and_a_card_id_with_an_optional_set_code() {
    let line = |text: &str| Line::parse(text).unwrap();
    assert_eq!(line("4 shock"), Line { count: 4, set: None, card: "shock".into() });
    assert_eq!(line(" 2x  red/bolt.toml "), Line { count: 2, set: None, card: "red/bolt".into() });
    assert_eq!(line("shock"), Line { count: 1, set: None, card: "shock".into() });
    assert_eq!(line("3 SWE:troll"), Line { count: 3, set: Some("SWE".into()), card: "troll".into() });
    assert_eq!(line("3 SWE:troll").key(), "SWE:troll");
    assert_eq!(Line::of("SWE:troll", 3), line("3 SWE:troll"));
    // A card whose id is a number still reads as a card.
    assert_eq!(line("42"), Line { count: 1, set: None, card: "42".into() });
    for bad in ["", "0 shock", "999 shock", "4 two words", "4 ../shock", "4 a\\b", "4 bad code:shock", "4 :shock"] {
        assert!(Line::parse(bad).is_err(), "{bad:?} read as a line");
    }
    assert_eq!(stem_for("shock"), "shock");
    assert_eq!(stem_for("SWE:red/troll"), "~set/SWE/red/troll");
}

#[test]
fn a_deck_file_round_trips_and_keeps_what_it_doesnt_know() {
    let text = r#"# my notes stay out of the way
name = "Burn"
main = ["4 shock", "oops two words", "2 shock", "1 SWE:troll"]
format = "pioneer"

[basics]
mountain = 20
"#;
    let deck = DeckFile::parse(text).unwrap();
    assert_eq!((deck.name.as_str(), deck.basics.counts()), ("Burn", [0, 0, 0, 20, 0]));
    let (lines, problems) = deck.lines(Part::Main);
    assert_eq!(lines, [Line::of("shock", 6), Line::of("SWE:troll", 1)]);
    assert_eq!(problems.len(), 1);
    assert_eq!((deck.main_count(), deck.sideboard_count()), (27, 0));
    let again = DeckFile::parse(&deck.to_toml()).unwrap();
    assert_eq!(again, deck);
    assert_eq!(again.extra["format"].as_str(), Some("pioneer"));
    assert!(deck.to_toml().starts_with("# A constructed deck"));
    assert!(DeckFile::parse("main = 3").is_err());
    assert!(DeckFile::parse("[basics]\nforest = 100000").is_err());
}

#[test]
fn editing_counts_keeps_the_order_and_merges_repeated_lines() {
    let mut deck = DeckFile::named("Burn");
    deck.main = vec!["2 shock".into(), "not a line at all".into(), "1 red/bolt".into(), "1 shock".into()];
    deck.add(Part::Main, "shock", 1);
    assert_eq!(deck.main, ["4 shock", "not a line at all", "1 red/bolt"]);
    deck.add(Part::Main, "red/bolt", -1);
    deck.add(Part::Main, "red/bolt", -1);
    assert_eq!(deck.main, ["4 shock", "not a line at all"]);
    deck.add(Part::Main, "SWE:troll", 2);
    deck.set_count(Part::Sideboard, "shock", 3);
    assert_eq!(deck.main.last().unwrap(), "2 SWE:troll");
    assert_eq!((deck.count_of(Part::Main, "SWE:troll"), deck.count_of(Part::Sideboard, "shock")), (2, 3));
    deck.set_count(Part::Main, "shock", u32::MAX);
    assert_eq!(deck.count_of(Part::Main, "shock"), MAX_COUNT);
}

#[test]
fn the_usual_limits_are_hints_and_a_finished_deck_has_none() {
    let cards = cards();
    let mut deck = DeckFile::named("Burn");
    deck.main = vec!["5 shock".into(), "30 peak".into(), "1 goblin".into(), "1 missing".into(), "4 SWE:troll".into()];
    deck.sideboard = vec!["16 red/bolt".into()];
    let hints = check(&deck, &cards);
    let has = |part: &str| hints.iter().any(|h| h.contains(part));
    assert!(has("5 copies of Shock") && has("16 copies of Bolt"), "{hints:?}");
    assert!(has("Goblin is a token") && has("No card \"missing\""), "{hints:?}");
    assert!(has("at least 60") && has("sideboard has 16"), "{hints:?}");
    assert!(!has("Snowy Peak") && !has("Troll"), "basics are unlimited and four copies are fine: {hints:?}");

    let mut fine = DeckFile::named("Burn");
    fine.main = vec!["4 shock".into(), "4 red/bolt".into(), "4 SWE:troll".into(), "28 peak".into()];
    fine.basics.mountain = 20;
    fine.sideboard = vec!["15 peak".into()];
    assert_eq!(check(&fine, &cards), Vec::<String>::new());
}

#[test]
fn a_deck_becomes_a_game_deck_with_its_basics_and_other_sets_cards() {
    let mut deck = DeckFile::named("Burn");
    deck.notes = " Race. ".into();
    deck.main = vec!["2 shock".into(), "1 SWE:troll".into()];
    deck.sideboard = vec!["1 red/bolt".into()];
    deck.basics.mountain = 2;
    let built = to_game_deck(&deck, &cards()).unwrap();
    assert_eq!(built.stems, ["shock", "shock", "~set/SWE/troll", "~basic/mountain", "~basic/mountain"]);
    assert_eq!((built.name.as_str(), built.brief.as_str(), built.cards.len()), ("Burn", "Race.", 3));
    assert_eq!(built.cards["~set/SWE/troll"].name, "Troll");
    // The table accepts it, synthetic stems and all.
    let seat = |deck| setup::Seat { name: "Ann".into(), control: crate::game::Control::Human, deck };
    let game = setup::new_game(1, 0, [seat(built.clone()), seat(built)], BTreeMap::new(), BTreeMap::new(), None, 0);
    let dir = tempfile::tempdir().unwrap();
    crate::game::store::save(dir.path(), &game.unwrap()).unwrap();

    deck.main.push("1 missing".into());
    assert!(to_game_deck(&deck, &cards()).is_err());
    assert!(to_game_deck(&DeckFile::named("Empty"), &cards()).is_err());
}

#[test]
fn decks_are_files_in_the_decks_folder() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    assert_eq!(stems(root), Vec::<String>::new());
    let mut deck = DeckFile::named("Red Burn!");
    deck.main = vec!["4 shock".into()];
    let stem = new_stem(root, &deck.name);
    write(root, &stem, &deck)?;
    assert_eq!(read(root, &stem)?, deck);
    assert_eq!(stems(root), [stem.clone()]);
    assert_eq!(stem_of(root, &path(root, &stem)), Some(stem.clone()));
    assert_eq!(stem_of(root, &root.join("card/shock.toml")), None);
    let second = new_stem(root, &deck.name);
    assert_ne!(second, stem, "a second deck of the same name needs its own file");
    assert!(!new_stem(root, "///").is_empty());
    for bad in ["", "..", "../x", "a/b", ".hidden", " x"] {
        assert!(read(root, bad).is_err() && write(root, bad, &deck).is_err(), "{bad:?} was taken as a file name");
    }
    std::fs::write(path(root, "broken"), "main = [")?;
    assert!(read(root, "broken").is_err());
    assert_eq!(stems(root).len(), 2, "a broken deck is still listed, so it can be opened and fixed");
    Ok(())
}

#[test]
fn a_pool_holds_the_home_sets_cards_plainly_and_other_sets_by_code() -> Result<()> {
    let (home, other) = (tempfile::tempdir()?, tempfile::tempdir()?);
    for (root, file, name) in [(home.path(), "shock", "Shock"), (other.path(), "troll", "Troll")] {
        std::fs::create_dir_all(root.join("card"))?;
        std::fs::write(root.join(format!("card/{file}.toml")), format!("name = \"{name}\"\n"))?;
    }
    let others = [("SWE".to_owned(), other.path().to_path_buf()), ("bad code".to_owned(), other.path().to_path_buf())];
    let both = pool(Some(home.path()), &others);
    assert_eq!(both.keys().collect::<Vec<_>>(), ["SWE:troll", "shock"]);
    assert_eq!(pool(None, &others).keys().collect::<Vec<_>>(), ["SWE:troll"]);
    Ok(())
}

fn costed(name: &str, cost: &str, types: &str) -> Card {
    Card { mana_cost: Some(cost.into()), ..card(name, types) }
}

/// A pool of other sets' cards, as the Play library's decks name them.
fn library_cards() -> BTreeMap<String, Card> {
    BTreeMap::from([
        ("SWE:shock".to_owned(), costed("Shock", "{R}", "Instant")),
        ("SWE:troll".to_owned(), costed("Troll", "{3}{G}", "Creature — Troll")),
        ("SWE:giant".to_owned(), costed("Giant", "{5}{R}{R}", "Creature — Giant")),
        ("NOR:owl".to_owned(), costed("Owl", "{1}{U}", "Creature — Bird")),
        ("NOR:peak".to_owned(), card("Snowy Peak", "Land")),
    ])
}

fn library_deck() -> DeckFile {
    let mut deck = DeckFile::named("Trolls");
    deck.main = vec!["4 SWE:troll".into(), "4 SWE:shock".into(), "2 NOR:owl".into(), "4 NOR:peak".into()];
    deck.sideboard = vec!["2 SWE:giant".into()];
    deck.basics.mountain = 8;
    deck
}

fn keys(columns: &[Vec<Slot>]) -> Vec<Vec<String>> {
    let name = |slot: &Slot| match slot {
        Slot::Card(key) => key.clone(),
        Slot::Basic(index) => basic_name(*index).to_owned(),
    };
    columns.iter().map(|col| col.iter().map(name).collect()).collect()
}

#[test]
fn an_old_deck_file_without_a_layout_reads_and_writes_as_before() {
    let text = "name = \"Burn\"\nmain = [\"4 SWE:shock\"]\nformat = \"pioneer\"\n\n[basics]\nmountain = 20\n";
    let deck = DeckFile::parse(text).unwrap();
    assert!(deck.layout.is_empty());
    let written = deck.to_toml();
    assert!(!written.contains("layout"), "{written}");
    assert_eq!(DeckFile::parse(&written).unwrap(), deck);
    // Shown, it is by mana cost in both areas.
    let shown = deck.shown_layout(&library_cards());
    assert_eq!((shown.main.sort, shown.sideboard.sort), (Sort::Cost, Sort::Cost));
    assert_eq!(keys(&shown.main.columns), [vec!["SWE:shock"], vec!["Mountain"]]);
}

#[test]
fn a_custom_layout_round_trips_with_what_it_doesnt_know() {
    let text = r#"name = "Trolls"
main = ["4 SWE:troll", "4 SWE:shock"]
sideboard = ["2 SWE:giant"]
format = "pioneer"

[basics]
mountain = 8

[layout]
zoom = 2

[layout.main]
sort = "custom"
stacked = true
columns = [["SWE:shock", { basic = "mountain" }], [], ["SWE:troll"]]

[layout.sideboard]
sort = "color"
"#;
    let deck = DeckFile::parse(text).unwrap();
    assert_eq!(deck.layout.main.sort, Sort::Custom);
    assert_eq!(keys(&deck.layout.main.columns), [vec!["SWE:shock", "Mountain"], vec![], vec!["SWE:troll"]]);
    assert_eq!(deck.layout.sideboard.sort, Sort::Color);
    let written = deck.to_toml();
    assert!(written.contains("{ basic = \"Mountain\" }"), "{written}");
    let again = DeckFile::parse(&written).unwrap();
    assert_eq!(again, deck, "{written}");
    assert_eq!(again.extra["format"].as_str(), Some("pioneer"));
    for unknown in ["zoom = 2", "stacked = true"] {
        assert!(written.contains(unknown), "{unknown} was lost: {written}");
    }
}

#[test]
fn a_layout_that_names_cards_the_deck_doesnt_hold_is_repaired_never_an_error() {
    let text = r#"name = "Trolls"
main = ["4 SWE:troll", "4 SWE:shock", "oops two words"]

[layout.main]
sort = "custom"
columns = [["SWE:gone", "SWE:shock", "SWE:shock", 7, "4 SWE:troll", { basic = "Wastes" }, { basic = "Forest" }], "not a column", [[]]]

[layout.sideboard]
sort = "sideways"
columns = [["SWE:shock"]]
"#;
    let deck = DeckFile::parse(text).unwrap();
    let shown = deck.shown_layout(&library_cards());
    // The deck holds shock (once) and troll; troll and the bad entries were
    // left out where they were written, so troll is placed anew.
    assert_eq!(keys(&shown.main.columns), [vec!["SWE:shock", "SWE:troll"], vec![]]);
    assert_eq!(shown.sideboard.sort, Sort::Cost, "an unknown sort is by mana cost");
    assert!(shown.sideboard.columns.is_empty(), "the sideboard holds nothing");
    for broken in ["layout = 3", "[layout]\nmain = \"x\"", "[layout.main]\ncolumns = 4\nsort = 5"] {
        let deck = DeckFile::parse(&format!("main = [\"1 SWE:shock\"]\n{broken}")).unwrap();
        assert_eq!(keys(&deck.shown_layout(&library_cards()).main.columns), [vec!["SWE:shock"]], "{broken}");
    }
    // More than MAX_COLUMNS columns: the rest join the last.
    let mut wide = library_deck();
    wide.layout.main.sort = Sort::Custom;
    wide.layout.main.columns = (0..20).map(|_| Vec::new()).collect();
    wide.layout.main.columns[19] = vec![Slot::Card("SWE:troll".into())];
    let shown = wide.shown_layout(&library_cards());
    assert_eq!(shown.main.columns.len(), MAX_COLUMNS);
    assert_eq!(shown.main.columns[MAX_COLUMNS - 1][0], Slot::Card("SWE:troll".into()));
}

#[test]
fn sorting_lays_areas_out_and_the_lists_follow_the_columns() {
    let cards = library_cards();
    let mut deck = library_deck();
    deck.repair_layout(&cards);
    assert!(deck.layout.is_empty(), "a sorted layout keeps no columns");
    assert_eq!(deck.main, ["4 SWE:shock", "2 NOR:owl", "4 SWE:troll", "4 NOR:peak"], "by mana cost");
    let shown = deck.shown_layout(&cards);
    let headings: Vec<String> =
        shown.main.columns.iter().map(|col| heading(Sort::Cost, &col[0], &cards).unwrap()).collect();
    assert_eq!(headings, ["1", "2", "4", "Lands"]);
    assert_eq!(keys(&shown.main.columns)[3], ["NOR:peak", "Mountain"], "added basics after the other lands");

    deck.sort_area(Part::Main, Sort::Color, &cards);
    let shown = deck.shown_layout(&cards);
    let headings: Vec<String> =
        shown.main.columns.iter().map(|col| heading(Sort::Color, &col[0], &cards).unwrap()).collect();
    assert_eq!(headings, ["Blue", "Red", "Green", "Lands"]);
    assert_eq!(deck.main, ["2 NOR:owl", "4 SWE:shock", "4 SWE:troll", "4 NOR:peak"]);
    assert_eq!(deck.layout.main.sort, Sort::Color);
    assert!(deck.to_toml().contains("sort = \"color\""));

    // A card the pool doesn't have sorts last, under its own heading.
    deck.add(Part::Main, "DAN:gone", 1);
    deck.repair_layout(&cards);
    let shown = deck.shown_layout(&cards);
    let last = shown.main.columns.last().unwrap();
    assert_eq!(heading(Sort::Color, &last[0], &cards).as_deref(), Some("Not in the pool"));
}

#[test]
fn a_drag_makes_an_area_custom_and_survives_saving_and_reading_again() -> Result<()> {
    let cards = library_cards();
    let mut deck = library_deck();
    deck.repair_layout(&cards);
    // Shock to the bottom of the troll column, and troll to a new column.
    let (shock, troll) = (Slot::Card("SWE:shock".into()), Slot::Card("SWE:troll".into()));
    deck.place(Part::Main, &shock, 2, usize::MAX, &cards)?;
    assert_eq!(deck.layout.main.sort, Sort::Custom);
    assert_eq!(deck.layout.sideboard.sort, Sort::Cost, "only the area dragged in");
    deck.place(Part::Main, &troll, 4, 0, &cards)?;
    let expected = [vec!["NOR:owl"], vec!["SWE:shock"], vec!["NOR:peak", "Mountain"], vec!["SWE:troll"]];
    // The emptied first column stays, so the list keeps the area's order.
    assert_eq!(keys(&deck.layout.main.columns)[1..], expected);
    assert_eq!(deck.main, ["2 NOR:owl", "4 SWE:shock", "4 NOR:peak", "4 SWE:troll"]);

    let dir = tempfile::tempdir()?;
    write(dir.path(), "trolls", &deck)?;
    let again = read(dir.path(), "trolls")?;
    assert_eq!(again, deck);
    assert_eq!(again.shown_layout(&cards), deck.shown_layout(&cards));

    // Sorting again forgets the columns.
    deck.sort_area(Part::Main, Sort::Cost, &cards);
    assert!(deck.layout.is_empty());
    Ok(())
}

#[test]
fn dropping_copies_adds_moves_one_and_lands_where_dropped() -> Result<()> {
    let cards = library_cards();
    let mut deck = library_deck();
    deck.repair_layout(&cards);
    let (giant, troll) = (Slot::Card("SWE:giant".into()), Slot::Card("SWE:troll".into()));
    // From the pool, without a place: one more, where the sort puts it.
    deck.drop_copy(None, &giant, Part::Main, None, &cards)?;
    assert_eq!(deck.count_of(Part::Main, "SWE:giant"), 1);
    assert_eq!(deck.layout.main.sort, Sort::Cost);
    // From the sideboard to the first column of the main deck: one copy
    // moves, and lands there, though the sort put it elsewhere.
    deck.drop_copy(Some(Part::Sideboard), &giant, Part::Main, Some((0, 0)), &cards)?;
    assert_eq!((deck.count_of(Part::Main, "SWE:giant"), deck.count_of(Part::Sideboard, "SWE:giant")), (2, 1));
    assert_eq!(deck.layout.main.sort, Sort::Custom);
    assert_eq!(deck.layout.main.columns[0][0], giant);
    // A troll to the sideboard's new column: a stack of its own there.
    deck.drop_copy(Some(Part::Main), &troll, Part::Sideboard, Some((5, 0)), &cards)?;
    assert_eq!((deck.count_of(Part::Main, "SWE:troll"), deck.count_of(Part::Sideboard, "SWE:troll")), (3, 1));
    assert_eq!(keys(&deck.layout.sideboard.columns), [vec!["SWE:giant"], vec!["SWE:troll"]]);
    // Added basics stay in the main deck; within an area a drop moves.
    assert!(deck.drop_copy(Some(Part::Main), &Slot::Basic(3), Part::Sideboard, None, &cards).is_err());
    deck.drop_copy(Some(Part::Main), &Slot::Basic(3), Part::Main, Some((0, 0)), &cards)?;
    assert_eq!(deck.layout.main.columns[0][0], Slot::Basic(3));
    assert_eq!(deck.basics.mountain, 8);
    // The last copy moved out takes its stack along.
    deck.drop_copy(Some(Part::Sideboard), &giant, Part::Main, None, &cards)?;
    assert!(deck.layout.sideboard.find(&giant).is_none());
    assert_eq!(deck.stack_count(Part::Main, &giant), 3);
    deck.add_slot(Part::Main, &Slot::Basic(3), -1);
    assert_eq!(deck.stack_count(Part::Main, &Slot::Basic(3)), 7);
    Ok(())
}

#[test]
fn suggested_lands_fill_the_deck_to_sixty_by_its_colored_mana_symbols() {
    let mut cards = library_cards();
    cards.insert("NOR:grove".into(), card("Grove", "Land — Forest"));
    cards.insert("NOR:rune".into(), costed("Rune", "{2}", "Artifact"));
    let mut deck = DeckFile::named("Gruul");
    // Shock asks for {R} four times, Troll for {G} twelve times; the
    // Groves already make green.
    deck.main = vec!["4 SWE:shock".into(), "12 SWE:troll".into(), "4 NOR:grove".into(), "16 DAN:gone".into()];
    deck.basics.island = 3;
    let basics = suggest_basics(&deck, &cards, MIN_MAIN);
    assert_eq!(basics.total(), 60 - 36, "fills the main deck to sixty");
    let [w, u, b, r, g] = basics.counts();
    assert_eq!((w, u, b), (0, 0, 0), "only colors the spells ask for");
    assert!(r >= 1 && g > r, "red gets a source first, green the most: {r} {g}");
    // A colorless deck keeps its basics; a full one needs none.
    let mut colorless = DeckFile::named("Robots");
    colorless.main = vec!["20 NOR:rune".into()];
    colorless.basics.plains = 2;
    assert_eq!(suggest_basics(&colorless, &cards, MIN_MAIN).plains, 2);
    deck.main.push("30 NOR:peak".into());
    assert_eq!(suggest_basics(&deck, &cards, MIN_MAIN).total(), 0);
}
