//! The move from `formats/<folder>/`, with the name in `format.toml`, to
//! `collections/<folder>/` with a `collection.toml`. (From before each had a
//! repository of its own: `repos.rs`; from before there were any:
//! `migrate.rs`.)
use super::*;
use crate::archive::Archive;
use crate::history::History;
use crate::play::layout::GIVEN;

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A library as the app left it before collections: "Nordic" with a deck in
/// a folder, one flagged with a comment, one archived and a field this
/// version doesn't know; "SWE" twice, by one name; a deleted "Gone"; tabs.
fn old() -> (tempfile::TempDir, PathBuf) {
    let (dir, library) = library();
    let root = library.root().to_path_buf();
    std::fs::remove_dir_all(root.join(COLLECTIONS_DIR)).unwrap();
    let commit = |folder: &str, files: &[(&str, &str)], message: &str| {
        let home = root.join("formats").join(folder);
        for (file, text) in files {
            write(&home, file, text);
        }
        let files: Vec<String> = files.iter().map(|(file, _)| file.to_string()).collect();
        History::open(&home).unwrap().commit_files(message, &files).unwrap().unwrap();
    };
    let nordic =
        "name = \"Nordic\"\nsets = [\"SWE\", \"NOR\"]\nbanned = [\"SWE:shock\"]\n\n[set_names]\nSWE = \"Tales\"\n";
    commit("Nordic", &[("format.toml", nordic)], "Create format Nordic");
    commit("Nordic", &[("decks/Aggro/Burn.toml", "name = \"Burn\"\n")], "Create deck Burn");
    commit("Nordic", &[("decks/Aggro/Burn.toml", "name = \"Burn\"\nmain = [\"4 SWE:shock\"]\n")], "Save deck Burn");
    let comment = "---\nauthor: Ann\n---\n\nToo slow.\n";
    commit("Nordic", &[("reviews/Burn/2026-12-01T10-00-00Z-ann.md", comment)], "Comment on deck Burn");
    commit("Nordic", &[("decks/Old.toml", "name = \"Old\"\n")], "Create deck Old");
    for folder in ["SWE", "SWE 2"] {
        commit(folder, &[("format.toml", "name = \"SWE\"\nsets = [\"SWE\"]\n")], "Create format SWE");
    }
    Archive::new(&root).archive("formats/Nordic/decks/Old.toml", Some("Old".into()), Vec::new()).unwrap();
    let nordic = History::open(&root.join("formats/Nordic")).unwrap();
    nordic.commit_files("Delete deck Old", &["decks/Old.toml".into()]).unwrap().unwrap();
    // Deleted: its deck and its file in the archive, its folder aside.
    commit("Gone", &[("format.toml", "name = \"Gone\"\nsets = [\"NOR\"]\n")], "Create format Gone");
    commit("Gone", &[("decks/Lost.toml", "name = \"Lost\"\n")], "Create deck Lost");
    for (file, name) in [("decks/Lost.toml", "Lost"), ("format.toml", "Gone")] {
        Archive::new(&root).archive(&format!("formats/Gone/{file}"), Some(name.into()), Vec::new()).unwrap();
    }
    let aside = root.join(".mtg/deleted-formats/000000000000001-0");
    std::fs::create_dir_all(&aside).unwrap();
    std::fs::rename(root.join("formats/Gone"), aside.join("Gone")).unwrap();
    let session = "expanded = [\"formats\", \"formats/Nordic/decks\"]\n\n[[panes]]\n\
                   tabs = [\"formats/Nordic/decks/Aggro/Burn.toml\", \"formats/Nordic/format.toml\", \"sets.toml\"]\n";
    write(&root, ".mtg/session.toml", session);
    let chat = r#"{"messages": [{"text": "See formats/Nordic", "files": ["formats/Nordic/format.toml", "formats/Nordic/decks/Aggro/Burn.toml"], "n": 1.5}]}"#;
    write(&root, ".mtg/agent/chats/1.json", chat);
    (dir, root)
}

/// The versions the History of `file` lists, newest first.
fn versions(library: &Library, folder: &str, file: &str) -> Vec<String> {
    let history = library.collection_history(folder).unwrap().lock().unwrap().clone();
    let read = history.file_versions(&mut Default::default(), &[(file.to_owned(), 50)]).remove(0);
    read.log.into_iter().map(|entry| entry.message).collect()
}

