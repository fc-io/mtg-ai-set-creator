//! Decks and folders moved and copied between collections: names taken,
//! what comes along, cut short or failing at every step, and taken back.
use super::*;
use crate::play::transfer::STOP;
use crate::play::{How, Transferred};
use crate::reviews::{self, Author, Kind};

/// The collections Red and Blue. Red has Burn, and Aggro with a Burn of its
/// own, Fast/Rush in it, a note and an empty folder; each deck a comment.
fn red_and_blue() -> (tempfile::TempDir, Library) {
    let (dir, library) = library();
    for name in ["Red", "Blue"] {
        library.new_collection(&codes(&["SWE"]), Some(name)).unwrap();
    }
    for (folder, name, card) in
        [("", "Burn", "4 SWE:shock"), ("Aggro", "Burn", "3 SWE:bolt"), ("Aggro/Fast", "Rush", "2 SWE:goblin")]
    {
        library.new_deck_from_in("Red", folder, name, &deck(name, &[card])).unwrap();
    }
    let aggro = library.collection_dir("Red").join("decks/Aggro");
    std::fs::write(aggro.join("ideas.txt"), "More haste").unwrap();
    std::fs::create_dir(aggro.join("Later")).unwrap();
    for (key, text) in [("Red/Burn", "top"), ("Red/Aggro/Burn", "aggro"), ("Red/Aggro/Fast/Rush", "rush")] {
        comment(&library, key, text);
        library.flag_deck(key, true).unwrap();
    }
    library.commit(None).unwrap();
    (dir, library)
}

fn comment(library: &Library, key: &str, text: &str) {
    let author = Author { login: Some("anna".into()), name: None };
    let path = library.root().join(deck_rel(key));
    reviews::write(library.root(), &path, &author, text, 1_796_558_400, Kind::Comment).unwrap();
}

fn says(library: &Library, key: &str) -> Vec<String> {
    library.deck_thread(key).into_iter().map(|comment| comment.text).collect()
}

fn keys(library: &Library) -> Vec<String> {
    let mut keys: Vec<String> = library.all_deck_keys().into_iter().map(|(_, key)| key).collect();
    keys.sort();
    keys
}

fn main_of(library: &Library, key: &str) -> Vec<String> {
    library.deck(key).unwrap().main
}

fn clean(library: &Library) {
    assert!(library.pending().unwrap().is_empty(), "{:?}", library.pending());
}

fn go(library: &Library, from: &str, is_dir: bool, into: &str, how: How) -> Transferred {
    library.transfer(from, is_dir, into, how).unwrap().unwrap()
}

/// Every file under `collections/`, with what it holds.
fn everything(library: &Library) -> Vec<(String, String)> {
    let mut all: Vec<(String, String)> = crate::folders::files_under(&library.collections_dir())
        .into_iter()
        .map(|path| (crate::paths::rel(library.root(), &path), std::fs::read_to_string(&path).unwrap()))
        .collect();
    all.sort();
    all
}

#[test]
fn a_name_taken_gets_a_number_and_nothing_is_overwritten() {
    let (_dir, library) = red_and_blue();
    library.new_deck_from("Blue", "Burn", &deck("Burn", &["1 SWE:island"])).unwrap();
    let theirs = std::fs::read(library.root().join(deck_rel("Blue/Burn"))).unwrap();
    let moved = go(&library, "Red/Burn", false, "Blue/", How::Move);
    assert_eq!((moved.to.as_str(), moved.comments), ("Blue/Burn 2", 1));
    assert_eq!(moved.renamed, Some(("Burn".into(), "Burn 2".into())));
    assert_eq!(library.deck("Blue/Burn 2").unwrap().name, "Burn 2");
    assert_eq!(messages_in(&library, "Blue")[0], "Move deck Burn to collection Blue as Burn 2");
    let copy = go(&library, "Red/Aggro/Burn", false, "Blue/", How::Copy);
    assert_eq!(copy.to, "Blue/Burn 3");
    // A deck called so in a file of another name counts too.
    std::fs::write(library.root().join(deck_rel("Blue/x")), "name = \"Rush\"\n").unwrap();
    assert_eq!(go(&library, "Red/Aggro/Fast/Rush", false, "Blue/", How::Copy).to, "Blue/Rush 2");
    // A folder's is the folder's own: its decks keep theirs.
    library.new_deck_in("Blue", "aggro", "Burn").unwrap();
    assert_eq!(go(&library, "Red/Aggro", true, "Blue/", How::Move).to, "Blue/Aggro 2");
    assert_eq!(main_of(&library, "Blue/Aggro 2/Burn"), ["3 SWE:bolt"]);
    assert_eq!(std::fs::read(library.root().join(deck_rel("Blue/Burn"))).unwrap(), theirs);
    library.commit(None).unwrap();
    clean(&library);
}

