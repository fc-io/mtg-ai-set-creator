//! A set cloned from GitHub without the app ([`super::github_copy`]) and
//! turning its syncing on ([`super::turn_on_with`]), with a local bare
//! repository standing in for GitHub.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use card::history::{self, History};

use super::*;
use crate::engine::{self, Outcome};

fn git(dir: &Path, args: &[&str]) -> String {
    let mut command = git::command(None);
    command.current_dir(dir).args(["-c", "user.name=Seed", "-c", "user.email=seed@example.com"]).args(args);
    git::output(command, "git").unwrap()
}

/// A folder with `set.toml` and a git repository whose `origin` is `url`.
fn repo_with_remote(root: &Path, url: &str) {
    std::fs::create_dir_all(root).unwrap();
    std::fs::write(root.join("set.toml"), "name = \"Test Set\"\n").unwrap();
    git(root, &["init", "-q", "--initial-branch=main"]);
    git(root, &["remote", "add", "origin", url]);
}

fn slug(root: &Path) -> Option<String> {
    github_copy(root).map(|(owner, name)| format!("{owner}/{name}"))
}

#[test]
fn a_github_clone_is_a_copy_with_https_or_ssh_remotes() {
    let dir = tempfile::tempdir().unwrap();
    let https = dir.path().join("https");
    repo_with_remote(&https, "https://github.com/fc-io/draft-night");
    assert_eq!(slug(&https).as_deref(), Some("fc-io/draft-night"));
    let ssh = dir.path().join("ssh");
    repo_with_remote(&ssh, "git@github.com:fc-io/draft-night.git");
    assert_eq!(slug(&ssh).as_deref(), Some("fc-io/draft-night"));
}

#[test]
fn other_remotes_marked_sets_and_bare_folders_are_not() {
    let dir = tempfile::tempdir().unwrap();
    let gitlab = dir.path().join("gitlab");
    repo_with_remote(&gitlab, "https://gitlab.com/fc-io/draft-night.git");
    assert_eq!(slug(&gitlab), None, "not on GitHub");

    let marked = dir.path().join("marked");
    repo_with_remote(&marked, "https://github.com/fc-io/draft-night.git");
    git(&marked, &["config", "mtg.sync", "true"]);
    assert_eq!(slug(&marked), None, "syncs already");

    let no_set = dir.path().join("no-set");
    repo_with_remote(&no_set, "https://github.com/fc-io/draft-night.git");
    std::fs::remove_file(no_set.join("set.toml")).unwrap();
    assert_eq!(slug(&no_set), None, "no set at the top");

    let plain = dir.path().join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    std::fs::write(plain.join("set.toml"), "name = \"Plain\"\n").unwrap();
    History::open(&plain).unwrap();
    assert_eq!(slug(&plain), None, "the app's own history only");
}

#[test]
fn a_set_inside_a_bigger_repository_is_not() {
    let dir = tempfile::tempdir().unwrap();
    let outer = dir.path().join("outer");
    repo_with_remote(&outer, "https://github.com/fc-io/everything.git");
    let set = outer.join("sets/draft-night");
    std::fs::create_dir_all(&set).unwrap();
    std::fs::write(set.join("set.toml"), "name = \"Draft Night\"\n").unwrap();
    assert_eq!(slug(&set), None);
}

/// A bare repository holding a set, standing in for GitHub, and a plain
/// `git clone` of it (no `mtg.sync`), as GitHub Desktop makes.
fn remote_and_clone(dir: &Path) -> (PathBuf, PathBuf) {
    let remote = dir.join("remote.git");
    git(dir, &["init", "-q", "--bare", "--initial-branch=main", remote.to_str().unwrap()]);
    let seed = dir.join("seed");
    repo_with_remote(&seed, remote.to_str().unwrap());
    std::fs::create_dir_all(seed.join("card")).unwrap();
    std::fs::write(seed.join("card/angel.toml"), "name = \"Serra Angel\"\n").unwrap();
    git(&seed, &["add", "-A"]);
    git(&seed, &["commit", "-q", "-m", "First"]);
    git(&seed, &["push", "-q", "origin", "main"]);
    let copy = dir.join("copy");
    git(dir, &["clone", "-q", remote.to_str().unwrap(), copy.to_str().unwrap()]);
    (remote, copy)
}

