//! A deck's versions go on through its moves and renames.
use super::*;
use crate::decks::DeckFile;
use crate::play::{Library, deck_rel};

/// The history the deck `key` is in, its collection's, and its file there.
fn of(library: &Library, key: &str) -> (History, String) {
    let rel = deck_rel(key);
    let (folder, file) = crate::play::place(&rel).unwrap();
    let history = library.collection_history(folder).unwrap().lock().unwrap().clone();
    (history, file.to_owned())
}

fn versions(library: &Library, key: &str) -> Vec<String> {
    let (history, file) = of(library, key);
    let read = history.file_versions(&mut FileLogs::default(), &[(file, 50)]);
    assert_eq!(read[0].log.len(), read[0].count);
    read[0].log.iter().map(|entry| entry.message.clone()).collect()
}

fn library() -> (tempfile::TempDir, Library) {
    let dir = tempfile::tempdir().unwrap();
    let library = Library::open(&dir.path().join("play")).unwrap();
    library.new_collection(&[], Some("F")).unwrap();
    library.new_collection(&[], Some("G")).unwrap();
    (dir, library)
}

#[test]
fn a_decks_versions_follow_it_through_folders_names_and_collections() {
    let (_dir, library) = library();
    let key = library.new_deck("F", "Burn [red]").unwrap();
    let mut deck = library.deck(&key).unwrap();
    deck.main = vec!["4 SWE:shock".into(), "4 SWE:bolt".into()];
    library.save_deck_and_commit(&key, &deck).unwrap();
    // Another of the same name elsewhere isn't mixed up with it.
    let other = library.new_deck("G", "Burn [red]").unwrap();
    let folder = library.new_folder("F/", "Aggro").unwrap();
    let key = library.move_into(&key, false, &folder).unwrap().unwrap().to;
    let folder = library.rename_folder_of_decks(&folder, "Fast").unwrap();
    let key = library.rename_deck(&crate::play::rekey(&key, &folder.from, &folder.to), "Sligh").unwrap();
    let id = library.archive_folder("F/Fast").unwrap().unwrap();
    library.restore(&id).unwrap();
    let key = library.move_into(&key, false, "G/").unwrap().unwrap().to;
    assert_eq!(key, "G/Sligh");
    assert_eq!(
        versions(&library, &key),
        [
            "Move deck Sligh to collection G",
            "Restore folder Fast (1 deck)",
            "Archive folder Fast",
            "Rename deck Burn [red] to Sligh",
            "Rename folder Aggro to Fast",
            "Move deck Burn [red] to Aggro",
            "Save deck Burn [red]",
            "Create deck Burn [red]",
        ]
    );
    assert_eq!(versions(&library, &other), ["Create deck Burn [red]"]);
    // Each version's text, by the name it had then.
    let (history, file) = of(&library, &key);
    let logs = history.file_versions(&mut FileLogs::default(), &[(file.clone(), 50)]);
    let text = |n: usize| {
        let bytes = history.version_at(&logs[0].log[n].id, &file).unwrap();
        bytes.map(|bytes| DeckFile::parse(&String::from_utf8(bytes).unwrap()).unwrap())
    };
    assert_eq!(text(0).unwrap().name, "Sligh");
    assert_eq!(text(5).unwrap(), deck);
    assert_eq!(text(7).unwrap().main_count(), 0);
}

#[test]
fn a_new_deck_in_the_step_that_archived_another_isnt_that_one() {
    let (_dir, library) = library();
    let main = vec!["4 SWE:shock".into(), "4 SWE:bolt".into()];
    let mut deck = DeckFile { main, ..DeckFile::default() };
    library.new_deck_from("F", "Burn", &deck).unwrap();
    deck.main = vec!["4 SWE:owl".into(), "4 SWE:island".into()];
    let new = crate::play::PlayChange::NewDeck {
        folder: "F".into(),
        dir: String::new(),
        name: "Birds".into(),
        text: deck.to_toml(),
    };
    library.apply(&[crate::play::PlayChange::ArchiveDeck { key: "F/Burn".into() }, new]).unwrap();
    library.commit(Some("Agent: swapped them")).unwrap();
    assert_eq!(versions(&library, "F/Birds"), ["Agent: swapped them"]);
}

#[test]
fn a_folders_decks_bring_their_versions_to_another_collection_and_back() {
    let (_dir, library) = library();
    let mut decks = Vec::new();
    // One name in two folders of the one that moves.
    for (dir, card) in [("Aggro", "4 SWE:shock"), ("Aggro/Red", "4 SWE:bolt")] {
        let key = library.new_deck_in("F", dir, "Burn").unwrap();
        let deck = DeckFile { name: "Burn".into(), main: vec![card.into()], ..DeckFile::default() };
        library.save_deck_and_commit(&key, &deck).unwrap();
        decks.push(deck);
    }
    let out = library.move_into("F/Aggro", true, "G/").unwrap().unwrap();
    assert_eq!(out.to, "G/Aggro");
    let own = ["Save deck Burn", "Create deck Burn"];
    let there = |key: &str, moves: &[&str]| {
        assert_eq!(versions(&library, key), [moves, &own].concat(), "{key}");
    };
    there("G/Aggro/Burn", &["Move folder Aggro to collection G"]);
    there("G/Aggro/Red/Burn", &["Move folder Aggro to collection G"]);
    // Each with its own text of before, not the other's.
    for (key, deck) in ["G/Aggro/Burn", "G/Aggro/Red/Burn"].into_iter().zip(&decks) {
        let (history, file) = of(&library, key);
        let logs = history.file_versions(&mut FileLogs::default(), &[(file.clone(), 50)]);
        let saved = history.version_at(&logs[0].log[1].id, &file).unwrap().unwrap();
        assert_eq!(DeckFile::parse(&String::from_utf8(saved).unwrap()).unwrap(), *deck, "{key}");
    }
    // Archived there and restored, then back where they were.
    let id = library.archive_folder("G/Aggro").unwrap().unwrap();
    library.restore(&id).unwrap();
    library.move_into("G/Aggro", true, "F/").unwrap();
    for (key, deck) in ["F/Aggro/Burn", "F/Aggro/Red/Burn"].into_iter().zip(&decks) {
        assert_eq!(library.deck(key).unwrap(), *deck);
        let log = versions(&library, key);
        assert!(
            log[0] == "Move folder Aggro to collection F" && log.ends_with(&own.map(String::from)),
            "{key}: {log:?}"
        );
    }
    assert!(library.pending().unwrap().is_empty());
}
