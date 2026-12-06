use super::*;

const ANGEL: &str = "name = \"Serra Angel\"\nmana_cost = \"{3}{W}{W}\"\nflag = \"Too strong at 3 mana?\"\n";

/// A set shared as Anna (`.git` marked `mtg.sync`, her no-reply email)
/// with the angel's note committed.
fn shared_set() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::write(root.join("set.toml"), "name = \"Test\"\ncode = \"TST\"\n").unwrap();
    std::fs::write(root.join("card/serra_angel.toml"), ANGEL.replace("flag = \"Too strong at 3 mana?\"\n", ""))
        .unwrap();
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git").args(args).current_dir(&root).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    };
    git(&["init", "-q", "--initial-branch=main"]);
    git(&["config", "mtg.sync", "true"]);
    git(&["config", "user.name", "Anna Svensson"]);
    git(&["config", "user.email", "42+anna@users.noreply.github.com"]);
    let history = History::open(&root).unwrap();
    history.commit("Snapshot").unwrap();
    std::fs::write(root.join("card/serra_angel.toml"), ANGEL).unwrap();
    history.commit("Flag card/serra_angel.toml").unwrap();
    (dir, root)
}

fn thread(root: &Path) -> Vec<Comment> {
    reviews::thread_of(root, &root.join("card/serra_angel.toml"))
}

#[test]
fn a_note_becomes_the_first_comment_by_whoever_wrote_it() {
    let (_dir, root) = shared_set();
    let history = History::open(&root).unwrap();
    let flagged_at = history.log(0, 1).unwrap()[0].entry.time;
    // Edits not part of the migration stay uncommitted.
    std::fs::write(root.join("set.toml"), "name = \"Test 2\"\ncode = \"TST\"\n").unwrap();

    let hash = note_hash("serra_angel", "Too strong at 3 mana?");
    let name = file_name(flagged_at, "serra_angel", "Too strong at 3 mana?");
    assert_eq!(name, format!("{}-flag-{hash}.md", reviews::stamp(flagged_at)));
    assert_eq!(hash.len(), 8);
    assert_eq!(note_hash("serra_angel", " Too strong at 3 mana? "), hash, "the note trimmed");
    assert_ne!(note_hash("shivan_dragon", "Too strong at 3 mana?"), hash, "the card's id counts");

    let changed = migrate(&root).unwrap();
    assert_eq!(changed, [format!("reviews/serra_angel/{name}"), "card/serra_angel.toml".to_string()]);
    let card = std::fs::read_to_string(root.join("card/serra_angel.toml")).unwrap();
    assert_eq!(card, ANGEL.replace("\"Too strong at 3 mana?\"", "true"));
    let comments = thread(&root);
    assert_eq!(comments.len(), 1);
    let first = &comments[0];
    assert_eq!((first.login.as_deref(), first.name.as_deref()), (Some("anna"), Some("Anna Svensson")));
    assert_eq!((first.time, first.text.as_str()), (flagged_at, "Too strong at 3 mana?"));
    assert!(!first.is_system());

    // One commit of its own, the set.toml edit left out.
    let log = history.log(0, 1).unwrap();
    assert_eq!(log[0].entry.message, MESSAGE);
    let files: Vec<&str> = log[0].files.iter().map(|(_, file)| file.as_str()).collect();
    assert_eq!(files, ["card/serra_angel.toml", format!("reviews/serra_angel/{name}").as_str()]);
    assert_eq!(history.changed_files().unwrap(), ["set.toml"]);

    // Again: nothing to do, nothing changes.
    assert!(migrate(&root).unwrap().is_empty());
    assert_eq!(thread(&root).len(), 1);
    assert_eq!(history.log(0, 1).unwrap()[0].entry.message, MESSAGE);
}

#[test]
fn the_same_note_already_in_the_thread_isnt_written_twice() {
    let (_dir, root) = shared_set();
    // Another app moved it first (say, at the file's time): the flag line
    // still has the note here, but the thread has its file.
    let folder = root.join("reviews/serra_angel");
    std::fs::create_dir_all(&folder).unwrap();
    let other = folder.join(file_name(1_700_000_000, "serra_angel", "Too strong at 3 mana?"));
    std::fs::write(&other, "+++\nname = \"flag note\"\ntime = \"2023-11-14T22:13:20Z\"\n+++\nToo strong at 3 mana?\n")
        .unwrap();
    assert_eq!(migrate(&root).unwrap(), ["card/serra_angel.toml"]);
    assert_eq!(thread(&root).len(), 1);
    // A different note is another comment.
    std::fs::write(root.join("card/serra_angel.toml"), ANGEL.replace("Too strong", "Too weak")).unwrap();
    assert_eq!(migrate(&root).unwrap().len(), 2);
    assert_eq!(thread(&root).len(), 2);
}

#[test]
fn without_a_commit_or_a_known_author_the_note_is_the_flag_notes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::write(root.join("card/serra_angel.toml"), ANGEL).unwrap();
    std::fs::write(root.join("card/bolt.toml"), "name = \"Bolt\"\nflag = \"\"\n").unwrap();
    std::fs::write(root.join("card/kite.toml"), "name = \"Kite\"\nflag = true\n").unwrap();
    let mtime = modified(&root.join("card/serra_angel.toml"));
    let mut changed = migrate(root).unwrap();
    changed.sort();
    let name = file_name(mtime, "serra_angel", "Too strong at 3 mana?");
    assert_eq!(
        changed,
        ["card/bolt.toml".to_string(), "card/serra_angel.toml".into(), format!("reviews/serra_angel/{name}")]
    );
    let comments = thread(root);
    assert_eq!((comments[0].login.as_deref(), comments[0].author()), (None, UNKNOWN_AUTHOR.to_string()));
    assert_eq!(comments[0].time, mtime);
    // A blank note is a flag without one: no comment.
    assert_eq!(std::fs::read_to_string(root.join("card/bolt.toml")).unwrap(), "name = \"Bolt\"\nflag = true\n");
    assert!(!root.join("reviews/bolt").exists());
    // The app's own history (its name on every commit) doesn't know who.
    let history = History::open(root).unwrap();
    assert_eq!(history.log(0, 1).unwrap()[0].entry.message, MESSAGE);
}

#[test]
fn commit_authors_map_to_logins_and_names() {
    let author = |login: Option<&str>, name: Option<&str>| {
        Some(Author { login: login.map(String::from), name: name.map(String::from) })
    };
    assert_eq!(author_of("Anna", "42+anna@users.noreply.github.com"), author(Some("anna"), Some("Anna")));
    assert_eq!(author_of("anna", "anna@users.noreply.github.com"), author(Some("anna"), None));
    assert_eq!(author_of("Fredrik", "f@example.com"), author(None, Some("Fredrik")));
    assert_eq!(author_of(history::DEFAULT_NAME, "history@mtg-ai-set-creator.invalid"), None);
    assert_eq!(author_of("", ""), None);
}

#[test]
fn the_agents_note_is_its_comment() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("card")).unwrap();
    let path = root.join("card/serra_angel.toml");
    std::fs::write(&path, "name = \"Serra Angel\"\n").unwrap();
    let agent = Author { login: None, name: Some("Agent".into()) };
    let text = move_note(root, &path, ANGEL, &agent, 1_765_000_000).unwrap();
    assert!(text.contains("flag = true\n"), "{text}");
    let comments = thread(root);
    assert_eq!((comments[0].author(), comments[0].text.as_str()), ("Agent".to_string(), "Too strong at 3 mana?"));
    assert_eq!(move_note(root, &path, "name = \"A\"\n", &agent, 0).unwrap(), "name = \"A\"\n");
}
