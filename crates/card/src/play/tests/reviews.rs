//! A deck's flag and review thread: the file's collection, what is committed,
//! and the thread following its deck (renamed, moved, duplicated, archived,
//! restored, its collection renamed or deleted, an agent's changes undone).
use super::*;
use crate::decks::Part;
use crate::reviews::{self, Author, Kind};

const AT: i64 = 1_796_558_400;

fn anna() -> Author {
    Author { login: Some("anna".into()), name: Some("Anna".into()) }
}

/// The collections Red and Blue, and Burn (4 shock) in Red.
fn with_burn() -> (tempfile::TempDir, Library) {
    let (dir, library) = library();
    for name in ["Red", "Blue"] {
        library.new_collection(&[], Some(name)).unwrap();
    }
    let mut deck = DeckFile::named("Burn");
    deck.main = vec!["4 SWE:shock".into()];
    library.new_deck_from("Red", "Burn", &deck).unwrap();
    (dir, library)
}

fn comment(library: &Library, key: &str, text: &str, time: i64) -> String {
    let path = library.root().join(deck_rel(key));
    let file = reviews::write(library.root(), &path, &anna(), text, time, Kind::Comment).unwrap();
    crate::paths::rel(library.root(), &file)
}

fn texts(library: &Library, key: &str) -> Vec<String> {
    library.deck_thread(key).into_iter().map(|comment| comment.text).collect()
}

fn clean(library: &Library) {
    assert!(library.pending().unwrap().is_empty(), "{:?}", library.pending());
}

#[test]
fn a_flag_is_one_line_of_the_deck_and_no_card_of_it() {
    let (_dir, library) = with_burn();
    let path = library.root().join(deck_rel("Red/Burn"));
    // By hand: comments and all stay as written.
    let old = "# mine\nname = \"Burn\"\nmain = [\"4 SWE:shock\"] # all of it\n\n[basics]\nmountain = 20\n";
    std::fs::write(&path, old).unwrap();
    let before = library.deck("Red/Burn").unwrap();
    assert!(!before.is_flagged());
    assert!(!before.to_toml().contains("flag"), "an unflagged deck is written as ever");
    assert!(library.flag_deck("Red/Burn", true).unwrap());
    assert!(!library.flag_deck("Red/Burn", true).unwrap(), "already");
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text, old.replace("# all of it\n", "# all of it\nflag = true\n"));
    let flagged = library.deck("Red/Burn").unwrap();
    assert!(flagged.is_flagged() && flagged.extra.is_empty());
    assert!(flagged.to_toml().contains("\nflag = true\n"));
    assert_eq!(DeckFile::parse(&flagged.to_toml()).unwrap(), flagged);
    // The same cards, sizes and game.
    assert_eq!((flagged.main_count(), flagged.lines(Part::Main)), (24, before.lines(Part::Main)));
    let cards = std::collections::BTreeMap::from([(
        "SWE:shock".to_owned(),
        crate::Card::from_toml(&card("Shock", "Instant", "{R}")).unwrap(),
    )]);
    let game = |deck| format!("{:?}", crate::decks::to_game_deck(deck, &cards).unwrap());
    assert_eq!(game(&flagged), game(&before));
    assert_eq!(crate::decks::check(&flagged, &cards), crate::decks::check(&before, &cards));
    assert!(library.flag_deck("Red/Burn", false).unwrap());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), old);
    // A note typed in the field reads as a flag, as a card's.
    let noted = DeckFile::parse("name = \"A\"\nflag = \"Too slow?\"\n").unwrap();
    assert!(noted.is_flagged() && noted.to_toml().contains("flag = \"Too slow?\""));
    assert!(!DeckFile::parse("name = \"A\"\nflag = false\n").unwrap().is_flagged());
}

#[test]
fn comments_live_in_the_collection_and_are_committed_with_the_library() {
    let (_dir, library) = with_burn();
    let file = comment(&library, "Red/Burn", "Too few lands?", AT);
    assert_eq!(file, "collections/Red/reviews/Burn/20261206-120000-anna.md");
    let text = std::fs::read_to_string(library.root().join(&file)).unwrap();
    assert_eq!(
        text, "+++\nlogin = \"anna\"\nname = \"Anna\"\ntime = \"2026-12-06T12:00:00Z\"\n+++\nToo few lands?\n",
        "a card's comment file"
    );
    assert_eq!(library.pending().unwrap(), [file]);
    library.commit(None).unwrap();
    assert_eq!(messages_in(&library, "Red")[0], "Comment on deck Burn");
    clean(&library);
    for no in [
        "collections/Red/reviews/x.md",
        "collections/Red/reviews/Burn/x.txt",
        "collections/Red/reviews/Burn/.x.md",
        "collections/../reviews/Burn/x.md",
        "reviews/Burn/x.md",
        "collections/Red/reviews//x.md",
    ] {
        assert_eq!(deck_of_comment(no), None, "{no}");
    }
}

