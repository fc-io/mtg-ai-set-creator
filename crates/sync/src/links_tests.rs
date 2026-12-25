//! The app's own clones and syncs never make a symbolic link
//! (`crate::links`): a link in the repository arrives as a small text file
//! holding where it points, and a person's own links stay as they are, on
//! disk and in the repository. A local bare repository stands in for
//! GitHub; links point at a folder of the test's own.

use std::os::unix::fs::symlink;

use super::*;

/// `name`'s clone of `url`, as Open from GitHub… makes it.
fn clone_as(dir: &Path, url: &str, name: &str) -> Person {
    let root = dir.join(name);
    let id = Identity { name: name.into(), email: format!("{name}@example.com") };
    let repo = setup::clone(url, &root, None, &id).unwrap();
    let history = Mutex::new(History::open(&root).unwrap());
    Person { root, repo, history }
}

/// What the bare repository at `remote` records at `path` on `main`:
/// its mode and object.
fn on_github(remote: &str, path: &str) -> String {
    let mut command = git::command(None);
    command.arg("--git-dir").arg(remote).args(["ls-tree", "main", "--", path]);
    let out = git::output(command, "ls-tree").unwrap();
    out.split('\t').next().unwrap_or_default().to_string()
}

/// Every symbolic link in `root`, but its `.git`.
fn links_in(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let kind = entry.file_type().unwrap();
            if kind.is_symlink() {
                found.push(entry.path());
            } else if kind.is_dir() && entry.file_name() != ".git" {
                stack.push(entry.path());
            }
        }
    }
    found
}

fn is_link(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|meta| meta.is_symlink())
}

/// Fredrik's set with a link at a file's name and a linked folder (his
/// own, made on his computer and committed), and Carol's clone of it made
/// by the app; the folder the link points to.
fn a_set_with_links(dir: &Path) -> (Person, Person, String, PathBuf) {
    let (fredrik, _anna) = two_people(dir);
    let remote = fredrik.repo.config("remote.origin.url").unwrap();
    let library = dir.join("library");
    std::fs::create_dir_all(&library).unwrap();
    std::fs::write(library.join("Bear.png"), "bear").unwrap();
    std::fs::create_dir_all(fredrik.root.join("lore")).unwrap();
    fredrik.write("lore/world.md", "# World\n");
    symlink("world.md", fredrik.root.join("lore/readme.md")).unwrap();
    symlink(&library, fredrik.root.join("card art")).unwrap();
    assert_eq!(fredrik.sync(), Outcome::Synced { pulled: vec![], pushed: true });
    assert!(on_github(&remote, "card art").starts_with("120000 "), "committed as a link");
    let carol = clone_as(dir, &remote, "carol");
    (fredrik, carol, remote, library)
}

/// A clone made by the app, and its later syncs, create no link: each is
/// a text file holding where it points; the next sync pushes nothing; the
/// status says what wasn't created; the clone's config says so for the
/// person's own Git.
#[test]
fn the_apps_clone_and_syncs_create_no_links() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, carol, remote, library) = a_set_with_links(dir.path());
    assert_eq!(links_in(&carol.root), Vec::<PathBuf>::new());
    assert_eq!(carol.read("lore/readme.md"), "world.md");
    assert_eq!(carol.read("card art"), library.to_string_lossy());
    assert_eq!(carol.repo.git(&["config", "--local", "--get", "core.symlinks"]).unwrap().trim(), "false");
    let told = crate::app_dir::describe(&crate::app_dir::take_left_out(&carol.root)).unwrap();
    assert!(told.starts_with("2 links in this set's repository were not created"), "{told}");
    assert!(told.contains(&format!("card art → {}", library.display())), "{told}");
    // Nothing to commit or push: the placeholders are the links, unchanged.
    assert_eq!(carol.sync(), Outcome::Synced { pulled: vec![], pushed: false });
    // Another link comes in.
    symlink(&library, fredrik.root.join("more art")).unwrap();
    assert_eq!(fredrik.sync(), Outcome::Synced { pulled: vec![], pushed: true });
    let Outcome::Synced { pulled, pushed: false } = carol.sync() else { panic!("should sync") };
    assert_eq!(pulled, ["more art"]);
    assert_eq!(links_in(&carol.root), Vec::<PathBuf>::new());
    let told = crate::app_dir::describe(&crate::app_dir::take_left_out(&carol.root)).unwrap();
    assert_eq!(
        told,
        format!(
            "A link in this set's repository was not created: more art → {}; each is a small text file holding \
             where it points, as the app never makes a link from GitHub. To use one here, put a folder of your own \
             in its place: it stays on this computer and isn't uploaded (a link of your own there goes up to GitHub \
             for everyone, replacing this one, unless it points where this one does)",
            library.display()
        )
    );
    // Carol's edit goes up; the links stay links on GitHub.
    carol.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Light."));
    assert!(matches!(carol.sync(), Outcome::Synced { pushed: true, .. }));
    for path in ["card art", "more art", "lore/readme.md"] {
        assert!(on_github(&remote, path).starts_with("120000 "), "{path}");
    }
}