#[test]
fn turning_on_marks_the_clone_and_the_first_sync_pushes_and_pulls() {
    let dir = tempfile::tempdir().unwrap();
    let (remote, copy) = remote_and_clone(dir.path());
    let url = remote.to_string_lossy().into_owned();
    // Worked on before, in the app's own history; then an edit not committed.
    let history = History::open(&copy).unwrap();
    history.commit("Snapshot on opening").unwrap();
    assert!(!history.is_shared());
    std::fs::write(copy.join("card/angel.toml"), "name = \"Serra Angel\"\npower = \"4\"\n").unwrap();
    let history = Mutex::new(history);

    let identity = Identity { name: "Anna".into(), email: "a@example.com".into() };
    turn_on_with(&copy, &history, &url, &identity).unwrap();
    let repo = Repo::new(&copy);
    assert!(history::is_shared(&copy) && history.lock().unwrap().is_shared());
    assert_eq!(repo.config("user.name").as_deref(), Some("Anna"));
    assert_eq!(repo.config("user.email").as_deref(), Some("a@example.com"));
    assert_eq!(repo.config("remote.origin.url").as_deref(), Some(url.as_str()));
    assert!(copy.join(".gitignore").is_file());
    assert!(copy.join(".mtg/history.git/HEAD").is_file(), "the private history stays");

    assert_eq!(engine::sync(&repo, &history, None), Outcome::Synced { pulled: vec![], pushed: true });
    let theirs = git(dir.path(), &[&format!("--git-dir={url}"), "show", "main:card/angel.toml"]);
    assert!(theirs.contains("power = \"4\""), "{theirs}");
    let author = git(&copy, &["log", "-1", "--format=%an"]);
    assert_eq!(author.trim(), "Anna");

    let seed = dir.path().join("seed");
    git(&seed, &["pull", "-q", "origin", "main"]);
    std::fs::write(seed.join("card/dragon.toml"), "name = \"Shivan Dragon\"\n").unwrap();
    git(&seed, &["add", "-A"]);
    git(&seed, &["commit", "-q", "-m", "Dragon"]);
    git(&seed, &["push", "-q", "origin", "main"]);
    let Outcome::Synced { pulled, .. } = engine::sync(&repo, &history, None) else { panic!("should sync") };
    assert_eq!(pulled, ["card/dragon.toml"]);
}

#[test]
fn turning_on_needs_the_main_branch() {
    let dir = tempfile::tempdir().unwrap();
    let (remote, copy) = remote_and_clone(dir.path());
    let url = remote.to_string_lossy().into_owned();
    let history = Mutex::new(History::open(&copy).unwrap());
    let identity = Identity { name: "Anna".into(), email: "a@example.com".into() };

    git(&copy, &["switch", "-q", "-c", "draft"]);
    let err = turn_on_with(&copy, &history, &url, &identity).unwrap_err().to_string();
    assert!(err.contains("branch `draft`"), "{err}");
    git(&copy, &["switch", "-q", "--detach", "main"]);
    let err = turn_on_with(&copy, &history, &url, &identity).unwrap_err().to_string();
    assert!(err.contains("detached"), "{err}");
    assert!(!history::is_shared(&copy), "left unmarked");
}

/// File ▸ Duplicate Set… of a shared set, shared again: a new repository
/// with its own history, and the original's remote as it was.
#[test]
fn a_shared_duplicate_gets_its_own_repository() {
    let dir = tempfile::tempdir().unwrap();
    let bare = |name: &str| {
        let path = dir.path().join(name);
        git(dir.path(), &["init", "-q", "--bare", "--initial-branch=main", path.to_str().unwrap()]);
        path.to_string_lossy().into_owned()
    };
    let (first, second) = (bare("first.git"), bare("second.git"));
    let identity = Identity { name: "Fredrik".into(), email: "f@example.com".into() };

    let original = dir.path().join("Draft Night");
    std::fs::create_dir_all(original.join("card")).unwrap();
    std::fs::write(original.join("set.toml"), "# Our set\nname = \"Draft Night\"\ncode = \"DRN\"\n").unwrap();
    std::fs::write(original.join("card/angel.toml"), "name = \"Serra Angel\"\n").unwrap();
    let history = Mutex::new(History::open(&original).unwrap());
    history.lock().unwrap().commit("The original's own edit").unwrap();
    share(&original, &history, &first, &identity).unwrap();
    assert!(matches!(engine::sync(&Repo::new(&original), &history, None), Outcome::Synced { pushed: true, .. }));
    let before = git(dir.path(), &[&format!("--git-dir={first}"), "rev-parse", "main"]);

    let copy = dir.path().join("Draft Night copy");
    card::duplicate::copy_content(&original, &copy).unwrap();
    card::duplicate::rename(&copy, "Draft Night copy", Some("DNC")).unwrap();
    let copied = share_duplicate(&copy, &second, &identity).unwrap();
    let repo = Repo::new(&copy);
    assert_eq!(engine::sync(&repo, &copied, None), Outcome::Synced { pulled: vec![], pushed: true });

    assert_eq!(repo.config("remote.origin.url").as_deref(), Some(second.as_str()));
    assert_eq!(repo.config("mtg.sync").as_deref(), Some("true"));
    assert!(!copy.join(".mtg/history.git").exists(), "the history lives in .git");
    let log = git(&copy, &["log", "--format=%s"]);
    assert!(!log.contains("The original's own edit"), "no link to the original's history: {log}");
    let set = git(dir.path(), &[&format!("--git-dir={second}"), "show", "main:set.toml"]);
    assert_eq!(set, "# Our set\nname = \"Draft Night copy\"\ncode = \"DNC\"\n");
    let readme = std::fs::read_to_string(copy.join("README.md")).unwrap();
    assert!(readme.contains("Draft Night copy") && !readme.contains(first.as_str()), "{readme}");

    assert_eq!(Repo::new(&original).config("remote.origin.url").as_deref(), Some(first.as_str()));
    assert_eq!(git(dir.path(), &[&format!("--git-dir={first}"), "rev-parse", "main"]), before);
    assert!(std::fs::read_to_string(original.join("set.toml")).unwrap().contains("\"Draft Night\""));
}

