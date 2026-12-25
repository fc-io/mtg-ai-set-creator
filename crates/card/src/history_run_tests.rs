//! What a deadline may do to the history's git ([`super::run_until`]):
//! end a read at once, never kill a write, and never leave or remove a
//! lock. Each test ends what it started on every path ([`Ends`]): resumed
//! if stopped, then killed, its whole group. Nothing a test starts lives
//! more than twenty seconds in any case.
// What stops and signals processes is for Unix; the rest runs anywhere.
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]
use super::super::History;
use super::*;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Sends `signal` to process group `group`; never group 0, 1 or our own.
fn signal_group(signal: &str, group: i32) {
    let own = std::process::id() as i32;
    if group > 1 && group != own {
        Command::new("kill").args([&format!("-{signal}"), "--", &format!("-{group}")]).output().ok();
    }
}

fn alive(pid: i32) -> bool {
    Command::new("kill").args(["-0", &pid.to_string()]).output().is_ok_and(|out| out.status.success())
}

/// Process groups a test started, resumed and killed when it ends,
/// whether its assertions held or not.
struct Ends(Arc<std::sync::Mutex<Vec<i32>>>);

impl Drop for Ends {
    fn drop(&mut self) {
        for &group in self.0.lock().unwrap().iter() {
            signal_group("CONT", group);
            signal_group("KILL", group);
        }
    }
}

/// Waits up to `most` for `done`.
fn wait_for(most: Duration, mut done: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < most {
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    done()
}

/// Stops the process whose id `pid_file` will hold as soon as it and
/// `lock` are there (on a thread of its own), noting it in `ends`.
fn stop_when_locked(pid_file: PathBuf, lock: PathBuf, ends: &Ends) -> std::thread::JoinHandle<Option<i32>> {
    let groups = ends.0.clone();
    std::thread::spawn(move || {
        let mut pid = None;
        wait_for(Duration::from_secs(10), || {
            pid = fs::read_to_string(&pid_file).ok().and_then(|text| text.trim().parse::<i32>().ok());
            pid.is_some() && lock.exists()
        });
        let pid = pid?;
        groups.lock().unwrap().push(pid);
        Command::new("kill").args(["-STOP", &pid.to_string()]).output().ok();
        Some(pid)
    })
}

/// A stand-in for a git that writes: takes `lock` (relative to its
/// folder), says who it is, and lets go of the lock when told to end
/// (SIGTERM), as git does; ends by itself after twenty seconds.
fn writer(dir: &Path, lock: &str) -> Command {
    let mut command = Command::new("sh");
    let program = format!(
        "trap 'rm -f {lock}; kill $! 2>/dev/null; exit 143' TERM; mkdir -p \"$(dirname {lock})\"; : > {lock}; \
         echo $$ > writer.pid; sleep 20 & wait"
    );
    command.current_dir(dir).args(["-c", &program]);
    command
}

/// A write that can't run when its deadline passes (stopped, as git on a
/// slow or busy disk) is never killed: the app neither leaves its lock
/// behind nor removes it while it lives, and once it runs it lets go.
fn a_stopped_write_keeps_its_lock_until_it_ends(lock: &str, args: &[&str]) {
    let dir = tempfile::tempdir().unwrap();
    let ends = Ends(Default::default());
    let lock_path = dir.path().join(lock);
    let stopper = stop_when_locked(dir.path().join("writer.pid"), lock_path.clone(), &ends);
    let start = Instant::now();
    let result = run_until(writer(dir.path(), lock), args, start + Duration::from_millis(1500), AtWork::none(), None);
    let took = start.elapsed();
    let pid = stopper.join().unwrap().expect("the writer started and took its lock");
    assert!(result.unwrap_err().to_string().contains(TOO_LONG));
    assert!(took < Duration::from_secs(12), "took {took:?}");
    assert!(lock_path.exists(), "the lock of a git still running is never removed");
    // Once it can run, it lets go of its lock and ends.
    Command::new("kill").args(["-CONT", &pid.to_string()]).output().ok();
    assert!(wait_for(Duration::from_secs(10), || !lock_path.exists()), "the app's own git left {lock} behind");
    assert!(wait_for(Duration::from_secs(10), || !alive(pid)), "the git ended was reaped");
}

#[cfg(unix)]
#[test]
fn a_stopped_write_past_its_deadline_keeps_the_index_lock_until_it_ends() {
    a_stopped_write_keeps_its_lock_until_it_ends("index.lock", &["add", "-A"]);
}

#[cfg(unix)]
#[test]
fn a_stopped_commit_past_its_deadline_keeps_the_ref_lock_until_it_ends() {
    a_stopped_write_keeps_its_lock_until_it_ends("refs/heads/main.lock", &["commit", "-q", "-m", "x"]);
}

/// A set with `count` committed cards, each then changed.
fn changed_set(count: usize) -> (tempfile::TempDir, History) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("card")).unwrap();
    for i in 0..count {
        fs::write(root.join(format!("card/c{i}.toml")), format!("name = \"C{i}\"\n")).unwrap();
    }
    let history = History::open(root).unwrap();
    history.commit("Snapshot").unwrap();
    for i in 0..count {
        fs::write(root.join(format!("card/c{i}.toml")), format!("name = \"C{i}\"\nrules_text = \"x\"\n")).unwrap();
    }
    (dir, history)
}

