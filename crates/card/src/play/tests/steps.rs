//! An answer's changes that are steps of the library's own: named as they
//! were before the answer whatever else it did, recorded as the agent's, and
//! taken back and made again any number of times.
use super::*;
use crate::attribution::AgentMark;
use crate::decks::Part;
use crate::play::{DeckOp, Done, How, Names, PlayChange, deck_rel};
use crate::reviews::{self, Author, Kind};

/// Red with Burn (a comment) and Aggro/Rush, and Blue.
fn red_and_blue() -> (tempfile::TempDir, Library) {
    let (dir, library) = library();
    for name in ["Red", "Blue"] {
        library.new_collection(&codes(&["SWE"]), Some(name)).unwrap();
    }
    for (folder, name) in [("", "Burn"), ("Aggro", "Rush")] {
        library.new_deck_from_in("Red", folder, name, &deck(name, &["4 SWE:shock"])).unwrap();
    }
    let author = Author { login: Some("anna".into()), name: None };
    let path = library.root().join(deck_rel("Red/Burn"));
    reviews::write(library.root(), &path, &author, "Slow?", 1_796_558_400, Kind::Comment).unwrap();
    library.commit(None).unwrap();
    (dir, library)
}

fn keys(library: &Library) -> Vec<String> {
    let mut keys: Vec<String> = library.all_deck_keys().into_iter().map(|(_, key)| key).collect();
    keys.sort();
    keys
}

fn transfer(key: &str, is_dir: bool, into: &str, how: How) -> PlayChange {
    PlayChange::Transfer { key: key.into(), is_dir, into: into.into(), how }
}

/// Undoes `done`, makes it again from what that did, twice over.
fn there_and_back(library: &Library, done: &[Done], before: &[String], after: &[String]) {
    let mut done = done.to_vec();
    for _ in 0..2 {
        let (undone, left) = library.undo(&done);
        assert_eq!((left, keys(library)), (Vec::new(), before.to_vec()));
        let (again, left) = library.undo(&undone);
        assert_eq!((left, keys(library)), (Vec::new(), after.to_vec()));
        done = again;
    }
}

#[test]
fn a_deck_renamed_and_changed_by_the_answer_moves_as_it_is_then() {
    let (_dir, library) = red_and_blue();
    let before = keys(&library);
    let more = DeckOp::Add { part: Part::Main, card: "SWE:shock".into(), count: 1 };
    // The answer's own order: the move is said first.
    let changes = [
        transfer("Red/Burn", false, "Blue/Fire/Hot", How::Move),
        PlayChange::EditDeck { key: "Red/Burn".into(), rename: Some("Ember".into()), ops: vec![more] },
        PlayChange::NewFolder { key: "Blue/Fire/Hot".into() },
    ];
    // Into a folder that isn't there yet, it can't be: said, the rest made.
    let halted = library.apply(&changes).unwrap_err();
    assert!(format!("{:#}", halted.error).contains("isn't there any more"), "{:#}", halted.error);
    library.undo(&halted.done);
    let changes = [changes[2].clone(), changes[0].clone(), changes[1].clone()];
    let done = library.apply(&changes).unwrap();
    let after = keys(&library);
    assert_eq!(after, ["Blue/Fire/Hot/Ember", "Red/Aggro/Rush"]);
    assert_eq!(library.deck("Blue/Fire/Hot/Ember").unwrap().main, ["5 SWE:shock"]);
    assert_eq!(library.deck_thread("Blue/Fire/Hot/Ember").len(), 1, "its comment came along");
    there_and_back(&library, &done, &before, &after);
}

#[test]
fn folders_go_and_copies_go_to_the_archive_and_back() {
    let (_dir, library) = red_and_blue();
    let before = keys(&library);
    let done = library
        .apply(&[transfer("Red/Aggro", true, "Blue/", How::Copy), transfer("Red/Aggro/Rush", false, "Red/", How::Copy)])
        .unwrap();
    let after = keys(&library);
    assert_eq!(after, ["Blue/Aggro/Rush", "Red/Aggro/Rush", "Red/Burn", "Red/Rush"]);
    there_and_back(&library, &done, &before, &after);
    // The folder moved, and a deck of it by its name from before.
    library.undo(&done);
    let moves = [transfer("Red/Aggro", true, "Blue/", How::Move), transfer("Red/Aggro/Rush", false, "Red/", How::Move)];
    let done = library.apply(&moves).unwrap();
    assert_eq!(keys(&library), ["Red/Burn", "Red/Rush"]);
    assert!(library.folder_path("Blue/Aggro").unwrap().is_dir());
    there_and_back(&library, &done, &before, &["Red/Burn".into(), "Red/Rush".into()]);
}

