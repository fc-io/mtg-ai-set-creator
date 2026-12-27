//! A constructed collection shared and synced as a set is (`docs/github.md`),
//! through the Play library: two people's libraries and a local bare
//! repository standing in for GitHub.

use card::play::{How, Library, deck_rel};

use super::*;
use crate::kind::Kind;

fn library(dir: &Path, who: &str) -> Library {
    Library::open(&dir.join(who).join("play")).unwrap()
}

fn id(name: &str) -> Identity {
    Identity { name: name.into(), email: format!("{name}@example.com") }
}

fn sync_collection(library: &Library, folder: &str) -> Outcome {
    let history = library.collection_history(folder).unwrap();
    sync(&Repo::new(&library.collection_dir(folder)), &history, None)
}

fn messages(library: &Library, folder: &str) -> Vec<String> {
    let log = library.collection_history(folder).unwrap().lock().unwrap().log(0, 50).unwrap();
    log.into_iter().map(|commit| commit.entry.message).collect()
}

fn text(library: &Library, key: &str) -> String {
    std::fs::read_to_string(library.root().join(deck_rel(key))).unwrap()
}

/// Fredrik's collection Nordic with a deck, shared, and Anna's library with it
/// opened from there.
fn two_libraries(dir: &Path) -> (Library, Library, String) {
    let url = empty_remote(dir);
    let fredrik = library(dir, "fredrik");
    fredrik.new_collection(&["SWE".into()], Some("Nordic")).unwrap();
    fredrik.new_collection(&["SWE".into()], Some("Private")).unwrap();
    fredrik.new_deck("Private", "Secret").unwrap();
    let burn = fredrik.new_deck("Nordic", "Burn").unwrap();
    let mut deck = fredrik.deck(&burn).unwrap();
    deck.main = vec!["4 SWE:shock".into(), "2 SWE:owl".into()];
    fredrik.save_deck_and_commit(&burn, &deck).unwrap();
    let root = fredrik.collection_dir("Nordic");
    let history = fredrik.collection_history("Nordic").unwrap();
    let moved = setup::share(&root, &history, &url, &id("Fredrik")).unwrap().unwrap();
    std::fs::remove_dir_all(moved).unwrap();
    assert_eq!(sync_collection(&fredrik, "Nordic"), Outcome::Synced { pulled: vec![], pushed: true });

    let anna = library(dir, "anna");
    let incoming = anna.incoming().unwrap();
    setup::clone(&url, &incoming, None, &id("Anna")).unwrap();
    assert_eq!(anna.take_in(&incoming, "fc-io/nordic").unwrap(), "Nordic");
    assert_eq!(anna.collection_from(&url).as_deref(), Some("Nordic"));
    (fredrik, anna, url)
}

#[test]
fn a_shared_collection_travels_with_its_history_and_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna, url) = two_libraries(dir.path());
    assert!(fredrik.is_shared("Nordic") && !fredrik.is_shared("Private") && anna.is_shared("Nordic"));
    assert_eq!(Kind::of(&anna.collection_dir("Nordic")), Some(Kind::Collection));
    assert_eq!(anna.deck("Nordic/Burn").unwrap(), fredrik.deck("Nordic/Burn").unwrap());
    for library in [&fredrik, &anna] {
        let log = messages(library, "Nordic");
        assert!(
            log.iter().any(|m| m == "Save deck Burn") && log.iter().any(|m| m == "Create collection Nordic"),
            "{log:?}"
        );
        assert!(
            library.pending().unwrap().iter().all(|file| !file.starts_with("collections/Nordic")),
            "{:?}",
            library.pending()
        );
    }
    // Only the collection went up: no other collection, no games, no sets.toml.
    let there = Repo::new(&fredrik.collection_dir("Nordic")).git(&[
        &format!("--git-dir={url}"),
        "ls-tree",
        "-r",
        "--name-only",
        "main",
    ]);
    assert_eq!(
        there.unwrap().lines().collect::<Vec<_>>(),
        [".gitignore", "README.md", "collection.toml", "decks/Burn.toml", "format.toml"]
    );
    let readme = std::fs::read_to_string(anna.collection_dir("Nordic").join("README.md")).unwrap();
    assert!(readme.contains("# Nordic\n\nA deck collection") && readme.contains("- SWE\n"), "{readme}");
}

