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
