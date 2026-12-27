//! Formats: their `format.toml`, folders, names and decks.
use super::*;
use crate::decks::Part;

/// A library knowing SWE and NOR, each with a card.
fn with_sets() -> (tempfile::TempDir, Library) {
    let (dir, library) = library();
    let swe =
        make_set(&dir.path().join("swe"), "Swedish Tales", "SWE", "", &[("shock", card("Shock", "Instant", "{R}"))]);
    let nor = make_set(&dir.path().join("nor"), "Norse", "NOR", "", &[("troll", card("Troll", "Creature", "{B}"))]);
    library.register(&[candidate(&swe, "Swedish Tales", "SWE"), candidate(&nor, "Norse", "NOR")]).unwrap();
    (dir, library)
}

#[test]
fn a_format_toml_round_trips_and_keeps_what_it_doesnt_know() {
    let text = r#"theme = "dark"
name = "Nordic"
sets = ["SWE", "NOR", "SWE", "bad code!"]
banned = ["SWE:shock"]
"#;
    let nordic = Format::parse(text, "Nordic");
    assert_eq!((nordic.name.as_str(), nordic.folder.as_str()), ("Nordic", "Nordic"));
    assert_eq!(nordic.sets, ["SWE", "NOR"], "a code once, and only codes");
    assert!(nordic.extra.contains_key("banned") && nordic.error.is_none());
    let written = nordic.to_toml();
    assert!(written.starts_with("# A constructed format of Play Mode"), "{written}");
    assert!(written.contains("theme = \"dark\"") && !written.contains("folder"), "{written}");
    assert_eq!(Format::parse(&written, "Nordic"), nordic);
    let unnamed = Format::parse("sets = []", "Mine");
    assert_eq!(unnamed.name, "Mine", "a format without a name goes by its folder");
    let broken = Format::parse("name = [", "Broken");
    assert_eq!((broken.name.as_str(), broken.sets.len()), ("Broken", 0));
    assert!(broken.error.as_deref().is_some_and(|e| e.starts_with("format.toml doesn't read")));

    // The library finds formats by their format.toml, and only those.
    let (_dir, library) = with_sets();
    for (folder, text) in [("Nordic", text), ("Broken", "name = ["), ("Mine", "sets = [\"SWE\"]")] {
        std::fs::create_dir_all(library.format_dir(folder)).unwrap();
        std::fs::write(library.format_dir(folder).join(FORMAT_FILE), text).unwrap();
    }
    std::fs::create_dir_all(library.format_dir("Loose/decks")).unwrap();
    let (formats, problems) = library.formats();
    let names: Vec<&str> = formats.list.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["Broken", "Mine", "Nordic"], "by name; a folder without format.toml isn't one");
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(library.pending().unwrap().len(), 3, "each format.toml is the library's: {:?}", library.pending());
    library.commit(None).unwrap();
    assert_eq!(messages_in(&library, "Mine"), ["Change format Mine"]);
    // A broken one is fixed by giving it sets, never written over before.
    assert_eq!(std::fs::read_to_string(library.format_dir("Broken").join(FORMAT_FILE)).unwrap(), "name = [");
    let fixed = library.set_format_sets("Broken", &codes(&["NOR"])).unwrap();
    assert_eq!((fixed.name.as_str(), fixed.error.is_none()), ("Broken", true));
}

#[test]
fn a_format_is_named_after_its_sets_and_its_folder_after_its_name() {
    let (_dir, library) = with_sets();
    let format = library.new_format(&codes(&["SWE", "NOR", "SWE"]), None).unwrap();
    assert_eq!((format.name.as_str(), format.folder.as_str()), ("SWE + NOR", "SWE + NOR"));
    assert_eq!(format.sets, ["SWE", "NOR"]);
    assert!(library.root().join("formats/SWE + NOR/decks").is_dir());
    let text = std::fs::read_to_string(library.format_dir("SWE + NOR").join(FORMAT_FILE)).unwrap();
    assert!(text.contains("name = \"SWE + NOR\"") && text.contains("sets = ["), "{text}");
    assert_eq!(messages_in(&library, "SWE + NOR"), ["Create format SWE + NOR"]);
    assert!(library.pending().unwrap().is_empty());

    // The same sets again: another folder, numbered.
    let again = library.new_format(&codes(&["SWE", "NOR"]), None).unwrap();
    assert_eq!(again.folder, "SWE + NOR 2");
    // A name a folder can't hold as is.
    let odd = library.new_format(&codes(&["SWE"]), Some(" Swe: old/new? ")).unwrap();
    assert_eq!((odd.name.as_str(), odd.folder.as_str()), ("Swe: old/new?", "Swe- old-new-"));
    assert_eq!(folder_for("CON", &[]), "CON format", "a device name on Windows");
    assert_eq!(folder_for("...", &[]), "Format");
    assert_eq!(auto_name(&[]), "No sets");
    assert_eq!(library.formats().0.list.len(), 3);
}

