//! Subfolders of a format's `decks/`: a deck's key is its path there, two
//! folders may each hold a deck of the same name, and what isn't a real
//! folder of the format is never read or written.

use super::*;
use crate::decks::{self as files, DeckFile};
use crate::play::{Done, PlayChange, deck_rel, key_of_rel, split_key};

fn keys(library: &Library) -> Vec<String> {
    library.all_deck_keys().into_iter().map(|(_, key)| key).collect()
}

/// A library with the format `F`, whose decks are in folders.
fn nested() -> (tempfile::TempDir, Library) {
    let dir = tempfile::tempdir().unwrap();
    let library = Library::open(&dir.path().join("play")).unwrap();
    library.new_format(&[], Some("F")).unwrap();
    for (folder, name) in [("", "Burn"), ("Aggro", "Burn"), ("Aggro/Red", "Burn"), ("Control", "Wall")] {
        library.new_deck_in("F", folder, name).unwrap();
    }
    (dir, library)
}

#[test]
fn a_decks_key_is_its_path_in_the_formats_decks() {
    for (key, rel) in [
        ("F/Burn", "formats/F/decks/Burn.toml"),
        ("F/Aggro/Burn", "formats/F/decks/Aggro/Burn.toml"),
        ("F/Aggro/Red/Burn", "formats/F/decks/Aggro/Red/Burn.toml"),
    ] {
        assert_eq!(deck_rel(key), rel);
        assert_eq!(key_of_rel(rel).as_deref(), Some(key));
        assert_eq!(split_key(key).unwrap().0, "F");
    }
    for bad in [
        "formats/F/decks/../Burn.toml",
        "formats/F/decks/Aggro/../Burn.toml",
        "formats/F/decks/./Burn.toml",
        "formats/F/decks//Burn.toml",
        "formats/F/decks/.hidden/Burn.toml",
        "formats/F/decks/con/Burn.toml",
        "formats/F/decks/a\\b/Burn.toml",
        "formats/F/decks/c:/Burn.toml",
        "formats/F/decks/ Aggro/Burn.toml",
        "formats/F/decks",
        "formats/F/Aggro/decks/Burn.toml",
        "decks/Aggro/burn.toml",
    ] {
        assert_eq!(key_of_rel(bad), None, "{bad}");
    }
    let deep = format!("formats/F/decks/{}Burn.toml", "a/".repeat(17));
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
    std::fs::remove_dir(library.root().join("formats/F/decks/Aggro/Red")).unwrap();
    assert_eq!(library.restore_deck(&id).unwrap(), "F/Aggro/Red/Fire", "its folder too");
    let listed: Vec<(String, String)> =
        library.all_decks(&library.sets().0).into_iter().map(|(_, deck)| (deck.stem, deck.name)).collect();
    assert!(listed.contains(&("F/Aggro/Red/Fire".into(), "Fire".into())), "{listed:?}");
}

#[test]
fn a_format_moves_and_goes_with_its_folders() {
    let (_dir, library) = nested();
    let format = library.rename_format("F", "Swedish").unwrap();
    assert_eq!(format.folder, "Swedish");
    assert!(library.deck("Swedish/Aggro/Red/Burn").is_ok());
    assert!(library.pending().unwrap().is_empty());
    library.new_format(&[], Some("Other")).unwrap();
    assert_eq!(library.move_deck("Swedish/Aggro/Red/Burn", "Other").unwrap(), "Other/Burn");
    library.delete_format("Swedish").unwrap();
    assert!(!library.format_dir("Swedish").exists(), "no empty folders are left");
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
    std::fs::create_dir(root.join("formats/No sets/decks/Old")).unwrap();
    std::fs::rename(root.join("formats/No sets/decks/burn.toml"), root.join("formats/No sets/decks/Old/burn.toml"))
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
    assert!(done.contains(&Done::Created { file: "formats/F/decks/Aggro/Burn.toml".into() }), "{done:?}");
    assert!(done.contains(&Done::Created { file: "formats/F/decks/New/One/Burn.toml".into() }));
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
    std::os::unix::fs::symlink(&away, library.format_dir("F").join("decks/Linked")).unwrap();
    assert!(!keys(&library).iter().any(|key| key.contains("Linked")));
    assert!(!files::dirs(&library.format_dir("F"), "").contains(&"Linked".to_owned()));
    assert!(library.deck("F/Linked/Secret").is_err());
    assert!(library.new_deck_in("F", "Linked", "X").is_err());
    assert!(library.save_deck("F/Linked/Secret", &DeckFile::default()).is_err());
    assert!(library.own_file("formats/F/decks/Linked/Secret.toml").is_err());
    library.delete_format("F").unwrap();
    assert_eq!(std::fs::read_dir(&away).unwrap().count(), 1, "nothing written or removed there");
}