#[test]
fn a_collection_named_after_its_sets_is_found_under_its_new_name() {
    let (dir, library) = library();
    let set = |code: &str| candidate(&make_set(&dir.path().join(code), code, code, "", &[]), code, code);
    library.register(&[set("SWE"), set("NOR")]).unwrap();
    library.new_collection(&codes(&["SWE"]), None).unwrap();
    library.new_collection(&codes(&["SWE"]), Some("Red")).unwrap();
    library.new_deck_from("Red", "Burn", &deck("Burn", &["4 SWE:shock"])).unwrap();
    let sets = PlayChange::FormatSets { folder: "SWE".into(), sets: codes(&["SWE", "NOR"]) };
    let done = library.apply(&[transfer("Red/Burn", false, "SWE/", How::Move), sets]).unwrap();
    assert_eq!(keys(&library), ["SWE + NOR/Burn"]);
    assert!(library.undo(&done).1.is_empty());
    assert_eq!(keys(&library), ["Red/Burn"]);
    assert!(library.collection("SWE").is_ok());
}

#[test]
fn a_folder_made_goes_only_while_it_is_empty() {
    let (_dir, library) = red_and_blue();
    let made = |key: &str| library.apply(&[PlayChange::NewFolder { key: key.into() }]).unwrap();
    let done = made("Red/Slow");
    assert_eq!(done, [Done::FolderMade { key: "Red/Slow".into(), filled: false }]);
    assert!(made("Red/Slow").is_empty(), "there already");
    let (undone, _) = library.undo(&done);
    assert!(!library.folder_path("Red/Slow").unwrap().exists());
    let (again, _) = library.undo(&undone);
    assert_eq!(again, done);
    library.new_deck_in("Red", "Slow", "Turtle").unwrap();
    let (undone, left) = library.undo(&done);
    assert!(undone.is_empty() && left[0].contains("isn't empty by now"), "{left:?}");
}

/// Its own steps are the agent's in the history, the person's edits before
/// them never; out of a shared collection nothing goes unasked.
#[test]
fn its_steps_are_marked_and_a_shared_collection_keeps_its_decks() {
    let (_dir, library) = red_and_blue();
    let mark = AgentMark::new("codex", "gpt", "Fredrik");
    let mut edited = library.deck("Red/Burn").unwrap();
    edited.notes = "Mine".into();
    library.save_deck("Red/Burn", &edited).unwrap();
    let change = [transfer("Red/Burn", false, "Blue/", How::Move)];
    library.check(&change).unwrap();
    library.marked(&mark).apply_checked(&change, &mut Names::default()).unwrap();
    for (folder, versions) in [("Red", 1), ("Blue", 0)] {
        let history = library.collection_history(folder).unwrap();
        let log = history.lock().unwrap().log(0, 5).unwrap();
        assert_eq!(log[0].entry.message, "Move deck Burn to collection Blue");
        assert_eq!(log[0].entry.author, crate::history::Author::Agent, "{folder}");
        assert!(log[versions].entry.message.contains("deck Burn"));
        if folder == "Red" {
            assert_ne!(log[1].entry.author, crate::history::Author::Agent, "{}", log[1].entry.message);
        }
    }
    // Shared, by the repository it then has.
    let git = library.collection_dir("Red").join(".git");
    std::fs::create_dir_all(&git).unwrap();
    std::fs::write(git.join("config"), "[mtg]\n\tsync = true\n").unwrap();
    assert!(library.is_shared("Red"));
    let out = transfer("Red/Aggro/Rush", false, "Blue/", How::Move);
    assert!(library.leaves_shared("Red/Aggro/Rush", false, "Blue/", How::Move));
    assert!(!library.leaves_shared("Red/Aggro/Rush", false, "Red/", How::Move));
    assert!(!library.leaves_shared("Red/Aggro/Rush", false, "Blue/", How::Copy));
    let halted = library.apply(&[out]).unwrap_err();
    assert!(halted.done.is_empty() && format!("{:#}", halted.error).contains("only the player"));
    assert!(library.deck("Red/Aggro/Rush").is_ok());
}

