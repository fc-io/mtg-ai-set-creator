use super::*;

fn beta(pid: u32) -> Holder {
    Holder {
        app: "Card Set Creator (Beta)".into(),
        build: "v0.1.5-beta.10".into(),
        pid,
        host: "studio".into(),
        opened_at: "2026-12-12T08:42:00Z".into(),
    }
}

#[test]
fn the_holder_writes_who_it_is_and_another_handle_reads_it() {
    let dir = tempfile::tempdir().unwrap();
    let lock = SetLock::acquire(dir.path(), &beta(4567)).unwrap();
    assert!(dir.path().join(LOCK_FILE).is_file());
    assert_eq!(holder(dir.path()), Some(beta(4567)));
    // A second handle fails, in this process too, and says who has it.
    match SetLock::acquire(dir.path(), &beta(1)) {
        Err(LockError::Held(who)) => assert_eq!(who, beta(4567)),
        other => panic!("expected the lock to be held, got {other:?}"),
    }
    drop(lock);
}

#[test]
fn dropping_the_lock_releases_it_and_removes_who() {
    let dir = tempfile::tempdir().unwrap();
    let lock = SetLock::acquire(dir.path(), &beta(4567)).unwrap();
    drop(lock);
    assert_eq!(holder(dir.path()), None);
    assert!(!dir.path().join(HOLDER_FILE).exists(), "open.toml goes with the lock");
    // The lock file stays (removing it could race with the next app), and
    // the next one takes it.
    assert!(dir.path().join(LOCK_FILE).is_file());
    let again = SetLock::acquire(dir.path(), &beta(7)).unwrap();
    assert_eq!(holder(dir.path()).map(|who| who.pid), Some(7));
    drop(again);
}

#[test]
fn a_file_left_by_a_crash_never_blocks() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".mtg")).unwrap();
    std::fs::write(dir.path().join(LOCK_FILE), "").unwrap();
    std::fs::write(dir.path().join(HOLDER_FILE), beta(99).to_toml()).unwrap();
    assert_eq!(holder(dir.path()), None, "nobody holds it");
    let lock = SetLock::acquire(dir.path(), &beta(4567)).unwrap();
    assert_eq!(holder(dir.path()).map(|who| who.pid), Some(4567), "open.toml is the new holder's");
    drop(lock);
}

#[test]
fn asking_who_holds_a_folder_never_opened_makes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(holder(dir.path()), None);
    assert!(!dir.path().join(".mtg").exists());
}

#[test]
fn open_toml_round_trips_and_a_bad_one_knows_nothing() {
    assert_eq!(Holder::parse(&beta(4567).to_toml()), beta(4567));
    assert_eq!(Holder::parse("pid = 12\n"), Holder { pid: 12, ..Holder::default() });
    assert_eq!(Holder::parse("app = \"Card Se"), Holder::default());
    assert_eq!(Holder::parse("pid = 1\nlater = \"field\"\n").pid, 1);
}

#[test]
fn describing_the_holder() {
    let dev = Holder { app: "Card Set Creator (Dev)".into(), build: "dev".into(), ..beta(123) };
    let stable = Holder { app: "Card Set Creator".into(), build: "v0.1.5".into(), ..beta(89) };
    assert_eq!(dev.describe("studio"), "Card Set Creator (Dev, pid 123)");
    assert_eq!(beta(4567).describe("studio"), "Card Set Creator (Beta, v0.1.5-beta.10, pid 4567)");
    assert_eq!(stable.describe("studio"), "Card Set Creator (v0.1.5, pid 89)");
    assert_eq!(beta(4567).describe("laptop"), "Card Set Creator (Beta, v0.1.5-beta.10, pid 4567, on studio)");
    assert_eq!(Holder::default().describe("studio"), "another app");
    assert_eq!(Holder { pid: 7, ..Holder::default() }.describe("studio"), "another app (pid 7)");
}

#[test]
fn a_holder_named_before_dev_and_beta_gets_its_kind_from_its_build() {
    let old = |build: &str| Holder { app: "Card Set Creator".into(), build: build.into(), ..beta(5) };
    assert_eq!(old("dev").describe("studio"), "Card Set Creator (Dev, pid 5)");
    assert_eq!(old("v0.1.5-beta.10").describe("studio"), "Card Set Creator (Beta, v0.1.5-beta.10, pid 5)");
    assert_eq!(old("v0.1.5").describe("studio"), "Card Set Creator (v0.1.5, pid 5)");
    assert_eq!(old("").describe("studio"), "Card Set Creator (pid 5)");
    assert!(beta(1).is_here("studio") && !beta(1).is_here("laptop") && Holder::default().is_here("laptop"));
}

/// Run in a child process by [`another_process_holds_the_lock_until_it_ends`]:
/// holds the lock on `MTG_TEST_HOLD_LOCK`'s folder until stdin closes.
#[test]
fn hold_the_lock_in_a_child() {
    use std::io::Write as _;
    let Some(dir) = std::env::var_os("MTG_TEST_HOLD_LOCK") else { return };
    let _lock = SetLock::acquire(Path::new(&dir), &Holder::this_process("Card Set Creator (Dev)", "dev")).unwrap();
    // The harness may have begun the line with the test's name.
    println!("lock held by the child");
    std::io::stdout().flush().unwrap();
    std::io::stdin().read_line(&mut String::new()).ok();
}

#[test]
fn another_process_holds_the_lock_until_it_ends() {
    use std::io::BufRead as _;
    use std::process::{Command, Stdio};
    let dir = tempfile::tempdir().unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "set_lock::tests::hold_the_lock_in_a_child", "--nocapture", "--test-threads=1"])
        .env("MTG_TEST_HOLD_LOCK", dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let stdout = std::io::BufReader::new(child.stdout.take().unwrap());
    assert!(
        stdout.lines().map_while(Result::ok).any(|line| line.ends_with("lock held by the child")),
        "the child took the lock"
    );
    let who = holder(dir.path()).expect("the child holds it");
    assert_eq!((who.pid, who.build.as_str()), (child.id(), "dev"));
    assert!(matches!(SetLock::acquire(dir.path(), &beta(1)), Err(LockError::Held(_))));
    // Killed, as a crash: the system lets go of its lock.
    child.kill().unwrap();
    child.wait().unwrap();
    let start = std::time::Instant::now();
    while holder(dir.path()).is_some() && start.elapsed() < std::time::Duration::from_secs(5) {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(holder(dir.path()), None);
    drop(SetLock::acquire(dir.path(), &beta(1)).unwrap());
}

#[test]
fn this_process_is_described_as_itself() {
    let me = Holder::this_process("Card Set Creator (Dev)", "dev");
    assert_eq!(me.pid, std::process::id());
    assert_eq!(me.host, this_host());
    assert_eq!(me.opened_at.len(), "2026-12-12T08:42:00Z".len(), "{}", me.opened_at);
    assert!(me.is_here(this_host()));
}
