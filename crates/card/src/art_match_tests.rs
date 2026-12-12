use super::*;

#[test]
fn splits_a_suffix_after_any_dash() {
    assert_eq!(split_suffix("Serra Angel – 2"), ("Serra Angel", Some(2)));
    assert_eq!(split_suffix("serra_angel-2"), ("serra_angel", Some(2)));
    assert_eq!(split_suffix("Serra Angel—3"), ("Serra Angel", Some(3)));
    assert_eq!(split_suffix("Serra Angel -10"), ("Serra Angel", Some(10)));
    assert_eq!(split_suffix("Serra Angel − 4"), ("Serra Angel", Some(4)));
    assert_eq!(split_suffix("Serra Angel ‐5"), ("Serra Angel", Some(5)));
    assert_eq!(split_suffix("Serra Angel‑6"), ("Serra Angel", Some(6)));
    assert_eq!(split_suffix("Serra Angel ‒ 7"), ("Serra Angel", Some(7)));
    assert_eq!(split_suffix("Serra Angel ﹣8"), ("Serra Angel", Some(8)));
    assert_eq!(split_suffix("Serra Angel－9"), ("Serra Angel", Some(9)));
    assert_eq!(split_suffix("Serra Angel ― 11"), ("Serra Angel", Some(11)));
    assert_eq!(split_suffix("serra_angel_-_2"), ("serra_angel", Some(2)));
    assert_eq!(split_suffix("Serra Angel - 2 "), ("Serra Angel", Some(2)));
    assert_eq!(split_suffix("bolt-02"), ("bolt", Some(2)));
}

#[test]
fn no_suffix_without_a_dash_a_base_or_a_number_from_one() {
    for text in [
        "Serra Angel",
        "Serra Angel 2",
        "Borrowing 100,000 Arrows",
        "serra-angel",
        "-3",
        " – 3",
        "bolt-2b",
        "bolt-",
        "bolt-0",
        "bolt-99999999999",
        "",
    ] {
        assert_eq!(split_suffix(text), (text, None), "{text:?}");
    }
    // `-1` is version 1, written out.
    assert_eq!(split_suffix("serra_angel-1"), ("serra_angel", Some(1)));
}

#[test]
fn normalises_to_ascii_letters_and_single_spaces() {
    assert_eq!(normalize("Jace, the Mind Sculptor"), "jace the mind sculptor");
    assert_eq!(normalize("jace_the_mind_sculptor"), "jace the mind sculptor");
    assert_eq!(normalize("Lim-Dûl's Vault"), "limduls vault");
    assert_eq!(normalize("Æther Vial"), "aether vial");
    assert_eq!(normalize("Fire // Ice"), "fire ice");
    assert_eq!(normalize("Borrowing 100,000 Arrows"), "borrowing arrows");
    assert_eq!(normalize("Niv-Mizzet, Parun"), "nivmizzet parun");
    assert_eq!(normalize("  Sol   Ring  "), "sol ring");
    assert_eq!(normalize("__x__"), "x");
    assert_eq!(normalize("Ætherling"), "aetherling");
    assert_eq!(normalize("∞"), "");
}

#[test]
fn keys_of_names_and_stems() {
    assert_eq!(art_key("Serra Angel – 2"), ("serra angel".into(), 2));
    assert_eq!(art_key("serra_angel"), ("serra angel".into(), 1));
    assert_eq!(art_key("serra_angel-1"), ("serra angel".into(), 1));
    // `-0` is no suffix; the digit and dash are dropped as any others.
    assert_eq!(art_key("serra_angel-0"), ("serra angel".into(), 1));
    assert_eq!(art_key("Jace, the Mind Sculptor—3"), ("jace the mind sculptor".into(), 3));
    assert_eq!(name_key("Jace, the Mind Sculptor"), art_key("jace_the_mind_sculptor").0);
    assert_eq!(name_key("Serra Angel - 2"), "serra angel");
    assert_eq!(name_key("Borrowing 100,000 Arrows"), "borrowing arrows");
    assert_eq!(clean_name("Jace, the Mind Sculptor"), "Jace the Mind Sculptor");
    assert_eq!(clean_name("Niv-Mizzet, Parun"), "NivMizzet Parun");
    assert_eq!(clean_name("Fire // Ice"), "Fire Ice");
}

#[test]
fn accented_letters_fold_as_in_slugs() {
    assert_eq!(clean_name("The Leaning Tower of Norrbärke"), "The Leaning Tower of Norrbarke");
    assert_eq!(clean_name("Gruvrået, som lånade"), "Gruvraet som lanade");
    assert_eq!(clean_name("Öde äng"), "Ode ang");
    assert_eq!(clean_name("Straße der Æsir"), "Strasse der AEsir");
    assert_eq!(clean_name("Brød, Über Élan"), "Brod Uber Elan");
    assert_eq!(name_key("Norrbärke - 2"), "norrbarke");
    assert_eq!(art_key("Norrbärke – 2"), ("norrbarke".into(), 2));
    // The same folding as card files: a slug keys as the name does.
    for name in ["Bjära", "Ödegården", "Straße", "Ægir", "Cœur de Élan"] {
        assert_eq!(normalize(&crate::project::slug(name)), name_key(name), "{name}");
    }
}