#[test]
fn renaming_a_format_moves_its_folder_and_its_decks_with_it() {
    let (_dir, library) = with_sets();
    let format = library.new_format(&codes(&["SWE"]), None).unwrap();
    let key = library.new_deck(&format.folder, "Burn").unwrap();
    assert_eq!(key, "SWE/Burn");
    library.save_deck(&key, &deck("Burn", &["4 SWE:shock"])).unwrap();

    let renamed = library.rename_format("SWE", "Swedish Standard").unwrap();
    assert_eq!((renamed.name.as_str(), renamed.folder.as_str()), ("Swedish Standard", "Swedish Standard"));
    assert!(!library.root().join("formats/SWE").exists());
    let moved = deck_key("Swedish Standard", "Burn");
    assert_eq!(library.deck(&moved).unwrap().main, ["4 SWE:shock"], "the edit went with it");
    assert_eq!(messages_in(&library, "Swedish Standard")[0], "Rename format SWE to Swedish Standard");
    assert!(library.pending().unwrap().is_empty(), "the move is one commit: {:?}", library.pending());

    // Named by hand: new sets leave the name alone.
    let kept = library.set_format_sets("Swedish Standard", &codes(&["SWE", "NOR"])).unwrap();
    assert_eq!((kept.name.as_str(), kept.sets.len()), ("Swedish Standard", 2));
    // Named after its sets: the name, and the folder, follow them.
    let auto = library.new_format(&codes(&["NOR"]), None).unwrap();
    library.new_deck(&auto.folder, "Trolls").unwrap();
    let both = library.set_format_sets("NOR", &codes(&["NOR", "SWE"])).unwrap();
    assert_eq!((both.name.as_str(), both.folder.as_str()), ("NOR + SWE", "NOR + SWE"));
    assert!(library.deck("NOR + SWE/Trolls").is_ok());
    assert_eq!(messages_in(&library, "NOR + SWE")[0], "Change the sets of format NOR + SWE");
    assert!(library.pending().unwrap().is_empty());
    // A name taken by another format's folder: numbered.
    assert_eq!(library.rename_format("NOR + SWE", "swedish standard").unwrap().folder, "swedish standard 2");
    assert!(library.rename_format("nope", "x").is_err() && library.rename_format("Swedish Standard", " ").is_err());
}

#[test]
fn a_deleted_format_leaves_its_decks_in_the_archive() {
    let (_dir, library) = with_sets();
    let format = library.new_format(&codes(&["SWE"]), None).unwrap();
    library.new_deck(&format.folder, "Burn").unwrap();
    library.delete_format("SWE").unwrap();
    assert!(library.formats().0.list.is_empty());
    assert!(!library.format_dir("SWE").exists());
    assert!(library.pending().unwrap().is_empty());
    let deleted = library.deleted_decks();
    assert_eq!((deleted.len(), deleted[0].card.as_deref()), (1, Some("Burn")), "decks only");
    // Restored, it comes back with its format.
    assert_eq!(library.restore_deck(&deleted[0].id).unwrap(), "SWE/Burn");
    let (formats, _) = library.formats();
    assert_eq!(formats.list.iter().map(|f| f.folder.as_str()).collect::<Vec<_>>(), ["SWE"]);
    assert_eq!(formats.list[0].sets, ["SWE"], "its format.toml from the archive");
    let log = messages_in(&library, "SWE");
    assert_eq!(log, ["Restore deck Burn", "Delete format SWE", "Create deck Burn", "Create format SWE"]);
    assert!(library.pending().unwrap().is_empty());
}

#[test]
fn a_deck_moves_to_another_format() {
    let (_dir, library) = with_sets();
    let (a, b) =
        (library.new_format(&codes(&["SWE"]), None).unwrap(), library.new_format(&codes(&["NOR"]), None).unwrap());
    let burn = library.new_deck(&a.folder, "Burn").unwrap();
    library.new_deck(&b.folder, "Burn").unwrap();
    let moved = library.move_deck(&burn, &b.folder).unwrap();
    assert_eq!(moved, "NOR/Burn 2", "beside the deck of the same name");
    assert!(library.deck(&burn).is_err());
    assert_eq!(messages_in(&library, "SWE")[0], "Move deck Burn to format NOR");
    assert_eq!(messages_in(&library, "NOR")[0], "Move deck Burn to format NOR");
    assert!(library.pending().unwrap().is_empty());
    assert_eq!(library.move_deck(&moved, "NOR").unwrap(), moved, "already there");
    assert!(library.move_deck(&moved, "nope").is_err());
    let keys: Vec<String> = library.all_deck_keys().into_iter().map(|(_, key)| key).collect();
    assert_eq!(keys, ["NOR/Burn", "NOR/Burn 2"]);
}

