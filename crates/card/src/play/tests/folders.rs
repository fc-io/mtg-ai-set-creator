//! Subfolders of a collection's `decks/`: a deck's key is its path there, two
//! folders may each hold a deck of the same name, and what isn't a real
//! folder of the collection is never read or written.

use super::*;
#[cfg(unix)]
use crate::decks as files;
use crate::decks::DeckFile;
use crate::play::{Done, PlayChange, deck_rel, folder_key_of_rel, key_of_rel, split_key};

fn keys(library: &Library) -> Vec<String> {
    library.all_deck_keys().into_iter().map(|(_, key)| key).collect()
}

/// A library with the collection `F`, whose decks are in folders.
fn nested() -> (tempfile::TempDir, Library) {
    let dir = tempfile::tempdir().unwrap();
    let library = Library::open(&dir.path().join("play")).unwrap();
    library.new_collection(&[], Some("F")).unwrap();
    for (folder, name) in [("", "Burn"), ("Aggro", "Burn"), ("Aggro/Red", "Burn"), ("Control", "Wall")] {
        library.new_deck_in("F", folder, name).unwrap();
    }
    (dir, library)
}

#[test]
fn a_decks_key_is_its_path_in_the_collections_decks() {
    for (key, rel) in [
        ("F/Burn", "collections/F/decks/Burn.toml"),
        ("F/Aggro/Burn", "collections/F/decks/Aggro/Burn.toml"),
        ("F/Aggro/Red/Burn", "collections/F/decks/Aggro/Red/Burn.toml"),
    ] {
        assert_eq!(deck_rel(key), rel);
        assert_eq!(key_of_rel(rel).as_deref(), Some(key));
        assert_eq!(split_key(key).unwrap().0, "F");
    }
    for bad in [
        "collections/F/decks/../Burn.toml",
        "collections/F/decks/Aggro/../Burn.toml",
        "collections/F/decks/./Burn.toml",
        "collections/F/decks//Burn.toml",
        "collections/F/decks/.hidden/Burn.toml",
        "collections/F/decks/con/Burn.toml",
        "collections/F/decks/a\\b/Burn.toml",
        "collections/F/decks/c:/Burn.toml",
        "collections/F/decks/ Aggro/Burn.toml",
        "collections/F/decks",
        "collections/F/Aggro/decks/Burn.toml",
        "decks/Aggro/burn.toml",
    ] {
        assert_eq!(key_of_rel(bad), None, "{bad}");
    }
    let deep = format!("collections/F/decks/{}Burn.toml", "a/".repeat(17));
    assert_eq!(key_of_rel(&deep), None, "too deep");
}

#[test]
fn the_same_name_in_two_folders_is_two_decks() {
    let (_dir, library) = nested();
    assert_eq!(keys(&library), ["F/Aggro/Red/Burn", "F/Aggro/Burn", "F/Control/Wall", "F/Burn"], "as the sidebar");
    assert!(library.pending().unwrap().is_empty(), "each in the history");
    let mut deck = library.deck("F/Aggro/Burn").unwrap();
    deck.notes = "The fast one".into();
    library.save_deck_and_commit("F/Aggro/Burn", &deck).unwrap();
    assert_eq!(library.deck("F/Burn").unwrap().notes, "");
    assert_eq!(library.deck("F/Aggro/Red/Burn").unwrap().notes, "");
    // Free names are looked for in the deck's own folder only.
    assert_eq!(library.new_deck_in("F", "Aggro", "burn").unwrap(), "F/Aggro/burn 2");
    assert_eq!(library.new_deck_in("F", "Control", "Burn").unwrap(), "F/Control/Burn");
    // A copy, a rename and the archive keep to the folder.
    assert_eq!(library.duplicate_deck("F/Aggro/Red/Burn", "Sligh").unwrap(), "F/Aggro/Red/Sligh");
    assert_eq!(library.rename_deck("F/Aggro/Red/Burn", "Fire").unwrap(), "F/Aggro/Red/Fire");
    let id = library.delete_deck("F/Aggro/Red/Fire").unwrap();
    library.delete_deck("F/Aggro/Red/Sligh").unwrap();
    std::fs::remove_dir(library.root().join("collections/F/decks/Aggro/Red")).unwrap();
    assert_eq!(library.restore_deck(&id).unwrap(), "F/Aggro/Red/Fire", "its folder too");
    let listed: Vec<(String, String)> =
        library.all_decks(&library.sets().0).into_iter().map(|(_, deck)| (deck.stem, deck.name)).collect();
    assert!(listed.contains(&("F/Aggro/Red/Fire".into(), "Fire".into())), "{listed:?}");
}