#[test]
fn a_thread_follows_its_deck_and_every_step_commits_it() {
    let (_dir, library) = with_burn();
    comment(&library, "Red/Burn", "One", AT);
    comment(&library, "Red/Burn", "Two", AT + 1);
    library.flag_deck("Red/Burn", true).unwrap();
    library.commit(None).unwrap();
    let there = |rel: &str| library.root().join("collections").join(rel).exists();
    // Renamed.
    let fire = library.rename_deck("Red/Burn", "Fire").unwrap();
    assert_eq!((fire.as_str(), texts(&library, &fire)), ("Red/Fire", vec!["One".into(), "Two".into()]));
    assert!(!there("Red/reviews/Burn"));
    clean(&library);
    // To another collection, beside a deck of that name.
    library.new_deck("Blue", "Fire").unwrap();
    comment(&library, "Blue/Fire", "Another deck's", AT);
    library.commit(None).unwrap();
    let moved = library.move_deck(&fire, "Blue").unwrap();
    assert_eq!((moved.as_str(), texts(&library, &moved)), ("Blue/Fire 2", vec!["One".into(), "Two".into()]));
    assert_eq!(texts(&library, "Blue/Fire"), ["Another deck's"]);
    assert!(!there("Red/reviews"), "nothing left empty");
    clean(&library);
    // A copy is flagged as a card's is, without the conversation.
    let copy = library.duplicate_deck(&moved, "Ice").unwrap();
    assert!(library.deck(&copy).unwrap().is_flagged() && texts(&library, &copy).is_empty());
    // Its collection renamed.
    library.rename_collection("Blue", "Cold").unwrap();
    assert_eq!(texts(&library, "Cold/Fire 2").len(), 2);
    clean(&library);
}

/// A name differing only in case is the same folder on some disks.
#[test]
fn a_thread_follows_a_rename_of_its_decks_letters_case() {
    let (_dir, library) = with_burn();
    comment(&library, "Red/Burn", "One", AT);
    let key = library.rename_deck("Red/Burn", "BURN").unwrap();
    assert_eq!((key.as_str(), texts(&library, &key)), ("Red/BURN", vec!["One".into()]));
    let names = std::fs::read_dir(library.root().join("collections/Red/reviews")).unwrap();
    assert_eq!(names.map(|e| e.unwrap().file_name().into_string().unwrap()).collect::<Vec<_>>(), ["BURN"]);
}

#[test]
fn a_thread_is_archived_and_restored_with_its_deck() {
    let (_dir, library) = with_burn();
    comment(&library, "Red/Burn", "Ours", AT);
    library.commit(None).unwrap();
    let id = library.delete_deck("Red/Burn").unwrap();
    assert!(!library.root().join("collections/Red/reviews").exists());
    assert_eq!(crate::card_bundle::describe_files(&library.deleted_decks()[0].with), "1 review comment");
    clean(&library);
    // Restored beside a new deck of its name: each keeps its own thread.
    library.new_deck("Red", "Burn").unwrap();
    comment(&library, "Red/Burn", "The new one's", AT);
    library.commit(None).unwrap();
    let back = library.restore_deck(&id).unwrap();
    assert_ne!(back, "Red/Burn");
    assert_eq!(texts(&library, &back), ["Ours"]);
    assert_eq!(texts(&library, "Red/Burn"), ["The new one's"]);
    clean(&library);
    // Its collection deleted: the thread goes with each deck, the folder goes.
    library.delete_collection("Red").unwrap();
    assert!(!library.root().join("collections/Red").exists());
    clean(&library);
    let entry = library.deleted_decks().into_iter().find(|entry| entry.original == deck_rel(&back)).unwrap();
    let back = library.restore_deck(&entry.id).unwrap();
    assert_eq!(texts(&library, &back), ["Ours"]);
    clean(&library);
}

