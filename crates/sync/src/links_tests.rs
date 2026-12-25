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
             where it points, as the app never makes a link from GitHub",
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