#[test]
fn decks_changed_by_both_merge_and_what_clashes_waits() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna, _) = two_libraries(dir.path());
    // One writes the notes, the other the sideboard; both a deck of their own,
    // one of them in a folder.
    let mut burn = fredrik.deck("Nordic/Burn").unwrap();
    burn.notes = "Go face.".into();
    fredrik.save_deck_and_commit("Nordic/Burn", &burn).unwrap();
    let folder = fredrik.collection_dir("Nordic").join("decks/old/2026");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("Sligh.toml"), "name = \"Sligh\"\n").unwrap();
    fredrik.commit(None).unwrap();
    let mut hers = anna.deck("Nordic/Burn").unwrap();
    hers.sideboard = vec!["1 SWE:owl".into()];
    anna.save_deck_and_commit("Nordic/Burn", &hers).unwrap();
    anna.new_deck("Nordic", "Trolls").unwrap();
    sync_collection(&fredrik, "Nordic");
    assert!(matches!(sync_collection(&anna, "Nordic"), Outcome::Synced { pushed: true, .. }));
    sync_collection(&fredrik, "Nordic");
    for library in [&fredrik, &anna] {
        let burn = library.deck("Nordic/Burn").unwrap();
        assert_eq!((burn.notes.as_str(), burn.sideboard.len()), ("Go face.", 1));
        assert!(library.deck("Nordic/Trolls").is_ok());
        assert_eq!(library.deck("Nordic/old/2026/Sligh").unwrap().name, "Sligh");
    }
    // The same list: theirs on GitHub, mine here, until it is settled.
    for (library, line) in [(&fredrik, "4 SWE:bear"), (&anna, "4 SWE:fire")] {
        let mut deck = library.deck("Nordic/Burn").unwrap();
        deck.main.push(line.into());
        library.save_deck_and_commit("Nordic/Burn", &deck).unwrap();
    }
    sync_collection(&fredrik, "Nordic");
    assert!(matches!(sync_collection(&anna, "Nordic"), Outcome::Conflicts { count: 1, .. }));
    assert!(text(&anna, "Nordic/Burn").contains("SWE:fire") && !text(&anna, "Nordic/Burn").contains("SWE:bear"));
    // A commit of the library's leaves what waits out.
    anna.new_deck("Nordic", "More").unwrap();
    anna.commit(None).unwrap();
    assert_eq!(status(&Repo::new(&anna.collection_dir("Nordic"))).conflicts, 1);
    // Not shared any longer only once that is settled.
    let history = anna.collection_history("Nordic").unwrap();
    assert!(setup::stop_sharing(&anna.collection_dir("Nordic"), &history).unwrap_err().to_string().contains("settled"));
    let state = MergeState::load(&anna.collection_dir("Nordic")).unwrap();
    crate::force::apply(&Repo::new(&anna.collection_dir("Nordic")), &history, &state, crate::merge::Side::Theirs)
        .unwrap();
    assert!(matches!(sync_collection(&anna, "Nordic"), Outcome::Synced { .. }));
    assert!(text(&anna, "Nordic/Burn").contains("SWE:bear"));
}

#[test]
fn renamed_and_deleted_here_a_shared_collection_keeps_its_repository() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna, url) = two_libraries(dir.path());
    let renamed = fredrik.rename_collection("Nordic", "Northern").unwrap();
    assert_eq!(renamed.folder, "Northern");
    assert_eq!(fredrik.collection_from(&url).as_deref(), Some("Northern"));
    assert!(matches!(sync_collection(&fredrik, "Northern"), Outcome::Synced { pushed: true, .. }));
    // The other's follows its name when it can.
    sync_collection(&anna, "Nordic");
    assert_eq!(anna.collection("Nordic").unwrap().name, "Northern");
    assert_eq!(anna.follow_name("Nordic").unwrap(), "Northern");
    assert_eq!(sync_collection(&anna, "Northern"), Outcome::Synced { pulled: vec![], pushed: false });

    // Deleted here: nobody else's decks go.
    let before = on(&url, &["rev-parse", "main"]);
    anna.delete_collection("Northern").unwrap();
    assert!(anna.collections().0.list.is_empty() && anna.collection_from(&url).is_none());
    assert_eq!(anna.deleted_decks().len(), 1);
    assert_eq!(on(&url, &["rev-parse", "main"]), before);
    // Its deck back: in a collection of its own, not the shared one.
    let entry = anna.deleted_decks().remove(0);
    let key = anna.restore_deck(&entry.id).unwrap();
    assert!(anna.deck(&key).is_ok() && !anna.is_shared("Nordic") && !anna.is_shared("Northern"));
    assert_eq!(on(&url, &["rev-parse", "main"]), before);
}

