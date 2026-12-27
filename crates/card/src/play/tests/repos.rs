//! A repository per collection, and the move to it from the library's one
//! history. The old library is a real one: the bundle is the history the
//! app kept before collections had their own, of a few decks from before
//! collections, collections renamed and deleted, decks renamed, moved and deleted
//! and an agent's step.
use super::*;
use crate::history::History;
use crate::play::layout::GIVEN;

const BUNDLE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/play-library-before-format-repos.bundle");
const NORDIC: &str = "Nordic Åäö -Old- [x]";

fn git(root: &Path, args: &[&str]) -> String {
    let output = crate::git::command()
        .env("GIT_DIR", root.join(".mtg/history.git"))
        .env("GIT_WORK_TREE", root)
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    crate::git::check(output, args[0]).unwrap()
}

/// The old library's folder, as the app before this left it.
fn old() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("play");
    std::fs::create_dir_all(root.join(".mtg")).unwrap();
    let to = root.join(".mtg/history.git");
    let init = crate::git::command().args(["init", "-q", "--bare", "--initial-branch=main"]).arg(&to).output().unwrap();
    crate::git::check(init, "init").unwrap();
    git(&root, &["-c", "protocol.file.allow=always", "fetch", "-q", BUNDLE, "main:main"]);
    git(&root, &["reset", "-q", "--hard"]);
    (dir, root)
}

/// The messages of the versions of `file` in the collection `folder`, newest first.
fn versions(library: &Library, folder: &str, file: &str) -> Vec<String> {
    let history = library.collection_history(folder).unwrap();
    let history = history.lock().unwrap();
    history.file_log(file, 0, 50).unwrap().into_iter().map(|entry| entry.message).collect()
}

fn text_at(library: &Library, folder: &str, file: &str, back: usize) -> String {
    let history = library.collection_history(folder).unwrap();
    let history = history.lock().unwrap();
    let id = history.file_log(file, back, 1).unwrap().remove(0).id;
    String::from_utf8(history.file_at(&id, file).unwrap().unwrap()).unwrap()
}

/// Every file in the library's folder but the histories, with its text.
fn all_files(root: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut std::collections::BTreeMap<String, Vec<u8>>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                if entry.file_name() != ".mtg" {
                    walk(root, &path, out);
                }
            } else {
                out.insert(crate::paths::rel(root, &path), std::fs::read(&path).unwrap());
            }
        }
    }
    let mut out = Default::default();
    walk(root, root, &mut out);
    out
}

