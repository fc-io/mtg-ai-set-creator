//! Shared collections: sets this computer hasn't, or has another of, and
//! putting a downloaded collection in the library.
use super::*;

/// The library knowing `sets` (name, code), each with a card `shock`, and a
/// collection "Nordic" of SWE and NOR shared by someone who calls them Swedish
/// Tales and Norse, with a deck.
fn opened(sets: &[(&str, &str)]) -> (tempfile::TempDir, Library, Sets) {
    let (dir, library) = library();
    for (ix, (name, code)) in sets.iter().enumerate() {
        let path =
            make_set(&dir.path().join(ix.to_string()), name, code, "", &[("shock", card("Shock", "Instant", "{R}"))]);
        library.register(&[candidate(&path, name, code)]).unwrap();
    }
    let from = library.incoming().unwrap();
    std::fs::create_dir_all(from.join("decks")).unwrap();
    let names =
        "name = \"Nordic\"\nsets = [\"SWE\", \"NOR\"]\n\n[set_names]\nSWE = \"Swedish Tales\"\nNOR = \"Norse\"\n";
    std::fs::write(from.join(FORMAT_FILE), names).unwrap();
    std::fs::write(from.join("decks/Burn.toml"), BURN).unwrap();
    assert_eq!(library.take_in(&from, "ann/nordic").unwrap(), "Nordic");
    let (sets, _) = library.sets();
    library.recognize_sets(&sets);
    (dir, library, sets)
}

const BURN: &str = "# mine\nname = \"Burn\"\nmain = [\"4 SWE:shock\", \"2 NOR:troll\", \"3 SWE:fire/bolt\", \"odd line!\"]\n\
                    interest = [\"NOR:owl\"]\nnewer = 1\n\n[layout.main]\nsort = \"custom\"\ncolumns = [[\"NOR:troll\"], [\"SWE:shock\", \"SWE:fire/bolt\"]]\n";

fn hints(library: &Library, sets: &Sets) -> Vec<String> {
    let collection = library.collection("Nordic").unwrap();
    let pool = Pool::load(sets, &collection.format.sets);
    library.collection_decks("Nordic", sets, &pool)[0].hints.clone()
}

#[test]
fn a_deck_of_a_set_that_isnt_here_says_which_and_keeps_every_line() {
    let (_dir, library, sets) = opened(&[("Swedish Tales", "SWE")]);
    let said = hints(&library, &sets);
    assert_eq!(
        said[0],
        "The set Norse (NOR) isn't on this computer. Its cards stay in the deck, but the deck can't be played until you have the set."
    );
    assert!(!said.iter().any(|hint| hint.contains("SWE is")), "{said:?}");
    let collection = library.collection("Nordic").unwrap();
    let burn = library.deck("Nordic/Burn").unwrap();
    assert_eq!(collection.format.missing_sets(&burn, &sets), ["Norse (NOR)"]);

    // An edit, by hand or by the agent, leaves its other lines as they were.
    let lines = |deck: &DeckFile| (deck.main.clone(), deck.interest.clone(), deck.extra.clone());
    let mut edited = burn.clone();
    edited.add(crate::decks::Part::Main, "SWE:shock", -1);
    edited.repair_layout(&Pool::load(&sets, &collection.format.sets).cards);
    library.save_deck("Nordic/Burn", &edited).unwrap();
    let mut wanted = lines(&burn);
    wanted.0[0] = "3 SWE:shock".into();
    let sorted = |mut lines: (Vec<String>, Vec<String>, _)| {
        lines.0.sort();
        lines
    };
    assert_eq!(sorted(lines(&library.deck("Nordic/Burn").unwrap())), sorted(wanted.clone()));
    let op = DeckOp::Add { part: crate::decks::Part::Main, card: "SWE:shock".into(), count: 1 };
    let change = PlayChange::EditDeck { key: "Nordic/Burn".into(), rename: Some("Fire".into()), ops: vec![op] };
    library.apply(&[change]).unwrap();
    wanted.0[0] = "4 SWE:shock".into();
    let fire = library.deck("Nordic/Fire").unwrap();
    assert_eq!(sorted(lines(&fire)), sorted(wanted));
    assert!(fire.to_toml().contains("NOR:troll\"]"), "its place in the layout too: {}", fire.to_toml());
    // Its sets changed: the one that isn't here is kept, by its name.
    let codes = codes(&["SWE", "NOR", "ELSE"]);
    let collection = library.set_format_sets("Nordic", &codes).unwrap();
    assert_eq!((collection.format.set_name("NOR"), &collection.format.sets), (Some("Norse"), &codes));
}

