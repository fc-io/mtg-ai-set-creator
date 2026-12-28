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
    assert_eq!(stems(root), std::slice::from_ref(&stem));
    assert_eq!(stem_of(root, &path(root, &stem)), Some(stem.clone()));
    assert_eq!(stem_of(root, &root.join("card/shock.toml")), None);
    let second = new_stem(root, &deck.name);
    assert_ne!(second, stem, "a second deck of the same name needs its own file");
    assert!(!new_stem(root, "///").is_empty());
    for bad in ["", "..", "../x", "a//b", "a/../b", "/a", "a/", ".git/b", "con/b", ".hidden", " x"] {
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
pub(super) fn library_cards() -> BTreeMap<String, Card> {
    BTreeMap::from([
        ("SWE:shock".to_owned(), costed("Shock", "{R}", "Instant")),
        ("SWE:troll".to_owned(), costed("Troll", "{3}{G}", "Creature — Troll")),
        ("SWE:giant".to_owned(), costed("Giant", "{5}{R}{R}", "Creature — Giant")),
        ("NOR:owl".to_owned(), costed("Owl", "{1}{U}", "Creature — Bird")),
        ("NOR:peak".to_owned(), card("Snowy Peak", "Land")),
    ])
}

pub(super) fn library_deck() -> DeckFile {
    let mut deck = DeckFile::named("Trolls");
    deck.main = vec!["4 SWE:troll".into(), "4 SWE:shock".into(), "2 NOR:owl".into(), "4 NOR:peak".into()];
    deck.sideboard = vec!["2 SWE:giant".into()];
    deck.basics.mountain = 8;
    deck
}

pub(super) fn name(slot: &Slot) -> String {
    match slot {
        Slot::Card(key) => key.clone(),
        Slot::Basic(index) => basic_name(*index).to_owned(),
    }
}

/// Each column's cards, copies side by side named once.
pub(super) fn keys(columns: &[Vec<Slot>]) -> Vec<Vec<String>> {
    let piles = |col: &Vec<Slot>| col.chunk_by(|a, b| a == b).map(|pile| name(&pile[0])).collect();
    columns.iter().map(piles).collect()
}

/// Each column's piles as "3 SWE:shock".
pub(super) fn piles(columns: &[Vec<Slot>]) -> Vec<Vec<String>> {
    let pile = |pile: &[Slot]| format!("{} {}", pile.len(), name(&pile[0]));
    columns.iter().map(|col| col.chunk_by(|a, b| a == b).map(pile).collect()).collect()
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
    assert_eq!(piles(&shown.main.columns), [["4 SWE:shock"], ["8 Mountain"], ["8 Mountain"], ["4 Mountain"]]);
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
    assert_eq!(shown.sideboard.sort, Sort::Custom, "a sort this version doesn't know shows as arranged by hand");
    assert!(shown.sideboard.columns.iter().all(Vec::is_empty), "the sideboard holds nothing");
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
    assert_eq!(headings, ["1", "2", "4", "Lands", "Lands"]);
    assert_eq!(keys(&shown.main.columns)[3..], [["NOR:peak"], ["Mountain"]], "basics after the other lands");

    deck.sort_area(Part::Main, Sort::Color, &cards);
    let shown = deck.shown_layout(&cards);
    let headings: Vec<String> =
        shown.main.columns.iter().map(|col| heading(Sort::Color, &col[0], &cards).unwrap()).collect();
    assert_eq!(headings, ["Blue", "Red", "Green", "Lands", "Lands"]);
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
    // The Shocks to the bottom of the troll column, and the Trolls to a new
    // column, one by one.
    let (shock, troll) = (Slot::Card("SWE:shock".into()), Slot::Card("SWE:troll".into()));
    for _ in 0..4 {
        deck.place(Part::Main, (&shock, 0), 2, usize::MAX, &cards)?;
    }
    assert_eq!(deck.layout.main.sort, Sort::Custom);
    assert_eq!(deck.layout.sideboard.sort, Sort::Cost, "only the area dragged in");
    for _ in 0..4 {
        deck.place(Part::Main, (&troll, 0), 5, 0, &cards)?;
    }
    let expected = [["NOR:owl"], ["SWE:shock"], ["NOR:peak"], ["Mountain"], ["SWE:troll"]];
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
    deck.drop_copy(None, (&giant, 0), Part::Main, None, &cards)?;
    assert_eq!(deck.count_of(Part::Main, "SWE:giant"), 1);
    assert_eq!(deck.layout.main.sort, Sort::Cost);
    // From the sideboard to the first column of the main deck: one copy
    // moves, and lands there, though the sort put it elsewhere.
    deck.drop_copy(Some(Part::Sideboard), (&giant, 0), Part::Main, Some((0, 0)), &cards)?;
    assert_eq!((deck.count_of(Part::Main, "SWE:giant"), deck.count_of(Part::Sideboard, "SWE:giant")), (2, 1));
    assert_eq!(deck.layout.main.sort, Sort::Custom);
    assert_eq!(deck.layout.main.columns[0][0], giant);
    // A troll to the sideboard's new column: a stack of its own there.
    deck.drop_copy(Some(Part::Main), (&troll, 0), Part::Sideboard, Some((5, 0)), &cards)?;
    assert_eq!((deck.count_of(Part::Main, "SWE:troll"), deck.count_of(Part::Sideboard, "SWE:troll")), (3, 1));
    assert_eq!(keys(&deck.layout.sideboard.columns), [vec!["SWE:giant"], vec!["SWE:troll"]]);
    // An added basic moves one copy to another part, as a card does;
    // within an area a drop moves the stack.
    deck.drop_copy(Some(Part::Main), (&Slot::Basic(3), 0), Part::Sideboard, None, &cards)?;
    assert_eq!((deck.basics.mountain, deck.side_basics.mountain), (7, 1));
    deck.drop_copy(Some(Part::Sideboard), (&Slot::Basic(3), 0), Part::Main, None, &cards)?;
    deck.drop_copy(Some(Part::Main), (&Slot::Basic(3), 0), Part::Main, Some((0, 0)), &cards)?;
    assert_eq!(deck.layout.main.columns[0][0], Slot::Basic(3));
    assert_eq!((deck.basics.mountain, deck.side_basics.mountain), (8, 0));
    // The last copy moved out takes its stack along.
    deck.drop_copy(Some(Part::Sideboard), (&giant, 0), Part::Main, None, &cards)?;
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

#[test]
fn a_deck_never_gets_a_windows_device_name_as_its_file_name() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let deck = DeckFile::named("Con");
    for device in ["con", "CON", "Nul", "prn", "aux", "com1", "LPT9", "con.backup", "nul "] {
        assert!(write(root, device, &deck).is_err(), "{device:?} was taken as a file name");
        assert!(read(root, device).is_err(), "{device:?} was read");
    }
    // Names that only start like one are fine.
    for fine in ["console", "com10", "com", "nul_2", "aux_deck"] {
        write(root, fine, &deck)?;
    }
    assert_eq!(new_stem(root, "Con"), "con_deck");
    assert_eq!(new_stem(root, "COM1"), "com1_deck");
    assert_eq!(new_stem(root, "Nul"), "nul_deck");
    Ok(())
}

#[test]
fn a_newer_builds_sort_and_slots_survive_this_version_saving_the_deck() -> Result<()> {
    let text = r#"name = "Trolls"
main = ["4 SWE:troll", "4 SWE:shock"]

[layout.main]
sort = "rarity"
columns = [["SWE:shock", { group = "Burn" }, "SWE:troll"], [7, { basic = "Wastes" }]]
"#;
    let cards = library_cards();
    let mut deck = DeckFile::parse(text)?;
    assert_eq!(deck.layout.main.sort, Sort::Custom, "shown as arranged by hand");
    assert_eq!(keys(&deck.shown_layout(&cards).main.columns), [vec!["SWE:shock", "SWE:troll"], vec![]]);
    assert_eq!(DeckFile::parse(&deck.to_toml())?, deck);
    let columns = |deck: &DeckFile| -> Result<(toml::Value, toml::Value)> {
        let table: toml::Table = deck.to_toml().parse()?;
        let main = &table["layout"]["main"];
        Ok((main["sort"].clone(), main.get("columns").cloned().unwrap_or(toml::Value::Array(vec![]))))
    };
    // Edits that don't arrange this area keep the sort and the slots in place.
    deck.drop_copy(None, (&Slot::Card("NOR:owl".into()), 0), Part::Main, None, &cards)?;
    deck.drop_copy(None, (&Slot::Card("SWE:giant".into()), 0), Part::Sideboard, None, &cards)?;
    let expected: toml::Table =
        r#"columns = [["SWE:shock", { group = "Burn" }, "SWE:troll", "NOR:owl"], [7, { basic = "Wastes" }]]"#
            .parse()?;
    assert_eq!(columns(&deck)?, (toml::Value::from("rarity"), expected["columns"].clone()));
    // Arranged here, it is this version's custom order, the slots still in place.
    deck.place(Part::Main, (&Slot::Card("NOR:owl".into()), 0), 0, 0, &cards)?;
    let expected: toml::Table =
        r#"columns = [["NOR:owl", { group = "Burn" }, "SWE:shock", "SWE:troll"], [7, { basic = "Wastes" }]]"#
            .parse()?;
    assert_eq!(columns(&deck)?, (toml::Value::from("custom"), expected["columns"].clone()));
    // Sorted here, the arrangement and what this version didn't know go.
    deck.sort_area(Part::Main, Sort::Cost, &cards);
    assert!(deck.layout.is_empty() && !deck.to_toml().contains("Burn"), "{}", deck.to_toml());
    Ok(())
}

#[test]
fn a_deck_of_the_most_lines_is_counted_laid_out_and_checked_in_linear_time() {
    // As many lines as a list may have, each its own card, and a few
    // repeated: what the builder works out each time such a deck changes.
    let mut cards = BTreeMap::new();
    let mut deck = DeckFile::named("Pile");
    for n in 0..MAX_LINES {
        let key = format!("SWE:card{n}");
        cards.insert(key.clone(), costed(&format!("Card {n}"), "{1}{R}", "Creature — Goblin"));
        deck.main.push(format!("1 {key}"));
        if n % 5 == 0 {
            deck.sideboard.push(format!("1 {key}"));
        }
    }
    deck.sideboard.extend((0..MAX_LINES - deck.sideboard.len()).map(|n| format!("1 SWE:card{}", n % 10)));
    deck.sort_area(Part::Main, Sort::Custom, &cards);
    let clock = std::time::Instant::now();
    for round in 0..10u32 {
        let counts = Counts::of(&deck);
        let shown = deck.shown_layout(&cards);
        let stacks: u32 = shown.main.columns.iter().flatten().map(|slot| counts.stack(Part::Main, slot)).sum();
        let held: u32 = cards.keys().map(|key| counts.get(Part::Main, key) + counts.get(Part::Sideboard, key)).sum();
        assert_eq!((stacks, held), (500 + round, 1000 + round));
        assert!(check(&deck, &cards).iter().any(|hint| hint.contains("sideboard has 500")));
        deck.add(Part::Main, &format!("SWE:card{round}"), 1);
        deck.repair_layout(&cards);
    }
    assert_eq!(deck.counts(Part::Sideboard)["SWE:card3"], 40, "repeated lines add up");
    let took = clock.elapsed();
    assert!(took < std::time::Duration::from_secs(1), "ten rounds took {took:?}");
}

#[test]
fn every_section_sorts_by_mana_value_or_color_and_keeps_forced_columns() -> Result<()> {
    let cards = library_cards();
    let mut deck = library_deck();
    deck.interest = vec!["1 SWE:giant".into(), "2 NOR:owl".into(), "1 SWE:shock".into()];
    deck.repair_layout(&cards);
    // By mana value: a column per value, lands last.
    let shown = deck.shown_layout(&cards);
    assert_eq!(keys(&shown.interest.columns), [vec!["SWE:shock"], vec!["NOR:owl"], vec!["SWE:giant"]]);
    // By color: blue, then red.
    deck.sort_area(Part::Interest, Sort::Color, &cards);
    let shown = deck.shown_layout(&cards);
    assert_eq!(keys(&shown.interest.columns), [vec!["NOR:owl"], vec!["SWE:shock", "SWE:giant"]], "by mana value");
    assert_eq!(heading(Sort::Color, &shown.interest.columns[0][0], &cards).as_deref(), Some("Blue"));
    // Forced columns: arranged by hand, kept through a write and a read.
    deck.place(Part::Interest, (&Slot::Card("SWE:shock".into()), 0), 0, 0, &cards)?;
    assert_eq!(deck.layout.interest.sort, Sort::Custom);
    let again = DeckFile::parse(&deck.to_toml())?;
    assert_eq!(keys(&again.shown_layout(&cards).interest.columns), [vec!["SWE:shock", "NOR:owl"], vec!["SWE:giant"]]);
    // A new card in a forced-column area joins the last column with a spell.
    let mut more = again.clone();
    more.add(Part::Interest, "SWE:troll", 1);
    more.repair_layout(&cards);
    assert_eq!(keys(&more.layout.interest.columns)[1], ["SWE:giant", "SWE:troll"]);
    assert!(deck.to_toml().contains("[layout.interest]"), "{}", deck.to_toml());
    // The lists are what the deck holds: the layout never changes them.
    assert_eq!(again.part_count(Part::Interest), 4);
    Ok(())
}

#[test]
fn a_free_area_keeps_each_card_where_it_was_put_and_reads_back() -> Result<()> {
    let cards = library_cards();
    let mut deck = library_deck();
    deck.repair_layout(&cards);
    let (shock, troll) = (Slot::Card("SWE:shock".into()), Slot::Card("SWE:troll".into()));
    // Going free, every card starts where its column showed it.
    deck.arrange(Part::Main, Some(Sort::Custom), Some(Spread::Free), None, &cards);
    let shown = deck.shown_layout(&cards);
    assert_eq!(shown.main.places.len(), 22, "fourteen cards and the Mountains");
    assert_eq!(shown.main.place_of(&shock), Some((0., 24.)), "Shock tops the first column");
    assert_eq!(shown.main.place_of(&Slot::Card("NOR:owl".into())), Some((173., 24.)), "the Owl the second");
    // Moved anywhere: kept, written and read back.
    deck.place_free(Some(Part::Main), (&shock, 0), Part::Main, (412.4, 87.6), &cards)?;
    let text = deck.to_toml();
    assert!(text.contains("sort = \"free\"") && text.contains("x = 412"), "{text}");
    let again = DeckFile::parse(&text)?;
    assert_eq!(again.shown_layout(&cards).main.places.last(), Some(&(shock, 412.4, 87.6)));
    assert_eq!(again.main, deck.main, "the lists stay as they were");
    // From another part, or the overview, a copy comes along.
    deck.place_free(Some(Part::Sideboard), (&Slot::Card("SWE:giant".into()), 0), Part::Main, (10., 300.), &cards)?;
    assert_eq!((deck.count_of(Part::Main, "SWE:giant"), deck.count_of(Part::Sideboard, "SWE:giant")), (1, 1));
    deck.place_free(None, (&troll, 0), Part::Main, (-50., 1e9), &cards)?;
    assert_eq!(deck.count_of(Part::Main, "SWE:troll"), 5);
    let (last, x, y) = deck.shown_layout(&cards).main.places.last().cloned().unwrap();
    assert_eq!(last, troll);
    assert_eq!((x, y), (-50., 20_000.), "left of the area as it was put, and no farther than a place goes");
    // A card added otherwise goes on a row of its own below the rest.
    deck.add(Part::Main, "NOR:owl", 0);
    deck.drop_copy(None, (&Slot::Card("SWE:giant".into()), 0), Part::Main, None, &cards)?;
    deck.set_count(Part::Main, "NOR:owl", 0);
    deck.repair_layout(&cards);
    let places = deck.shown_layout(&cards).main.places;
    assert!(!places.iter().any(|(slot, ..)| *slot == Slot::Card("NOR:owl".into())), "a stack gone takes its place");
    // Sorting again leaves the free places behind.
    deck.sort_area(Part::Main, Sort::Cost, &cards);
    assert!(!deck.to_toml().contains("places"));
    Ok(())
}

#[test]
fn every_section_takes_added_basics_and_only_the_main_deck_plays_them() -> Result<()> {
    let cards = library_cards();
    let mut deck = library_deck();
    deck.add_slot(Part::Sideboard, &Slot::Basic(0), 2);
    deck.add_slot(Part::Interest, &Slot::Basic(4), 1);
    deck.add_slot(Part::Interest, &Slot::Basic(4), -3);
    deck.add_slot(Part::Interest, &Slot::Basic(1), 1);
    assert_eq!((deck.side_basics.plains, deck.interest_basics.forest, deck.interest_basics.island), (2, 0, 1));
    assert_eq!((deck.sideboard_count(), deck.part_count(Part::Interest)), (4, 1));
    let text = deck.to_toml();
    assert!(text.contains("[sideboard_basics]") && text.contains("[interest_basics]"), "{text}");
    let again = DeckFile::parse(&text)?;
    assert_eq!(again, deck);
    let counts = Counts::of(&again);
    assert_eq!((counts.stack(Part::Sideboard, &Slot::Basic(0)), counts.stack(Part::Main, &Slot::Basic(0))), (2, 0));
    let mut layout = again.clone();
    layout.repair_layout(&cards);
    assert!(layout.layout.sideboard.columns.is_empty(), "a sorted area keeps no columns");
    assert!(layout.shown_layout(&cards).sideboard.find(&Slot::Basic(0)).is_some());
    // Only the main deck's basics are shuffled up.
    assert_eq!(to_game_deck(&again, &cards)?.stems.len(), deck.main_count());
    Ok(())
}

/// Checks `text` against the pinned file `name` in `src/`, or writes it
/// with `UPDATE_PINS=1`: what a deck's layout saves and shows, kept as it
/// was before the deck builders shared their columns.
fn pinned(name: &str, text: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join(name);
    if std::env::var_os("UPDATE_PINS").is_some() {
        std::fs::write(&path, text).unwrap();
    }
    let want = std::fs::read_to_string(&path).unwrap();
    assert!(want == text, "{name} changed; got:\n{text}");
}

/// Each section's columns (or places) as keys, with each column's heading.
fn shown_text(deck: &DeckFile, cards: &BTreeMap<String, Card>) -> String {
    let shown = deck.shown_layout(cards);
    let mut out = String::new();
    for part in Part::ALL {
        let area = shown.area(part);
        out.push_str(&format!(
            "{part:?} ({})\n",
            if area.is_free() { "Free".into() } else { format!("{:?}", area.sort) }
        ));
        for col in &area.columns {
            let head = col.first().and_then(|s| heading(area.sort, s, cards)).unwrap_or_else(|| "-".into());
            let stacks: Vec<String> =
                col.chunk_by(|a, b| a == b).map(|pile| format!("{}×{}", name(&pile[0]), pile.len())).collect();
            out.push_str(&format!("  [{head}] {}\n", stacks.join(" | ")));
        }
        for pile in area.places.chunk_by(|a, b| a.0 == b.0) {
            let (slot, x, y) = &pile[0];
            out.push_str(&format!("  @{x},{y} {}\n", name(slot)));
        }
    }
    out
}

#[test]
fn sorts_drags_basics_and_the_saved_layout_are_as_pinned() -> Result<()> {
    let mut cards = library_cards();
    cards.insert("SWE:zap".into(), costed("Zap", "{R}", "Instant"));
    cards.insert("SWE:aard".into(), costed("aardvark", "{R}", "Creature — Aardvark"));
    cards.insert("NOR:gold".into(), costed("Gold", "{W}{U}", "Creature — Sphinx"));
    cards.insert("NOR:rock".into(), costed("Rock", "{2}", "Artifact"));
    let mut deck = library_deck();
    for key in ["SWE:zap", "SWE:aard", "NOR:gold", "NOR:rock"] {
        deck.add(Part::Main, key, 2);
    }
    deck.add(Part::Main, "SWE:lost", 1);
    deck.basics.island = 2;
    deck.add(Part::Sideboard, "NOR:rock", 1);
    deck.add_slot(Part::Sideboard, &Slot::Basic(0), 1);
    deck.interest = vec!["1 NOR:owl".into(), "1 SWE:shock".into()];
    deck.repair_layout(&cards);
    let mut out = format!("# by cost\n{}", shown_text(&deck, &cards));
    for part in Part::ALL {
        deck.sort_area(part, Sort::Color, &cards);
    }
    out.push_str(&format!("# by color\n{}", shown_text(&deck, &cards)));
    deck.place(Part::Main, (&Slot::Basic(3), 0), 0, 0, &cards)?;
    deck.drop_copy(Some(Part::Main), (&Slot::Card("SWE:shock".into()), 0), Part::Sideboard, Some((0, 0)), &cards)?;
    deck.drop_copy(None, (&Slot::Card("SWE:giant".into()), 0), Part::Main, Some((9, 0)), &cards)?;
    deck.place_free(Some(Part::Main), (&Slot::Card("NOR:owl".into()), 0), Part::Interest, (300., 40.), &cards)?;
    out.push_str(&format!("# dragged\n{}", shown_text(&deck, &cards)));
    deck.add(Part::Main, "SWE:troll", 1);
    deck.add(Part::Main, "NOR:peak", -4);
    deck.basics.forest = 3;
    deck.repair_layout(&cards);
    out.push_str(&format!("# added\n{}", shown_text(&deck, &cards)));
    let text = deck.to_toml();
    out.push_str(&format!("# saved\n{text}"));
    pinned("decks_layout_pinned.txt", &out);
    let again = DeckFile::parse(&text)?;
    assert_eq!(again, deck);
    assert_eq!(shown_text(&again, &cards), shown_text(&deck, &cards));
    Ok(())
}

#[test]
fn a_free_place_is_kept_to_the_tenth_of_a_point() {
    let mut deck = DeckFile::parse("name = \"Free\"\nmain = [\"2 SWE:shock\"]\n").unwrap();
    let cards = BTreeMap::new();
    let shock = Slot::Card("SWE:shock".into());
    deck.place_free(Some(Part::Main), (&shock, 0), Part::Main, (717.4, 243.), &cards).unwrap();
    // One a hair from its pile isn't of it.
    deck.place_free(Some(Part::Main), (&shock, 0), Part::Main, (717.6, 261.), &cards).unwrap();
    let text = deck.to_toml();
    assert!(text.contains("x = 717.4\ny = 243\n"), "{text}");
    assert_eq!(DeckFile::parse(&text).unwrap().shown_layout(&cards).main.places, deck.shown_layout(&cards).main.places);
}