#[test]
fn a_collection_moves_and_goes_with_its_folders() {
    let (_dir, library) = nested();
    let collection = library.rename_collection("F", "Swedish").unwrap();
    assert_eq!(collection.folder, "Swedish");
    assert!(library.deck("Swedish/Aggro/Red/Burn").is_ok());
    assert!(library.pending().unwrap().is_empty());
    library.new_collection(&[], Some("Other")).unwrap();
    assert_eq!(library.move_deck("Swedish/Aggro/Red/Burn", "Other").unwrap(), "Other/Burn");
    library.delete_collection("Swedish").unwrap();
    assert!(!library.collection_dir("Swedish").exists(), "no empty folders are left");
    assert!(library.pending().unwrap().is_empty());
    let entry = library.deleted_decks().into_iter().find(|e| e.original.ends_with("Control/Wall.toml")).unwrap();
    assert_eq!(library.restore_deck(&entry.id).unwrap(), "Swedish/Control/Wall");
}

#[test]
fn an_old_librarys_keys_games_and_decks_stay_as_they_are() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("play");
    std::fs::create_dir_all(root.join("decks/sub")).unwrap();
    std::fs::write(root.join("decks/burn.toml"), "name = 'Burn'\nmain = ['4 SWE:shock']\n").unwrap();
    std::fs::write(root.join("decks/sub/other.toml"), "name = 'Other'\n").unwrap();
    let library = Library::open(&root).unwrap();
    assert_eq!(keys(&library), ["No sets/burn"]);
    assert!(root.join("decks/sub/other.toml").is_file(), "never a deck of it: left alone");
    assert_eq!(library.resolve_deck_key("burn").as_deref(), Some("No sets/burn"));
    // Moved into a folder since: still the deck an old game's stem names.
    std::fs::create_dir(root.join("collections/No sets/decks/Old")).unwrap();
    std::fs::rename(
        root.join("collections/No sets/decks/burn.toml"),
        root.join("collections/No sets/decks/Old/burn.toml"),
    )
    .unwrap();
    assert_eq!(library.resolve_deck_key("burn").as_deref(), Some("No sets/Old/burn"));
}

