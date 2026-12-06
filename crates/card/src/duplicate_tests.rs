use super::*;

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn a_new_set_takes_the_next_free_number() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(folder_for(dir.path(), "Draft Night"), dir.path().join("Draft Night"));
    std::fs::create_dir(dir.path().join("Draft Night")).unwrap();
    assert_eq!(folder_for(dir.path(), "Draft Night"), dir.path().join("Draft Night 2"));
    std::fs::create_dir(dir.path().join("Draft Night 2")).unwrap();
    assert_eq!(folder_for(dir.path(), " Draft Night "), dir.path().join("Draft Night 3"));
}

#[test]
fn folder_names_are_safe_on_every_system() {
    assert_eq!(folder_name("Rise/Fall: Act 1?"), "Rise-Fall- Act 1-");
    assert_eq!(folder_name("  "), "My Set");
    assert_eq!(folder_name("Dots..."), "Dots");
}

#[test]
fn a_duplicate_leaves_out_history_exports_and_reviews() {
    let dir = tempfile::tempdir().unwrap();
    let (from, to) = (dir.path().join("Set"), dir.path().join("Set copy"));
    for file in [
        "set.toml",
        "card/serra_angel.toml",
        "card art/serra_angel.jpg",
        "template/frames/w.png",
        "lore/README.md",
        "keywords/flying.toml",
        "print runs/first.toml",
        "boosters/draft.toml",
        "goals.toml",
        "art styles/oil.toml",
        ".git/HEAD",
        ".mtg/history.git/HEAD",
        ".mtg/session.json",
        "export/cards.xml",
        "reviews/serra_angel/20261206-154300-anna.md",
        "card/.DS_Store",
        "card art/new.png.partial",
    ] {
        write(&from.join(file), "x");
    }
    copy_content(&from, &to).unwrap();
    for kept in [
        "set.toml",
        "card/serra_angel.toml",
        "card art/serra_angel.jpg",
        "template/frames/w.png",
        "lore/README.md",
        "keywords/flying.toml",
        "print runs/first.toml",
        "boosters/draft.toml",
        "goals.toml",
        "art styles/oil.toml",
    ] {
        assert!(to.join(kept).is_file(), "{kept} is kept");
    }
    for dropped in [".git", ".mtg", "export", "reviews", "card/.DS_Store", "card art/new.png.partial"] {
        assert!(!to.join(dropped).exists(), "{dropped} is left out");
    }
    assert!(from.join(".git/HEAD").exists() && from.join("reviews").exists(), "the original is untouched");
    assert!(copy_content(&from, &to).is_err(), "never into a folder with files");
}

#[test]
fn renaming_keeps_the_comments() {
    let dir = tempfile::tempdir().unwrap();
    let text = "# My set\nname = \"Sample Set\" # shown\ncode = \"SMP\"\n\n# Legal line\ncopyright = \"x\"\n";
    write(&dir.path().join("set.toml"), text);
    rename(dir.path(), "Sample Set copy", Some("SMC")).unwrap();
    let text = std::fs::read_to_string(dir.path().join("set.toml")).unwrap();
    assert_eq!(
        text,
        "# My set\nname = \"Sample Set copy\" # shown\ncode = \"SMC\"\n\n# Legal line\ncopyright = \"x\"\n"
    );
    rename(dir.path(), "Other", None).unwrap();
    assert!(std::fs::read_to_string(dir.path().join("set.toml")).unwrap().contains("code = \"SMC\""));
}