#[test]
fn opening_an_old_library_gives_each_collection_its_past() {
    let (_dir, root) = old();
    let before = all_files(&root);
    let old_log = git(&root, &["log", "--format=%H"]);
    let library = Library::open(&root).unwrap();
    // Every file as it was, by its name in collections/, but the names'.
    let after = all_files(&root);
    let was: Vec<(String, Vec<u8>)> =
        before.into_iter().map(|(file, bytes)| (file.replacen("formats/", "collections/", 1), bytes)).collect();
    let same = |file: &str| !file.ends_with("/format.toml");
    assert!(was.iter().filter(|(file, _)| same(file)).all(|(file, bytes)| after.get(file) == Some(bytes)));
    let new: Vec<&String> = after.keys().filter(|file| !was.iter().any(|(was, _)| was == *file)).collect();
    assert!(new.len() == 2 && new.iter().all(|file| file.ends_with("/collection.toml")), "{new:?}");
    assert!(library.pending().unwrap().is_empty(), "{:?}", library.pending());

    // A deck from before collections, through the move and a renamed folder.
    assert_eq!(
        versions(&library, NORDIC, "decks/burn.toml"),
        ["Save deck Burn", "Save deck Burn", "Save deck Burn", "Save deck Burn", "Create deck Burn"]
    );
    assert!(text_at(&library, NORDIC, "decks/burn.toml", 4).contains("\"1 SWE:shock\""));
    // One moved in from another collection, where it was renamed.
    assert_eq!(
        versions(&library, NORDIC, "decks/Red Deck.toml"),
        [
            "Save deck Red Deck",
            "Save deck Red Deck",
            "Rename deck Sligh to Red Deck",
            "Save deck Sligh",
            "Create deck Sligh"
        ]
    );
    // Its format.toml, and an agent's step as the agent's.
    let log = versions(&library, NORDIC, "format.toml");
    assert_eq!((log.len(), log[0].as_str()), (3, GIVEN), "{log:?}");
    let history = library.collection_history(NORDIC).unwrap();
    let trolls = history.lock().unwrap().file_log("decks/Trolls é.toml", 0, 9).unwrap();
    assert_eq!((trolls.len(), trolls[0].author), (2, crate::history::Author::Agent));
    assert!(trolls[0].who.is_agent());
    // Times as they were.
    let was = git(&root, &["log", "-1", "--format=%at %ct", "--grep=more trolls"]);
    let shown = format!("{} {}", trolls[0].time, trolls[0].time);
    assert_eq!(was.trim(), shown);

    // Another collection in a folder the first was called by once: its own
    // past alone, with the deck that left it and the one deleted.
    let log = messages_in(&library, "SWE + NOR");
    assert_eq!(
        log,
        [
            GIVEN,
            "Change the sets of format SWE + NOR",
            "Create deck Stay",
            "Delete deck Gone",
            "Create deck Gone",
            "Move deck Red Deck to format Nordic Åäö \"Old\" [x]",
            "Save deck Red Deck",
            "Rename deck Sligh to Red Deck",
            "Save deck Sligh",
            "Create deck Sligh",
            "Create format SWE",
        ]
    );
    // The library's own: everything it had, and one commit more, in which
    // it only lets go.
    let log = git(&root, &["log", "--format=%H"]);
    assert_eq!(log.lines().skip(1).collect::<Vec<_>>(), old_log.lines().collect::<Vec<_>>());
    assert_eq!(messages(&library)[0], "Keep each collection's history in its own folder");
    let kept = git(&root, &["ls-files"]);
    assert!(
        !kept.contains("formats/")
            && !kept.contains("collections/")
            && kept.contains("sets.toml")
            && kept.contains("games/"),
        "{kept}"
    );
}

#[test]
fn the_move_to_repositories_is_done_once() {
    let (_dir, root) = old();
    let library = Library::open(&root).unwrap();
    let (own, nordic) = (messages(&library), messages_in(&library, NORDIC));
    let again = Library::open(&root).unwrap();
    assert!(!again.separate_collections().unwrap());
    assert_eq!((messages(&again), messages_in(&again, NORDIC)), (own, nordic));
    assert!(!root.join("collections").join(NORDIC).join(".mtg").read_dir().unwrap().flatten().any(|entry| {
        let name = entry.file_name();
        name.to_string_lossy().contains("new") || name.to_string_lossy().contains("unfinished")
    }));
}

#[test]
fn a_move_to_repositories_cut_short_goes_on() {
    let (_dir, root) = old();
    let library = Library::at(&root);
    library.move_folders().unwrap();
    // One collection done, another's half made, then the app was killed.
    library.collection_history("SWE + NOR").unwrap();
    let half = library.collection_dir(NORDIC).join(".mtg/history.git.new-1");
    std::fs::create_dir_all(&half).unwrap();
    std::fs::write(half.join("HEAD"), "ref: refs/heads/main\n").unwrap();
    assert!(git(&root, &["ls-files"]).contains("formats/"), "the library still has them");
    // Meanwhile edits, recorded or not.
    std::fs::write(root.join(crate::play::deck_rel("SWE + NOR/Stay")), deck("Stay", &["1 SWE:shock"]).to_toml())
        .unwrap();
    std::fs::write(root.join(crate::play::deck_rel(&deck_key(NORDIC, "burn"))), deck("Burn", &[]).to_toml()).unwrap();

    let library = Library::open(&root).unwrap();
    assert_eq!(versions(&library, NORDIC, "decks/burn.toml").len(), 5);
    assert!(!git(&root, &["ls-files"]).contains("collections/"));
    // The edits that waited are the collections' next versions.
    let mut waiting = [deck_rel("SWE + NOR/Stay"), deck_rel(&deck_key(NORDIC, "burn"))];
    waiting.sort_by_key(|file| file.contains("SWE + NOR"));
    assert_eq!(library.pending().unwrap(), waiting);
    library.commit(None).unwrap();
    assert_eq!(messages_in(&library, "SWE + NOR")[..2], ["Save deck Stay", GIVEN]);
    assert_eq!(versions(&library, NORDIC, "decks/burn.toml").len(), 6);
    assert!(!library.collection_dir(NORDIC).join(".mtg/called-in-the-library").exists(), "done with");
}