#[test]
fn reading_the_history_never_takes_the_index_lock() {
    let (dir, history) = changed_set(3000);
    let lock = dir.path().join(".mtg/history.git/index.lock");
    let (done, seen) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    let watcher = {
        let (done, seen, lock) = (done.clone(), seen.clone(), lock.clone());
        std::thread::spawn(move || {
            while !done.load(Ordering::Relaxed) {
                if lock.symlink_metadata().is_ok() {
                    seen.store(true, Ordering::Relaxed);
                }
            }
        })
    };
    for _ in 0..5 {
        assert_eq!(history.changed_files().unwrap().len(), 3000);
    }
    done.store(true, Ordering::Relaxed);
    watcher.join().unwrap();
    assert!(!seen.load(Ordering::Relaxed), "git status took index.lock: a killed one would leave it");
    let optional = history
        .command()
        .get_envs()
        .any(|(name, value)| name == "GIT_OPTIONAL_LOCKS" && value.is_some_and(|value| value == "0"));
    assert!(optional, "every git the history runs takes no optional lock");
}

#[cfg(unix)]
#[test]
fn a_real_git_add_stopped_past_its_deadline_never_leaves_its_lock() {
    let (dir, history) = changed_set(3);
    let root = dir.path();
    let ends = Ends(Default::default());
    // A clean filter as slow as a stalled disk, which says which git runs
    // it; git holds index.lock meanwhile. It ends by itself.
    fs::write(root.join(".gitattributes"), "*.toml filter=slow\n").unwrap();
    let pid_file = root.join("git.pid");
    let filter = format!("filter.slow.clean=echo $PPID > '{}'; sleep 3; cat", pid_file.display()); // slash-ok: a path for sh
    let lock = root.join(".mtg/history.git/index.lock");
    let stopper = stop_when_locked(pid_file, lock.clone(), &ends);
    let start = Instant::now();
    let result = until(start + Duration::from_millis(1500), || history.git(&["-c", &filter, "add", "-A"]));
    let took = start.elapsed();
    let pid = stopper.join().unwrap().expect("git started its filter");
    assert!(result.unwrap_err().to_string().contains(TOO_LONG));
    assert!(took < Duration::from_secs(12), "took {took:?}");
    Command::new("kill").args(["-CONT", &pid.to_string()]).output().ok();
    assert!(wait_for(Duration::from_secs(10), || !lock.exists()), "the app's kill left index.lock behind");
    assert!(wait_for(Duration::from_secs(10), || !alive(pid)), "the git ended was reaped");
    // And the history records again.
    fs::remove_file(root.join(".gitattributes")).unwrap();
    assert!(history.commit("Edit").unwrap().is_some());
}