/// A person's own links: one git doesn't track yet is committed as a link
/// (not what it points to), and one checked out as a link before stays a
/// link on disk and in the repository through commits and syncs.
#[test]
fn a_persons_own_links_survive_commits_and_syncs() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, carol, remote, library) = a_set_with_links(dir.path());
    let before = on_github(&remote, "card art");
    symlink(&library, fredrik.root.join("references")).unwrap();
    fredrik.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Light."));
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    assert!(on_github(&remote, "references").starts_with("120000 "), "committed as a link");
    assert_eq!(on_github(&remote, "references/Bear.png"), "", "not what it points to");
    assert_eq!(on_github(&remote, "card art"), before);
    for path in ["card art", "lore/readme.md", "references"] {
        assert!(is_link(&fredrik.root.join(path)), "{path}");
    }
    // Carol (placeholders) replaces one with a link of her own to the
    // same place: nothing changes on GitHub.
    std::fs::remove_file(carol.root.join("card art")).unwrap();
    symlink(&library, carol.root.join("card art")).unwrap();
    let Outcome::Synced { pushed: false, .. } = carol.sync() else { panic!("pushed a change Carol didn't make") };
    assert_eq!(on_github(&remote, "card art"), before);
    assert!(is_link(&carol.root.join("card art")));
}

/// A set whose own config says `core.symlinks=true` (a handed-over
/// folder's, or a person's on Windows in Developer Mode) gets
/// placeholders from the app's syncs all the same; its own value stays.
#[test]
fn a_set_whose_config_says_symlinks_true_gets_placeholders_too() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, carol, _remote, library) = a_set_with_links(dir.path());
    carol.repo.git(&["config", "--local", "core.symlinks", "true"]).unwrap();
    symlink(&library, fredrik.root.join("more art")).unwrap();
    assert_eq!(fredrik.sync(), Outcome::Synced { pulled: vec![], pushed: true });
    let Outcome::Synced { pulled, pushed: false } = carol.sync() else { panic!("should sync") };
    assert_eq!(pulled, ["more art"]);
    assert!(!is_link(&carol.root.join("more art")));
    assert_eq!(carol.read("more art"), library.to_string_lossy());
    assert_eq!(carol.repo.git(&["config", "--local", "--get", "core.symlinks"]).unwrap().trim(), "true");
}

/// A plain `git clone` of the bare repository at `remote` (links made as
/// links, as on macOS and Linux): whether it checks out cleanly.
fn plain_clone_checks_out(dir: &Path, remote: &str) -> Result<(), String> {
    let to = dir.join("plain");
    std::fs::remove_dir_all(&to).ok();
    let mut command = git::command(None);
    command.args(["-c", "core.symlinks=true", "clone", "-q", remote]).arg(&to);
    git::output(command, "clone").map_err(|err| format!("{err:#}"))?;
    let repo = Repo::new(&to);
    let status = repo.git(&["-c", "core.symlinks=true", "status", "--porcelain"]).map_err(|err| format!("{err:#}"))?;
    if status.is_empty() { Ok(()) } else { Err(format!("not clean after checkout: {status}")) }
}