#[test]
fn what_an_answer_did_is_kept_as_it_was() {
    let (_dir, library) = red_and_blue();
    let done = library.apply(&[transfer("Red/Burn", false, "Blue/", How::Move)]).unwrap();
    let text = serde_json::to_string(&done).unwrap();
    assert_eq!(serde_json::from_str::<Vec<Done>>(&text).unwrap(), done);
}

#[test]
fn folders_are_renamed_and_removed_when_empty() {
    let (_dir, library) = red_and_blue();
    let before = keys(&library);
    let rename = |key: &str, name: &str| PlayChange::RenameFolder { key: key.into(), name: name.into() };
    let remove = |key: &str| PlayChange::RemoveFolder { key: key.into() };
    // Renamed, a deck moved into it and out of it by the names from before.
    let changes = [
        rename("Red/Aggro", "Fast"),
        transfer("Red/Burn", false, "Red/Aggro", How::Move),
        transfer("Red/Aggro/Rush", false, "Blue/", How::Move),
    ];
    let done = library.apply(&changes).unwrap();
    let after = keys(&library);
    assert_eq!(after, ["Blue/Rush", "Red/Fast/Burn"]);
    there_and_back(&library, &done, &before, &after);
    // Not empty: it stays, and so does what is in it.
    let halted = library.apply(&[remove("Red/Fast")]).unwrap_err();
    assert!(format!("{:#}", halted.error).contains("isn't empty"), "{:#}", halted.error);
    library.apply(&[PlayChange::NewFolder { key: "Red/Fast/In".into() }]).unwrap();
    library.delete_deck("Red/Fast/Burn").unwrap();
    assert!(library.apply(&[remove("Red/Fast")]).is_err(), "a folder in it");
    let done = library.apply(&[remove("Red/Fast/In"), remove("Red/Fast")]).unwrap();
    assert!(!library.folder_path("Red/Fast").unwrap().exists());
    library.undo(&done);
    assert!(library.folder_path("Red/Fast/In").unwrap().is_dir());
}

/// As the app's own Rename Collection leaves it, to the byte; and back.
#[test]
fn a_collection_is_renamed_as_the_app_does_it() {
    let (_dir, library) = red_and_blue();
    let files = |library: &Library| {
        let mut all: Vec<(String, String)> = crate::folders::files_under(&library.collections_dir())
            .into_iter()
            .map(|path| (crate::paths::rel(library.root(), &path), std::fs::read_to_string(&path).unwrap()))
            .collect();
        all.sort();
        all
    };
    let before = files(&library);
    library.rename_collection("Red", "Crimson").unwrap();
    let by_hand = files(&library);
    library.rename_collection("Crimson", "Red").unwrap();
    assert_eq!(files(&library), before);
    let change = PlayChange::RenameCollection { folder: "Red".into(), name: "Crimson".into() };
    let done = library.apply(&[transfer("Blue/None", true, "Red/", How::Move), change.clone()]);
    assert!(done.is_err() && files(&library) == before, "checked whole first");
    let done = library.apply(&[transfer("Red/Burn", false, "Red/Aggro", How::Move), change]).unwrap();
    assert!(library.deck("Crimson/Aggro/Burn").is_ok(), "moved after, by its name from before");
    let (undone, left) = library.undo(&done);
    assert!(left.is_empty() && files(&library) == before, "{left:?}");
    library.undo(&undone);
    library.undo(&done[2..]);
    assert_eq!(files(&library), by_hand);
}