#[test]
fn an_answer_makes_a_deck_in_a_folder_and_renames_one_there() {
    let (_dir, library) = nested();
    let new = |dir: &str| PlayChange::NewDeck {
        folder: "F".into(),
        dir: dir.into(),
        name: "Burn".into(),
        text: DeckFile::default().to_toml(),
    };
    let rename = PlayChange::EditDeck { key: "F/Aggro/Burn".into(), rename: Some("Fire".into()), ops: Vec::new() };
    let done = library.apply(&[new("Aggro"), rename, new("New/One")]).unwrap();
    assert!(done.contains(&Done::Created { file: "collections/F/decks/Aggro/Burn.toml".into() }), "{done:?}");
    assert!(done.contains(&Done::Created { file: "collections/F/decks/New/One/Burn.toml".into() }));
    assert!(library.deck("F/Aggro/Fire").is_ok() && library.deck("F/Burn").is_ok());
    let (_, left) = library.undo(&done);
    assert!(left.is_empty(), "{left:?}");
    assert_eq!(library.deck("F/Aggro/Burn").unwrap().name, "Burn");
    for bad in ["../..", "/etc", "a//b", ".mtg", "con", "a\\b"] {
        assert!(library.apply(&[new(bad)]).unwrap_err().done.is_empty(), "{bad}");
    }
    // As an answer of a version without folders was kept.
    let old: PlayChange =
        serde_json::from_str(r#"{"do": "new_deck", "folder": "F", "name": "X", "text": ""}"#).unwrap();
    assert!(matches!(old, PlayChange::NewDeck { dir, .. } if dir.is_empty()));
}

#[cfg(unix)]
#[test]
fn a_linked_folder_is_no_folder_of_decks() {
    let (dir, library) = nested();
    let away = dir.path().join("away");
    std::fs::create_dir(&away).unwrap();
    std::fs::write(away.join("Secret.toml"), "name = 'Secret'\n").unwrap();
    std::os::unix::fs::symlink(&away, library.collection_dir("F").join("decks/Linked")).unwrap();
    assert!(!keys(&library).iter().any(|key| key.contains("Linked")));
    assert!(!files::dirs(&library.collection_dir("F"), "").contains(&"Linked".to_owned()));
    assert!(library.deck("F/Linked/Secret").is_err());
    assert!(library.new_deck_in("F", "Linked", "X").is_err());
    assert!(library.save_deck("F/Linked/Secret", &DeckFile::default()).is_err());
    assert!(library.own_file("collections/F/decks/Linked/Secret.toml").is_err());
    library.delete_collection("F").unwrap();
    assert_eq!(std::fs::read_dir(&away).unwrap().count(), 1, "nothing written or removed there");
}

/// The newest `n` messages of the collection `F`'s history.
fn messages(library: &Library, n: usize) -> Vec<String> {
    messages_in(library, "F").into_iter().take(n).collect()
}

#[test]
fn folders_are_made_renamed_and_moved_with_their_decks() {
    let (_dir, library) = nested();
    assert_eq!(folder_key_of_rel("collections/F/decks").as_deref(), Some("F/"));
    assert_eq!(folder_key_of_rel("collections/F/decks/Aggro/Red").as_deref(), Some("F/Aggro/Red"));
    for bad in [
        "collections/F",
        "collections/F/deck",
        "collections/F/decksx",
        "collections/F/decks/../x",
        "decks",
        "collections/F/decks/",
    ] {
        assert_eq!(folder_key_of_rel(bad), None, "{bad}");
    }
    assert_eq!(library.deck_folders(), ["F/Aggro", "F/Aggro/Red", "F/Control"]);
    // New: empty, so in no history, numbered when taken.
    assert_eq!(library.new_folder("F/", "New Folder").unwrap(), "F/New Folder");
    assert_eq!(library.new_folder("F/", "New Folder").unwrap(), "F/New Folder 2");
    assert_eq!(library.new_folder("F/Aggro", "New Folder").unwrap(), "F/Aggro/New Folder");
    assert!(library.pending().unwrap().is_empty());
    // Renamed: its decks' keys follow; a name taken or no platform's isn't one.
    assert_eq!(library.rename_folder_of_decks("F/Aggro", "Fast").unwrap().to, "F/Fast");
    assert_eq!(messages(&library, 1), ["Rename folder Aggro to Fast"]);
    assert!(library.deck("F/Fast/Red/Burn").is_ok() && library.pending().unwrap().is_empty());
    for bad in ["control", "Control", "fast", "a/b", "..", ".x", "con", "a:b", "", " "] {
        assert!(library.rename_folder_of_decks("F/Fast", bad).is_err(), "{bad}");
    }
    assert!(library.rename_folder_of_decks("F/", "x").is_err(), "decks/ keeps its name");
    // Moved: a folder into another, a deck out, never over another.
    assert_eq!(library.move_into("F/Fast/Red", true, "F/Control").unwrap().unwrap().to, "F/Control/Red");
    assert!(library.deck("F/Control/Red/Burn").is_ok());
    assert_eq!(messages(&library, 1), ["Move folder Fast/Red to Control"]);
    let taken = library.move_into("F/Control/Red/Burn", false, "F/").unwrap_err().to_string();
    assert!(taken.contains("already has a Burn.toml"), "{taken}");
    assert_eq!(library.move_into("F/Burn", false, "F/").unwrap(), None, "there already");
    assert!(library.move_into("F/Control", true, "F/Control/Red").is_err(), "into itself");
    assert!(library.move_into("F/", true, "F/Control").is_err(), "decks/ stays");
    assert_eq!(library.move_into("F/Burn", false, "F/Control").unwrap().unwrap().to, "F/Control/Burn");
    // To another collection, a deck and a folder.
    library.new_collection(&[], Some("G")).unwrap();
    assert_eq!(library.move_into("F/Control/Burn", false, "G/").unwrap().unwrap().to, "G/Burn");
    assert_eq!(library.move_into("F/Control", true, "G/").unwrap().unwrap().to, "G/Control");
    assert_eq!(messages(&library, 2), ["Move folder Control to collection G", "Move deck Burn to collection G"]);
    assert!(library.deck("G/Control/Red/Burn").is_ok() && library.deck("G/Control/Wall").is_ok());
    assert_eq!(keys(&library), ["F/Fast/Burn", "G/Control/Red/Burn", "G/Control/Wall", "G/Burn"]);
    assert!(library.pending().unwrap().is_empty());
}

#[test]
fn a_folder_goes_to_the_archive_as_one_entry_and_comes_back_to_its_place() {
    let (_dir, library) = nested();
    std::fs::write(library.collection_dir("F").join("decks/Aggro/notes.txt"), "keep").unwrap();
    std::fs::write(library.collection_dir("F").join("decks/Aggro/.DS_Store"), "x").unwrap();
    let id = library.archive_folder("F/Aggro").unwrap().unwrap();
    assert_eq!(keys(&library), ["F/Control/Wall", "F/Burn"]);
    assert_eq!(library.deck_folders(), ["F/Control"]);
    let entries = library.deleted_decks();
    assert_eq!(entries.iter().map(|entry| entry.card.as_deref()).collect::<Vec<_>>(), [Some("Aggro (2 decks)")]);
    assert_eq!(messages(&library, 1), ["Archive folder Aggro"]);
    // A deck of its name made meanwhile: that one stays, the old beside it.
    library.new_deck_in("F", "Aggro", "Burn").unwrap();
    let back = library.restore(&id).unwrap();
    assert_eq!(back.name, "Aggro (2 decks)");
    assert_eq!(keys(&library), ["F/Aggro/Red/Burn", "F/Aggro/Burn", "F/Aggro/Burn-2", "F/Control/Wall", "F/Burn"]);
    assert_eq!(std::fs::read_to_string(library.collection_dir("F").join("decks/Aggro/notes.txt")).unwrap(), "keep");
    assert!(library.deleted_decks().is_empty() && library.pending().unwrap().is_empty());
    // Without a deck: only files, still restorable; empty: just gone.
    let folder = library.new_folder("F/", "Ideas").unwrap();
    assert_eq!(library.archive_folder(&folder).unwrap(), None);
    assert!(library.deleted_decks().is_empty() && !library.deck_folders().contains(&folder));
    let folder = library.new_folder("F/", "Ideas").unwrap();
    std::fs::write(library.folder_path(&folder).unwrap().join("a.txt"), "").unwrap();
    let id = library.archive_folder(&folder).unwrap().unwrap();
    assert_eq!(library.deleted_decks().len(), 1);
    assert!(library.restore(&id).unwrap().keys.is_empty());
    assert!(library.deck_folders().contains(&folder));
    assert!(library.archive_folder("F/").is_err(), "decks/ stays");
}

#[cfg(unix)]
#[test]
fn a_folder_with_a_link_in_it_stays_and_nothing_goes_through_one() {
    let (dir, library) = nested();
    let away = dir.path().join("away");
    std::fs::create_dir(&away).unwrap();
    std::fs::write(away.join("x.toml"), "").unwrap();
    let decks = library.collection_dir("F").join("decks");
    std::os::unix::fs::symlink(&away, decks.join("Control/Linked")).unwrap();
    assert!(library.archive_folder("F/Control").is_err());
    assert!(library.rename_folder_of_decks("F/Control", "C").is_err());
    assert!(library.move_into("F/Control", true, "F/Aggro").is_err());
    assert!(library.move_into("F/Burn", false, "F/Control/Linked").is_err());
    assert!(library.new_folder("F/Control/Linked", "x").is_err());
    assert!(library.new_folder("../../away", "x").is_err() && library.new_folder("F/../..", "x").is_err());
    assert_eq!(std::fs::read_dir(&away).unwrap().count(), 1);
    assert!(library.deck("F/Control/Wall").is_ok() && library.deck("F/Burn").is_ok());
}

#[test]
fn an_entry_that_would_restore_out_of_the_library_is_refused() {
    let (_dir, library) = nested();
    let id = library.archive_folder("F/Aggro").unwrap().unwrap();
    let file = library.root().join(".mtg/archive").join(&id).join("entry.toml");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replace("collections/F/decks/Aggro/Red/Burn.toml", "../out.toml")).unwrap();
    assert!(library.restore(&id).is_err());
    assert!(!library.root().parent().unwrap().join("out.toml").exists());
}
