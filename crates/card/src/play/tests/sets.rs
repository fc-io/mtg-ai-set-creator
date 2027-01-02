use super::*;

#[test]
fn opening_a_library_makes_its_folders_its_sets_file_and_a_first_commit() {
    let (dir, library) = library();
    let root = dir.path().join("play");
    assert!(root.join("collections").is_dir() && root.join("games").is_dir() && root.join(SETS_FILE).is_file());
    assert_eq!(messages(&library), ["Create the Play library"]);
    let again = Library::open(&root).unwrap();
    assert_eq!(again, library);
    assert_eq!(messages(&library).len(), 1, "opening it again commits nothing");
    let mut names: Vec<String> =
        std::fs::read_dir(&root).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    assert_eq!(names, [".mtg", "collections", "games", "sets.toml"], "nothing else is written");
    let (sets, problems) = library.sets();
    assert_eq!((sets, problems), (Sets::default(), Vec::<String>::new()));
    assert!(library.pending().unwrap().is_empty());
}

/// The sets an import brings, one after another, are in `sets.toml` at
/// once and committed together, saying which; whoever commits first.
#[test]
fn sets_known_one_by_one_are_committed_together_saying_which() {
    let (dir, library) = library();
    let sets: Vec<Candidate> = (0..13)
        .map(|i| {
            let (name, code) = (format!("Set {i}"), format!("S{i:02}"));
            candidate(&make_set(&dir.path().join(&code), &name, &code, "", &[]), &name, &code)
        })
        .collect();
    let before = messages(&library).len();
    for set in &sets[..2] {
        assert_eq!(library.know_set_uncommitted(&set.path, &set.name, &set.code).unwrap(), set.code);
    }
    assert_eq!(messages(&library).len(), before, "nothing committed yet");
    assert_eq!(library.pending().unwrap(), [SETS_FILE]);
    assert!(library.commit_sets().unwrap().is_some());
    assert_eq!(messages(&library)[0], "Add sets S00, S01");
    assert_eq!(library.commit_sets().unwrap(), None, "nothing left");
    for set in &sets[2..] {
        library.know_set_uncommitted(&set.path, &set.name, &set.code).unwrap();
    }
    // Committed with everything else, by their number past ten.
    assert!(library.commit(None).unwrap().is_some());
    assert_eq!(messages(&library)[0], "Add 11 sets: S02, S03, S04, S05, S06, S07, S08, S09, S10, S11 and 1 more");
    assert!(library.pending().unwrap().is_empty());
    assert_eq!(library.sets().0.list().len(), 13);
}

#[test]
fn two_sets_with_the_same_code_get_distinct_codes_that_stay() {
    let (dir, library) = library();
    let a = make_set(&dir.path().join("a"), "Alpha", "SWE", "", &[]);
    let b = make_set(&dir.path().join("b"), "Beta", "SWE", "", &[]);
    let c = make_set(&dir.path().join("c"), "Gamma", "swe", "", &[]);
    let (sets, registered, problems) =
        library.register(&[candidate(&a, "Alpha", "SWE"), candidate(&b, "Beta", "SWE")]).unwrap();
    assert!(problems.is_empty());
    assert_eq!(registered.added, ["SWE", "SWE2"]);
    assert_eq!(registered.message(), "Add sets SWE, SWE2");
    assert_eq!((sets.get("SWE").unwrap().path.as_path(), sets.get("SWE2").unwrap().path.as_path()), (&*a, &*b));
    assert_eq!(messages(&library)[0], "Add sets SWE, SWE2");

    // In another order, or one of them alone, nothing changes.
    let (sets, registered, _) = library.register(&[candidate(&b, "Beta", "SWE")]).unwrap();
    assert!(!registered.changed() && sets.list().len() == 2);
    assert_eq!(sets.get("SWE").unwrap().name, "Alpha", "a set no longer among the candidates stays");
    // Codes differ ignoring case too; the same folder twice is one set.
    let (sets, registered, _) =
        library.register(&[candidate(&c, "Gamma", "swe"), candidate(&dir.path().join("c/."), "Gamma", "swe")]).unwrap();
    assert_eq!(registered.added, ["swe3"]);
    assert_eq!(sets.list().len(), 3);
}