#[test]
fn an_agents_changes_take_the_thread_and_undo_puts_it_back() {
    let (_dir, library) = with_burn();
    comment(&library, "Red/Burn", "Too slow?", AT);
    let edit = |key: &str, rename: Option<&str>, ops: Vec<DeckOp>| PlayChange::EditDeck {
        key: key.into(),
        rename: rename.map(Into::into),
        ops,
    };
    // Renamed and flagged with a note: the note is the agent's comment.
    let flag = |note: &str| DeckOp::Flag { note: Some(note.into()) };
    let done = library.apply(&[edit("Red/Burn", Some("Fire"), vec![flag(" Which finisher? ")])]).unwrap();
    assert_eq!(texts(&library, "Red/Fire"), ["Too slow?", "Which finisher?"]);
    let last = library.deck_thread("Red/Fire").pop().unwrap();
    assert_eq!((last.login.as_deref(), last.author().as_str()), (None, "Agent"));
    let text = std::fs::read_to_string(library.root().join(deck_rel("Red/Fire"))).unwrap();
    assert!(text.contains("\nflag = true\n"), "{text}");
    // Another note on a flagged deck changes no file but the thread.
    assert!(library.apply(&[edit("Red/Fire", None, vec![flag("Or none?")])]).unwrap().is_empty());
    assert_eq!(texts(&library, "Red/Fire").len(), 3);
    let (undone, left) = library.undo(&done);
    assert_eq!((undone.len(), left.len()), (2, 0), "{left:?}");
    assert_eq!(texts(&library, "Red/Burn").len(), 3, "the thread is back with the deck");
    assert!(!library.deck("Red/Burn").unwrap().is_flagged());
    // Archived by the agent, and back.
    let done = library.apply(&[PlayChange::ArchiveDeck { key: "Red/Burn".into() }]).unwrap();
    assert!(library.deck_thread("Red/Burn").is_empty());
    library.undo(&done);
    assert_eq!(texts(&library, "Red/Burn").len(), 3);
    // Cleared.
    library.flag_deck("Red/Burn", true).unwrap();
    library.apply(&[edit("Red/Burn", None, vec![DeckOp::Flag { note: None }])]).unwrap();
    assert!(!library.deck("Red/Burn").unwrap().is_flagged());
    // A new deck flagged as it is made.
    let new = PlayChange::NewDeck {
        folder: "Red".into(),
        dir: String::new(),
        name: "Ice".into(),
        text: "name = \"Ice\"\nflag = \"Enough cards?\"\n".into(),
    };
    library.apply(&[new]).unwrap();
    assert_eq!(texts(&library, "Red/Ice"), ["Enough cards?"]);
    assert_eq!(library.deck("Red/Ice").unwrap().flag.as_deref(), Some(""));
    library.commit(None).unwrap();
    clean(&library);
}

/// Two decks of one name in folders of `decks/` go by their paths, as
/// cards do: a thread stays its own deck's when another comes or goes.
#[test]
fn decks_of_one_name_in_two_folders_keep_their_own_threads() {
    let (_dir, library) = with_burn();
    let home = library.collection_dir("Red");
    let decks = home.join("decks");
    let place = |rel: &str| decks.join(format!("{rel}.toml"));
    let folder = |key: &str| {
        let folder = reviews::folder_of(library.root(), &library.root().join(deck_rel(key))).unwrap();
        crate::paths::rel(&home, &folder)
    };
    let ours = vec!["Ours".to_owned()];
    comment(&library, "Red/Burn", "Ours", AT);
    library.commit(None).unwrap();
    // Alone, moved into a folder: its thread stays where it is.
    std::fs::create_dir_all(decks.join("aggro")).unwrap();
    std::fs::create_dir_all(decks.join("slow")).unwrap();
    library.move_deck_files("Red/Burn", "Red/aggro/Burn").unwrap();
    assert_eq!((texts(&library, "Red/aggro/Burn"), folder("Red/aggro/Burn")), (ours.clone(), "reviews/Burn".into()));
    // A comment then names the deck, not only its id.
    let mut deck = library.deck("Red/aggro/Burn").unwrap();
    deck.name = "Fast Burn".into();
    library.save_deck("Red/aggro/Burn", &deck).unwrap();
    library.commit(None).unwrap();
    comment(&library, "Red/aggro/Burn", "Ours too", AT + 1);
    library.commit(None).unwrap();
    assert_eq!(messages_in(&library, "Red")[0], "Comment on deck Fast Burn");
    let ours = vec!["Ours".to_owned(), "Ours too".to_owned()];
    // Another of its name, in any case, brought in by a sync: still the first's.
    std::fs::copy(place("aggro/Burn"), place("slow/burn")).unwrap();
    assert_eq!((texts(&library, "Red/aggro/Burn"), texts(&library, "Red/slow/burn")), (ours.clone(), vec![]));
    assert_eq!(folder("Red/slow/burn"), "reviews/slow/burn");
    std::fs::remove_file(place("slow/burn")).unwrap();
    // Made here: the first's goes to its path, making room for the new one's.
    let new = library.new_deck("Red", "Burn").unwrap();
    clean(&library);
    comment(&library, &new, "The new one's", AT);
    library.commit(None).unwrap();
    assert_eq!(
        (texts(&library, "Red/aggro/Burn"), folder("Red/aggro/Burn")),
        (ours.clone(), "reviews/aggro/Burn".into())
    );
    assert_eq!((texts(&library, &new), folder(&new)), (vec!["The new one's".into()], "reviews/Burn".into()));
    // A folder renamed: with the decks in it.
    library.rename_folder_of_decks("Red/aggro", "fast").unwrap();
    clean(&library);
    assert_eq!((texts(&library, "Red/fast/Burn"), folder("Red/fast/Burn")), (ours.clone(), "reviews/fast/Burn".into()));
    library.commit(None).unwrap();
    // The other archived: the bare name is free again; and restored, each
    // has its own.
    let id = library.delete_deck(&new).unwrap();
    assert_eq!((texts(&library, "Red/fast/Burn"), folder("Red/fast/Burn")), (ours.clone(), "reviews/Burn".into()));
    clean(&library);
    assert_eq!(library.restore_deck(&id).unwrap(), "Red/Burn");
    assert_eq!((texts(&library, "Red/fast/Burn"), texts(&library, &new)), (ours, vec!["The new one's".into()]));
    clean(&library);
}

