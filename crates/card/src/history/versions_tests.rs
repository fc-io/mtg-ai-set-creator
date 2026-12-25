//! [`History::file_versions`] gives what reading each file afresh gives,
//! however the history moved, and keeps the files that can't have changed.

use std::path::Path;
use std::process::Command;

use super::*;

/// Each file's versions read afresh, as the app did before the cache.
fn fresh(history: &History, files: &[(String, usize)]) -> Vec<FileVersions> {
    files
        .iter()
        .map(|(file, limit)| FileVersions {
            log: history.file_log(file, 0, *limit).unwrap_or_default(),
            count: history.file_count(file).unwrap_or_default(),
        })
        .collect()
}

fn files(list: &[(&str, usize)]) -> Vec<(String, usize)> {
    list.iter().map(|(file, limit)| (file.to_string(), *limit)).collect()
}

fn write(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// Runs git in `root` on `git_dir`, as a person or a sync would.
fn git(root: &Path, git_dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .env("GIT_DIR", git_dir)
        .env("GIT_WORK_TREE", root)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(root)
        .args(["-c", "user.name=Someone", "-c", "user.email=someone@x.invalid", "-c", "commit.gpgSign=false"])
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// Reads `asked` through `logs` and checks it against a fresh read; the
/// files `logs` kept from before (not read again).
fn check(history: &History, logs: &mut FileLogs, asked: &[(String, usize)]) -> Vec<String> {
    // A copy whose kept counts can't be right: what it gives back as is
    // wasn't read again.
    const KEPT: usize = usize::MAX;
    let mut probe = logs.clone();
    for (_, versions) in probe.files.values_mut() {
        versions.count = KEPT;
    }
    let mut kept: Vec<String> = asked
        .iter()
        .zip(history.file_versions(&mut probe, asked))
        .filter(|(_, versions)| versions.count == KEPT)
        .map(|((file, _), _)| file.clone())
        .collect();
    kept.sort();
    let read = history.file_versions(logs, asked);
    assert_eq!(read, fresh(history, asked), "{asked:?}");
    kept
}

#[test]
fn files_the_new_commits_didnt_touch_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let history = History::open(root).unwrap();
    let mut logs = FileLogs::default();
    let asked = files(&[("card/a.toml", 50), ("card/b.toml", 50), ("card/c.toml", 50)]);

    // No commits yet: nothing to list, nothing kept.
    write(root, "card/a.toml", "a1");
    assert!(check(&history, &mut logs, &asked).is_empty());
    assert_eq!(history.file_versions(&mut logs, &asked)[0], FileVersions::default());
    history.commit("First").unwrap().unwrap();
    write(root, "card/b.toml", "b1");
    history.commit("B").unwrap().unwrap();
    assert!(check(&history, &mut logs, &asked).is_empty(), "the first commit reads them all");
    assert_eq!(check(&history, &mut logs, &asked), ["card/a.toml", "card/b.toml", "card/c.toml"]);

    // One commit on top: only its file is read again.
    write(root, "card/a.toml", "a2");
    history.commit("A again").unwrap().unwrap();
    assert_eq!(check(&history, &mut logs, &asked), ["card/b.toml", "card/c.toml"]);
    assert_eq!(history.file_versions(&mut logs, &asked)[0].count, 3 - 1);

    // Several on top, one of them adding a file a tab already showed as new.
    write(root, "card/b.toml", "b2");
    history.commit("B again").unwrap().unwrap();
    write(root, "card/c.toml", "c1");
    history.commit("C").unwrap().unwrap();
    write(root, "lore/world.md", "# World");
    history.commit("Lore").unwrap().unwrap();
    assert_eq!(check(&history, &mut logs, &asked), ["card/a.toml"]);

    // A rename: both names are read again.
    std::fs::rename(root.join("card/a.toml"), root.join("card/d.toml")).unwrap();
    history.commit("Rename").unwrap().unwrap();
    let asked = files(&[("card/a.toml", 50), ("card/b.toml", 50), ("card/c.toml", 50), ("card/d.toml", 50)]);
    assert_eq!(check(&history, &mut logs, &asked), ["card/b.toml", "card/c.toml"]);

    // More versions asked for: read again, the others kept.
    let more = files(&[("card/a.toml", 1), ("card/b.toml", 50), ("card/c.toml", 50), ("card/d.toml", 50)]);
    assert_eq!(check(&history, &mut logs, &more), ["card/b.toml", "card/c.toml", "card/d.toml"]);
    assert_eq!(history.file_versions(&mut logs, &more)[0].log.len(), 1);
    assert_eq!(check(&history, &mut logs, &asked), ["card/b.toml", "card/c.toml", "card/d.toml"]);
}

#[test]
fn a_history_moved_back_or_rewritten_is_read_again() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let history = History::open(root).unwrap();
    let git_dir = root.join(crate::history::APP_DIR).join("history.git");
    let mut logs = FileLogs::default();
    let asked = files(&[("card/a.toml", 50), ("card/b.toml", 50)]);
    for n in 1..=3 {
        write(root, "card/a.toml", &format!("a{n}"));
        write(root, "card/b.toml", "b");
        history.commit(&format!("A{n}")).unwrap().unwrap();
    }
    check(&history, &mut logs, &asked);

    // Back two commits.
    git(root, &git_dir, &["reset", "-q", "--soft", "HEAD~2"]);
    assert!(check(&history, &mut logs, &asked).is_empty());
    assert_eq!(history.file_versions(&mut logs, &asked)[0].count, 1);
    // A commit on top of that (of a's staged text): b is kept; that
    // commit amended: read again.
    git(root, &git_dir, &["commit", "-q", "-m", "Other line"]);
    assert_eq!(check(&history, &mut logs, &asked), ["card/b.toml"]);
    git(root, &git_dir, &["commit", "-q", "--amend", "-m", "Amended"]);
    assert!(check(&history, &mut logs, &asked).is_empty());
    assert_eq!(history.file_versions(&mut logs, &asked)[0].log[0].message, "Amended");

    // A wildcard pathspec matches other files' commits: never kept.
    let wild = files(&[("card/*.toml", 50), ("card/b.toml", 50)]);
    assert_eq!(check(&history, &mut logs, &wild), ["card/b.toml"]);
    assert_eq!(check(&history, &mut logs, &wild), ["card/b.toml"]);
}