/// A placeholder Carol rewrites (a page, a large file, one with a NUL
/// byte, one other line) is committed and pushed as the file it now is,
/// not as a link holding its bytes; an unchanged one beside them stays a
/// link and changes nothing; a plain clone of GitHub's copy checks out.
#[test]
fn a_placeholder_rewritten_is_pushed_as_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    for name in ["big.md", "nul.md", "other.md"] {
        symlink("world.md", fredrik.root.join("lore").join(name)).unwrap();
    }
    assert_eq!(fredrik.sync(), Outcome::Synced { pulled: vec![], pushed: true });
    let Outcome::Synced { pushed: false, .. } = carol.sync() else { panic!("should sync") };
    let card_art = on_github(&remote, "card art");
    carol.write("lore/readme.md", "# Readme\n\nA real page now.\n");
    carol.write("lore/big.md", "a".repeat(3400));
    carol.write("lore/nul.md", b"a\0b");
    carol.write("lore/other.md", "world.md\n");
    let Outcome::Synced { pushed: true, .. } = carol.sync() else { panic!("should push") };
    for path in ["lore/readme.md", "lore/big.md", "lore/nul.md", "lore/other.md"] {
        assert!(on_github(&remote, path).starts_with("100644 "), "{path}: {}", on_github(&remote, path));
    }
    let mut command = git::command(None);
    command.arg("--git-dir").arg(&remote).args(["show", "main:lore/readme.md"]);
    assert_eq!(git::output(command, "show").unwrap(), "# Readme\n\nA real page now.\n");
    assert_eq!(on_github(&remote, "card art"), card_art, "the unchanged placeholder stays the link");
    assert_eq!(carol.repo.git(&["status", "--porcelain"]).unwrap(), "");
    assert_eq!(carol.sync(), Outcome::Synced { pulled: vec![], pushed: false });
    plain_clone_checks_out(dir.path(), &remote).unwrap();
}

/// In a clone with real links (made before the app made placeholders),
/// the app's own save of a file reached through a link replaces the link
/// with a file (written to a new file renamed over it): that is pushed as
/// a file, and the other links stay links.
#[test]
fn a_real_link_the_app_saves_over_is_pushed_as_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, _carol, remote, _library) = a_set_with_links(dir.path());
    assert!(is_link(&fredrik.root.join("lore/readme.md")));
    card::project::atomic_write(&fredrik.root.join("lore/readme.md"), "# Readme, saved over\n").unwrap();
    assert!(!is_link(&fredrik.root.join("lore/readme.md")));
    let Outcome::Synced { pushed: true, .. } = fredrik.sync() else { panic!("should push") };
    assert!(on_github(&remote, "lore/readme.md").starts_with("100644 "), "{}", on_github(&remote, "lore/readme.md"));
    assert!(on_github(&remote, "card art").starts_with("120000 "));
    assert!(is_link(&fredrik.root.join("card art")));
    plain_clone_checks_out(dir.path(), &remote).unwrap();
}

/// A link both sides changed (Fredrik retargets it; Carol puts a link of
/// her own elsewhere in place of her text file): the merge keeps a link,
/// GitHub's (Fredrik's), never a file holding a target; the status says
/// so; a plain clone of the pushed merge checks out.
#[test]
fn a_link_both_sides_changed_merges_as_theirs_link() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    let (his, hers) = (dir.path().join("his library"), dir.path().join("her library"));
    std::fs::create_dir_all(&his).unwrap();
    std::fs::create_dir_all(&hers).unwrap();
    std::fs::remove_file(fredrik.root.join("card art")).unwrap();
    symlink(&his, fredrik.root.join("card art")).unwrap();
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    std::fs::remove_file(carol.root.join("card art")).unwrap();
    symlink(&hers, carol.root.join("card art")).unwrap();
    crate::app_dir::take_left_out(&carol.root);
    let outcome = carol.sync();
    assert!(matches!(outcome, Outcome::Synced { pushed: true, .. }), "{outcome:?}");
    let entry = on_github(&remote, "card art");
    assert!(entry.starts_with("120000 "), "{entry}");
    let mut command = git::command(None);
    command.arg("--git-dir").arg(&remote).args(["show", "main:card art"]);
    assert_eq!(git::output(command, "show").unwrap(), his.to_string_lossy());
    let told = crate::app_dir::describe(&crate::app_dir::take_left_out(&carol.root)).unwrap();
    assert!(
        told.contains("A link at card art changed both here and on GitHub") && told.contains("from GitHub was kept")
    );
    plain_clone_checks_out(dir.path(), &remote).unwrap();
}