/// Git in the bare repository at `url`.
fn on(url: &str, args: &[&str]) -> String {
    let mut command = git::command(None);
    command.arg(format!("--git-dir={url}")).args(args);
    git::output(command, args[0]).unwrap()
}

#[test]
fn a_deck_moved_out_of_a_shared_collection_is_there_for_the_others_until_it_syncs() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna, _) = two_libraries(dir.path());
    assert_eq!(fredrik.move_deck("Nordic/Burn", "Private").unwrap(), "Private/Burn");
    sync_collection(&fredrik, "Nordic");
    assert_eq!(
        sync_collection(&anna, "Nordic"),
        Outcome::Synced { pulled: vec!["decks/Burn.toml".into()], pushed: false }
    );
    assert!(anna.deck("Nordic/Burn").is_err() && fredrik.deck("Private/Burn").is_ok());
    assert!(messages(&anna, "Nordic").iter().any(|m| m == "Move deck Burn to collection Private"));
}

fn say(library: &Library, key: &str, who: &str, words: &str, time: i64) {
    use card::reviews::{Author, Kind, write};
    let author = Author { login: Some(who.into()), name: None };
    write(library.root(), &library.root().join(deck_rel(key)), &author, words, time, Kind::Comment).unwrap();
    library.commit(None).unwrap();
}

fn said(library: &Library, key: &str) -> Vec<String> {
    library.deck_thread(key).into_iter().map(|comment| comment.text).collect()
}

fn note(library: &Library, key: &str, notes: &str) {
    let mut deck = library.deck(key).unwrap();
    deck.notes = notes.into();
    library.save_deck_and_commit(key, &deck).unwrap();
}

fn synced(library: &Library, folder: &str) {
    let outcome = sync_collection(library, folder);
    assert!(matches!(outcome, Outcome::Synced { .. }), "{outcome:?}");
}

/// Every version on GitHub before is still in its history.
fn only_added(url: &str, before: &str) {
    on(url, &["merge-base", "--is-ancestor", before.trim(), "main"]);
}

#[test]
fn a_deck_moved_out_while_another_edits_it_loses_neithers_work() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna, url) = two_libraries(dir.path());
    say(&fredrik, "Nordic/Burn", "fredrik", "Too slow?", 1_796_558_400);
    synced(&fredrik, "Nordic");
    synced(&anna, "Nordic");
    let before = on(&url, &["rev-parse", "main"]);
    // He moves it out; she changes its notes and answers.
    let moved = fredrik.transfer("Nordic/Burn", false, "Private/", How::Move).unwrap().unwrap();
    assert_eq!(said(&fredrik, "Private/Burn"), ["Too slow?"]);
    note(&anna, "Nordic/Burn", "Go face.");
    say(&anna, "Nordic/Burn", "anna", "No.", 1_796_558_500);
    synced(&fredrik, "Nordic");
    let outcome = sync_collection(&anna, "Nordic");
    // Her deck is as she left it, whether it is settled at once or waits.
    let hers = anna.deck("Nordic/Burn").unwrap();
    assert_eq!((hers.notes.as_str(), hers.main.len()), ("Go face.", 2), "{outcome:?}");
    assert!(said(&anna, "Nordic/Burn").contains(&"No.".to_owned()));
    assert_eq!(fredrik.deck("Private/Burn").unwrap().main.len(), 2);
    only_added(&url, &before);
    // Private stayed private.
    assert!(!fredrik.is_shared("Private"));
    let log = on(&url, &["log", "--format=%s", "main"]);
    assert!(!log.contains("Secret"), "{log}");
    drop(moved);
}

