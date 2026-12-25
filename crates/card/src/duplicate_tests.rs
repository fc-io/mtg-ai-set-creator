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

/// The original's links are made again in the copy, nothing behind them
/// copied: one out of the set points where it really leads (the copy
/// shares that folder, and its bar asks about it); one leading nowhere
/// points where it would lead; one inside the set leads to the same place
/// in the copy. A link keeps its own text when that leads to the same
/// place from the copy (a relative link, the copy beside the original),
/// else gets the absolute path. They were left out without a word; then
/// every link out was made absolute, a home folder's name written into a
/// copy beside the original that didn't need it.
#[cfg(unix)]
#[test]
fn a_duplicate_makes_the_links_again_and_says_which_it_shares() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let (from, library) = (dir.path().join("Set"), dir.path().join("Art library"));
    write(&from.join("set.toml"), "name = \"Set\"\n");
    write(&from.join("card/bear.toml"), "name = \"Bear\"\n");
    write(&library.join("bear.png"), "png");
    std::fs::create_dir_all(from.join("lore")).unwrap();
    symlink("../Art library", from.join("card art")).unwrap();
    symlink("../../Gone", from.join("lore/shared")).unwrap();
    symlink("card", from.join("old cards")).unwrap();
    let library = crate::platform::canonical(&library).unwrap();
    let gone = crate::platform::canonical(dir.path()).unwrap().join("Gone");

    // Beside the original: the same text leads to the same places.
    let beside = dir.path().join("Set copy");
    let links = copy_content(&from, &beside).unwrap();
    assert_eq!(std::fs::read_link(beside.join("card art")).unwrap(), Path::new("../Art library"));
    assert!(beside.join("card art/bear.png").is_file(), "the same folder");
    assert_eq!(std::fs::read_dir(&library).unwrap().count(), 1, "nothing copied into it");
    assert_eq!(std::fs::read_link(beside.join("lore/shared")).unwrap(), Path::new("../../Gone"));
    assert_eq!(std::fs::read_link(beside.join("old cards")).unwrap(), Path::new("card"), "inside: the copy's own");
    assert!(beside.join("old cards/bear.toml").is_file());

    // Deeper: the text would lead elsewhere, so where it really leads.
    let deeper = dir.path().join("deeper/Set copy");
    copy_content(&from, &deeper).unwrap();
    assert_eq!(std::fs::read_link(deeper.join("card art")).unwrap(), library, "where it really leads");
    assert_eq!(std::fs::read_link(deeper.join("lore/shared")).unwrap(), gone);
    assert_eq!(std::fs::read_link(deeper.join("old cards")).unwrap(), Path::new("card"));

    let rels: Vec<(&str, bool, bool)> =
        links.iter().map(|link| (link.rel.as_str(), link.outside, link.there)).collect();
    assert_eq!(rels, [("card art", true, true), ("lore/shared", true, false), ("old cards", false, true)]);
    let notice = links_notice(&links).unwrap();
    assert!(notice.contains("shares 2 folders with the original") && notice.contains("bar will ask"), "{notice}");
    assert!(notice.contains("“card art” → ../Art library"), "{notice}");
    assert!(notice.contains("“lore/shared”") && notice.contains("(not there now)"), "{notice}");
    assert!(!notice.contains("old cards"), "{notice}");
}

/// A link that can't be made in the copy (on Windows, making one may need
/// rights the person doesn't have) is left out and said; and the names are
/// the set author's, written out safely, at most five.
#[test]
fn a_link_left_out_of_a_duplicate_is_said_and_the_names_are_shown_safely() {
    let link = |rel: &str, failed: Option<&str>| CopiedLink {
        rel: rel.to_string(),
        target: PathBuf::from("/Volumes/Art"),
        outside: true,
        there: true,
        failed: failed.map(str::to_string),
    };
    let mut links = vec![link("card art", Some("A required privilege is not held by the client."))];
    links.extend((0..7).map(|n| link(&format!("lore/{n}\nSaved."), None)));
    let notice = links_notice(&links).unwrap();
    assert!(
        notice.contains("Left out, as the link couldn't be made in the copy: “card art” → /Volumes/Art"),
        "{notice}"
    );
    assert!(notice.contains("privilege is not held"), "{notice}");
    assert!(notice.contains("shares 7 folders") && notice.contains("and 2 more"), "{notice}");
    assert!(!notice.contains('\n') && notice.contains(r"lore/0\u{000a}Saved."), "{notice}");
    assert_eq!(links_notice(&[CopiedLink { outside: false, ..link("old cards", None) }]), None);
}
