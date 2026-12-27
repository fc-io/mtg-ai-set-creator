use super::*;

const NOON: i64 = 1_796_558_400; // 2026-12-06T12:00:00Z

fn set(cards: &[&str]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("set.toml"), "name = \"Test\"\n").unwrap();
    for card in cards {
        let path = dir.path().join("card").join(format!("{card}.toml"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, format!("name = \"{card}\"\n")).unwrap();
    }
    dir
}

fn fredrik() -> Author {
    Author { login: Some("fredrik".into()), name: Some("Fredrik".into()) }
}

fn anna() -> Author {
    Author { login: Some("anna-b".into()), name: None }
}

#[test]
fn a_comment_file_round_trips() {
    assert_eq!(iso_time(NOON), "2026-12-06T12:00:00Z");
    assert_eq!(parse_time("2026-12-06T12:00:00Z"), Some(NOON));
    assert_eq!(parse_time("1970-01-01"), Some(0));
    let comment = Comment {
        file: String::new(),
        login: Some("fredrik".into()),
        name: Some("Fredrik".into()),
        time: NOON,
        text: "Too strong at 3 mana?\n\nMaybe {3}{W}{W}.".into(),
        resolves: false,
        reopens: false,
    };
    let text = to_text(&comment);
    assert_eq!(
        text,
        "+++\nlogin = \"fredrik\"\nname = \"Fredrik\"\ntime = \"2026-12-06T12:00:00Z\"\n+++\nToo strong at 3 mana?\n\nMaybe {3}{W}{W}.\n"
    );
    assert_eq!(parse(&text), comment);
    let resolved = Comment { login: None, name: None, resolves: true, text: "resolved".into(), ..comment.clone() };
    assert!(to_text(&resolved).contains("resolves = true"));
    assert_eq!(parse(&to_text(&resolved)), resolved);
    assert_eq!(parse(&to_text(&resolved)).author(), "You");
    // Written elsewhere: CRLF, and no front matter at all.
    assert_eq!(parse(&text.replace('\n', "\r\n")), comment);
    assert_eq!(parse("Just a note\n").text, "Just a note");
    assert_eq!(comment.author(), "@fredrik");
}

#[test]
fn threads_are_per_card_oldest_first() {
    let dir = set(&["serra_angel", "red/bolt", "island"]);
    let root = dir.path();
    let angel = root.join("card/serra_angel.toml");
    let bolt = root.join("card/red/bolt.toml");
    let second = write(root, &angel, &anna(), "Agreed, {4}{W}.", NOON + 60, Kind::Comment).unwrap();
    let first = write(root, &angel, &fredrik(), "  Too strong?  ", NOON, Kind::Comment).unwrap();
    // The same second by the same person: a file of its own.
    let again = write(root, &angel, &fredrik(), "And the art.", NOON, Kind::Comment).unwrap();
    write(root, &bolt, &Author::default(), "Fine.", NOON, Kind::Resolves).unwrap();
    assert_eq!(crate::paths::rel(root, &first), "reviews/serra_angel/20261206-120000-fredrik.md");
    assert_eq!(crate::paths::rel(root, &again), "reviews/serra_angel/20261206-120000-fredrik-2.md");
    assert_eq!(crate::paths::rel(root, &second), "reviews/serra_angel/20261206-120100-anna-b.md");

    let thread = thread_of(root, &angel);
    let texts: Vec<&str> = thread.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(texts, ["Too strong?", "And the art.", "Agreed, {4}{W}."]);
    assert_eq!(thread[2].author(), "@anna-b");
    let index = index(root);
    assert_eq!(index.len(), 2);
    assert_eq!(index[&angel].len(), 3);
    assert!(index[&bolt][0].resolves);
    assert!(thread_of(root, &root.join("card/island.toml")).is_empty());
    assert_eq!(files(root, &bolt), ["reviews/bolt/20261206-120000-you.md"]);
}

#[test]
fn latest_comments_are_cut_to_a_length() {
    let comment =
        |text: &str, login: &str| Comment { text: text.into(), login: Some(login.into()), ..Default::default() };
    let thread = [comment("First", "a"), comment("Second\nline", "b"), comment("Third one", "a")];
    let lines = latest(&thread, 2, 140);
    assert_eq!(
        lines.iter().map(|l| (l.author.as_str(), l.text.as_str())).collect::<Vec<_>>(),
        [("@b", "Second line"), ("@a", "Third one")]
    );
    // The newest gets the room first; the older one what is left.
    let lines = latest(&thread, 2, 14);
    assert_eq!(lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["Seco…", "Third one"]);
    let long = [comment(&"word ".repeat(60), "a")];
    // A long newest comment leaves the one before it some room.
    let both = [comment("Older and fairly short", "b"), comment(&"word ".repeat(60), "a")];
    let lines = latest(&both, 2, PREVIEW_CHARS);
    assert_eq!(lines[0].text, "Older and fairly short");
    assert_eq!(lines.iter().map(|l| l.text.chars().count()).sum::<usize>(), PREVIEW_CHARS);
    let text = &latest(&long, 2, PREVIEW_CHARS)[0].text;
    assert_eq!(text.chars().count(), PREVIEW_CHARS);
    assert!(text.ends_with("word…"));
    assert!(latest(&[], 2, 140).is_empty());
}