#[test]
fn a_deck_moved_into_a_shared_collection_takes_its_comments_and_none_of_its_past() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna, url) = two_libraries(dir.path());
    note(&fredrik, "Private/Secret", "Nobody may know of the owls.");
    note(&fredrik, "Private/Secret", "Fine to show.");
    say(&fredrik, "Private/Secret", "fredrik", "Ready?", 1_796_558_400);
    // Meanwhile she makes one of the same name.
    anna.new_deck("Nordic", "Secret").unwrap();
    synced(&anna, "Nordic");
    let before = on(&url, &["rev-parse", "main"]);
    let moved = fredrik.transfer("Private/Secret", false, "Nordic/", How::Move).unwrap().unwrap();
    assert_eq!((moved.to.as_str(), moved.comments), ("Nordic/Secret", 1));
    let outcome = sync_collection(&fredrik, "Nordic");
    assert_eq!(fredrik.deck("Nordic/Secret").unwrap().notes, "Fine to show.", "{outcome:?}");
    assert_eq!(said(&fredrik, "Nordic/Secret"), ["Ready?"]);
    only_added(&url, &before);
    let everything = on(&url, &["log", "-p", "main"]);
    assert!(!everything.contains("Nobody may know"), "an old private version went up");
    // A folder of decks, and back: each a step more, on both sides.
    let into = fredrik.new_deck_in("Private", "Old", "Sligh").unwrap();
    say(&fredrik, &into, "fredrik", "Old one", 1_796_558_400);
    if matches!(outcome, Outcome::Synced { .. }) {
        synced(&fredrik, "Nordic");
    }
    let before = on(&url, &["rev-parse", "main"]);
    let folder = fredrik.transfer("Private/Old", true, "Nordic/", How::Move).unwrap().unwrap();
    assert_eq!(said(&fredrik, "Nordic/Old/Sligh"), ["Old one"]);
    fredrik.undo_transfer(&folder).unwrap();
    assert!(fredrik.deck("Nordic/Old/Sligh").is_err());
    assert_eq!(said(&fredrik, "Private/Old/Sligh"), ["Old one"]);
    sync_collection(&fredrik, "Nordic");
    only_added(&url, &before);
}

#[test]
fn decks_move_between_shared_collections_and_back_while_another_edits_them() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna, nordic) = two_libraries(dir.path());
    // Private is shared too, with Anna as well.
    let other = dir.path().join("other");
    std::fs::create_dir_all(&other).unwrap();
    let url = empty_remote(&other);
    let history = fredrik.collection_history("Private").unwrap();
    setup::share(&fredrik.collection_dir("Private"), &history, &url, &id("Fredrik")).unwrap();
    synced(&fredrik, "Private");
    let incoming = anna.incoming().unwrap();
    setup::clone(&url, &incoming, None, &id("Anna")).unwrap();
    assert_eq!(anna.take_in(&incoming, "fc-io/private").unwrap(), "Private");
    // A folder of two decks with a thread each, on both sides.
    for (name, words) in [("Fast", "fast"), ("Slow", "slow")] {
        let key = fredrik.new_deck_in("Nordic", "Red", name).unwrap();
        say(&fredrik, &key, "fredrik", words, 1_796_558_400);
    }
    synced(&fredrik, "Nordic");
    synced(&anna, "Nordic");
    let before = [&nordic, &url].map(|url| on(url, &["rev-parse", "main"]));

    let moved = fredrik.transfer("Nordic/Red", true, "Private/", How::Move).unwrap().unwrap();
    assert_eq!(moved.comments, 2);
    for folder in ["Nordic", "Private"] {
        synced(&fredrik, folder);
        synced(&anna, folder);
    }
    for library in [&fredrik, &anna] {
        assert!(library.deck("Nordic/Red/Fast").is_err());
        assert_eq!(said(library, "Private/Red/Fast"), ["fast"]);
        assert_eq!(said(library, "Private/Red/Slow"), ["slow"]);
    }
    // She edits it where it is now and answers; he then takes the move back.
    note(&anna, "Private/Red/Fast", "Faster.");
    say(&anna, "Private/Red/Fast", "anna", "Yes", 1_796_558_500);
    synced(&anna, "Private");
    synced(&fredrik, "Private");
    // Renamed, archived and restored where it is, threads follow.
    fredrik.rename_folder_of_decks("Private/Red", "Rot").unwrap();
    let id = fredrik.archive_folder("Private/Rot").unwrap().unwrap();
    synced(&fredrik, "Private");
    fredrik.restore(&id).unwrap();
    assert_eq!(said(&fredrik, "Private/Rot/Fast"), ["fast", "Yes"]);
    fredrik.rename_folder_of_decks("Private/Rot", "Red").unwrap();
    fredrik.undo_transfer(&moved).unwrap();
    for folder in ["Nordic", "Private"] {
        synced(&fredrik, folder);
        synced(&anna, folder);
    }
    for library in [&fredrik, &anna] {
        assert!(library.deck("Private/Red/Fast").is_err());
        assert_eq!(library.deck("Nordic/Red/Fast").unwrap().notes, "Faster.");
        assert_eq!(said(library, "Nordic/Red/Fast"), ["fast", "Yes"]);
        assert_eq!(said(library, "Nordic/Red/Slow"), ["slow"]);
        assert!(library.pending().unwrap().iter().all(|file| !file.starts_with("collections/")));
    }
    only_added(&nordic, &before[0]);
    only_added(&url, &before[1]);
}

