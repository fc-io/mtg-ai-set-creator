//! What is the collection's and what its format's: the two files, and the
//! names collections go by.
use super::collections::with_sets;
use super::*;

fn text(library: &Library, rel: String) -> String {
    std::fs::read_to_string(library.root().join(rel)).unwrap()
}

#[test]
fn a_collections_two_files_round_trip_and_keep_what_they_dont_know() {
    let own = "theme = \"dark\"\nname = \"Nordic\"\n";
    let format = "sets = [\"SWE\", \"NOR\", \"SWE\", \"bad code!\"]\nbanned = [\"SWE:shock\"]\n";
    let nordic = Collection::parse(own, "Nordic");
    assert_eq!((nordic.name.as_str(), nordic.folder.as_str(), &nordic.error), ("Nordic", "Nordic", &None));
    let written = nordic.to_toml();
    assert!(written.starts_with("# A deck collection of Play Mode"), "{written}");
    assert!(written.contains("theme = \"dark\"") && !written.contains("folder"), "{written}");
    assert!(!written.contains("sets ="), "the sets are the format's: {written}");
    assert_eq!(Collection::parse(&written, "Nordic"), nordic);
    let parsed = Format::parse(format);
    assert_eq!(parsed.sets, ["SWE", "NOR"], "a code once, and only codes");
    let written = parsed.to_toml();
    assert!(written.starts_with("# The format of the decks") && written.contains("banned = ["), "{written}");
    assert!(!written.contains("name"), "the name is the collection's: {written}");
    assert_eq!(Format::parse(&written), parsed);
    assert_eq!(Collection::parse("", "Mine").name, "Mine", "one without a name goes by its folder");
    let broken = Collection::parse("name = [", "Broken");
    assert_eq!(broken.name, "Broken");
    assert!(broken.error.as_deref().is_some_and(|e| e.starts_with("collection.toml doesn't read")));
    assert!(Format::parse("sets = [").error.is_some_and(|e| e.starts_with("format.toml doesn't read")));

    // The library finds collections by their files, and only those.
    let (_dir, library) = with_sets();
    for (folder, own, sets) in
        [("Nordic", own, format), ("Broken", "name = [", "sets = [\"SWE\"]"), ("Mine", "", "sets = [")]
    {
        std::fs::create_dir_all(library.collection_dir(folder)).unwrap();
        std::fs::write(library.root().join(Library::collection_rel(folder)), own).unwrap();
        std::fs::write(library.root().join(Library::format_rel(folder)), sets).unwrap();
    }
    std::fs::create_dir_all(library.collection_dir("Loose/decks")).unwrap();
    std::fs::create_dir_all(library.collection_dir("Bare")).unwrap();
    std::fs::write(library.root().join(Library::collection_rel("Bare")), "name = \"Bare\"").unwrap();
    let (collections, problems) = library.collections();
    let names: Vec<&str> = collections.list.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["Bare", "Broken", "Mine", "Nordic"], "by name; a folder without either file isn't one");
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert_eq!(library.collection("Broken").unwrap().format.sets, ["SWE"], "its format reads all the same");
    assert_eq!(library.pending().unwrap().len(), 7, "both files are the library's: {:?}", library.pending());
    library.commit(None).unwrap();
    assert_eq!(messages_in(&library, "Nordic"), ["Change collection Nordic, change the sets of collection Nordic"]);

    // Every save keeps what this version doesn't know, in both files.
    library.set_format_sets("Nordic", &codes(&["NOR"])).unwrap();
    library.rename_collection("Nordic", "North").unwrap();
    let (own, format) =
        (text(&library, Library::collection_rel("North")), text(&library, Library::format_rel("North")));
    assert!(own.contains("theme = \"dark\"") && own.contains("name = \"North\""), "{own}");
    assert!(format.contains("banned = [\"SWE:shock\"]") && format.contains("sets = [\"NOR\"]"), "{format}");

    // A broken one is fixed by the change that is about it, never before.
    library.rename_collection("Mine", "Ours").unwrap();
    assert_eq!(text(&library, Library::format_rel("Ours")), "sets = [");
    let fixed = library.set_format_sets("Ours", &codes(&["NOR"])).unwrap();
    assert_eq!((fixed.name.as_str(), fixed.format.error.is_none()), ("Ours", true));
    library.set_format_sets("Broken", &codes(&["NOR"])).unwrap();
    assert_eq!(text(&library, Library::collection_rel("Broken")), "name = [");
    assert_eq!(library.rename_collection("Broken", "Broken").unwrap().error, None);
}

#[test]
fn no_two_collections_go_by_one_name() {
    let (_dir, library) = with_sets();
    let both = codes(&["SWE", "NOR"]);
    library.new_collection(&both, None).unwrap();
    let second = library.new_collection(&both, None).unwrap();
    assert_eq!((second.name.as_str(), second.folder.as_str()), ("SWE + NOR 2", "SWE + NOR 2"));
    assert_eq!(second.format, library.collection("SWE + NOR").unwrap().format, "of the same format");
    let own = text(&library, Library::collection_rel("SWE + NOR 2"));
    assert!(own.contains("name = \"SWE + NOR 2\""), "{own}");
    // Numbered, it is still called after its sets, and follows them.
    assert!(second.named_after_sets());
    assert_eq!(library.set_format_sets("SWE + NOR 2", &codes(&["NOR"])).unwrap().name, "NOR");
    assert_eq!(library.set_format_sets("NOR", &both).unwrap().name, "SWE + NOR 2");
    // Renamed to a name taken, in any case.
    let mine = library.new_collection(&codes(&["SWE"]), Some("Mine")).unwrap();
    assert!(!mine.named_after_sets());
    assert_eq!(library.rename_collection("Mine", "swe + nor").unwrap().name, "swe + nor 3");
    assert_eq!(library.rename_collection("swe + nor 3", "Mine").unwrap().name, "Mine");

    // One opened from GitHub goes by a number here, by its name there.
    let from = library.incoming().unwrap();
    std::fs::create_dir_all(&from).unwrap();
    std::fs::write(from.join(COLLECTION_FILE), "name = \"SWE + NOR\"\n").unwrap();
    assert_eq!(library.take_in(&from, "ann/decks").unwrap(), "SWE + NOR 3");
    let taken = library.collection("SWE + NOR 3").unwrap();
    assert_eq!((taken.name.as_str(), taken.written.as_deref()), ("SWE + NOR 3", Some("SWE + NOR")));
    assert!(taken.to_toml().contains("name = \"SWE + NOR\"\n"), "not renamed for the others: {}", taken.to_toml());
    assert_eq!(library.follow_name("SWE + NOR 3").unwrap(), "SWE + NOR 3");
    let all = library.collections().0.list;
    assert!(all.iter().all(|c| c.name == c.folder), "{all:?}");
    // Its name back once the other is gone.
    library.delete_collection("SWE + NOR").unwrap();
    assert_eq!(library.collection("SWE + NOR 3").unwrap().name, "SWE + NOR");
}
