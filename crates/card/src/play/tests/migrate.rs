//! The move from the one constructed pool to collections.
use super::*;

/// A library as one from before collections left it: SWE and NOR in the
/// pool (`constructed = true`), DAN known but not in it, and two decks in
/// `decks/`, committed.
fn old_library() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("play");
    let swe =
        make_set(&dir.path().join("swe"), "Swedish Tales", "SWE", "", &[("shock", card("Shock", "Instant", "{R}"))]);
    let nor = make_set(&dir.path().join("nor"), "Norse", "NOR", "", &[("troll", card("Troll", "Creature", "{B}"))]);
    let dan = make_set(&dir.path().join("dan"), "Danish", "DAN", "", &[]);
    std::fs::create_dir_all(root.join("decks")).unwrap();
    let set = |code: &str, path: &Path, on: bool| {
        let mark = if on { "constructed = true\n" } else { "" };
        format!("[[set]]\ncode = \"{code}\"\nname = \"{code}\"\npath = '{}'\n{mark}\n", path.display())
    };
    let sets =
        format!("limited = \"SWE\"\n\n{}{}{}", set("SWE", &swe, true), set("DAN", &dan, false), set("NOR", &nor, true));
    std::fs::write(root.join(SETS_FILE), sets).unwrap();
    let mut burn = deck("Burn", &["4 SWE:shock", "2 NOR:troll"]);
    burn.basics.mountain = 18;
    std::fs::write(root.join("decks/burn.toml"), burn.to_toml()).unwrap();
    std::fs::write(root.join("decks/broken.toml"), "main = [").unwrap();
    // Its history, as the old app kept it.
    let history = crate::history::History::open(&root).unwrap();
    let files = ["sets.toml", "decks/burn.toml", "decks/broken.toml"].map(String::from);
    history.commit_files("Old library", &files).unwrap();
    (dir, root)
}

#[test]
fn opening_an_old_library_moves_its_decks_into_a_collection_of_its_pool() {
    let (_dir, root) = old_library();
    let library = Library::open(&root).unwrap();
    let (collections, _) = library.collections();
    assert_eq!(collections.list.len(), 1);
    let collection = &collections.list[0];
    assert_eq!((collection.name.as_str(), collection.folder.as_str()), ("SWE + NOR", "SWE + NOR"));
    assert_eq!(collection.format.sets, ["SWE", "NOR"], "the pool's sets, in sets.toml's order");

    // Every deck moved whole, the broken one too; nothing deleted.
    assert!(!root.join("decks").exists(), "the old folder, empty, is gone");
    let burn = library.deck("SWE + NOR/burn").unwrap();
    assert_eq!((burn.main.len(), burn.basics.mountain), (2, 18));
    let broken = std::fs::read_to_string(root.join("collections/SWE + NOR/decks/broken.toml")).unwrap();
    assert_eq!(broken, "main = [");

    // The pool's marks are gone from sets.toml; the rest is as it was.
    let text = std::fs::read_to_string(root.join(SETS_FILE)).unwrap();
    assert!(!text.contains("constructed"), "{text}");
    let (sets, _) = library.sets();
    assert_eq!((sets.list().len(), sets.limited().map(|s| s.code.as_str())), (3, Some("SWE")));

    // One step of the history, with every file it moved.
    assert_eq!(messages(&library)[1], "Move the constructed decks into collection SWE + NOR");
    assert!(library.pending().unwrap().is_empty(), "{:?}", library.pending());
    let files = library.history().unwrap().log(1, 1).unwrap().remove(0).files;
    for file in [
        "decks/burn.toml",
        "collections/SWE + NOR/decks/burn.toml",
        "collections/SWE + NOR/collection.toml",
        "collections/SWE + NOR/format.toml",
        SETS_FILE,
    ] {
        assert!(files.iter().any(|(_, f)| f == file), "{file} in {files:?}");
    }

    // From then on the collection has its own, with the decks' versions from
    // before collections.
    let log = messages_in(&library, "SWE + NOR");
    assert_eq!(log, ["Move the constructed decks into collection SWE + NOR", "Old library"]);

    // The deck plays as before: its contents become the game's.
    let seat = |name: &str| ConstructedSeat {
        deck: "SWE + NOR/burn".into(),
        name: name.into(),
        control: crate::game::Control::Human,
    };
    let game = library.new_constructed_game([seat("Ann"), seat("Bo")], 0, 1, 0).unwrap();
    assert_eq!(game.players[0].deck.len(), 24);
    assert_eq!(library.resolve_deck_key("burn").as_deref(), Some("SWE + NOR/burn"), "an old game's stem");
}

#[test]
fn the_move_is_idempotent() {
    let (_dir, root) = old_library();
    let library = Library::open(&root).unwrap();
    let before = messages(&library);
    let collections = library.collections();
    assert_eq!(library.migrate_constructed().unwrap(), None, "nothing left to move");
    let again = Library::open(&root).unwrap();
    assert_eq!((messages(&again), again.collections()), (before, collections));
}

#[test]
fn a_move_cut_short_finishes_into_the_same_collection() {
    let (_dir, root) = old_library();
    let library = Library::open(&root).unwrap();
    // A deck back in the old folder (an older app wrote it meanwhile).
    std::fs::create_dir_all(root.join("decks")).unwrap();
    std::fs::write(root.join("decks/burn.toml"), deck("Burn again", &["1 SWE:shock"]).to_toml()).unwrap();
    let moved = library.migrate_constructed().unwrap().unwrap();
    assert_eq!(moved.keys["burn"], "SWE + NOR/burn 2", "beside the deck already moved");
    assert_eq!(library.collections().0.list.len(), 1, "the same collection");
    assert_eq!(library.deck("SWE + NOR/burn").unwrap().name, "Burn");
}

#[test]
fn an_old_deck_restored_from_the_archive_joins_the_collection() {
    let (_dir, root) = old_library();
    // A deck deleted before collections, in the archive.
    let library = Library::open(&root).unwrap();
    std::fs::create_dir_all(root.join("decks")).unwrap();
    std::fs::write(root.join("decks/old.toml"), deck("Old", &[]).to_toml()).unwrap();
    let entry = crate::archive::Archive::new(&root).archive("decks/old.toml", Some("Old".into()), Vec::new()).unwrap();
    std::fs::remove_dir(root.join("decks")).ok();
    assert_eq!(library.restore_deck(&entry.id).unwrap(), "SWE + NOR/old");
    assert!(library.pending().unwrap().is_empty());
}

#[test]
fn a_new_library_and_one_without_a_pool_move_nothing_or_by_their_decks() {
    let (_dir, library) = library();
    assert!(library.collections().0.list.is_empty());
    assert_eq!(library.migrate_constructed().unwrap(), None);

    // Decks, but no set marked: a collection of the sets they name.
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("play");
    let swe = make_set(&dir.path().join("swe"), "Swedish Tales", "SWE", "", &[]);
    std::fs::create_dir_all(root.join("decks")).unwrap();
    std::fs::write(root.join(SETS_FILE), format!("[[set]]\ncode = \"SWE\"\npath = '{}'\n", swe.display())).unwrap();
    std::fs::write(root.join("decks/burn.toml"), deck("Burn", &["4 SWE:shock"]).to_toml()).unwrap();
    let library = Library::open(&root).unwrap();
    let (collections, _) = library.collections();
    assert_eq!(
        (collections.list[0].name.as_str(), &collections.list[0].format.sets[..]),
        ("SWE", &codes(&["SWE"])[..])
    );
}