#[test]
fn a_move_takes_everything_along_and_a_copy_starts_fresh() {
    let (_dir, library) = red_and_blue();
    let copy = go(&library, "Red/Aggro", true, "Blue/", How::Copy);
    assert_eq!((copy.to.as_str(), copy.comments), ("Blue/Aggro", 0));
    for key in ["Blue/Aggro/Burn", "Blue/Aggro/Fast/Rush"] {
        assert!(!library.deck(key).unwrap().is_flagged() && says(&library, key).is_empty(), "{key}");
    }
    assert!(library.deck("Red/Aggro/Burn").unwrap().is_flagged());
    assert_eq!(says(&library, "Red/Aggro/Burn"), ["aggro"]);
    assert_eq!(messages_in(&library, "Blue")[..2], ["Copy folder Aggro from collection Red", "Create collection Blue"]);
    assert_eq!(library.undo_transfer(&copy).unwrap(), None);
    assert_eq!(library.deleted_decks()[0].card.as_deref(), Some("Aggro (2 decks)"));
    let before = everything(&library);

    let moved = go(&library, "Red/Aggro", true, "Blue/", How::Move);
    assert_eq!((moved.to.as_str(), moved.comments), ("Blue/Aggro", 2));
    assert_eq!(keys(&library), ["Blue/Aggro/Burn", "Blue/Aggro/Fast/Rush", "Red/Burn"]);
    let home = library.collection_dir("Blue").join("decks/Aggro");
    assert_eq!(std::fs::read_to_string(home.join("ideas.txt")).unwrap(), "More haste");
    assert!(home.join("Later").is_dir() && !library.collection_dir("Red").join("decks/Aggro").exists());
    for (key, text) in [("Blue/Aggro/Burn", "aggro"), ("Blue/Aggro/Fast/Rush", "rush"), ("Red/Burn", "top")] {
        assert!(library.deck(key).unwrap().is_flagged(), "{key}");
        assert_eq!(says(&library, key), [text], "{key}");
    }
    clean(&library);

    let back = library.undo_transfer(&moved).unwrap().unwrap();
    assert_eq!((back.to.as_str(), back.comments), ("Red/Aggro", 2));
    assert_eq!(everything(&library), before, "every file as it was");
    assert_eq!(messages_in(&library, "Red")[0], "Undo Move folder Aggro to collection Blue");
    assert_eq!(messages_in(&library, "Blue")[0], "Undo Move folder Aggro to collection Blue");
    clean(&library);
}

#[test]
fn a_copy_in_its_own_collection_is_a_duplicate() {
    let (_dir, library) = red_and_blue();
    let copy = go(&library, "Red/Burn", false, "Red/", How::Copy);
    assert_eq!(copy.to, "Red/Burn 2");
    assert!(library.deck("Red/Burn 2").unwrap().is_flagged(), "as Duplicate… has it");
    assert!(says(&library, "Red/Burn 2").is_empty() && says(&library, "Red/Burn") == ["top"]);
    assert_eq!(go(&library, "Red/Aggro", true, "Red/", How::Copy).to, "Red/Aggro 2");
    assert_eq!(says(&library, "Red/Aggro/Burn"), ["aggro"], "its thread is still its own");
    for into in ["Red/Aggro", "Red/Aggro/Fast"] {
        let err = library.transfer("Red/Aggro", true, into, How::Copy).unwrap_err().to_string();
        assert!(err.contains("into itself"), "{err}");
    }
    // A move keeps to what a set does: a taken name is refused.
    let err = library.transfer("Red/Burn", false, "Red/Aggro", How::Move).unwrap_err().to_string();
    assert!(err.contains("already has a Burn.toml"), "{err}");
    assert_eq!(library.transfer("Red/Burn", false, "Red/", How::Move).unwrap(), None);
    let moved = go(&library, "Red/Burn", false, "Red/Aggro/Fast", How::Move);
    library.undo_transfer(&moved).unwrap();
    assert!(library.deck("Red/Burn").is_ok() && says(&library, "Red/Burn") == ["top"]);
    clean(&library);
}

