//! A lock left in the history's repository by anything (a crash, a power
//! cut, another tool): never removed by the app, but named once commits
//! keep failing on it ([`History::blocked_by`]).
use super::*;
use std::fs;

/// A set with one card, committed, then changed.
fn changed_set() -> (tempfile::TempDir, History) {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("card")).unwrap();
    fs::write(dir.path().join("card/bear.toml"), "name = \"Bear\"\n").unwrap();
    let history = History::open(dir.path()).unwrap();
    history.commit("Snapshot").unwrap().unwrap();
    fs::write(dir.path().join("card/bear.toml"), "name = \"Bear\"\nrules_text = \"Trample\"\n").unwrap();
    (dir, history)
}

/// Commits fail on `lock` (relative to the repository) left there before,
/// are named after two failures, and record again once it is gone.
fn a_lock_left_before_is_named(lock: &str) {
    let (dir, history) = changed_set();
    let lock = dir.path().join(".mtg/history.git").join(lock);
    fs::create_dir_all(lock.parent().unwrap()).unwrap();
    fs::write(&lock, "").unwrap();
    let err = history.commit("Edit").unwrap_err();
    assert_eq!(lock_in_the_way(&err).as_deref(), Some(lock.as_path()), "{err:#}");
    assert_eq!(history.blocked_by(), None, "one failure could be another git at work");
    assert!(history.commit_files("Edit", &["card/bear.toml".into()]).is_err());
    assert_eq!(history.blocked_by().as_deref(), Some(lock.as_path()));
    let notice = blocked_notice(&lock);
    assert!(notice.starts_with(BLOCKED) && notice.contains(&lock.display().to_string()), "{notice}"); // slash-ok: a test
    assert!(lock.exists(), "never removed by the app");
    fs::remove_file(&lock).unwrap();
    assert_eq!(history.blocked_by(), None, "gone");
    assert!(history.commit("Edit").unwrap().is_some());
    assert_eq!(history.blocked_by(), None);
}

#[test]
fn an_index_lock_left_before_is_named_after_commits_fail_on_it() {
    a_lock_left_before_is_named("index.lock");
}

#[test]
fn a_ref_lock_left_before_is_named_after_commits_fail_on_it() {
    a_lock_left_before_is_named("refs/heads/main.lock");
}

#[test]
fn a_lock_in_a_windows_gits_message_is_found() {
    // As Git for Windows says it: a drive, forward slashes, spaces.
    let err = anyhow::anyhow!(
        "git add failed: fatal: Unable to create 'C:/Users/Ana Lund/OneDrive/Sets/My Set/.mtg/history.git/index.lock': \
         File exists.\n\nAnother git process seems to be running in this repository"
    );
    assert_eq!(
        lock_in_the_way(&err),
        Some(PathBuf::from("C:/Users/Ana Lund/OneDrive/Sets/My Set/.mtg/history.git/index.lock"))
    );
    // A repository named with backslashes, as the app passes it there.
    let err = anyhow::anyhow!(
        "git commit failed: fatal: Unable to create 'C:\\Sets\\My Set\\.mtg\\history.git/refs/heads/main.lock': File exists."
    );
    assert_eq!(lock_in_the_way(&err), Some(PathBuf::from("C:\\Sets\\My Set\\.mtg\\history.git/refs/heads/main.lock")));
    assert_eq!(lock_in_the_way(&anyhow::anyhow!("git add failed: fatal: pathspec 'x' did not match")), None);
}