#[test]
fn a_deleted_deck_and_folder_come_back_and_go_again() {
    let (_dir, library) = red_and_blue();
    let all = keys(&library);
    let burn = library.delete_deck("Red/Burn").unwrap();
    let aggro = library.archive_folder("Red/Aggro").unwrap().unwrap();
    let entries = library.deleted_decks();
    let folder = |id: &str| super::super::deleted_folder(entries.iter().find(|entry| entry.id == id).unwrap());
    assert_eq!((folder(&burn), folder(&aggro)), (None, Some("Red/Aggro".into())));
    let restore = |id: &str| PlayChange::RestoreDeck { id: id.into() };
    let done = library.apply(&[restore(&burn), restore(&aggro)]).unwrap();
    assert_eq!(keys(&library), all);
    assert_eq!(library.deck_thread("Red/Burn").len(), 1, "with its comment");
    there_and_back(&library, &done, &[], &all);
    let halted = library.apply(&[restore("20200101-000000-1")]).unwrap_err();
    assert!(halted.done.is_empty() && format!("{:#}", halted.error).contains("isn't in the archive"));
    // Its folder with another deck by now stays.
    library.undo(&done);
    let id = library.deleted_decks().into_iter().find(|e| super::super::deleted_folder(e).is_some()).unwrap().id;
    let done = library.apply(&[restore(&id)]).unwrap();
    library.new_deck_in("Red", "Aggro", "More").unwrap();
    let (undone, left) = library.undo(&done);
    assert!(undone.is_empty() && left[0].contains("has other decks by now"), "{left:?}");
}

/// A comment follows its deck to its new name, leaves its flag and cards
/// alone, and is taken out and put back any number of times.
#[test]
fn a_comment_is_the_agents_and_goes_back_and_forth() {
    let (_dir, library) = red_and_blue();
    let comment = PlayChange::Comment { key: "Red/Burn".into(), text: " Two more lands. ".into() };
    let rename = PlayChange::EditDeck { key: "Red/Burn".into(), rename: Some("Ember".into()), ops: Vec::new() };
    let mut done = library.apply(&[comment, rename]).unwrap();
    let says = |key: &str| library.deck_thread(key).iter().map(|c| (c.author(), c.text.clone())).collect::<Vec<_>>();
    assert_eq!(says("Red/Ember")[1], ("Agent".to_owned(), "Two more lands.".to_owned()));
    assert!(!library.deck("Red/Ember").unwrap().is_flagged());
    library.commit(None).unwrap();
    assert!(library.pending().unwrap().is_empty());
    for _ in 0..2 {
        let (undone, left) = library.undo(&done);
        assert_eq!((left, says("Red/Burn").len()), (Vec::new(), 1));
        let (again, left) = library.undo(&undone);
        assert_eq!((left, says("Red/Ember").len()), (Vec::new(), 2));
        done = again;
    }
    let empty = PlayChange::Comment { key: "Red/Ember".into(), text: " ".into() };
    assert!(library.apply(&[empty]).is_err());
    // Only a comment of a deck's is ever taken out.
    for file in ["collections/Red/decks/Ember.toml", "sets.toml", "collections/Red/reviews/../decks/Ember.toml"] {
        let done = Done::Commented { key: "Red/Ember".into(), file: file.into(), text: String::new() };
        assert_eq!(library.undo(&[done]).1.len(), 1, "{file}");
    }
    assert!(library.deck("Red/Ember").is_ok());
}

/// An earlier version is a new save with its cards, notes and layout; the
/// deck keeps its name and flag, and Undo has the later one back.
#[test]
fn a_deck_becomes_an_earlier_version_of_itself() {
    let (_dir, library) = red_and_blue();
    let early = std::fs::read_to_string(library.root().join(deck_rel("Red/Burn"))).unwrap();
    let ops = vec![
        DeckOp::Set { part: Part::Main, card: "SWE:shock".into(), count: 1 },
        DeckOp::Notes { text: "Slower.".into() },
        DeckOp::Flag { note: Some(String::new()) },
    ];
    library.apply(&[PlayChange::EditDeck { key: "Red/Burn".into(), rename: Some("Ember".into()), ops }]).unwrap();
    let back =
        PlayChange::EditDeck { key: "Red/Ember".into(), rename: None, ops: vec![DeckOp::Become { text: early }] };
    let done = library.apply(&[back]).unwrap();
    let deck = library.deck("Red/Ember").unwrap();
    assert_eq!(
        (deck.name.as_str(), deck.main.as_slice(), deck.notes.as_str()),
        ("Ember", &["4 SWE:shock".to_owned()][..], "")
    );
    assert!(deck.is_flagged());
    assert!(library.undo(&done).1.is_empty());
    assert_eq!(library.deck("Red/Ember").unwrap().notes, "Slower.");
    let bad = PlayChange::EditDeck {
        key: "Red/Ember".into(),
        rename: None,
        ops: vec![DeckOp::Become { text: "main = 3".into() }],
    };
    assert!(library.apply(&[bad]).is_err());
}