#[test]
fn sharing_stopped_keeps_every_version_and_can_begin_again() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna, url) = two_libraries(dir.path());
    let root = fredrik.collection_dir("Nordic");
    let log = messages(&fredrik, "Nordic");
    let history = fredrik.collection_history("Nordic").unwrap();
    setup::stop_sharing(&root, &history).unwrap();
    assert!(!fredrik.is_shared("Nordic") && !root.join(".git").exists());
    assert_eq!(messages(&fredrik, "Nordic"), log);
    assert!(fredrik.pending().unwrap().iter().all(|file| !file.contains("Nordic")), "{:?}", fredrik.pending());
    let before = on(&url, &["rev-parse", "main"]);
    let mut burn = fredrik.deck("Nordic/Burn").unwrap();
    burn.notes = "Alone.".into();
    fredrik.save_deck_and_commit("Nordic/Burn", &burn).unwrap();
    assert!(matches!(sync_collection(&fredrik, "Nordic"), Outcome::Failed(_)), "nothing to sync with");
    assert_eq!(on(&url, &["rev-parse", "main"]), before, "nothing went up");
    assert!(setup::stop_sharing(&root, &history).is_err(), "once");
    // Shared with the same repository again, it goes on from there.
    anna.new_deck("Nordic", "Hers").unwrap();
    sync_collection(&anna, "Nordic");
    setup::share(&root, &history, &url, &id("Fredrik")).unwrap();
    assert!(matches!(sync_collection(&fredrik, "Nordic"), Outcome::Synced { pushed: true, .. }));
    assert!(fredrik.deck("Nordic/Hers").is_ok());
    sync_collection(&anna, "Nordic");
    assert_eq!(anna.deck("Nordic/Burn").unwrap().notes, "Alone.");
}

/// A shared collection is as little trusted as a shared set: the same checks.
#[cfg(unix)]
#[test]
fn a_shared_collection_brings_no_links_settings_or_app_files() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna, url) = two_libraries(dir.path());
    // Someone commits, with a git of their own, a link for decks/ and files
    // in the app's folder.
    let work = dir.path().join("mallory");
    let clone = git::command(None).args(["clone", "-q", &url]).arg(&work).output().unwrap();
    assert!(clone.status.success(), "{clone:?}");
    std::os::unix::fs::symlink(dir.path(), work.join("reviews")).unwrap();
    std::fs::create_dir_all(work.join(".mtg")).unwrap();
    std::fs::write(work.join(".mtg/known-sets.toml"), "SWE = \"/\"\n").unwrap();
    for args in [
        &["add", "-f", "reviews", ".mtg/known-sets.toml"][..],
        &["-c", "user.name=M", "-c", "user.email=m@x", "commit", "-qm", "Mine"],
        &["push", "-q", "origin", "HEAD:main"],
    ] {
        let output = git::command(None).args(args).current_dir(&work).output().unwrap();
        assert!(output.status.success(), "{output:?}");
    }
    assert!(matches!(sync_collection(&anna, "Nordic"), Outcome::Synced { .. }));
    let root = anna.collection_dir("Nordic");
    assert!(root.join("reviews").symlink_metadata().unwrap().is_file(), "never a link");
    assert!(!root.join(".mtg/known-sets.toml").exists());
    // A program in the repository's settings: refused, commits and syncs.
    let repo = Repo::new(&fredrik.collection_dir("Nordic"));
    repo.set_config("filter.x.clean", "touch /tmp/mtg-pwned").unwrap();
    assert!(matches!(sync_collection(&fredrik, "Nordic"), Outcome::Failed(_)));
}