#[test]
fn a_set_without_a_usable_code_gets_one_from_its_name() {
    let dir = tempfile::tempdir().unwrap();
    let mut sets = Sets::default();
    let mut add = |folder: &str, name: &str, code: &str| {
        let path = make_set(&dir.path().join(folder), name, code, "", &[]);
        sets.register(&[candidate(&path, name, code)]).added.remove(0)
    };
    assert_eq!(add("1", "Svenska Sagor", ""), "SS");
    assert_eq!(add("2", "Ödet", "  "), "ODE");
    assert_eq!(add("3", "", ""), "SET");
    assert_eq!(add("4", "Slashes", "a/b c"), "abc");
    assert_eq!(add("5", "Long", "ABCDEFGHIJKLMNOPQRST"), "ABCDEFGHIJKLMNOP");
    assert_eq!(add("6", "Long too", "ABCDEFGHIJKLMNOPQRST"), "ABCDEFGHIJKLMNO2");
    assert_eq!(add("7", "Again", "SET"), "SET2");
    assert!(sets.list().iter().all(|set| super::super::sets::is_code(&set.code)));
    let gone = sets.register(&[candidate(&dir.path().join("none"), "None", "NON")]);
    assert_eq!((gone.added.len(), gone.skipped.len()), (0, 1), "a folder that isn't a set is passed over");
}

#[test]
fn a_moved_set_is_new_until_relinked_and_its_old_code_comes_back() {
    let (dir, library) = library();
    let old =
        make_set(&dir.path().join("old"), "Swedish Tales", "SWE", "", &[("shock", card("Shock", "Instant", "{R}"))]);
    let (mut sets, ..) = library.register(&[candidate(&old, "Swedish Tales", "SWE")]).unwrap();
    std::fs::rename(&old, dir.path().join("new")).unwrap();
    let new = canonical(&dir.path().join("new"));
    assert!(sets.get("SWE").unwrap().is_missing());
    assert!(Pool::load(&sets, &codes(&["SWE"])).cards.is_empty(), "a missing set's cards are left out");

    let registered = sets.register(&[candidate(&new, "Swedish Tales", "SWE")]);
    assert_eq!(registered.added, ["SWE2"], "a moved folder is a new set by its path");
    sets.set_limited(Some("SWE2"));
    assert_eq!(sets.suggestions(), [Suggestion { missing: "SWE".into(), found: "SWE2".into(), path: new.clone() }]);

    assert_eq!(sets.relink("SWE", &new).unwrap(), Some("SWE2".to_owned()));
    let swe = sets.get("SWE").unwrap();
    assert_eq!((swe.path.as_path(), swe.is_missing()), (new.as_path(), false));
    assert!(sets.get("SWE2").is_none());
    assert_eq!(sets.limited().map(|set| set.code.as_str()), Some("SWE"));
    assert!(sets.suggestions().is_empty());
    assert!(!sets.register(&[candidate(&new, "Swedish Tales", "SWE")]).changed());
    assert_eq!(Pool::load(&sets, &codes(&["SWE"])).cards.keys().collect::<Vec<_>>(), ["SWE:shock"]);

    assert!(sets.relink("NOPE", &new).is_err());
    assert!(sets.relink("SWE", &dir.path().join("nowhere")).is_err());
    assert!(sets.relink("SWE", dir.path()).is_err(), "a folder that isn't a set");
    assert!(sets.forget("SWE").is_some() && sets.limited().is_none());
}