/// A link on one side, a file on the other (Fredrik retargets a link;
/// Carol rewrote her text file as a page): the file is kept at its path,
/// a file, and nothing lands on GitHub under another name
/// (`lore/readme.md~<commit>`, where git puts one side).
#[test]
fn a_link_against_a_file_keeps_the_file_at_its_path() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    fredrik.write("lore/other.md", "# Other\n");
    std::fs::remove_file(fredrik.root.join("lore/readme.md")).unwrap();
    symlink("other.md", fredrik.root.join("lore/readme.md")).unwrap();
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    carol.write("lore/readme.md", "# Readme\n\nCarol's page.\n");
    crate::app_dir::take_left_out(&carol.root);
    let outcome = carol.sync();
    assert!(matches!(outcome, Outcome::Synced { pushed: true, .. }), "{outcome:?}");
    assert!(on_github(&remote, "lore/readme.md").starts_with("100644 "), "{}", on_github(&remote, "lore/readme.md"));
    let mut command = git::command(None);
    command.arg("--git-dir").arg(&remote).args(["ls-tree", "-r", "--name-only", "main", "--", "lore"]);
    let listed = git::output(command, "ls-tree").unwrap();
    assert!(!listed.contains('~'), "{listed}");
    assert_eq!(carol.read("lore/readme.md"), "# Readme\n\nCarol's page.\n");
    let told = crate::app_dir::describe(&crate::app_dir::take_left_out(&carol.root)).unwrap();
    assert!(told.contains("A link at lore/readme.md changed") && told.contains("the file was kept"), "{told}");
    plain_clone_checks_out(dir.path(), &remote).unwrap();
}

/// An executable file both sides changed keeps its mode through the
/// merge (it was written as 100644).
#[test]
fn a_merged_files_mode_is_kept() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    let script = |person: &Person, text: &str| {
        person.write("tools/build.sh", text);
        std::fs::set_permissions(person.root.join("tools/build.sh"), std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    script(&fredrik, "#!/bin/sh\necho one\n");
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    assert!(matches!(carol.sync(), Outcome::Synced { .. }));
    script(&fredrik, "#!/bin/sh\necho his\n");
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    script(&carol, "#!/bin/sh\necho hers\n");
    let outcome = carol.sync();
    let pushed = matches!(outcome, Outcome::Synced { pushed: true, .. } | Outcome::Conflicts { pushed: true, .. });
    assert!(pushed, "Carol's merge went up: {outcome:?}");
    let merge = carol.repo.rev("HEAD").unwrap();
    assert_eq!(carol.repo.git(&["rev-list", "--parents", "-n1", &merge]).unwrap().split(' ').count(), 3, "a merge");
    let mut command = git::command(None);
    command.arg("--git-dir").arg(&remote).args(["rev-parse", "main"]);
    assert_eq!(git::output(command, "rev-parse").unwrap().trim(), merge);
    assert!(on_github(&remote, "tools/build.sh").starts_with("100755 "), "{}", on_github(&remote, "tools/build.sh"));
}

/// A mode only Carol changed (her card made executable, a field edited
/// beside Fredrik's: a merge field by field) is kept: theirs only where
/// they changed it.
#[test]
fn a_mode_only_mine_changed_is_kept_through_a_field_merge() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    assert!(on_github(&remote, "card/serra_angel.toml").starts_with("100644 "));
    fredrik.write("card/serra_angel.toml", ANGEL.replace("power = \"4\"", "power = \"5\""));
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    carol.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Hers."));
    let file = carol.root.join("card/serra_angel.toml");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
    let outcome = carol.sync();
    assert!(matches!(outcome, Outcome::Synced { pushed: true, .. }), "{outcome:?}");
    let merged = carol.read("card/serra_angel.toml");
    assert!(merged.contains("Hers.") && merged.contains("power = \"5\""), "{merged}");
    let mode = on_github(&remote, "card/serra_angel.toml");
    assert!(mode.starts_with("100755 "), "{mode}");
}