/// Folders of decks renamed, moved to another collection, archived and
/// restored take every deck's thread, whatever names are taken meanwhile.
#[test]
fn a_folder_of_decks_takes_its_threads_along() {
    let (_dir, library) = with_burn();
    let deck = library.deck("Red/Burn").unwrap();
    library.new_deck_from_in("Red", "Aggro", "Burn", &deck).unwrap();
    library.new_deck_from_in("Red", "Aggro/Fast", "Rush", &deck).unwrap();
    let one = |library: &Library, key: &str, text: &str| assert_eq!(texts(library, key), [text], "{key}");
    for (key, text) in [("Red/Burn", "top"), ("Red/Aggro/Burn", "aggro"), ("Red/Aggro/Fast/Rush", "rush")] {
        comment(&library, key, text, AT);
    }
    library.commit(None).unwrap();
    // One deck into a folder, and back.
    library.move_into("Red/Aggro/Fast/Rush", false, "Red/").unwrap().unwrap();
    one(&library, "Red/Rush", "rush");
    library.move_into("Red/Rush", false, "Red/Aggro/Fast").unwrap().unwrap();
    clean(&library);
    library.rename_folder_of_decks("Red/Aggro", "Quick").unwrap();
    one(&library, "Red/Quick/Burn", "aggro");
    one(&library, "Red/Quick/Fast/Rush", "rush");
    clean(&library);
    library.move_into("Red/Quick", true, "Blue/").unwrap().unwrap();
    one(&library, "Blue/Quick/Burn", "aggro");
    one(&library, "Blue/Quick/Fast/Rush", "rush");
    one(&library, "Red/Burn", "top");
    clean(&library);
    // Archived as one entry, nothing left behind; a deck takes a name.
    let id = library.archive_folder("Blue/Quick").unwrap().unwrap();
    assert_eq!(crate::card_bundle::describe_files(&library.deleted_decks()[0].with), "1 deck and 2 review comments");
    assert!(!library.root().join("collections/Blue/reviews").exists());
    clean(&library);
    library.new_deck_from_in("Blue", "Quick", "Burn", &deck).unwrap();
    comment(&library, "Blue/Quick/Burn", "newer", AT);
    library.commit(None).unwrap();
    let back = library.restore(&id).unwrap().keys;
    clean(&library);
    one(&library, "Blue/Quick/Burn", "newer");
    one(&library, "Blue/Quick/Fast/Rush", "rush");
    let burn = back.iter().find(|key| !key.ends_with("Rush")).unwrap();
    assert_ne!(burn, "Blue/Quick/Burn");
    one(&library, burn, "aggro");
}

/// Each collection is a repository: a comment is its own collection's commit, and a
/// deck moved to another takes its thread there, a step in both.
#[test]
fn comments_are_recorded_in_their_collections_repository() {
    let (_dir, library) = with_burn();
    let (own, blue) = (messages(&library), messages_in(&library, "Blue"));
    comment(&library, "Red/Burn", "Ours", AT);
    library.flag_deck("Red/Burn", true).unwrap();
    library.commit(Some("Flag deck Burn for review")).unwrap();
    assert_eq!(messages_in(&library, "Red")[0], "Flag deck Burn for review");
    let mut files: Vec<String> = last_files_in(&library, "Red").into_iter().map(|(_, file)| file).collect();
    files.sort();
    assert_eq!(files, ["decks/Burn.toml", "reviews/Burn/20261206-120000-anna.md"]);
    assert_eq!((messages(&library), messages_in(&library, "Blue")), (own.clone(), blue), "nowhere else");
    library.move_deck("Red/Burn", "Blue").unwrap();
    for folder in ["Red", "Blue"] {
        assert_eq!(messages_in(&library, folder)[0], "Move deck Burn to collection Blue");
    }
    assert_eq!(texts(&library, "Blue/Burn"), ["Ours"]);
    clean(&library);
    assert_eq!(messages(&library), own);
}