#[test]
fn an_undo_takes_back_what_was_said_and_changed_since() {
    let (_dir, library) = red_and_blue();
    library.new_deck("Blue", "Burn").unwrap();
    let moved = go(&library, "Red/Burn", false, "Blue/", How::Move);
    let mut deck = library.deck("Blue/Burn 2").unwrap();
    deck.notes = "Go face.".into();
    library.save_deck_and_commit("Blue/Burn 2", &deck).unwrap();
    let path = library.root().join(deck_rel("Blue/Burn 2"));
    let bo = Author { login: Some("bo".into()), name: None };
    reviews::write(library.root(), &path, &bo, "later", 1_796_558_500, Kind::Comment).unwrap();
    let back = library.undo_transfer(&moved).unwrap().unwrap();
    assert_eq!(back.to, "Red/Burn");
    let deck = library.deck("Red/Burn").unwrap();
    assert_eq!((deck.name.as_str(), deck.notes.as_str()), ("Burn", "Go face."));
    assert_eq!(says(&library, "Red/Burn"), ["top", "later"]);
    assert_eq!(keys(&library), ["Blue/Burn", "Red/Aggro/Burn", "Red/Aggro/Fast/Rush", "Red/Burn"]);
    clean(&library);
    // Its History has the versions from before.
    let log = library.collection_history("Red").unwrap().lock().unwrap().clone();
    let log = log.file_versions(&mut Default::default(), &[("decks/Burn.toml".to_owned(), 50)]).remove(0).log;
    assert_eq!(log.last().unwrap().message, "Create deck Burn");
    // Its place taken by now, or gone from where it went: said, nothing changed.
    let moved = go(&library, "Red/Burn", false, "Blue/", How::Move);
    library.new_deck("Red", "Burn").unwrap();
    let before = everything(&library);
    assert!(library.undo_transfer(&moved).unwrap_err().to_string().contains("has its place by now"));
    assert_eq!(everything(&library), before);
    library.delete_deck(&moved.to).unwrap();
    assert!(library.undo_transfer(&moved).unwrap_err().to_string().contains("isn't where it went"));
}

/// Stopped at each step in turn: a failure before anything was taken away
/// leaves all as it was; the app gone leaves every deck, with its cards and
/// its comments, in one of the two or in both.
#[test]
fn stopped_at_any_step_a_move_loses_nothing() {
    for (from, is_dir) in [("Red/Burn", false), ("Red/Aggro", true)] {
        for gone in [false, true] {
            let mut at = 0;
            loop {
                let (_dir, library) = red_and_blue();
                let before = everything(&library);
                STOP.set(Some((at, gone)));
                let result = library.transfer(from, is_dir, "Blue/", How::Move);
                let stopped = STOP.take().is_none();
                let context = format!("{from}, step {at}, gone: {gone}");
                if !stopped {
                    result.unwrap();
                    assert!(at >= 5, "{context}");
                    break;
                }
                let err = format!("{:#}", result.unwrap_err());
                if !gone && err.contains("stays where it was") {
                    assert_eq!(everything(&library), before, "{context}");
                }
                let library = Library::open(library.root()).unwrap();
                let now = everything(&library);
                for (file, text) in &before {
                    // Named by what they hold: every one has a card or words of its own.
                    let there = now
                        .iter()
                        .any(|(other, held)| held == text && other.rsplit('/').next() == file.rsplit('/').next());
                    assert!(there, "{context}: {file} is lost: {now:#?}");
                }
                // The next commit takes what waits, and it can be done over.
                library.commit(None).unwrap();
                clean(&library);
                if library.root().join(deck_rel("Red/Burn")).exists() {
                    go(&library, "Red/Burn", false, "Blue/", How::Move);
                    clean(&library);
                }
                at += 1;
            }
        }
    }
}

