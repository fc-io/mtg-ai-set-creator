use super::*;

const BASE: &str = "name = \"Serra Angel\"\nrules_text = \"Flying, vigilance\"\nflavor_text = \"Wings.\"\n";

fn file(kind: Kind) -> FileConflict {
    FileConflict {
        path: "card/serra_angel.toml".into(),
        base: None,
        mine: None,
        theirs: None,
        kind,
        who: "Anna".into(),
        fields: Default::default(),
        resolution: None,
        draft: None,
    }
}

#[test]
fn classifies_files_both_sides_touched() {
    let path = "card/serra_angel.toml";
    let mine = BASE.replace("vigilance", "lifelink");
    let theirs_flavor = BASE.replace("Wings.", "Light.");
    let theirs_rules = BASE.replace("vigilance", "first strike");
    let b = Some(BASE.as_bytes());

    // Different fields: merged by itself.
    let Classified::Auto(Some(merged)) = classify(path, b, Some(mine.as_bytes()), Some(theirs_flavor.as_bytes()))
    else {
        panic!("should merge by itself");
    };
    let merged = String::from_utf8(merged).unwrap();
    assert!(merged.contains("lifelink") && merged.contains("Light."));

    // The same field: fields to choose.
    assert_eq!(classify(path, b, Some(mine.as_bytes()), Some(theirs_rules.as_bytes())), Classified::Ask(Kind::Fields));
    // Collector numbers both renumbered differently: mine, until the app
    // renumbers the merged set.
    let numbered = |n: &str| format!("{BASE}collector_number = \"{n}\"\n");
    let (base_n, mine_n, theirs_n) = (numbered("001"), numbered("002"), numbered("003").replace("Wings.", "Light."));
    let Classified::Auto(Some(merged)) =
        classify(path, Some(base_n.as_bytes()), Some(mine_n.as_bytes()), Some(theirs_n.as_bytes()))
    else {
        panic!("collector numbers merge by themselves");
    };
    let merged = String::from_utf8(merged).unwrap();
    assert!(merged.contains("\"002\"") && merged.contains("Light."));
    let theirs_both = numbered("003").replace("vigilance", "first strike");
    let mine_both = numbered("002").replace("vigilance", "lifelink");
    assert_eq!(
        classify(path, Some(base_n.as_bytes()), Some(mine_both.as_bytes()), Some(theirs_both.as_bytes())),
        Classified::Ask(Kind::Fields)
    );
    // The same change: nothing to ask.
    assert_eq!(
        classify(path, b, Some(mine.as_bytes()), Some(mine.as_bytes())),
        Classified::Auto(Some(mine.clone().into_bytes()))
    );
    // Deleted on one side, changed on the other.
    assert_eq!(classify(path, b, None, Some(mine.as_bytes())), Classified::Ask(Kind::DeletedByMe));
    assert_eq!(classify(path, b, Some(mine.as_bytes()), None), Classified::Ask(Kind::DeletedByThem));
    // Deleted on one side, untouched on the other: deleted.
    assert_eq!(classify(path, b, None, b), Classified::Auto(None));
    // TOML that doesn't parse: the whole file.
    assert_eq!(classify(path, b, Some(b"name = "), Some(theirs_rules.as_bytes())), Classified::Ask(Kind::Text));
    // Other text, and images.
    assert_eq!(classify("notes.md", Some(b"a"), Some(b"b"), Some(b"c")), Classified::Ask(Kind::Text));
    let png = [0x89, b'P', b'N', b'G', 0, 1];
    let png2 = [0x89, b'P', b'N', b'G', 0, 2];
    assert_eq!(classify("card art/a.png", None, Some(&png), Some(&png2)), Classified::Ask(Kind::Binary));
}

#[test]
fn describes_what_each_side_did() {
    let mine = BASE.replace("vigilance", "lifelink");
    let theirs = BASE.replace("vigilance", "first strike").replace("Wings.", "Light.");
    let text = describe(&file(Kind::Fields), Some(BASE), Some(&mine), Some(&theirs), "Anna");
    assert_eq!(text, "Serra Angel: you changed the rules text, Anna changed the rules text and the flavor text");
    assert_eq!(
        describe(&file(Kind::DeletedByThem), Some(BASE), Some(&mine), None, "Anna"),
        "Serra Angel: Anna deleted it, you changed it"
    );
    let mut image = file(Kind::Binary);
    image.path = "card art/serra_angel.png".into();
    assert_eq!(describe(&image, None, None, None, "Anna"), "serra_angel.png: you and Anna both changed this image");
}