/// The library `root` is what [`old`] made, moved, whatever happened on the way.
fn assert_moved(root: &Path) -> Library {
    let library = Library::open(root).unwrap();
    assert!(!root.join("formats").exists(), "gone once empty");
    let (collections, problems) = library.collections();
    let named: Vec<(&str, &str)> = collections.list.iter().map(|c| (c.name.as_str(), c.folder.as_str())).collect();
    assert_eq!(named, [("Nordic", "Nordic"), ("SWE", "SWE"), ("SWE 2", "SWE 2")]);
    assert_eq!(problems, Vec::<String>::new());
    let nordic = library.collection("Nordic").unwrap();
    assert_eq!((&nordic.format.sets, nordic.format.set_name("SWE")), (&codes(&["SWE", "NOR"]), Some("Tales")));
    let text = |file: &str| std::fs::read_to_string(library.collection_dir("Nordic").join(file)).unwrap();
    assert!(text("collection.toml").contains("name = \"Nordic\""), "{}", text("collection.toml"));
    assert!(!text("format.toml").contains("name = \"Nordic\""), "{}", text("format.toml"));
    assert!(text("format.toml").contains("banned = [\"SWE:shock\"]"), "{}", text("format.toml"));

    // Every deck, by its key from before, with every version it had.
    assert_eq!(library.deck("Nordic/Aggro/Burn").unwrap().main, ["4 SWE:shock"]);
    assert_eq!(versions(&library, "Nordic", "decks/Aggro/Burn.toml"), ["Save deck Burn", "Create deck Burn"]);
    assert_eq!(versions(&library, "Nordic", "format.toml").last().unwrap(), "Create format Nordic");
    assert_eq!(library.deck_thread("Nordic/Aggro/Burn").len(), 1);
    // The tabs of last time.
    let session = std::fs::read_to_string(root.join(".mtg/session.toml")).unwrap();
    assert!(session.contains("collections/Nordic/decks/Aggro/Burn.toml") && session.contains("sets.toml"), "{session}");
    assert!(session.contains("\"collections\"") && !session.contains("formats"), "{session}");
    // The files a chat is about; what was said stays.
    let chat = std::fs::read_to_string(root.join(".mtg/agent/chats/1.json")).unwrap();
    assert!(chat.contains("\"collections/Nordic/decks/Aggro/Burn.toml\"") && chat.contains("1.5"), "{chat}");
    assert!(chat.contains("See formats/Nordic"), "{chat}");
    library
}

#[test]
fn a_library_of_formats_becomes_one_of_collections_with_every_version() {
    let (_dir, root) = old();
    let own = messages(&Library::at(&root));
    let library = assert_moved(&root);
    // One commit in each repository, none in the library's.
    assert_eq!(messages(&library), own);
    assert_eq!(
        messages_in(&library, "Nordic"),
        [
            GIVEN,
            "Delete deck Old",
            "Create deck Old",
            "Comment on deck Burn",
            "Save deck Burn",
            "Create deck Burn",
            "Create format Nordic"
        ]
    );
    assert_eq!(last_files_in(&library, "Nordic"), [('A', "collection.toml".into()), ('M', "format.toml".into())]);
    assert_eq!(messages_in(&library, "SWE 2"), [GIVEN, "Create format SWE"]);
    assert!(library.pending().unwrap().is_empty(), "{:?}", library.pending());
    // Two by one name: the second has its number written down.
    let second = library.collection("SWE 2").unwrap();
    assert_eq!((second.name.as_str(), second.written, second.format.sets.len()), ("SWE 2", None, 1));

    // Once.
    let logs = |library: &Library| ["Nordic", "SWE", "SWE 2"].map(|folder| messages_in(library, folder));
    let before = logs(&library);
    let again = assert_moved(&root);
    assert_eq!((logs(&again), messages(&again)), (before, own));

    // The archive's deck comes back to its place, with its past.
    let entry =
        |name: &str| library.deleted_decks().into_iter().find(|entry| entry.card.as_deref() == Some(name)).unwrap().id;
    assert_eq!(library.restore_deck(&entry("Old")).unwrap(), "Nordic/Old");
    assert_eq!(
        versions(&library, "Nordic", "decks/Old.toml"),
        ["Restore deck Old", "Delete deck Old", "Create deck Old"]
    );
    // And one of a deleted format's, with its collection.
    assert_eq!(library.restore_deck(&entry("Lost")).unwrap(), "Gone/Lost");
    let gone = library.collection("Gone").unwrap();
    assert_eq!((gone.name.as_str(), &gone.format.sets, gone.format.old_name), ("Gone", &codes(&["NOR"]), None));
    assert_eq!(versions(&library, "Gone", "decks/Lost.toml").last().unwrap(), "Create deck Lost");
    assert!(library.collection_dir("Gone").join(COLLECTION_FILE).is_file());
    assert!(library.pending().unwrap().is_empty(), "{:?}", library.pending());
}