#[test]
fn edits_that_waited_in_an_old_library_are_a_version_in_its_collection() {
    let (_dir, root) = old();
    let burn = format!("formats/{NORDIC}/decks/burn.toml");
    std::fs::write(root.join(&burn), deck("Burn", &[]).to_toml()).unwrap();
    let library = Library::open(&root).unwrap();
    assert_eq!(versions(&library, NORDIC, "decks/burn.toml")[..2], ["Save the changes that waited", "Save deck Burn"]);
    assert!(library.pending().unwrap().is_empty());
}

#[test]
fn an_older_app_on_the_library_loses_nothing() {
    let (_dir, root) = old();
    Library::open(&root).unwrap();
    // The app before this: its files in formats/, in the library's history.
    let old_app = History::open(&root).unwrap();
    let new = "formats/Later/format.toml".to_owned();
    std::fs::create_dir_all(root.join("formats/Later")).unwrap();
    std::fs::write(root.join(&new), "name = \"Later\"\nsets = [\"SWE\"]\n").unwrap();
    old_app.commit_files("Create format Later", &[new]).unwrap();

    let library = Library::open(&root).unwrap();
    assert!(!git(&root, &["ls-files"]).contains("formats/"), "let go again");
    assert_eq!(messages_in(&library, "Later"), [GIVEN, "Create format Later"]);
    assert!(library.pending().unwrap().is_empty(), "{:?}", library.pending());
}

#[test]
fn a_library_whose_collections_cant_be_moved_yet_stays_as_it_was() {
    let (_dir, root) = old();
    let lock = root.join(".mtg/history.git/index.lock");
    std::fs::write(&lock, "").unwrap();
    let library = Library::open(&root).unwrap();
    assert_eq!(library.collections().0.list.len(), 2);
    assert!(git(&root, &["ls-tree", "-r", "--name-only", "HEAD"]).contains("formats/"));
    std::fs::remove_file(&lock).unwrap();
    let library = Library::open(&root).unwrap();
    assert!(!git(&root, &["ls-files"]).contains("formats/"));
    assert_eq!(versions(&library, NORDIC, "decks/burn.toml").len(), 5);
}

#[test]
fn a_new_collection_has_a_repository_and_the_library_none_of_it() {
    let (_dir, library) = library();
    let own = messages(&library);
    let a = library.new_collection(&codes(&["SWE"]), None).unwrap().folder;
    assert!(library.collection_dir(&a).join(".mtg/history.git/HEAD").is_file(), "made with the collection");
    assert!(!library.collection_dir(&a).join(".git").exists() && !library.is_shared(&a), "local, as an unshared set");
    let burn = library.new_deck(&a, "Burn").unwrap();
    assert_eq!(messages_in(&library, &a), ["Create deck Burn", "Create collection SWE"]);
    assert_eq!(messages(&library), own, "nothing in the library's own");
    // What else is put in its folder is recorded with it, as in a set's.
    let b = library.new_collection(&codes(&["NOR"]), None).unwrap().folder;
    library.save_deck(&burn, &deck("Burn", &["1 SWE:shock"])).unwrap();
    std::fs::write(library.collection_dir(&b).join("README.md"), "Mine").unwrap();
    library.commit(None).unwrap().unwrap();
    assert_eq!(
        (&messages_in(&library, &a)[0], &messages_in(&library, &b)[0]),
        (&"Save deck Burn".into(), &"Edit README.md".into())
    );
}