/// The files a conflict holds back are written down before HEAD moves to
/// the merge: a sync that can't write them (its record in the way) stops
/// before anything moves, and the next one holds Carol's file back, never
/// committing hers over Fredrik's.
#[test]
fn what_waits_is_written_down_before_head_moves() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    fredrik.write("card/serra_angel.toml", ANGEL.replace("Wings.", "His."));
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    carol.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Hers."));
    let head = carol.repo.rev("HEAD").unwrap();
    let record = carol.root.join(".mtg/sync/merge.json");
    std::fs::create_dir_all(record.join("in the way")).unwrap();
    let outcome = carol.sync();
    assert!(matches!(outcome, Outcome::Failed(_)), "{outcome:?}");
    std::fs::remove_dir_all(&record).unwrap();
    let hers = carol.repo.rev("HEAD").unwrap();
    assert_ne!(hers, head, "her edit committed");
    let theirs = carol.repo.rev("refs/remotes/origin/main").unwrap();
    assert!(!carol.repo.is_ancestor(&theirs, &hers), "HEAD didn't move to the merge");
    let outcome = carol.sync();
    assert!(matches!(outcome, Outcome::Conflicts { count: 1, .. }), "{outcome:?}");
    assert!(carol.read("card/serra_angel.toml").contains("Hers."), "hers waits here");
    let mut command = git::command(None);
    command.arg("--git-dir").arg(&remote).args(["show", "main:card/serra_angel.toml"]);
    assert!(git::output(command, "show").unwrap().contains("His."), "never hers over his");
}

/// A `.mtg/sync/held` with no merge waiting (planted, as a ZIP of a set
/// folder brings it) holds nothing back once a sync looks: Carol's edit to
/// the card it names goes up.
#[test]
fn a_held_list_with_no_merge_waiting_holds_nothing_back() {
    let dir = tempfile::tempdir().unwrap();
    let (_fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    std::fs::create_dir_all(carol.root.join(".mtg/sync")).unwrap();
    std::fs::write(carol.root.join(card::history::HELD), "card/serra_angel.toml\n").unwrap();
    carol.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Hers."));
    let outcome = carol.sync();
    assert!(matches!(outcome, Outcome::Synced { pushed: true, .. }), "{outcome:?}");
    let mut command = git::command(None);
    command.arg("--git-dir").arg(&remote).args(["show", "main:card/serra_angel.toml"]);
    assert!(git::output(command, "show").unwrap().contains("Hers."));
    assert!(!carol.root.join(card::history::HELD).exists());
}

/// A file against a folder at its path, either way round: the file's
/// side, changed there, is kept beside the folder at a free name and
/// told, never dropped (`notes~<commit>` in git's merge).
#[test]
fn a_changed_file_where_the_other_side_has_a_folder_is_kept_beside_it() {
    type Change = fn(&Person);
    let cases: [(&str, Change, Change, Change, &str, &str); 3] = [
        (
            "file edited here, folder there",
            |p| p.write("notes", "n"),
            |p| p.write("notes", "mine"),
            |p| {
                std::fs::remove_file(p.root.join("notes")).unwrap();
                p.write("notes/a.md", "theirs");
            },
            "notes-2",
            "mine",
        ),
        (
            "folder base, file here, folder edited there",
            |p| p.write("notes/a.md", "a"),
            |p| {
                std::fs::remove_dir_all(p.root.join("notes")).unwrap();
                p.write("notes", "mine");
            },
            |p| p.write("notes/a.md", "a, theirs"),
            "notes-2",
            "mine",
        ),
        (
            "folder here, file edited there",
            |p| p.write("notes", "n"),
            |p| {
                std::fs::remove_file(p.root.join("notes")).unwrap();
                p.write("notes/a.md", "mine");
            },
            |p| p.write("notes", "theirs"),
            "notes-2",
            "theirs",
        ),
    ];
    for (case, base, mine, theirs, kept, text) in cases {
        let dir = tempfile::tempdir().unwrap();
        let (fredrik, carol, remote, _library) = a_set_with_links(dir.path());
        base(&fredrik);
        assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }), "{case}");
        assert!(matches!(carol.sync(), Outcome::Synced { .. }), "{case}");
        theirs(&fredrik);
        assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }), "{case}");
        mine(&carol);
        crate::app_dir::take_left_out(&carol.root);
        let outcome = carol.sync();
        assert!(
            matches!(outcome, Outcome::Synced { pushed: true, .. } | Outcome::Conflicts { .. }),
            "{case}: {outcome:?}"
        );
        assert_eq!(std::fs::read_to_string(carol.root.join(kept)).ok().as_deref(), Some(text), "{case}");
        assert!(on_github(&remote, kept).starts_with("100644 "), "{case}");
        let listed = carol.repo.git(&["ls-files"]).unwrap();
        assert!(!listed.contains('~'), "{case}: {listed}");
        let told = crate::app_dir::describe(&crate::app_dir::take_left_out(&carol.root)).unwrap_or_default();
        assert!(told.contains(&format!("as “{kept}”")), "{case}: {told}");
    }
}