#[test]
fn a_renamed_card_keeps_its_thread() {
    let dir = set(&["singe", "other"]);
    let root = dir.path();
    let (from, to) = (root.join("card/singe.toml"), root.join("card/sveda.toml"));
    write(root, &from, &fredrik(), "Check the name", NOON, Kind::Comment).unwrap();
    let before = card_ids::ids(root);
    let plans = crate::rename::plan(root, &[(from.clone(), to.clone())], &|p| std::fs::read_to_string(p).ok());
    for plan in &plans {
        plan.apply().unwrap();
    }
    let fixups = crate::moves::fixups(root, &[(from, to.clone())], &before, &|p| std::fs::read_to_string(p).ok());
    let moved = follow_ids(root, &fixups.card_ids);
    assert_eq!(moved, [(root.join("reviews/singe"), root.join("reviews/sveda"))]);
    assert_eq!(thread_of(root, &to)[0].text, "Check the name");
    assert!(!root.join("reviews/singe").exists());
    // Moving it into a subfolder keeps its id, and so its folder.
    let sub = root.join("card/red/sveda.toml");
    std::fs::create_dir_all(sub.parent().unwrap()).unwrap();
    let before = card_ids::ids(root);
    std::fs::rename(&to, &sub).unwrap();
    let changes = card_ids::changes(&before, &card_ids::ids(root), &[(to, sub.clone())]);
    assert!(follow_ids(root, &changes).is_empty());
    assert_eq!(thread_of(root, &sub).len(), 1);
    assert_eq!(
        describe_commit(root, &["reviews/sveda/20261206-120000-fredrik.md".into()]).as_deref(),
        Some("Comment on card/red/sveda.toml")
    );
    assert_eq!(
        describe_commit(root, &["reviews/a/x.md".into(), "reviews/b/y.md".into()]).as_deref(),
        Some("Comment on 2 cards")
    );
    assert_eq!(describe_commit(root, &["reviews/a/x.md".into(), "card/a.toml".into()]), None);
}

#[test]
fn archiving_a_card_takes_its_thread_and_restore_brings_it_back() {
    let dir = set(&["serra_angel", "island"]);
    let root = dir.path();
    let angel = root.join("card/serra_angel.toml");
    write(root, &angel, &fredrik(), "Too strong?", NOON, Kind::Comment).unwrap();
    write(root, &angel, &anna(), "Yes", NOON + 1, Kind::Comment).unwrap();
    let texts = crate::archive_fixups::Texts::default();
    let (card, with) = crate::archive_fixups::card_with(root, &angel, &texts);
    assert!(card.is_some());
    assert_eq!(with.iter().filter(|file| is_comment_file(file)).count(), 2, "{with:?}");
    assert_eq!(crate::card_bundle::describe(&with), "the card and 2 review comments");

    let archive = crate::archive::Archive::new(root);
    let entry = archive.archive_with("card/serra_angel.toml", with, card.map(|card| card.name), Vec::new()).unwrap();
    assert!(!angel.exists());
    assert!(threads(root).is_empty(), "the thread went with the card");
    let plan = archive.plan_restore(&entry, |file| std::fs::read_to_string(root.join(file)).ok());
    archive.finish_restore(&plan).unwrap();
    assert_eq!(thread_of(root, &angel).len(), 2);
}

/// An archived card's thread leaves its folder empty: a card renamed to
/// that name still brings its own thread; a folder with comments stays.
#[test]
fn an_emptied_thread_folder_is_no_thread() {
    let dir = set(&["serra_angel", "island"]);
    let root = dir.path();
    let island = root.join("card/island.toml");
    write(root, &island, &anna(), "Which plane?", NOON, Kind::Comment).unwrap();
    std::fs::create_dir_all(root.join("reviews/swamp")).unwrap();
    let to_swamp = [("island".to_string(), "swamp".to_string())];
    assert_eq!(follow_ids(root, &to_swamp), [(root.join("reviews/island"), root.join("reviews/swamp"))]);
    write_in(root, &root.join("reviews/forest"), &anna(), "Mine", NOON, Kind::Comment).unwrap();
    assert!(follow_ids(root, &[("swamp".to_string(), "forest".to_string())]).is_empty());
    assert!(root.join("reviews/swamp").is_dir());
}