#[test]
fn sets_folded_into_another_folder_leave_one_set_there() {
    let (dir, library) = library();
    let repo = make_set(&dir.path().join("repo/examples/sample-set"), "Sample Set", "SMP", "", &[]);
    let other = make_set(&dir.path().join("other/examples/sample-set"), "Sample Set", "SMP", "", &[]);
    let copy = make_set(&dir.path().join("MTG Sets/Sample Set"), "Sample Set", "SMP", "", &[]);
    let moved = |path: &Path| path.ends_with("examples/sample-set");
    let samples = [candidate(&repo, "Sample Set", "SMP"), candidate(&other, "Sample Set", "SMP")];

    // No set at the copy yet: the first takes it under its own code, the
    // other is folded in.
    let (mut sets, ..) = library.register(&samples).unwrap();
    sets.set_in_limited("SMP2", true);
    sets.set_limited(Some("SMP2"));
    assert_eq!(sets.fold_into(&moved, &copy).unwrap(), (true, vec!["SMP2".to_owned()]));
    let smp = sets.get("SMP").unwrap();
    assert_eq!((smp.path.as_path(), smp.in_limited), (canonical(&copy).as_path(), true));
    assert_eq!(sets.limited().map(|set| set.code.as_str()), Some("SMP"));
    assert_eq!(sets.list().len(), 1);
    assert_eq!(sets.fold_into(&moved, &copy).unwrap(), (false, Vec::new()), "nothing left to fold");
    assert!(sets.fold_into(&moved, &repo).is_err(), "not into a folder it would fold");

    // The copy known already (as in a library that had both): the
    // sample's entry goes, in sets.toml and its history.
    let (dir, library) = super::library();
    let repo = make_set(&dir.path().join("repo/examples/sample-set"), "Sample Set", "SMP", "", &[]);
    let copy = make_set(&dir.path().join("MTG Sets/Sample Set"), "Sample Set", "SMP", "", &[]);
    library.register(&[candidate(&copy, "Sample Set", "SMP"), candidate(&repo, "Sample Set", "SMP")]).unwrap();
    assert_eq!(library.fold_sets_into(&moved, &copy, "Use the copy").unwrap(), ["SMP2"]);
    let (sets, _) = library.sets();
    let left: Vec<(&str, &Path)> = sets.list().iter().map(|set| (set.code.as_str(), set.path.as_path())).collect();
    assert_eq!(left, [("SMP", canonical(&copy).as_path())]);
    assert_eq!(messages(&library)[0], "Use the copy");
    assert!(library.fold_sets_into(&moved, &copy, "Again").unwrap().is_empty());
    assert_ne!(messages(&library)[0], "Again", "nothing to commit");
}

#[test]
fn a_set_whose_own_code_changes_keeps_its_code_here() {
    let dir = tempfile::tempdir().unwrap();
    let path = make_set(&dir.path().join("s"), "Old Name", "SWE", "", &[]);
    let mut sets = Sets::default();
    sets.register(&[candidate(&path, "Old Name", "SWE")]);
    make_set(&path, "New Name", "SWF", "", &[]);
    let registered = sets.register(&[candidate(&path, "New Name", "SWF")]);
    assert_eq!(registered.recoded, [("SWE".to_owned(), "SWF".to_owned())]);
    assert_eq!(
        (registered.renamed.as_slice(), registered.message().as_str()),
        (["SWE".to_owned()].as_slice(), "Rename set SWE")
    );
    assert_eq!(sets.get("SWE").unwrap().name, "New Name");
    assert!(sets.get("SWF").is_none());
}