/// A repository (submodule) only in the base, a file on each side since:
/// the sync goes on (asking about the two files), never failing at every
/// try on reading the submodule's commit as a file.
#[test]
fn a_submodule_only_in_the_base_never_stops_the_sync() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, carol, _remote, _library) = a_set_with_links(dir.path());
    let head = fredrik.repo.rev("HEAD").unwrap();
    fredrik.repo.git(&["update-index", "--add", "--cacheinfo", &format!("160000,{head},ext")]).unwrap();
    fredrik.repo.git(&["commit", "-q", "-m", "A submodule"]).unwrap();
    fredrik.repo.git(&["push", "-q", "origin", "HEAD:refs/heads/main"]).unwrap();
    assert!(matches!(carol.sync(), Outcome::Synced { .. }));
    for (person, text) in [(&fredrik, "his"), (&carol, "hers")] {
        person.repo.git(&["rm", "-q", "--cached", "ext"]).unwrap();
        let at = person.root.join("ext");
        if at.is_dir() {
            std::fs::remove_dir_all(&at).unwrap();
        }
        person.write("ext", text);
        person.repo.git(&["add", "ext"]).unwrap();
        person.repo.git(&["commit", "-q", "-m", "A file"]).unwrap();
    }
    fredrik.repo.git(&["push", "-q", "origin", "HEAD:refs/heads/main"]).unwrap();
    let outcome = carol.sync();
    assert!(matches!(outcome, Outcome::Conflicts { count: 1, .. }), "{outcome:?}");
    assert_eq!(carol.read("ext"), "hers", "hers waits here");
}

/// A merge state that can't be read (cut short, or another version's)
/// holds what it held: Carol's file stays out of her commits, nothing
/// comes in over it, the sync says why, and GitHub keeps Fredrik's.
#[test]
fn an_unreadable_merge_state_holds_what_it_held() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    fredrik.write("card/serra_angel.toml", ANGEL.replace("Wings.", "His."));
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    carol.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Hers."));
    assert!(matches!(carol.sync(), Outcome::Conflicts { count: 1, .. }));
    std::fs::write(MergeState::path(&carol.root), "{\"ours\": ").unwrap();
    carol.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Hers, again."));
    let outcome = carol.sync();
    let Outcome::Failed(said) = &outcome else { panic!("{outcome:?}") };
    assert!(said.starts_with("The changes waiting to be settled in this set"), "{said}");
    // What it holds, why it can't be read, what dropping it does, and where
    // the file is for one who doesn't use Terminal.
    assert!(said.contains("stay as they are here (card/serra_angel.toml)"), "{said}");
    assert!(said.contains("The file holding them is damaged"), "{said}");
    assert!(said.contains("your version of each of these files will then replace GitHub's"), "{said}");
    assert!(said.contains(&MergeState::path(&carol.root).display().to_string()) && said.contains("⇧⌘."), "{said}");
    assert!(card::history::held(&carol.root).contains(&"card/serra_angel.toml".to_string()));
    // Written by a newer version: a choice this one doesn't know.
    let mut state: serde_json::Value = serde_json::from_str(&{
        let mut fine = MergeState::default();
        fine.files.push(crate::conflict::FileConflict {
            path: "card/serra_angel.toml".into(),
            base: None,
            mine: None,
            theirs: None,
            kind: Kind::Text,
            who: String::new(),
            fields: Default::default(),
            resolution: None,
            draft: None,
        });
        serde_json::to_string(&fine).unwrap()
    })
    .unwrap();
    state["files"][0]["resolution"] = serde_json::json!("KeepNewest");
    std::fs::write(MergeState::path(&carol.root), state.to_string()).unwrap();
    let Outcome::Failed(said) = carol.sync() else { panic!("should stop") };
    assert!(said.contains("A newer version of the app wrote them: sync with that version"), "{said}");
    let mut command = git::command(None);
    command.arg("--git-dir").arg(&remote).args(["show", "main:card/serra_angel.toml"]);
    assert!(git::output(command, "show").unwrap().contains("His."), "never hers over his");
    assert!(carol.read("card/serra_angel.toml").contains("Hers, again."));
}