/// "Open from GitHub…" again into the folder that has the set: its copy
/// is synced (GitHub's newer commits come in) instead of the open failing
/// because the folder isn't empty.
#[test]
fn opening_a_repository_again_brings_the_copy_there_up_to_date() {
    let dir = tempfile::tempdir().unwrap();
    let (remote, copy) = remote_and_clone(dir.path());
    let url = remote.to_string_lossy().into_owned();
    let identity = Identity { name: "Anna".into(), email: "a@example.com".into() };
    let history = Mutex::new(History::open(&copy).unwrap());
    turn_on_with(&copy, &history, &url, &identity).unwrap();
    assert!(matches!(engine::sync(&Repo::new(&copy), &history, None), Outcome::Synced { .. }));
    drop(history);

    // Someone pushes after the copy last synced.
    let seed = dir.path().join("seed");
    git(&seed, &["pull", "-q", "origin", "main"]);
    std::fs::write(seed.join("card/dragon.toml"), "name = \"Shivan Dragon\"\n").unwrap();
    git(&seed, &["add", "-A"]);
    git(&seed, &["commit", "-q", "-m", "Dragon"]);
    git(&seed, &["push", "-q", "origin", "main"]);
    let theirs = git(&seed, &["rev-parse", "HEAD"]);

    let existing = update_existing(&url, &copy, None, &identity).unwrap();
    let Some(Existing::Synced(Outcome::Synced { pulled, .. })) = existing else { panic!("{existing:?}") };
    assert_eq!(pulled, ["card/dragon.toml"]);
    assert!(copy.join("card/dragon.toml").is_file());
    assert_eq!(Repo::new(&copy).rev("HEAD"), Some(theirs.trim().to_string()));
    assert!(clone(&url, &copy, None, &identity).is_err(), "a fresh download still wants an empty folder");
}

#[test]
fn other_folders_are_left_to_the_download() {
    let dir = tempfile::tempdir().unwrap();
    let (remote, copy) = remote_and_clone(dir.path());
    let url = remote.to_string_lossy().into_owned();
    let identity = Identity { name: "Anna".into(), email: "a@example.com".into() };
    assert_eq!(update_existing(&url, &dir.path().join("missing"), None, &identity).unwrap(), None);
    let other = dir.path().join("other");
    repo_with_remote(&other, "https://github.com/fc-io/other-set.git");
    assert_eq!(update_existing(&url, &other, None, &identity).unwrap(), None, "another repository");
    std::fs::remove_file(copy.join("set.toml")).unwrap();
    assert_eq!(update_existing(&url, &copy, None, &identity).unwrap(), None, "not a set");
}

#[test]
fn a_plain_clone_of_the_repository_opens_as_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let plain = dir.path().join("swe");
    repo_with_remote(&plain, "git@github.com:FC-IO/swe.git");
    let identity = Identity { name: "Anna".into(), email: "a@example.com".into() };
    let url = github_url("fc-io", "swe");
    assert_eq!(update_existing(&url, &plain, None, &identity).unwrap(), Some(Existing::Copy));
    assert!(!history::is_shared(&plain), "turning syncing on stays the person's choice");
}

#[test]
fn the_same_repository_however_its_url_is_spelled() {
    assert!(same_repository("git@github.com:fc-io/swe.git", "https://github.com/fc-io/swe.git"));
    assert!(same_repository("https://github.com/FC-IO/Swe", "https://github.com/fc-io/swe.git"));
    assert!(!same_repository("https://github.com/fc-io/swe2.git", "https://github.com/fc-io/swe.git"));
    assert!(same_repository("/tmp/remote.git/", "/tmp/remote.git"));
    assert!(!same_repository("/tmp/a.git", "/tmp/b.git"));
}