#[test]
fn a_name_also_keys_with_its_accents_dropped() {
    assert_eq!(dropped_key("The Leaning Tower of Norrbärke"), "the leaning tower of norrbrke");
    assert_eq!(name_keys("Norrbärke - 2"), ["norrbarke", "norrbrke"]);
    assert_eq!(name_keys("Serra Angel"), ["serra angel"]);
    // Nothing left with them dropped: no second key.
    assert_eq!(name_keys("Åå"), ["aa"]);
}

#[test]
fn a_name_matches_art_named_either_way() {
    let dir = tempfile::tempdir().unwrap();
    let art = dir.path().join("card art");
    std::fs::create_dir_all(&art).unwrap();
    for file in ["Norrbrke.png", "Norrbarke-2.png", "norrbarke-3.png", "Norrbärke-3.jpg", "Norrbacke.png"] {
        std::fs::write(art.join(file), b"").unwrap();
    }
    let index = ArtIndex::scan(dir.path());
    let paths = |files: Vec<&ArtFile>| files.into_iter().map(|file| file.path.clone()).collect::<Vec<_>>();
    assert_eq!(
        paths(index.name_versions("Norrbärke")),
        ["card art/Norrbrke.png", "card art/Norrbarke-2.png", "card art/Norrbärke-3.jpg"]
    );
    assert_eq!(index.name_duplicates("Norrbärke"), [(3, vec!["card art/Norrbärke-3.jpg", "card art/norrbarke-3.png"])]);
    assert_eq!(paths(index.name_versions("Norrbrke")), ["card art/Norrbrke.png"]);
}

#[test]
fn indexes_the_art_folder() {
    let dir = tempfile::tempdir().unwrap();
    let art = dir.path().join("art");
    std::fs::create_dir_all(art.join("old")).unwrap();
    for file in [
        "serra_angel.png",
        "Serra Angel – 2.png",
        "Serra Angel—3.JPG",
        "serra_angel-1.webp",
        "SERRA ANGEL - 10.jpeg",
        "serra_angel-notes.txt",
        ".serra_angel-4.png",
        "serra_angel-5.png.partial",
        "old/serra_angel-6.png",
        "Jace, the Mind Sculptor.png",
        "∞.png",
    ] {
        std::fs::write(art.join(file), b"").unwrap();
    }
    let index = ArtIndex::scan(dir.path());
    let versions: Vec<_> = index.versions("serra angel").iter().map(|f| (f.number, f.path.as_str())).collect();
    assert_eq!(
        versions,
        [
            (1, "art/serra_angel-1.webp"),
            (2, "art/Serra Angel – 2.png"),
            (3, "art/Serra Angel—3.JPG"),
            // Subfolders count too.
            (6, "art/old/serra_angel-6.png"),
            (10, "art/SERRA ANGEL - 10.jpeg"),
        ]
    );
    assert_eq!(index.duplicates("serra angel"), [(1, vec!["art/serra_angel-1.webp", "art/serra_angel.png"])]);
    assert_eq!(index.versions("jace the mind sculptor").len(), 1);
    assert!(index.versions("").is_empty());
    assert!(index.versions("shivan dragon").is_empty());
    assert_eq!(index.files.len(), 7);
    assert!(ArtIndex::scan(&dir.path().join("nowhere")).files.is_empty());
}

#[test]
fn the_cached_index_follows_the_folder() {
    let dir = tempfile::tempdir().unwrap();
    let art = dir.path().join("art");
    std::fs::create_dir_all(&art).unwrap();
    std::fs::write(art.join("bolt.png"), b"").unwrap();
    assert_eq!(ArtIndex::cached(dir.path()).files.len(), 1);
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(art.join("Bolt – 2.png"), b"").unwrap();
    assert_eq!(ArtIndex::cached(dir.path()).versions("bolt").len(), 2);
}

#[test]
fn the_set_art_folder_named_by_art_is_the_cached_index() {
    let dir = tempfile::tempdir().unwrap();
    let art = dir.path().join("card art");
    std::fs::create_dir_all(&art).unwrap();
    std::fs::write(art.join("old_name.png"), b"").unwrap();
    std::fs::write(art.join("other.png"), b"").unwrap();
    let versions = |folders: &ArtFolders| folders.folder("card art").versions("old name").len();
    assert_eq!(versions(&ArtFolders::new(dir.path())), 1);
    // Another pass (a card tab's next refresh) reads it again only once it changed.
    SCANS.with(|scans| scans.set(0));
    assert_eq!(versions(&ArtFolders::new(dir.path())), 1);
    assert_eq!(SCANS.with(|scans| scans.get()), 0, "unchanged: kept");
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(art.join("old_name-2.png"), b"").unwrap();
    assert_eq!(versions(&ArtFolders::new(dir.path())), 2, "a new version shows");
    // Another folder is read once per pass, as before.
    std::fs::create_dir_all(dir.path().join("elsewhere")).unwrap();
    std::fs::write(dir.path().join("elsewhere/old_name.png"), b"").unwrap();
    SCANS.with(|scans| scans.set(0));
    let folders = ArtFolders::new(dir.path());
    assert_eq!(folders.folder("elsewhere").files.len(), 1);
    assert_eq!(folders.folder("elsewhere").files.len(), 1);
    assert_eq!(SCANS.with(|scans| scans.get()), 1);
}