/// A card Carol marked with her own Git to be left alone, then edited: the
/// mark is cleared, the edit goes up, and she is told why.
#[test]
fn a_mark_the_person_set_is_cleared_and_told() {
    let dir = tempfile::tempdir().unwrap();
    let (_fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    crate::app_dir::take_left_out(&carol.root);
    carol.repo.git(&["update-index", "--assume-unchanged", "--", "card/serra_angel.toml"]).unwrap();
    carol.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Hers."));
    assert!(matches!(carol.sync(), Outcome::Synced { pushed: true, .. }));
    let mut command = git::command(None);
    command.arg("--git-dir").arg(&remote).args(["show", "main:card/serra_angel.toml"]);
    assert!(git::output(command, "show").unwrap().contains("Hers."));
    let told = crate::app_dir::describe(&crate::app_dir::take_left_out(&carol.root)).unwrap_or_default();
    assert!(told.starts_with("“card/serra_angel.toml” was marked in Git to be left alone"), "{told}");
    assert!(matches!(carol.sync(), Outcome::Synced { pushed: false, .. }));
    assert_eq!(crate::app_dir::take_left_out(&carol.root), Vec::new(), "once");
}

/// A note about links can't fail a sync once its files are in place: with
/// the person's own Git holding `.git/config.lock` (so the clone's
/// `core.symlinks` can't be written) as a conflict and a new link come in,
/// the conflict is saved and held, and the next sync doesn't commit mine
/// over theirs.
#[test]
fn a_note_that_cant_be_written_never_loses_a_conflict() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna) = two_people(dir.path());
    let remote = fredrik.repo.config("remote.origin.url").unwrap();
    let local = |person: &Person| person.repo.git(&["config", "--local", "--get", "core.symlinks"]).ok();
    assert_eq!(local(&fredrik), None, "nothing set it yet");
    std::fs::create_dir_all(anna.root.join("lore")).unwrap();
    anna.write("lore/world.md", "# World\n");
    symlink("world.md", anna.root.join("lore/readme.md")).unwrap();
    anna.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Anna's."));
    assert!(matches!(anna.sync(), Outcome::Synced { pushed: true, .. }));
    fredrik.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Fredrik's."));
    let lock = fredrik.root.join(".git/config.lock");
    std::fs::write(&lock, "").unwrap();
    let outcome = fredrik.sync();
    std::fs::remove_file(&lock).unwrap();
    assert!(matches!(outcome, Outcome::Conflicts { count: 1, .. }), "{outcome:?}");
    assert!(card::history::held(&fredrik.root).contains(&"card/serra_angel.toml".to_string()));
    assert!(fredrik.read("card/serra_angel.toml").contains("Fredrik's."), "mine waits here");
    let _ = fredrik.sync();
    let mut command = git::command(None);
    command.arg("--git-dir").arg(&remote).args(["show", "main:card/serra_angel.toml"]);
    assert!(git::output(command, "show").unwrap().contains("Anna's."), "mine went over theirs unasked");
}

/// `git merge --abort` (the app's Abort for a merge started by hand) puts
/// a link back as a placeholder: told, as a sync's are.
#[test]
fn a_merge_abort_tells_the_links_it_puts_back() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, carol, _remote, _library) = a_set_with_links(dir.path());
    std::fs::remove_file(fredrik.root.join("lore/readme.md")).unwrap();
    fredrik.write("card/serra_angel.toml", ANGEL.replace("Wings.", "His."));
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    carol.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Hers."));
    carol.history.lock().unwrap().commit("Hers").unwrap().unwrap();
    crate::app_dir::take_left_out(&carol.root);
    carol.repo.git(&["fetch", "-q", "origin"]).unwrap();
    // By hand, in her own terminal: it stops on the conflict, with the
    // link deleted as Fredrik deleted it.
    assert!(!carol.repo.run(&["merge", "origin/main"]).unwrap().status.success());
    assert!(carol.root.join("lore/readme.md").symlink_metadata().is_err());
    crate::unfinished::abort(&carol.repo, &carol.history).unwrap();
    assert_eq!(carol.read("lore/readme.md"), "world.md");
    let told = crate::app_dir::describe(&crate::app_dir::take_left_out(&carol.root)).unwrap();
    assert!(told.starts_with("A link in this set's repository was not created: lore/readme.md → world.md"), "{told}");
}