#[test]
fn a_deck_file_has_three_sections_that_round_trip() {
    let mut burn = deck("Burn", &["4 SWE:shock"]);
    burn.sideboard = vec!["2 NOR:troll".into()];
    burn.interest = vec!["1 SWE:bolt".into(), "SWE:elk".into()];
    let text = burn.to_toml();
    assert!(text.contains("interest = [") && text.contains("sideboard = ["), "{text}");
    let again = crate::decks::DeckFile::parse(&text).unwrap();
    assert_eq!(again, burn);
    assert_eq!(
        (again.part_count(Part::Main), again.part_count(Part::Sideboard), again.part_count(Part::Interest)),
        (4, 2, 2)
    );
    assert_eq!(Part::ALL.map(Part::title), ["Main Deck", "Sideboard", "Cards of Interest"]);

    // Cards of interest aren't played: no copy limit, not in the game.
    let mut cards = std::collections::BTreeMap::new();
    cards.insert("SWE:shock".to_owned(), crate::Card { name: "Shock".into(), ..Default::default() });
    let mut many = deck("Many", &["4 SWE:shock"]);
    many.interest = vec!["4 SWE:shock".into()];
    assert!(!crate::decks::check(&many, &cards).iter().any(|h| h.contains("copies")));
    let game = crate::decks::to_game_deck(&many, &cards).unwrap();
    assert_eq!(game.stems.len(), 4);

    // Moving a card between sections, as a drag does.
    let mut moved = burn.clone();
    let slot = crate::decks::Slot::Card("SWE:shock".into());
    moved.drop_copy(Some(Part::Main), (&slot, 0), Part::Interest, None, &cards).unwrap();
    assert_eq!((moved.count_of(Part::Main, "SWE:shock"), moved.count_of(Part::Interest, "SWE:shock")), (3, 1));
    let mut lands = moved.clone();
    lands.basics.plains = 2;
    lands.drop_copy(Some(Part::Main), (&crate::decks::Slot::Basic(0), 0), Part::Interest, None, &cards).unwrap();
    assert_eq!((lands.basics.plains, lands.interest_basics.plains), (1, 1), "an added basic moves as a card does");
}

#[test]
fn a_card_outside_the_formats_sets_is_flagged() {
    let format = Format { name: "Nordic".into(), folder: "Nordic".into(), sets: codes(&["SWE"]), ..Default::default() };
    let mut mixed = deck("Mixed", &["4 SWE:shock", "2 NOR:troll", "1 plain"]);
    mixed.interest = vec!["1 DAN:viking".into()];
    let names = |key: &str| (key == "NOR:troll").then(|| "Troll".to_owned());
    let lints = legality(&mixed, &format, names);
    let found: Vec<(Part, &str)> = lints.iter().map(|lint| (lint.part, lint.key.as_str())).collect();
    assert_eq!(found, [(Part::Main, "NOR:troll"), (Part::Main, "plain"), (Part::Interest, "DAN:viking")]);
    assert_eq!(
        lints[0].message,
        "Troll (NOR:troll) in Main Deck isn't legal in Nordic: NOR isn't one of its sets (SWE)."
    );
    assert!(lints[1].message.contains("names no set"), "{}", lints[1].message);
    assert!(legality(&deck("Fine", &["4 SWE:shock"]), &format, |_| None).is_empty());
}

#[test]
fn deck_keys_and_paths_go_both_ways() {
    assert_eq!(deck_rel("Nordic/Burn"), "formats/Nordic/decks/Burn.toml");
    assert_eq!(deck_rel("burn"), "decks/burn.toml", "a deck from before formats");
    assert_eq!(key_of_rel("formats/Nordic/decks/Burn.toml").as_deref(), Some("Nordic/Burn"));
    assert_eq!(key_of_rel("decks/burn.toml").as_deref(), Some("burn"));
    for bad in
        ["formats/Nordic/Burn.toml", "formats/../decks/x.toml", "formats/N/decks/.x.toml", "formats/N/decks/x.json"]
    {
        assert_eq!(key_of_rel(bad), None, "{bad}");
    }
    let (_dir, library) = with_sets();
    assert!(library.deck("../x/y").is_err() && library.save_deck("a/../c", &deck("x", &[])).is_err());
}