#[test]
fn a_deck_moved_between_collections_is_in_a_history_whatever_happens() {
    let (_dir, library) = library();
    let (a, b) =
        (library.new_collection(&codes(&["A"]), None).unwrap(), library.new_collection(&codes(&["B"]), None).unwrap());
    let key = library.new_deck(&a.folder, "Burn").unwrap();
    let moved = library.move_deck(&key, &b.folder).unwrap();
    let message = "Move deck Burn to collection B";
    assert_eq!((&messages_in(&library, "A")[0][..], &messages_in(&library, "B")[0][..]), (message, message));
    // Cut short after the file moved, before either commit.
    let (from, to) =
        (library.root().join(crate::play::deck_rel(&moved)), library.root().join(crate::play::deck_rel(&key)));
    std::fs::rename(&from, &to).unwrap();
    let library = Library::open(library.root()).unwrap();
    assert_eq!(library.all_deck_keys().len(), 1);
    library.commit(None).unwrap();
    assert_eq!(
        (&messages_in(&library, "A")[0][..], &messages_in(&library, "B")[0][..]),
        ("Save deck Burn", "Delete deck Burn")
    );
}

#[test]
fn a_deleted_collection_comes_back_with_its_decks_past() {
    let (_dir, library) = library();
    library.new_collection(&codes(&["SWE"]), None).unwrap();
    let burn = library.new_deck("SWE", "Burn").unwrap();
    library.new_deck("SWE", "Other").unwrap();
    library.save_deck_and_commit(&burn, &deck("Burn", &["1 SWE:shock"])).unwrap();
    library.delete_collection("SWE").unwrap();
    assert!(!library.collection_dir("SWE").exists());
    // Another of the name meanwhile starts anew.
    library.new_collection(&codes(&["SWE"]), None).unwrap();
    assert_eq!(messages_in(&library, "SWE"), ["Create collection SWE"]);
    library.delete_collection("SWE").unwrap();
    // The one last deleted comes back; the first is still put aside.
    let entry = library.deleted_decks().into_iter().find(|entry| entry.card.as_deref() == Some("Burn")).unwrap();
    assert_eq!(library.restore_deck(&entry.id).unwrap(), "SWE/Burn");
    assert_eq!(messages_in(&library, "SWE")[..2], ["Restore deck Burn", "Delete collection SWE"]);
    assert!(library.deck("SWE/Other").is_err(), "only the deck restored");
}

#[test]
fn a_folder_keeps_its_name_while_a_sync_works_in_it() {
    let (_dir, library) = library();
    library.new_collection(&codes(&["SWE"]), None).unwrap();
    library.new_deck("SWE", "Burn").unwrap();
    let syncing = crate::play::Busy::new(&library.collection_dir("SWE"));
    let collection = library.rename_collection("SWE", "Standard").unwrap();
    assert_eq!((collection.name.as_str(), collection.folder.as_str()), ("Standard", "SWE"));
    assert!(library.delete_collection("SWE").is_err(), "nor deleted under it");
    assert_eq!(library.follow_name("SWE").unwrap(), "SWE");
    drop(syncing);
    assert_eq!(library.follow_name("SWE").unwrap(), "Standard");
    assert_eq!(library.follow_name("Standard").unwrap(), "Standard");
    assert_eq!(messages_in(&library, "Standard")[..2], ["Rename collection SWE to Standard", "Create deck Burn"]);
    assert!(library.pending().unwrap().is_empty());
}

