use super::*;

fn set(files: &[&str]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("set.toml"), "name = \"S\"\n").unwrap();
    for file in files {
        let path = dir.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "name = \"X\"\n").unwrap();
    }
    dir
}

fn names(root: &Path) -> Vec<(String, String)> {
    ids(root).into_iter().map(|card| (card.rel, card.id)).collect()
}

#[test]
fn cards_in_subfolders_keep_their_plain_name_while_it_is_unique() {
    let dir = set(&["card/bolt.toml", "card/red/shock.toml", "card/blue/deep/counter.toml", "card/.hidden/x.toml"]);
    assert_eq!(
        names(dir.path()),
        [
            ("blue/deep/counter".into(), "counter".into()),
            ("bolt".into(), "bolt".into()),
            ("red/shock".into(), "shock".into())
        ]
    );
    assert_eq!(card_path(dir.path(), "shock"), Some(dir.path().join("card/red/shock.toml")));
    // By path too.
    assert_eq!(card_path(dir.path(), "red/shock"), Some(dir.path().join("card/red/shock.toml")));
    assert_eq!(card_path(dir.path(), "red/bolt"), None);
}

#[test]
fn a_shared_name_goes_by_its_path_and_is_ambiguous_plain() {
    let dir = set(&["card/red/bolt.toml", "card/blue/bolt.toml", "card/bolt.toml"]);
    assert_eq!(
        names(dir.path()),
        [
            ("blue/bolt".into(), "blue/bolt".into()),
            ("bolt".into(), "bolt".into()),
            ("red/bolt".into(), "red/bolt".into())
        ]
    );
    let all = ids(dir.path());
    // The top-level file keeps the plain name.
    assert!(matches!(lookup(&all, "bolt"), Lookup::Found(card) if card.rel == "bolt"));
    std::fs::remove_file(dir.path().join("card/bolt.toml")).unwrap();
    let all = ids(dir.path());
    match lookup(&all, "bolt") {
        Lookup::Ambiguous(cards) => assert_eq!(cards.len(), 2),
        other => panic!("{other:?}"),
    }
    assert!(matches!(lookup(&all, "blue/bolt.toml"), Lookup::Found(card) if card.rel == "blue/bolt"));
}

#[test]
fn moving_a_card_reports_the_ids_that_change() {
    let dir = set(&["card/bolt.toml", "card/red/shock.toml", "card/blue/shock_2.toml"]);
    let root = dir.path();
    let before = ids(root);
    // Into a subfolder: the plain name stays.
    let (from, to) = (root.join("card/bolt.toml"), root.join("card/red/bolt.toml"));
    std::fs::rename(&from, &to).unwrap();
    assert!(changes(&before, &ids(root), &[(from, to)]).is_empty());
    // A second `shock` makes both... the moved one goes by its path.
    let before = ids(root);
    let (from, to) = (root.join("card/blue/shock_2.toml"), root.join("card/blue/shock.toml"));
    std::fs::rename(&from, &to).unwrap();
    assert_eq!(
        changes(&before, &ids(root), &[(from, to)]),
        [("shock_2".to_string(), "blue/shock".to_string()), ("shock".to_string(), "red/shock".to_string())]
    );
    // A folder moved: the cards in it follow.
    let before = ids(root);
    let (from, to) = (root.join("card/blue"), root.join("card/green"));
    std::fs::rename(&from, &to).unwrap();
    assert_eq!(changes(&before, &ids(root), &[(from, to)]), [("blue/shock".to_string(), "green/shock".to_string())]);
}

#[test]
fn card_files_are_found_at_any_depth() {
    let dir = set(&["card/a.toml", "card/x/y/z/b.toml", "card/x/notes.md", "lore/card/c.toml"]);
    let root = dir.path();
    let files: Vec<_> =
        crate::project::card_files(root).into_iter().map(|p| p.strip_prefix(root).unwrap().to_owned()).collect();
    assert_eq!(files, [PathBuf::from("card/a.toml"), PathBuf::from("card/x/y/z/b.toml")]);
    use crate::project::is_card_file;
    assert!(is_card_file(Path::new("card/red/bolt.toml")));
    assert!(is_card_file(Path::new("cards/bolt.toml")));
    assert!(is_card_file(Path::new("card/cards/bolt.toml")));
    assert!(!is_card_file(Path::new("lore/card/bolt.toml")));
    assert!(!is_card_file(Path::new("template/cards/bolt.toml")));
    assert!(!is_card_file(Path::new(".mtg/archive/1/files/card/bolt.toml")));
    assert!(!is_card_file(Path::new("card/.hidden/bolt.toml")));
    assert!(!is_card_file(&root.join("lore/card/c.toml")));
    assert!(is_card_file(&root.join("card/x/y/z/b.toml")));
    // A new card's file name is free in every subfolder.
    assert_eq!(crate::project::new_card_path(root, "B"), root.join("card/b_2.toml"));
}