#[test]
fn a_copy_that_fails_leaves_nothing_behind() {
    for at in 0..4 {
        let (_dir, library) = red_and_blue();
        let before = everything(&library);
        STOP.set(Some((at, false)));
        let result = library.transfer("Red/Aggro", true, "Blue/", How::Copy);
        STOP.set(None);
        assert!(result.is_err(), "step {at}");
        assert_eq!(everything(&library), before, "step {at}");
        assert!(!library.collection_dir("Blue").join("decks/Aggro").exists(), "no empty folder");
    }
}

#[test]
fn one_that_doesnt_read_moves_as_it_is_and_links_dont() {
    let (_dir, library) = red_and_blue();
    let broken = "name = \"Odd\nmain = [";
    std::fs::write(library.root().join(deck_rel("Red/Odd")), broken).unwrap();
    std::fs::write(library.root().join(deck_rel("Red/Mine")), "# mine\nname = \"Mine\" # so\nflag = true\nnew = 1\n")
        .unwrap();
    let odd = go(&library, "Red/Odd", false, "Blue/", How::Move);
    assert_eq!(std::fs::read_to_string(library.root().join(deck_rel(&odd.to))).unwrap(), broken);
    // Comments and fields of a newer version stay as written.
    let mine = go(&library, "Red/Mine", false, "Blue/", How::Copy);
    let text = std::fs::read_to_string(library.root().join(deck_rel(&mine.to))).unwrap();
    assert_eq!(text, "# mine\nname = \"Mine\" # so\nnew = 1\n");
    for (from, is_dir, into) in [
        ("Red/", true, "Blue/"),
        ("Red/Nope", false, "Blue/"),
        ("Red/Nope", true, "Blue/"),
        ("Red/Burn", false, "Nope/"),
        ("Red/Burn", false, "Blue/Nope"),
        ("Red/../Burn", false, "Blue/"),
    ] {
        for how in [How::Move, How::Copy] {
            assert!(library.transfer(from, is_dir, into, how).is_err(), "{from} into {into}");
        }
    }
}

#[test]
fn the_sets_a_deck_needs_there_are_told() {
    let (_dir, library) = red_and_blue();
    let mut deck = library.deck("Red/Aggro/Burn").unwrap();
    deck.interest = vec!["NOR:owl".into()];
    deck.sideboard = vec!["1 SWE:bear".into(), "2 DAN:wolf".into()];
    library.save_deck("Red/Aggro/Burn", &deck).unwrap();
    assert_eq!(library.sets_missing_for("Red/Aggro", true, "Blue"), ["DAN", "NOR"]);
    assert_eq!(library.sets_missing_for("Red/Burn", false, "Blue"), Vec::<String>::new());
}

/// Without git decks are only files: they move, and are recorded later.
#[cfg(unix)]
#[test]
fn decks_move_without_git() {
    use crate::git_check::StandIn;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("play");
    {
        let _computer = StandIn::with_path(dir.path());
        let library = Library::open(&root).unwrap();
        for name in ["Red", "Blue"] {
            library.new_collection(&[], Some(name)).unwrap();
        }
        library.new_deck("Red", "Burn").unwrap();
        let moved = go(&library, "Red/Burn", false, "Blue/", How::Move);
        assert_eq!(keys(&library), ["Blue/Burn"]);
        library.undo_transfer(&moved).unwrap();
        assert_eq!(keys(&library), ["Red/Burn"]);
    }
    let library = Library::open(&root).unwrap();
    library.commit(None).unwrap();
    clean(&library);
}