#[test]
fn decks_in_folders_are_carried_moved_and_deleted_as_any() {
    let (_dir, root) = old();
    // The app before this, with folders in decks/.
    let old_app = History::open(&root).unwrap();
    let key = deck_key("SWE + NOR", "Aggro/Red/Fast");
    let rel = crate::play::deck_rel(&key).replacen("collections/", "formats/", 1);
    std::fs::create_dir_all(root.join(&rel).parent().unwrap()).unwrap();
    for (lines, message) in [(vec![], "Create deck Fast"), (vec!["4 SWE:shock"], "Save deck Fast")] {
        std::fs::write(root.join(&rel), deck("Fast", &lines).to_toml()).unwrap();
        old_app.commit_files(message, std::slice::from_ref(&rel)).unwrap();
    }
    let library = Library::open(&root).unwrap();
    assert_eq!(versions(&library, "SWE + NOR", "decks/Aggro/Red/Fast.toml"), ["Save deck Fast", "Create deck Fast"]);
    library.move_deck(&key, NORDIC).unwrap();
    assert_eq!(messages_in(&library, "SWE + NOR")[0], messages_in(&library, NORDIC)[0]);
    let deep = library.new_deck_in("SWE + NOR", "Aggro/New", "Deep").unwrap();
    library.delete_deck(&deep).unwrap();
    assert_eq!(messages_in(&library, "SWE + NOR")[..2], ["Delete deck Deep", "Create deck Deep"]);
    library.new_deck_in("SWE + NOR", "Aggro", "Kept").unwrap();
    library.delete_collection("SWE + NOR").unwrap();
    assert!(!library.collection_dir("SWE + NOR").exists());
    let kept = library.deleted_decks().into_iter().find(|entry| entry.card.as_deref() == Some("Kept")).unwrap();
    assert_eq!(library.restore_deck(&kept.id).unwrap(), "SWE + NOR/Aggro/Kept");
    assert!(library.pending().unwrap().is_empty(), "{:?}", library.pending());
}

#[test]
fn a_decks_past_goes_along_to_another_collection_and_stays_out_of_a_shared_one() {
    let (_dir, library) = library();
    for name in ["Mine", "Other"] {
        library.new_collection(&codes(&["SWE"]), Some(name)).unwrap();
    }
    library.new_deck("Other", "Kept").unwrap();
    let key = library.new_deck("Mine", "Burn").unwrap();
    library.save_deck_and_commit(&key, &deck("Burn", &["4 SWE:shock"])).unwrap();
    let before = messages_in(&library, "Other");
    // An edit not recorded yet is a version of its own, before the move.
    library.save_deck(&key, &deck("Burn", &["4 SWE:shock", "2 SWE:bolt"])).unwrap();
    let moved = library.move_deck(&key, "Other").unwrap();
    let listed = |library: &Library, key: &str| -> Vec<String> {
        let rel = crate::play::deck_rel(key);
        let (folder, file) = place(&rel).unwrap();
        let history = library.collection_history(folder).unwrap().lock().unwrap().clone();
        let read = history.file_versions(&mut Default::default(), &[(file.to_owned(), 50)]).remove(0);
        read.log.into_iter().map(|entry| entry.message).collect()
    };
    let past = ["Move deck Burn to collection Other", "Save deck Burn", "Save deck Burn", "Create deck Burn"];
    assert_eq!(listed(&library, &moved), past);
    assert!(library.pending().unwrap().is_empty(), "{:?}", library.pending());
    // The collection's own line is as it was, and nothing odd is on disk.
    let dir = library.collection_dir("Other");
    let own = git(&dir, &["log", "--first-parent", "--format=%s"]);
    let own: Vec<&str> = own.lines().collect();
    assert_eq!(own[..2], ["Move deck Burn to collection Other", "Bring in the earlier versions from collection Mine"]);
    assert_eq!(own[2..], before);
    assert_eq!(
        git(&dir, &["ls-tree", "-r", "--name-only", "HEAD"]),
        "collection.toml\ndecks/Burn.toml\ndecks/Kept.toml\nformat.toml\n"
    );
    assert_eq!(git(&dir, &["for-each-ref", "--format=%(refname)"]), "refs/heads/main\n");
    git(&dir, &["fsck", "--strict"]);
    assert_eq!(messages_in(&library, "Mine")[0], "Move deck Burn to collection Other");

    // A folder of decks, there and back again.
    let folder = library.new_folder("Other/", "Aggro").unwrap();
    library.move_into(&moved, false, &folder).unwrap();
    let mine = library.move_into(&folder, true, "Mine/").unwrap().unwrap().to;
    let back = deck_key("Mine", "Aggro/Burn");
    assert_eq!(mine, "Mine/Aggro");
    assert_eq!(
        listed(&library, &back)[..3],
        ["Move folder Aggro to collection Mine", "Move deck Burn to Aggro", past[0]]
    );
    assert_eq!(listed(&library, &back).last().map(String::as_str), Some("Create deck Burn"));

    // Into a shared one: the deck, and not a word of what it was.
    let shared = library.collection_dir("Other");
    std::fs::rename(shared.join(".mtg/history.git"), shared.join(".git")).unwrap();
    for (key, value) in [("core.bare", "false"), ("mtg.sync", "true"), ("user.name", "F"), ("user.email", "f@x")] {
        let set = crate::git::command().arg("--git-dir").arg(shared.join(".git")).args(["config", key, value]).status();
        assert!(set.unwrap().success());
    }
    let moved = library.move_into(&back, false, "Other/").unwrap().unwrap().to;
    assert!(library.is_shared("Other"));
    // It was there before, so its first stay goes on; its time in Mine doesn't show.
    let log = listed(&library, &moved);
    assert_eq!(log[0], "Move deck Burn to collection Other");
    let history = library.collection_history("Other").unwrap().lock().unwrap().clone();
    let all: Vec<String> = history.log(0, 100).unwrap().into_iter().map(|c| c.entry.message).collect();
    assert_eq!(all.iter().filter(|m| m.starts_with("Bring in")).count(), 1, "{all:?}");
}