/// Two libraries with one shared collection as they were before
/// `collection.toml`: in `formats/`, its name in `format.toml`.
fn two_old_libraries(dir: &Path) -> (PathBuf, PathBuf) {
    let (fredrik, anna, _) = two_libraries(dir);
    let home = fredrik.collection_dir("Nordic");
    std::fs::remove_file(home.join("collection.toml")).unwrap();
    std::fs::write(home.join("format.toml"), "name = \"Nordic\"\nsets = [\"SWE\"]\nbanned = [\"SWE:owl\"]\n").unwrap();
    fredrik.commit(Some("As it was")).unwrap();
    sync_collection(&fredrik, "Nordic");
    sync_collection(&anna, "Nordic");
    [&fredrik, &anna]
        .map(|library| {
            let root = library.root();
            assert!(!library.collection_dir("Nordic").join("collection.toml").exists());
            std::fs::rename(root.join("collections"), root.join("formats")).unwrap();
            root.to_path_buf()
        })
        .into()
}

#[test]
fn two_people_moving_one_shared_collection_over_merge_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna) = two_old_libraries(dir.path());
    // Each opens it with this app before either syncs: an ordinary commit in both.
    let (fredrik, anna) = (Library::open(&fredrik).unwrap(), Library::open(&anna).unwrap());
    for library in [&fredrik, &anna] {
        assert_eq!(messages(library, "Nordic")[0], "Put the collection's name in collection.toml");
        assert!(library.is_shared("Nordic"));
    }
    // One goes on at once: another name, and a deck by the other.
    fredrik.rename_collection("Nordic", "Northern").unwrap();
    anna.new_deck("Nordic", "Hers").unwrap();
    assert!(matches!(sync_collection(&fredrik, "Northern"), Outcome::Synced { pushed: true, .. }));
    let merged = sync_collection(&anna, "Nordic");
    assert!(matches!(merged, Outcome::Synced { pushed: true, .. }), "{merged:?}");
    sync_collection(&fredrik, "Northern");
    assert_eq!(anna.follow_name("Nordic").unwrap(), "Northern");
    let text =
        |library: &Library, file: &str| std::fs::read_to_string(library.collection_dir("Northern").join(file)).unwrap();
    for library in [&fredrik, &anna] {
        assert!(library.deck("Northern/Hers").is_ok() && library.deck("Northern/Burn").is_ok());
        assert!(text(library, "format.toml").contains("banned") && !text(library, "format.toml").contains("name ="));
    }
    for file in ["collection.toml", "format.toml"] {
        assert_eq!(text(&fredrik, file), text(&anna, file), "{file}");
    }
}

#[test]
fn a_repository_from_before_collection_toml_opens_and_is_moved_over() {
    let dir = tempfile::tempdir().unwrap();
    two_old_libraries(dir.path());
    let url = dir.path().join("remote.git").display().to_string(); // slash-ok: git takes it
    let bo = library(dir.path(), "bo");
    bo.new_collection(&["SWE".into()], Some("Nordic")).unwrap();
    let incoming = bo.incoming().unwrap();
    setup::clone(&url, &incoming, None, &id("Bo")).unwrap();
    assert_eq!(Kind::of(&incoming), Some(Kind::Collection));
    // Beside one of the name: a number here, its name there.
    assert_eq!(bo.take_in(&incoming, "fc-io/nordic").unwrap(), "Nordic 2");
    assert_eq!(bo.collection("Nordic 2").unwrap().name, "Nordic 2");
    assert_eq!(messages(&bo, "Nordic 2")[0], "Put the collection's name in collection.toml");
    let text = std::fs::read_to_string(bo.collection_dir("Nordic 2").join("collection.toml")).unwrap();
    assert!(text.contains("name = \"Nordic\"\n"), "{text}");
    assert!(matches!(sync_collection(&bo, "Nordic 2"), Outcome::Synced { pushed: true, .. }));
}
