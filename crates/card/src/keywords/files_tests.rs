use super::*;

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn loads_keyword_files_in_subfolders() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "set.toml", "name = \"S\"\n");
    write(root, "keywords/pack.toml", "name = \"Pack\"\npattern = \"Pack {N}\"\nreminder = \"Find {N:words}.\"\n");
    write(root, "keywords/mechanics/flood.toml", "name = \"Flood\"\nauto_reminder = false\n");
    write(root, "keywords/broken.toml", "name = ");
    write(root, "keywords/README.md", "# Keywords\n");
    write(root, "keywords/.hidden.toml", "name = \"Hidden\"\n");
    let entries = list(root);
    let ids: Vec<&str> = entries.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(ids, ["broken", "mechanics/flood", "pack"]);
    assert!(entries[0].error.is_some());
    assert!(!entries[1].keyword.auto_reminder);
    assert!(is_keyword_file(&root.join("keywords/mechanics/flood.toml")));
    assert!(!is_keyword_file(&root.join("keywords/README.md")));
    assert!(!is_keyword_file(&root.join("card/pack.toml")));
    assert_eq!(id_of(&root.join("keywords/mechanics/flood.toml")), "mechanics/flood");
    // The set's keywords: the files that load.
    let set = crate::project::load_set(root).unwrap();
    let names: Vec<&str> = set.keywords.iter().map(|k| k.name.as_str()).collect();
    assert_eq!(names, ["Flood", "Pack"]);
    // Never written back into set.toml.
    assert!(!set.to_toml().contains("Pack"));
}

#[test]
fn reads_legacy_set_toml_keywords_and_files_win() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "set.toml",
        "name = \"S\"\n\n[[keywords]]\nname = \"Pack\"\nreminder = \"Old.\"\n\n[[keywords]]\nname = \"Herd\"\n",
    );
    write(root, "keywords/pack.toml", "name = \"Pack\"\nreminder = \"New.\"\n");
    let set = crate::project::load_set(root).unwrap();
    let got: Vec<(&str, &str)> = set.keywords.iter().map(|k| (k.name.as_str(), k.reminder.as_str())).collect();
    assert_eq!(got, [("Pack", "New."), ("Herd", "")]);
}

#[test]
fn migrates_set_toml_keywords_into_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let text = "# My set\nname = \"S\" # the name\n\n[[keywords]]\nname = \"Letter of Marque\"\npattern = \"Letter of Marque {cost}\"\n\n[keywords.mse]\nmode = \"expert\"\n\n[[keywords]]\nname = \"Flood\"\nauto_reminder = false\n\n[[keywords]]\nname = \"Pack\"\n\n[targets]\nsize = 40\n";
    write(root, "set.toml", text);
    write(root, "keywords/pack.toml", "name = \"Pack\"\npattern = \"Pack {N}\"\n");
    assert!(needs_migration(root));
    let migrated = migrate(root).unwrap().unwrap();
    // The files written, as paths in the set with `/` (`keywords\x.toml` on Windows).
    let rel: Vec<String> =
        migrated.written.iter().map(|p| p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/")).collect();
    assert_eq!(rel, ["keywords/letter-of-marque.toml", "keywords/flood.toml"]);
    assert_eq!(migrated.skipped, ["Pack"]);
    let set_text = std::fs::read_to_string(root.join("set.toml")).unwrap();
    assert!(set_text.starts_with("# My set\nname = \"S\" # the name\n"), "{set_text}");
    assert!(!set_text.contains("keywords") && set_text.contains("size = 40"), "{set_text}");
    let marque =
        Keyword::from_toml(&std::fs::read_to_string(root.join("keywords/letter-of-marque.toml")).unwrap()).unwrap();
    assert_eq!(marque.pattern, "Letter of Marque {cost}");
    assert_eq!(marque.extra["mse"]["mode"].as_str(), Some("expert"));
    assert!(root.join("keywords/README.md").is_file());
    let flood = std::fs::read_to_string(root.join("keywords/flood.toml")).unwrap();
    assert!(flood.contains("auto_reminder = false"));
    assert!(!needs_migration(root) && migrate(root).unwrap().is_none());
    let names: Vec<String> = crate::project::load_set(root).unwrap().keywords.into_iter().map(|k| k.name).collect();
    assert_eq!(names, ["Flood", "Letter of Marque", "Pack"]);
}

#[test]
fn new_files_get_free_names_and_paths_are_checked() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let pack = Keyword { name: "Pack".into(), auto_reminder: true, ..Default::default() };
    let first = write_new(root, None, &pack).unwrap();
    let second = write_new(root, None, &pack).unwrap();
    assert!(first.ends_with("keywords/pack.toml") && second.ends_with("keywords/pack-2.toml"));
    let sub = write_new(root, Some(&root.join("keywords/mechanics")), &pack).unwrap();
    assert!(sub.ends_with("keywords/mechanics/pack.toml"));
    assert_eq!(slug("Letter of Marque!"), "letter-of-marque");
    assert_eq!(slug("Sköld av ära"), "skold-av-ara");
    assert_eq!(slug("Übermacht"), "ubermacht");
    assert_eq!(validate_path("keywords/pack.toml").unwrap(), "pack");
    assert_eq!(validate_path("keywords/mechanics/pack-2.toml").unwrap(), "mechanics/pack-2");
    for bad in ["card/pack.toml", "keywords/Pack.toml", "keywords/pack.md", "keywords/../x.toml", "keywords/a b.toml"] {
        assert!(validate_path(bad).is_err(), "{bad}");
    }
    assert!(find_by_name(root, "pack").is_some());
    assert!(summary(root).contains("- Pack (keywords/mechanics/pack.toml): written \"Pack\""));
}

#[test]
fn edits_fields_keeping_the_rest() {
    let text = "# Pack, from the pilot\nname = \"Pack\" # the name\npattern = \"Pack {N}\"\nreminder = \"Old.\"\n\n[mse]\nmode = \"custom\"\n";
    let keyword = Keyword::from_toml(text).unwrap();
    let edited = with_fields(
        text,
        &Keyword {
            reminder: "Find {N:words}.".into(),
            pattern: String::new(),
            auto_reminder: false,
            ..keyword.clone()
        },
    );
    assert_eq!(
        edited,
        "# Pack, from the pilot\nname = \"Pack\" # the name\nreminder = \"Find {N:words}.\"\nauto_reminder = false\n\n[mse]\nmode = \"custom\"\n"
    );
    let back = with_fields(&edited, &Keyword { auto_reminder: true, ..Keyword::from_toml(&edited).unwrap() });
    assert!(!back.contains("auto_reminder"));
    assert_eq!(with_fields(text, &keyword), text);
    assert_eq!(Keyword::from_toml(&with_fields("name = ", &keyword)).unwrap().name, "Pack");
}

#[test]
fn drops_example_card_from_older_files() {
    let text = "name = \"Pack\"\nrules = \"A note.\"\nexample_card = \"wolf\"\n";
    let keyword = Keyword::from_toml(text).unwrap();
    assert!(keyword.extra.is_empty());
    assert!(!keyword.to_toml().contains("example_card"));
    // The rules note stays (the agent reads it); example_card goes.
    assert_eq!(with_fields(text, &keyword), "name = \"Pack\"\nrules = \"A note.\"\n");
}
