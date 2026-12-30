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

/// Joins a thread when dropped, whether the test's assertions held or not,
/// so nothing it runs outlives the test.
#[cfg(unix)]
struct Joined(Option<std::thread::JoinHandle<anyhow::Result<String>>>);

#[cfg(unix)]
impl Drop for Joined {
    fn drop(&mut self) {
        if let Some(thread) = self.0.take() {
            thread.join().ok();
        }
    }
}

#[cfg(unix)]
#[test]
fn a_lock_this_apps_own_git_holds_is_never_named() {
    let (dir, history) = changed_set();
    let root = dir.path();
    // This app's own git at work, slowly (a slow disk, a busy machine): a
    // clean filter that says it started, then takes three seconds, while
    // git holds index.lock. It ends by itself.
    fs::write(root.join(".gitattributes"), "*.toml filter=slow\n").unwrap();
    let started = root.join("filter.started");
    let filter = format!("filter.slow.clean=: > '{}'; sleep 3; cat", started.display()); // slash-ok: a path for sh
    let adding = {
        let history = history.clone();
        Joined(Some(std::thread::spawn(move || history.git(&["-c", &filter, "add", "-A"]))))
    };
    let lock = root.join(".mtg/history.git/index.lock");
    let start = std::time::Instant::now();
    while !(started.exists() && lock.exists()) && start.elapsed() < std::time::Duration::from_secs(10) {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(lock.exists(), "the app's git holds the index");
    // Commits fail on its lock meanwhile, but it is a running git of this
    // app's, which removes it as it ends: never one to delete.
    assert!(history.commit("Edit").is_err());
    assert!(history.commit("Edit").is_err());
    assert_eq!(history.blocked_by(), None);
    drop(adding);
    assert!(!lock.exists(), "gone as it ended");
}

#[test]
fn locks_that_come_and_go_are_never_named() {
    let (dir, history) = changed_set();
    let lock = dir.path().join(".mtg/history.git/index.lock");
    // Another git takes the index twice, each time a lock of its own (a
    // terminal's git, a status that refreshes the index): none left behind.
    let made = |ago: u64| {
        fs::write(&lock, "").unwrap();
        let then = std::time::SystemTime::now() - std::time::Duration::from_secs(ago);
        fs::File::options().write(true).open(&lock).unwrap().set_modified(then).unwrap();
    };
    made(60);
    assert!(history.commit("Edit").is_err());
    fs::remove_file(&lock).unwrap();
    made(30);
    assert!(history.commit("Edit").is_err());
    assert_eq!(history.blocked_by(), None, "two locks, each failed on once");
    // The second stays: two failures on it.
    assert!(history.commit("Edit").is_err());
    assert_eq!(history.blocked_by().as_deref(), Some(lock.as_path()));
    fs::remove_file(&lock).unwrap();
}

#[test]
fn a_lock_in_the_way_is_found_whatever_language_the_person_uses() {
    let (dir, history) = changed_set();
    let lock = dir.path().join(".mtg/history.git/index.lock");
    fs::write(&lock, "").unwrap();
    // A Swedish system, and a git that speaks Swedish where there is one
    // (Homebrew's), found first, as from a terminal.
    let os = std::ffi::OsStr::new;
    let mut dirs: Vec<PathBuf> = ["/opt/homebrew/bin", "/usr/local/bin"]
        .into_iter()
        .map(PathBuf::from)
        .filter(|d| d.join("git").exists())
        .collect();
    dirs.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()));
    let path = std::env::join_paths(dirs).unwrap();
    let swedish = [
        ("PATH", Some(path.as_os_str())),
        ("LANG", Some(os("sv_SE.UTF-8"))),
        ("LC_ALL", Some(os("sv_SE.UTF-8"))),
        ("LC_MESSAGES", Some(os("sv_SE.UTF-8"))),
        ("LANGUAGE", Some(os("sv"))),
    ];
    let err = crate::git::with_env(&swedish, || history.commit("Edit")).unwrap_err();
    assert_eq!(lock_in_the_way(&err).as_deref(), Some(lock.as_path()), "{err:#}");
    // Whatever git is installed: its messages are asked for in English.
    let envs = crate::git::with_env(&swedish, || {
        crate::git::command()
            .get_envs()
            .map(|(name, value)| (name.to_owned(), value.map(|v| v.to_owned())))
            .collect::<Vec<_>>()
    });
    let set = |name: &str| envs.iter().rev().find(|(n, _)| n == name).map(|(_, value)| value.clone());
    assert_eq!(set("LC_ALL"), Some(Some("C".into())));
    assert_eq!(set("LANGUAGE"), Some(None), "unset: gettext reads it before LC_ALL");
    fs::remove_file(&lock).unwrap();
}