#[test]
fn a_read_is_told_from_a_write_by_its_arguments() {
    // Ended at once past a deadline: they take no lock.
    for args in [
        &["status", "--porcelain"][..],
        &["-c", "core.quotepath=off", "diff", "--cached", "--name-only"],
        &["diff", "--cached", "--quiet", "HEAD", "--", "card/bear.toml"],
        &["diff", "--name-only", "HEAD~1", "HEAD", "--"],
        &["log", "-1"],
        &["rev-parse", "-q", "--verify", "HEAD^{commit}"],
        &["show", "HEAD:card/bear.toml"],
        &["cat-file", "--batch-check"],
        &["hash-object", "card/bear.toml"],
        &["config", "user.name"],
        &["config", "--get", "user.name"],
        &["config", "--list"],
    ] {
        assert!(reads(args), "{args:?} reads");
    }
    // Never killed: each takes a lock git removes only as it ends.
    for args in [
        &["add", "-A"][..],
        &["-c", "core.quotepath=off", "commit", "-q", "-m", "x"],
        &["update-ref", "refs/heads/main", "abc"],
        &["hash-object", "-w", "card/bear.toml"],
        &["config", "user.name", "Ana"],
        &["config", "--unset", "user.name"],
        &["config", "--unset-all", "user.name"],
        &["config", "--remove-section", "user"],
        &["config", "--add", "remote.origin.fetch", "x"],
        &["fetch", "origin"],
        &["gc"],
        // Comparing with the files refreshes the index.
        &["-c", "core.quotepath=off", "diff", "--name-only"],
        &["diff", "--quiet", "--", "card/bear.toml"],
        &["diff", "--name-only", "HEAD", "--"],
        &["diff", "--name-only", "HEAD~1", "HEAD"],
    ] {
        assert!(!reads(args), "{args:?} writes");
    }
}

#[test]
fn a_diff_is_a_read_only_where_git_takes_no_lock_for_it() {
    // Tried for real: on an index whose entries' times no longer match
    // their files (each touched since, its content as recorded), a form
    // that compares with the files refreshes the index and writes it back,
    // under index.lock, even with GIT_OPTIONAL_LOCKS=0.
    let (dir, history) = changed_set(20);
    let root = dir.path();
    history.commit("Edit").unwrap();
    let index = root.join(".mtg/history.git/index");
    let rewrites = |round: u64, args: &[&str]| {
        let now = std::time::SystemTime::now();
        for entry in fs::read_dir(root.join("card")).unwrap() {
            let file = fs::File::options().write(true).open(entry.unwrap().path()).unwrap();
            file.set_modified(now - Duration::from_secs(7200 - round)).unwrap();
        }
        let before = now - Duration::from_secs(3600);
        fs::File::options().write(true).open(&index).unwrap().set_modified(before).unwrap();
        history.run(args).unwrap();
        fs::metadata(&index).unwrap().modified().unwrap() != before
    };
    let forms: [(&[&str], bool); 8] = [
        (&["diff", "--cached", "--quiet"], false),
        (&["diff", "--cached", "--quiet", "HEAD", "--"], false),
        (&["diff", "--staged", "--name-only"], false),
        (&["diff", "--name-only", "HEAD~1", "HEAD", "--"], false),
        (&["diff", "--name-only", "HEAD~1..HEAD", "--"], false),
        (&["diff", "--quiet"], true),
        (&["diff", "--name-only"], true),
        (&["diff", "--name-only", "-z", "--no-renames", "HEAD", "--"], true),
    ];
    for (round, (args, locks)) in forms.into_iter().enumerate() {
        assert_eq!(rewrites(round as u64, args), locks, "git {args:?} takes index.lock");
        assert_eq!(reads(args), !locks, "git {args:?} is a read");
    }
}