#[test]
fn a_shared_sets_merges_and_who_you_are_read_every_file_again() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let git_dir = root.join(".git");
    git(root, &git_dir, &["init", "-q", "-b", "main"]);
    git(root, &git_dir, &["config", "mtg.sync", "true"]);
    git(root, &git_dir, &["config", "user.email", "me@x.invalid"]);
    git(root, &git_dir, &["config", "user.name", "Me"]);
    let history = History::open(root).unwrap();
    assert!(history.is_shared());
    let mut logs = FileLogs::default();
    let asked = files(&[("card/a.toml", 50), ("card/b.toml", 50), ("card/c.toml", 50)]);
    write(root, "card/a.toml", "a1");
    write(root, "card/b.toml", "b1");
    write(root, "card/c.toml", "c1");
    history.commit("Start").unwrap().unwrap();
    check(&history, &mut logs, &asked);

    // Someone else's branch changes b, ours changes a; merged, then a
    // merge on top that brings c back as it was on the other side.
    git(root, &git_dir, &["checkout", "-q", "-b", "theirs"]);
    write(root, "card/b.toml", "b2");
    write(root, "card/c.toml", "c2");
    git(root, &git_dir, &["commit", "-q", "-am", "Theirs"]);
    write(root, "card/c.toml", "c1");
    git(root, &git_dir, &["commit", "-q", "-am", "Theirs back"]);
    git(root, &git_dir, &["checkout", "-q", "main"]);
    write(root, "card/a.toml", "a2");
    history.commit("Ours").unwrap().unwrap();
    assert_eq!(check(&history, &mut logs, &asked), ["card/b.toml", "card/c.toml"]);
    git(root, &git_dir, &["merge", "-q", "--no-ff", "--no-edit", "theirs"]);
    assert!(check(&history, &mut logs, &asked).is_empty(), "a merge reads them all");
    assert_eq!(check(&history, &mut logs, &asked).len(), 3);

    // Entries are marked by who "you" are: a new email reads them again.
    let who = |logs: &mut FileLogs| history.file_versions(logs, &asked)[1].log[0].who.clone();
    let before = who(&mut logs);
    git(root, &git_dir, &["config", "user.email", "someone@x.invalid"]);
    assert!(check(&history, &mut logs, &asked).is_empty());
    assert_ne!(who(&mut logs), before, "b's last change was someone else's, now it's yours");
}
