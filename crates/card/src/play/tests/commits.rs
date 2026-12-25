//! Commits that fail, or have nothing to record.
use super::*;

/// What another app's git leaves while it works: the index's lock.
fn index_lock(library: &Library) -> PathBuf {
    library.root().join(".mtg/history.git/index.lock")
}

#[test]
fn a_failed_commit_leaves_the_change_standing_and_pending_for_the_next() {
    let (_dir, library) = library();
    let stem = library.new_deck("Burn").unwrap();
    library.save_deck_and_commit("spare", &deck("Spare", &[])).unwrap();
    let before = messages(&library).len();
    std::fs::write(index_lock(&library), "").unwrap();

    library.rename_deck(&stem, "Sligh").unwrap();
    let archived = library.delete_deck("spare").unwrap();
    assert_eq!(library.deck(&stem).unwrap().name, "Sligh", "the action stands");
    assert_eq!(library.deleted_decks()[0].id, archived);
    assert_eq!(library.pending().unwrap(), ["decks/burn.toml", "decks/spare.toml"]);
    assert!(library.commit(None).is_err(), "the explicit commit says it failed");
    assert_eq!(library.pending().unwrap().len(), 2, "still pending");
    assert_eq!(messages(&library).len(), before, "no commit was made");

    std::fs::remove_file(index_lock(&library)).unwrap();
    library.commit(None).unwrap().unwrap();
    assert_eq!(messages(&library)[0], "Save deck Sligh, delete deck spare");
    assert!(library.pending().unwrap().is_empty());
    let history = library.history().unwrap();
    assert_eq!(last_files(&history), [('M', "decks/burn.toml".to_owned()), ('D', "decks/spare.toml".to_owned())]);
}

#[test]
fn a_deck_made_and_deleted_between_commits_leaves_nothing_to_record() {
    let (_dir, library) = library();
    library.save_deck("draft", &deck("Draft", &["1 SWE:shock"])).unwrap();
    let before = messages(&library);
    let archived = library.delete_deck("draft").unwrap();
    assert_eq!(messages(&library), before, "nothing was ever committed of it");
    assert!(library.pending().unwrap().is_empty());
    assert_eq!(library.restore_deck(&archived).unwrap(), "draft");
    assert_eq!(messages(&library)[0], "Restore deck Draft");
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