/// Without git the move to a repository per collection waits; decks saved
/// meanwhile are plain files. Opened again once git is there, the move is
/// made with every collection's past, and what was saved meanwhile is the
/// person's next commit.
#[cfg(unix)]
#[test]
fn a_move_put_off_for_lack_of_git_is_made_once_it_is_there() {
    use crate::git_check::{self, Git, StandIn};
    let (dir, root) = old();
    let text = std::fs::read_to_string(root.join("formats").join(NORDIC).join("decks/burn.toml")).unwrap();
    {
        let bin = dir.path().join("no-git");
        std::fs::create_dir(&bin).unwrap();
        let _computer = StandIn::with_path(&bin);
        assert_eq!(git_check::check(), Git::Missing);
        // The files move without it, whole; only the repositories wait.
        let library = Library::open(&root).unwrap();
        assert!(!root.join("formats").exists());
        assert!(!super::super::repos::has_own(&library.collection_dir(NORDIC)), "the move waits");
        assert_eq!(library.collections().0.list.len(), 2);
        // Meanwhile: an edit, and even another name for the collection.
        let renamed = library.rename_collection(NORDIC, "North").unwrap();
        assert_eq!(renamed.folder, "North");
        let deck = library.collection_dir("North").join("decks/burn.toml");
        assert_eq!(std::fs::read_to_string(&deck).unwrap(), text);
        std::fs::write(&deck, format!("{text}\n# without git\n")).unwrap();
        let err = format!("{:#}", library.commit(None).unwrap_err());
        assert!(err.contains("Git isn't installed"), "{err}");
    }
    let library = Library::open(&root).unwrap();
    library.commit(None).unwrap();
    assert!(super::super::repos::has_own(&library.collection_dir("North")), "moved now");
    assert!(library.pending().unwrap().is_empty(), "{:?}", library.pending());
    let burn = versions(&library, "North", "decks/burn.toml");
    assert_eq!((burn.len(), burn.last().map(String::as_str)), (6, Some("Create deck Burn")), "its past too: {burn:?}");
    assert!(text_at(&library, "North", "decks/burn.toml", 0).contains("# without git"));
    assert!(!git(&root, &["ls-files"]).contains("formats/"));
    assert_eq!(library.collection("North").unwrap().name, "North");
}

/// A new library made without git: its decks are recorded once it comes.
#[cfg(unix)]
#[test]
fn a_library_made_without_git_gets_its_history_later() {
    use crate::git_check::StandIn;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("play");
    let folder = {
        let _computer = StandIn::with_path(dir.path());
        let library = Library::open(&root).unwrap();
        let folder = library.new_collection(&[], Some("Kitchen")).unwrap().folder;
        let decks = library.collection_dir(&folder).join("decks");
        std::fs::create_dir_all(&decks).unwrap();
        std::fs::write(decks.join("Burn.toml"), "name = \"Burn\"\n").unwrap();
        folder
    };
    let library = Library::open(&root).unwrap();
    library.commit(None).unwrap();
    assert!(library.pending().unwrap().is_empty());
    assert_eq!(versions(&library, &folder, "decks/Burn.toml").len(), 1);
    assert!(!messages(&library).is_empty());
}