#[test]
fn another_set_under_the_same_code_is_told_from_the_one_meant() {
    let (_dir, library, sets) = opened(&[("Space War", "SWE"), ("Norse", "NOR")]);
    let said = hints(&library, &sets);
    assert!(said[0].starts_with("SWE is Space War on this computer, and Swedish Tales in this format"), "{said:?}");
    assert!(!said.iter().any(|hint| hint.starts_with("NOR is")), "{said:?}");
    // It is the same set after all: picked again, it is the one.
    library.set_format_sets("Nordic", &codes(&["NOR"])).unwrap();
    let collection = library.set_format_sets("Nordic", &codes(&["NOR", "SWE"])).unwrap();
    assert_eq!(collection.format.set_name("SWE"), Some("Space War"));
    assert!(
        !hints(&library, &sets).iter().any(|hint| hint.contains("on this computer")),
        "{:?}",
        hints(&library, &sets)
    );
}

#[test]
fn a_set_recognized_once_stays_the_one_when_renamed() {
    let (dir, library, _) = opened(&[("Swedish Tales", "SWE"), ("Norse", "NOR")]);
    library.register(&[candidate(&canonical(&dir.path().join("0")), "Nordic Tales", "SWE")]).unwrap();
    let (sets, _) = library.sets();
    assert_eq!(sets.get("SWE").unwrap().name, "Nordic Tales");
    assert!(
        !hints(&library, &sets).iter().any(|hint| hint.contains("on this computer")),
        "{:?}",
        hints(&library, &sets)
    );
    let own = library.collection_dir("Nordic").join(".mtg/known-sets.toml");
    assert!(own.is_file(), "kept in the app's own folder, which is never shared");
}

#[test]
fn a_collection_about_to_be_shared_names_its_sets_and_no_paths() {
    let (dir, library) = library();
    let path = make_set(&dir.path().join("swe"), "Swedish Tales", "SWE", "", &[]);
    library.register(&[candidate(&path, "Swedish Tales", "SWE")]).unwrap();
    library.new_collection(&codes(&["SWE"]), None).unwrap();
    let file = library.collection_dir("SWE").join(FORMAT_FILE);
    assert!(!std::fs::read_to_string(&file).unwrap().contains("set_names"), "not while it is local");
    library.name_sets("SWE").unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("[set_names]\nSWE = \"Swedish Tales\""), "{text}");
    assert!(!text.contains(&*dir.path().to_string_lossy()), "{text}");
    let written = std::fs::metadata(&file).unwrap().modified().unwrap();
    library.name_sets("SWE").unwrap();
    assert_eq!(std::fs::metadata(&file).unwrap().modified().unwrap(), written, "once");
}

#[test]
fn a_downloaded_collection_never_goes_over_another() {
    let (_dir, library, _) = opened(&[]);
    let mine = std::fs::read(library.collection_dir("Nordic").join("decks/Burn.toml")).unwrap();
    let from = library.incoming().unwrap();
    std::fs::create_dir_all(&from).unwrap();
    let another = library.incoming().unwrap();
    assert_ne!(from, another, "a place of its own");
    std::fs::write(from.join(FORMAT_FILE), "name = \"nordic\"").unwrap();
    assert_eq!(library.take_in(&from, "bo/nordic").unwrap(), "nordic 2");
    assert_eq!(std::fs::read(library.collection_dir("Nordic").join("decks/Burn.toml")).unwrap(), mine);
    // A set, or neither: said, and left where it is.
    std::fs::create_dir_all(&from).unwrap();
    std::fs::write(from.join("set.toml"), "").unwrap();
    let err = library.take_in(&from, "bo/x").unwrap_err().to_string();
    assert_eq!(err, "bo/x holds a set, not a deck collection: open it in an editor window.");
    std::fs::remove_file(from.join("set.toml")).unwrap();
    assert!(library.take_in(&from, "bo/x").unwrap_err().to_string().contains("has no collection.toml"));
    // A name that could lead out of collections/.
    std::fs::write(from.join(FORMAT_FILE), "name = \"../../x\"").unwrap();
    let folder = library.take_in(&from, "bo/x").unwrap();
    assert!(!folder.contains('/') && library.collection_dir(&folder).join(FORMAT_FILE).is_file(), "{folder}");
}

#[test]
fn a_deck_isnt_played_without_a_set_it_plays() {
    let (_dir, library, sets) = opened(&[("Swedish Tales", "SWE")]);
    let play = |key: &str| {
        let seat =
            |name: &str| ConstructedSeat { deck: key.into(), name: name.into(), control: crate::game::Control::Human };
        library.new_constructed_game([seat("Ann"), seat("Bo")], 0, 1, 0)
    };
    let said = play("Nordic/Burn").unwrap_err().to_string();
    assert!(said.starts_with("Can't play Burn: No set has the code NOR."), "{said}");
    // Only among the cards of interest: they aren't played.
    let mut kept = deck("Kept", &["4 SWE:shock"]);
    kept.interest = vec!["NOR:owl".into()];
    library.save_deck("Nordic/Kept", &kept).unwrap();
    assert!(play("Nordic/Kept").is_ok(), "{:?}", play("Nordic/Kept").err());
    let hint = &library.collection("Nordic").unwrap().format.set_hints(&kept, &sets)[0].1;
    assert_eq!(hint, "The set Norse (NOR) isn't on this computer. Its cards of interest stay in the deck.");
}