#[test]
fn field_choices_settle_a_file() {
    let mine = BASE.replace("vigilance", "lifelink").replace("Wings.", "Mine.");
    let theirs = BASE.replace("vigilance", "first strike").replace("Wings.", "Theirs.");
    let merge = FieldMerge::new(Some(BASE), &mine, &theirs).unwrap();
    let mut conflict = file(Kind::Fields);
    assert!(!conflict.is_resolved(Some(&merge)));
    conflict.fields.insert("rules_text".into(), Side::Theirs);
    assert!(!conflict.is_resolved(Some(&merge)), "flavor text is still open");
    conflict.fields.insert("flavor_text".into(), Side::Mine);
    assert!(conflict.is_resolved(Some(&merge)));
    let merged = conflict.merged_fields(&merge, &mine, &theirs).unwrap();
    assert!(merged.contains("first strike") && merged.contains("Mine."));
}

#[test]
fn keep_both_names_the_next_art_version() {
    let none: Vec<String> = Vec::new();
    assert_eq!(keep_both_path("card art/serra_angel.png", &none), "card art/serra_angel-2.png");
    let taken = vec!["card art/serra_angel-2.png".to_string(), "card art/Serra Angel – 3.jpg".to_string()];
    assert_eq!(keep_both_path("card art/serra_angel.png", &taken), "card art/serra_angel-4.png");
    // Their file's format, and a version file's own number counts.
    assert_eq!(keep_both_path("card art/serra_angel-5.jpg", &taken), "card art/serra_angel-6.jpg");
    // Other cards' art doesn't count.
    let other = vec!["card art/shivan_dragon-7.png".to_string()];
    assert_eq!(keep_both_path("card art/serra_angel.png", &other), "card art/serra_angel-2.png");
}

#[test]
fn the_state_is_kept_on_disk() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(MergeState::load(dir.path()), None);
    let (ours, theirs) = ("a".repeat(40), "b".repeat(40));
    let mut state = MergeState { ours, theirs, their_name: "Anna".into(), ..Default::default() };
    state.files.push(file(Kind::Binary));
    state.files[0].resolution = Some(Resolution::KeepBoth);
    state.save(dir.path()).unwrap();
    assert_eq!(MergeState::load(dir.path()), Some(state));
    MergeState::clear(dir.path()).unwrap();
    assert_eq!(MergeState::load(dir.path()), None);
    MergeState::clear(dir.path()).unwrap();
}

#[test]
fn lists_read_naturally() {
    let list = |items: &[&str]| and_list(&items.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    assert_eq!(list(&["a"]), "a");
    assert_eq!(list(&["a", "b"]), "a and b");
    assert_eq!(list(&["a", "b", "c"]), "a, b and c");
}

/// The held list a saved merge writes reads back exactly with the released
/// app's reader (v0.1.8-beta.17's `card::history::held`, verbatim but for
/// its name), so switching to it during a conflict still holds the files.
#[test]
fn the_held_list_a_merge_writes_reads_back_in_the_released_app() {
    let released_held = |root: &Path| -> Vec<String> {
        std::fs::read_to_string(root.join(card::history::HELD))
            .map(|text| text.lines().filter(|line| !line.is_empty()).map(String::from).collect())
            .unwrap_or_default()
    };
    let dir = tempfile::tempdir().unwrap();
    let (ours, theirs) = ("a".repeat(40), "b".repeat(40));
    let mut state = MergeState { ours, theirs, held: true, their_name: "Anna".into(), ..Default::default() };
    for path in ["card/serra_angel.toml", "lore/world.md"] {
        let mut conflict = file(Kind::Text);
        conflict.path = path.into();
        state.files.push(conflict);
    }
    state.save(dir.path()).unwrap();
    assert_eq!(released_held(dir.path()), ["card/serra_angel.toml", "lore/world.md"]);
    let text = std::fs::read_to_string(dir.path().join(card::history::HELD)).unwrap();
    assert_eq!(text, "card/serra_angel.toml\nlore/world.md\n", "byte for byte as it wrote it");
}