#[test]
fn the_move_goes_on_wherever_it_was_cut_short() {
    let (new, old_dir) = ("collections", "formats");
    let archived = |root: &Path| {
        let entries = std::fs::read_dir(root.join(".mtg/archive")).unwrap().flatten();
        entries.map(|entry| entry.path()).find(|entry| entry.join("files/formats/Nordic").exists()).unwrap()
    };
    type Cut<'a> = (&'a str, Box<dyn Fn(&Path)>);
    let cuts: Vec<Cut> = vec![
        (
            "nothing yet but the empty folder",
            Box::new(|root| std::fs::create_dir_all(root.join("collections")).unwrap()),
        ),
        (
            "an entry's files, not yet its description",
            Box::new(move |root| {
                let files = archived(root).join("files");
                std::fs::rename(files.join("formats"), files.join("collections")).unwrap();
            }),
        ),
        (
            "one folder of three",
            Box::new(move |root| {
                std::fs::create_dir_all(root.join(new)).unwrap();
                std::fs::rename(root.join(old_dir).join("Nordic"), root.join(new).join("Nordic")).unwrap();
            }),
        ),
        (
            "every folder, and the name in both files",
            Box::new(move |root| {
                std::fs::rename(root.join(old_dir), root.join(new)).unwrap();
                write(root, "collections/Nordic/collection.toml", "name = \"Nordic\"\n");
                // Moved before any folder is.
                let chat = std::fs::read_to_string(root.join(".mtg/agent/chats/1.json")).unwrap();
                write(root, ".mtg/agent/chats/1.json", &chat.replace("\"formats/", "\"collections/"));
                write(
                    root,
                    ".mtg/session.toml",
                    "tabs = [\"collections/Nordic/decks/Aggro/Burn.toml\", \"sets.toml\", \"collections\"]\n",
                );
            }),
        ),
    ];
    for (what, cut) in cuts {
        let (_dir, root) = old();
        cut(&root);
        let library = assert_moved(&root);
        library.commit(None).unwrap();
        assert!(library.pending().unwrap().is_empty(), "{what}: {:?}", library.pending());
        assert_eq!(messages_in(&library, "Nordic").iter().filter(|m| *m == GIVEN).count(), 1, "{what}");
    }
}

#[test]
fn a_broken_format_waits_and_an_older_app_beside_this_loses_nothing() {
    let (_dir, root) = old();
    write(&root, "formats/SWE/format.toml", "name = [");
    let library = Library::open(&root).unwrap();
    let broken = library.collection("SWE").unwrap();
    assert!(broken.format.error.is_some() && broken.error.is_none());
    let file = library.collection_dir("SWE").join(FORMAT_FILE);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "name = [", "never written over");
    assert!(!library.collection_dir("SWE").join(COLLECTION_FILE).exists(), "its name isn't known yet");
    std::fs::write(&file, "name = \"Swedish\"\nsets = [\"SWE\"]\n").unwrap();
    let library = Library::open(&root).unwrap();
    assert_eq!(library.collection("SWE").unwrap().name, "Swedish");
    assert!(library.collection_dir("SWE").join(COLLECTION_FILE).is_file());

    // A dev build from before makes its folders again: beside what is here.
    write(&root, "formats/Nordic/format.toml", "name = \"Nordic\"\nsets = [\"DAN\"]\n");
    write(&root, "formats/Nordic/decks/New.toml", "name = \"New\"\n");
    let library = Library::open(&root).unwrap();
    assert_eq!(library.collection("Nordic").unwrap().format.sets, ["SWE", "NOR"]);
    let beside = library.collection("Nordic 2").unwrap();
    assert_eq!((beside.name.as_str(), &beside.format.sets), ("Nordic 2", &codes(&["DAN"])));
    assert!(library.deck("Nordic 2/New").is_ok());
}

#[test]
fn an_old_shared_repository_opened_gets_its_file_as_an_ordinary_commit() {
    let (_dir, library) = library();
    let from = library.incoming().unwrap();
    write(&from, "format.toml", "name = \"Nordic\"\nsets = [\"SWE\"]\n");
    write(&from, "decks/Burn.toml", "name = \"Burn\"\n");
    let history = History::open(&from).unwrap();
    history.commit_files("Create format Nordic", &["format.toml".into(), "decks/Burn.toml".into()]).unwrap();
    assert_eq!(library.take_in(&from, "ann/nordic").unwrap(), "Nordic");
    assert_eq!(messages_in(&library, "Nordic"), [GIVEN, "Create format Nordic"]);
    assert_eq!(library.collection("Nordic").unwrap().format.sets, ["SWE"]);
}
