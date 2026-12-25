use super::*;
use crate::history::History;
use crate::set_lock::{Holder, SetLock};

#[test]
fn a_sets_draft_is_committed_alone_and_other_edits_wait() {
    let dir = tempfile::tempdir().unwrap();
    let root = make_set(dir.path(), "Swedish Tales", "SWE", "", &[("shock", card("Shock", "Instant", "{R}"))]);
    std::fs::create_dir_all(root.join("drafts")).unwrap();
    std::fs::write(root.join("drafts/d1.json"), "{}").unwrap();
    let files = ["drafts/d1.json".to_owned()];
    // A set no editor ever opened: its history starts with the draft.
    let SetCommit::Committed(_) = commit_set_files(&root, &files, "Draft in SWE").unwrap() else { panic!() };
    let history = History::open(&root).unwrap();
    assert_eq!(last_files(&history), [('A', "drafts/d1.json".to_owned())]);
    assert_eq!(history.log(0, 5).unwrap()[0].entry.message, "Draft in SWE");
    assert!(history.changed_files().unwrap().contains(&"card/shock.toml".to_owned()), "the card waits");
    assert_eq!(commit_set_files(&root, &files, "Again").unwrap(), SetCommit::Unchanged);
    let never = ["games/never.json".to_owned()];
    assert_eq!(commit_set_files(&root, &never, "Gone").unwrap(), SetCommit::Unchanged, "made and gone again");

    std::fs::write(root.join("drafts/d1.json"), "{\"picks\":[]}").unwrap();
    std::fs::create_dir_all(root.join("games")).unwrap();
    std::fs::write(root.join("games/g1.json"), "{}").unwrap();
    let both = ["drafts/d1.json".to_owned(), "games/g1.json".to_owned()];
    let SetCommit::Committed(_) = commit_set_files(&root, &both, "Play in SWE").unwrap() else { panic!() };
    assert_eq!(last_files(&history), [('M', "drafts/d1.json".to_owned()), ('A', "games/g1.json".to_owned())]);
}

#[test]
fn a_set_an_app_has_open_is_left_to_its_editor() {
    let dir = tempfile::tempdir().unwrap();
    let root = make_set(dir.path(), "Swedish Tales", "SWE", "", &[]);
    std::fs::create_dir_all(root.join("games")).unwrap();
    std::fs::write(root.join("games/g1.json"), "{}").unwrap();
    let files = ["games/g1.json".to_owned()];
    let holder = Holder { app: "Card Set Creator (Beta)".into(), pid: 42, ..Holder::default() };
    let lock = SetLock::acquire(&root, &holder).unwrap();
    assert_eq!(commit_set_files(&root, &files, "Play").unwrap(), SetCommit::Deferred(holder));
    assert!(History::open(&root).unwrap().log(0, 1).unwrap().is_empty(), "nothing committed");
    drop(lock);
    assert!(matches!(commit_set_files(&root, &files, "Play").unwrap(), SetCommit::Committed(_)));
}

#[test]
fn only_play_modes_own_files_are_committed_and_any_other_name_is_left_out() {
    let dir = tempfile::tempdir().unwrap();
    let root = make_set(dir.path(), "Swedish Tales", "SWE", "", &[]);
    let long = format!("drafts/{}.json", "x".repeat(200));
    let bad = [
        "card/shock.toml",
        "set.toml",
        "drafts",
        "drafts/",
        "drafts/.json",
        "drafts/../set.toml",
        "drafts/sub/d.json",
        "drafts/.hidden.json",
        "drafts/d1.json.partial",
        "drafts/notes.txt",
        "drafts/a:b.json",
        "drafts/a\\b.json",
        "drafts/con.json",
        "games/burn.toml",
        "decks/burn.json",
        ".mtg/history.git",
        "../outside/drafts/x.json",
        "/drafts/x.json",
        "games\\x.json",
        long.as_str(),
    ];
    for name in bad {
        assert!(!is_play_file(name), "{name:?} was taken");
    }
    for name in ["drafts/d1.json", "games/g-1_x.json", "decks/burn.toml"] {
        assert!(is_play_file(name), "{name:?}");
    }

    // An odd name the watcher saw beside a draft: the draft is committed,
    // the odd name left out, and the batch doesn't fail.
    std::fs::create_dir_all(root.join("drafts")).unwrap();
    std::fs::write(root.join("drafts/d1.json"), "{}").unwrap();
    std::fs::write(root.join("drafts/notes.txt"), "mine").unwrap();
    let mut files: Vec<String> = bad.iter().map(|name| name.to_string()).collect();
    files.push("drafts/d1.json".to_owned());
    let SetCommit::Committed(_) = commit_set_files(&root, &files, "Draft").unwrap() else { panic!() };
    let history = History::open(&root).unwrap();
    assert_eq!(last_files(&history), [('A', "drafts/d1.json".to_owned())]);
    assert_eq!(commit_set_files(&root, &files[..2], "x").unwrap(), SetCommit::Unchanged, "nothing of its own");

    let not_a_set = dir.path().join("card");
    assert!(commit_set_files(&not_a_set, &["drafts/x.json".to_owned()], "x").is_err());
}