#[test]
fn choices_round_trip_and_unknown_fields_are_kept() {
    let (swe, nor) = (absolute("/sets/swe"), absolute("/sets/nor"));
    let text = format!(
        r#"theme = "dark"
limited = "SWE"

[[set]]
code = "SWE"
name = "Swedish Tales"
path = "{swe}"
color = "red"

[[set]]
code = "NOR"
path = "{nor}"
"#
    );
    let (mut sets, problems) = Sets::parse(&text);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(sets.limited().unwrap().code, "SWE");
    assert_eq!(sets.roots_of(&codes(&["SWE", "NOR"])), [], "both folders are missing");
    assert!(!sets.set_limited(Some("XYZ")) && sets.set_limited(Some("NOR")));
    let written = sets.to_toml();
    assert!(written.starts_with("# The sets Play Mode knows"));
    assert!(written.contains("theme = \"dark\"") && written.contains("color = \"red\""), "{written}");
    let (again, problems) = Sets::parse(&written);
    assert!(problems.is_empty());
    assert_eq!(again, sets);
    assert_eq!(again.get("SWE").unwrap().extra["color"].as_str(), Some("red"));
    assert_eq!(sets.root_of_stem("~set/SWE/red/bolt"), Some(Path::new(&swe)));
    for other in ["~set/XYZ/bolt", "~basic/forest", "card/bolt", "~set/SWE"] {
        assert_eq!(sets.root_of_stem(other), None, "{other}");
    }
}

#[test]
fn bad_entries_are_skipped_reported_and_written_back() {
    let long = "x".repeat(5_000);
    let text = format!(
        r#"limited = "NOPE"

[[set]]
code = "a/b"
path = "{}"

[[set]]
code = "UP"
path = "../.."

[[set]]
code = "REL"
path = "sets/rel"

[[set]]
code = "DOT"
path = "{}"

[[set]]
code = "OK"
name = "{long}"
path = "{}"

[[set]]
code = "ok"
path = "{}"

[[set]]
code = "TWIN"
path = "{}"

[[set]]
code = 7

[[set]]
code = "BAD"
path = 3
"#,
        absolute("/sets/a"),
        absolute("/sets/../etc"),
        absolute("/sets/ok"),
        absolute("/sets/other"),
        absolute("/sets/ok"),
    );
    let (mut sets, problems) = Sets::parse(&text);
    assert_eq!(sets.list().iter().map(|set| set.code.as_str()).collect::<Vec<_>>(), ["OK"]);
    assert_eq!(sets.get("OK").unwrap().name.len(), 200, "an overlong name is cut");
    assert_eq!(problems.len(), 9, "{problems:#?}");
    assert!(problems.iter().any(|p| p.contains("\"a/b\" isn't a set code")), "{problems:#?}");
    assert!(problems.iter().any(|p| p.contains("\"../..\" isn't a full path")), "{problems:#?}");
    assert!(problems.iter().any(|p| p.contains("limited")), "{problems:#?}");
    let written = sets.to_toml();
    assert!(written.contains("../..") && written.contains("a/b") && written.contains("TWIN"), "{written}");
    assert_eq!(Sets::parse(&written).1.len(), 8, "the skipped entries stay skipped, and stay");
    // A new set doesn't take a skipped entry's code.
    let dir = tempfile::tempdir().unwrap();
    let path = make_set(&dir.path().join("b"), "B", "BAD", "", &[]);
    assert_eq!(sets.register(&[candidate(&path, "B", "BAD")]).added, ["BAD2"]);

    assert_eq!(Sets::parse("set = 3").1.len(), 1);
    assert_eq!(Sets::parse("set = [1]").1.len(), 1);
    let many: String =
        (0..600).map(|i| format!("[[set]]\ncode = \"S{i}\"\npath = \"{}\"\n", absolute(&format!("/s/{i}")))).collect();
    let (sets, problems) = Sets::parse(&many);
    assert_eq!((sets.list().len(), problems.len()), (500, 1));
}