/// A link whose blob is huge (a link git can't even make, committed with
/// plain git) is neither read whole nor shown whole: the note says how
/// large it is.
#[test]
fn a_huge_link_is_not_read_or_shown_whole() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, carol, _remote, _library) = a_set_with_links(dir.path());
    let blob = fredrik.repo.write_blob(&vec![b'x'; 2_000_000]).unwrap();
    let cacheinfo = format!("120000,{blob},lore/huge");
    fredrik.repo.git(&["update-index", "--add", "--cacheinfo", &cacheinfo]).unwrap();
    fredrik.repo.git(&["commit", "-q", "-m", "A huge link"]).unwrap();
    fredrik.repo.git(&["push", "-q", "origin", "HEAD:refs/heads/main"]).unwrap();
    crate::app_dir::take_left_out(&carol.root);
    let Outcome::Synced { .. } = carol.sync() else { panic!("should sync") };
    let told = crate::app_dir::describe(&crate::app_dir::take_left_out(&carol.root)).unwrap();
    assert!(told.contains("lore/huge → (2000000 bytes, not shown)"), "{told}");
    assert!(told.len() < 2000, "{} bytes", told.len());
}

/// A page Carol wrote in a placeholder (committed as the file it is) while
/// Fredrik deleted the link: asked about, as any file one side deleted and
/// the other changed, never dropped from her folder unasked.
#[test]
fn a_page_in_a_placeholder_against_the_link_deleted_is_asked_about() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    std::fs::remove_file(fredrik.root.join("lore/readme.md")).unwrap();
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    carol.write("lore/readme.md", "# Readme\n\nCarol's page.\n");
    crate::app_dir::take_left_out(&carol.root);
    let outcome = carol.sync();
    assert!(matches!(outcome, Outcome::Conflicts { count: 1, .. }), "{outcome:?}");
    assert_eq!(carol.read("lore/readme.md"), "# Readme\n\nCarol's page.\n", "hers stays here");
    let state = MergeState::load(&carol.root).unwrap();
    assert_eq!((state.files[0].path.as_str(), &state.files[0].kind), ("lore/readme.md", &Kind::DeletedByThem));
    assert_eq!(on_github(&remote, "lore/readme.md"), "", "theirs goes ahead: deleted");
    let told = crate::app_dir::describe(&crate::app_dir::take_left_out(&carol.root));
    assert!(!told.is_some_and(|told| told.contains("A link at")), "not told as a link");
}

/// Both wrote a page in the placeholder (Fredrik's link replaced by a
/// page of his, Carol's text file rewritten): asked about, as any file
/// both changed; hers waits here, his on GitHub.
#[test]
fn pages_both_wrote_in_a_placeholder_are_asked_about() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    std::fs::remove_file(fredrik.root.join("lore/readme.md")).unwrap();
    fredrik.write("lore/readme.md", "# Readme\n\nFredrik's page.\n");
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    assert!(on_github(&remote, "lore/readme.md").starts_with("100644 "));
    carol.write("lore/readme.md", "# Readme\n\nCarol's page.\n");
    crate::app_dir::take_left_out(&carol.root);
    let outcome = carol.sync();
    assert!(matches!(outcome, Outcome::Conflicts { count: 1, .. }), "{outcome:?}");
    assert_eq!(carol.read("lore/readme.md"), "# Readme\n\nCarol's page.\n", "hers stays here");
    let state = MergeState::load(&carol.root).unwrap();
    assert_eq!((state.files[0].path.as_str(), &state.files[0].kind), ("lore/readme.md", &Kind::Text));
    let mut command = git::command(None);
    command.arg("--git-dir").arg(&remote).args(["show", "main:lore/readme.md"]);
    assert_eq!(git::output(command, "show").unwrap(), "# Readme\n\nFredrik's page.\n");
    let told = crate::app_dir::describe(&crate::app_dir::take_left_out(&carol.root));
    assert!(!told.is_some_and(|told| told.contains("A link at")), "not told as a link");
}

#[path = "link_folders_tests.rs"]
mod folders;

#[path = "planted_state_tests.rs"]
mod planted_state;
