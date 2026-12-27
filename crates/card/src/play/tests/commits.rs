//! Commits that fail, or have nothing to record.
use super::*;

/// What another app's git leaves while it works: the index's lock.
fn index_lock(library: &Library) -> PathBuf {
    library.collection_dir("F").join(".mtg/history.git/index.lock")
}

#[test]
fn a_failed_commit_leaves_the_change_standing_and_pending_for_the_next() {
    let (_dir, library) = library();
    let stem = library.new_deck("F", "Burn").unwrap();
    library.save_deck_and_commit(&f("spare"), &deck("Spare", &[])).unwrap();
    let before = messages_in(&library, "F").len();
    std::fs::write(index_lock(&library), "").unwrap();

    let stem = library.rename_deck(&stem, "Sligh").unwrap();
    let archived = library.delete_deck(&f("spare")).unwrap();
    assert_eq!(library.deck(&stem).unwrap().name, "Sligh", "the action stands");
    assert_eq!(library.deleted_decks()[0].id, archived);
    assert_eq!(library.pending().unwrap(), [f_rel("Burn"), f_rel("spare"), f_rel("Sligh")]);
    assert!(library.commit(None).is_err(), "the explicit commit says it failed");
    assert_eq!(library.pending().unwrap().len(), 3, "still pending");
    assert_eq!(messages_in(&library, "F").len(), before, "no commit was made");

    std::fs::remove_file(index_lock(&library)).unwrap();
    library.commit(None).unwrap().unwrap();
    assert_eq!(messages_in(&library, "F")[0], "Delete deck Burn, delete deck spare, save deck Sligh");
    assert!(library.pending().unwrap().is_empty());
    let files = last_files_in(&library, "F");
    let sligh = files.iter().any(|(_, f)| f == "decks/Sligh.toml");
    assert!(files.contains(&('D', "decks/spare.toml".into())) && sligh, "{files:?}");
}

#[test]
fn a_deck_made_and_deleted_between_commits_leaves_nothing_to_record() {
    let (_dir, library) = library();
    library.save_deck(&f("draft"), &deck("Draft", &["1 SWE:shock"])).unwrap();
    let before = messages_in(&library, "F");
    let archived = library.delete_deck(&f("draft")).unwrap();
    assert_eq!(messages_in(&library, "F"), before, "nothing was ever committed of it");
    assert!(library.pending().unwrap().is_empty());
    assert_eq!(library.restore_deck(&archived).unwrap(), f("draft"));
    assert_eq!(messages_in(&library, "F")[0], "Restore deck Draft");
    assert_eq!(library.commit(Some("Nothing")).unwrap(), None);
}

#[test]
fn a_library_whose_history_is_busy_still_opens() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("play");
    let lock = root.join(".mtg/history.git/index.lock");
    std::fs::create_dir_all(lock.parent().unwrap()).unwrap();
    std::fs::write(&lock, "").unwrap();
    let library = Library::open(&root).unwrap();
    assert!(messages(&library).is_empty());
    assert_eq!(library.pending().unwrap(), [SETS_FILE]);
    std::fs::remove_file(&lock).unwrap();
    assert!(library.commit(None).unwrap().is_some());
    assert_eq!(messages(&library), ["Change the sets"]);
    Library::open(&root).unwrap();
    assert_eq!(messages(&library).len(), 1, "a library with a history isn't committed again");
}