#[test]
fn a_sets_file_that_doesnt_read_is_archived_before_it_is_replaced() {
    let (dir, library) = library();
    let file = dir.path().join("play").join(SETS_FILE);
    std::fs::write(&file, "limited = [[[ oops").unwrap();
    let (sets, problems) = library.sets();
    assert_eq!((sets.list().len(), problems.len()), (0, 1));
    library.save_sets(&sets).unwrap();
    let archived = crate::archive::Archive::new(library.root()).list();
    assert_eq!(archived.len(), 1);
    let kept = crate::archive::Archive::new(library.root()).file_path(&archived[0]);
    assert_eq!(std::fs::read_to_string(kept).unwrap(), "limited = [[[ oops");
    assert_eq!(library.sets().1, Vec::<String>::new());

    // Too big to read: reported, never read whole.
    std::fs::write(&file, "#".repeat(2 << 20)).unwrap();
    let (sets, problems) = library.sets();
    assert!(sets.list().is_empty() && problems[0].contains("1 MiB"), "{problems:?}");
    #[cfg(unix)]
    {
        std::fs::remove_file(&file).unwrap();
        std::os::unix::fs::symlink("/etc/hosts", &file).unwrap();
        assert_eq!(library.sets().1.len(), 1, "a link isn't followed");
    }
}

#[test]
fn saving_over_a_sets_file_that_doesnt_read_keeps_every_set_this_app_knows() {
    let (dir, library) = library();
    let swe = make_set(&dir.path().join("swe"), "Swedish Tales", "SWE", "", &[]);
    let nor = make_set(&dir.path().join("nor"), "Norse", "NOR", "", &[]);
    library.register(&[candidate(&swe, "Swedish Tales", "SWE")]).unwrap();
    let (mut sets, _) = library.sets();
    sets.set_limited(Some("SWE"));
    sets.register(&[candidate(&nor, "Norse", "NOR")]);
    let file = library.root().join(SETS_FILE);
    std::fs::write(&file, "limited = [[[ oops").unwrap();

    library.save_sets(&sets).unwrap();
    let (now, problems) = library.sets();
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(now, sets, "what this app knows, all of it, not only what is new since it read the file");
    assert_eq!(now.limited().unwrap().code, "SWE");
    let archived = crate::archive::Archive::new(library.root()).list();
    assert_eq!(archived.len(), 1, "the broken file is kept");

    // Saved again after that, only later changes are carried, as before.
    sets.set_limited(Some("NOR"));
    library.save_sets(&sets).unwrap();
    assert_eq!(library.sets().0, sets);
}

#[test]
fn the_sets_added_to_limited_are_kept_with_them() {
    let (_dir, library) = library();
    let text = "[[set]]\ncode = \"SWE\"\nname = \"Swedish\"\npath = \"/sets/swe\"\n\n\
                [[set]]\ncode = \"NOR\"\nname = \"Norse\"\npath = \"/sets/nor\"\nmood = \"grim\"\n";
    let text = match cfg!(windows) {
        true => text.replace("\"/sets", "\"C:/sets"),
        false => text.to_owned(),
    };
    std::fs::write(library.root().join(SETS_FILE), text).unwrap();
    let (mut mine, problems) = library.sets();
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(mine.in_limited().count(), 0, "known, not added");
    let mut theirs = library.sets().0;
    assert!(mine.set_in_limited("NOR", true) && !mine.set_in_limited("NOR", true));
    assert!(!mine.set_in_limited("XYZ", true));
    library.save_sets(&mine).unwrap();
    // Another app, which read the file before, adds the other.
    assert!(theirs.set_in_limited("SWE", true));
    library.save_sets(&theirs).unwrap();
    let codes =
        |library: &Library| -> Vec<String> { library.sets().0.in_limited().map(|set| set.code.clone()).collect() };
    assert_eq!(codes(&library), ["SWE", "NOR"]);
    let text = std::fs::read_to_string(library.root().join(SETS_FILE)).unwrap();
    assert!(text.contains("mood") && text.matches("in_limited = true").count() == 2, "{text}");
    // Taken out: the set stays known, and the file says nothing of it.
    let mut mine = library.sets().0;
    assert!(mine.set_in_limited("SWE", false));
    library.save_sets(&mine).unwrap();
    assert_eq!(codes(&library), ["NOR"]);
    assert_eq!(library.sets().0.list().len(), 2);
}
