//! Pinning alongside the editor, sync and other apps that write the set.
use super::tests::{cards, deal, new_set, write};
use super::*;
use std::collections::BTreeMap;
use std::fs;
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn head(history: &History) -> String {
    history.log(0, 1).unwrap()[0].entry.id.clone()
}

/// The history's index, locked as another git process locks it, until
/// the result is dropped (after `for_ms`, at most, as that process ends).
fn locked_by_another_writer(root: &Path, for_ms: u64) -> std::thread::JoinHandle<()> {
    let lock = root.join(".mtg/history.git/index.lock");
    fs::write(&lock, "").unwrap();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(for_ms));
        fs::remove_file(lock).unwrap();
    })
}

#[test]
fn a_commit_fails_at_once_while_another_writer_has_the_index() {
    let (dir, history) = new_set();
    let root = dir.path();
    write(root, "card art/Bear.png", "new bear");
    // Locked until both commits are done, so failing after a wait looks
    // the same as failing at once but for the time.
    let lock = root.join(".mtg/history.git/index.lock");
    fs::write(&lock, "").unwrap();
    // As on the UI thread, which must never stall: each commit takes less
    // than the LOCK_WAIT it would take if it waited, with seconds to spare.
    let timed = |commit: &dyn Fn() -> anyhow::Result<Option<String>>| {
        let start = std::time::Instant::now();
        assert!(commit().is_err());
        start.elapsed()
    };
    let files = timed(&|| history.commit_files("Paint", &["card art/Bear.png".into()]));
    let all = timed(&|| history.commit("Paint"));
    fs::remove_file(&lock).unwrap();
    assert!(files < history::LOCK_WAIT && all < history::LOCK_WAIT, "waited {files:?} and {all:?}");
}

#[test]
fn a_commit_asked_to_waits_for_another_writers_index_lock() {
    let (dir, history) = new_set();
    let root = dir.path();
    for files in [true, false] {
        write(root, "card art/Bear.png", if files { "new bear" } else { "newer bear" });
        let other = locked_by_another_writer(root, 300);
        let commit = history::wait_for_lock(|| {
            if files { history.commit_files("Paint", &["card art/Bear.png".into()]) } else { history.commit("Paint") }
        });
        other.join().unwrap();
        assert!(commit.unwrap().is_some());
    }
}

#[test]
fn a_pin_lets_go_of_the_editors_history_between_tries() {
    let (dir, _history) = new_set();
    let root = dir.path();
    let editor = Arc::new(Mutex::new(History::open(root).unwrap()));
    history::share(&editor);
    write(root, "card art/Bear.png", "new bear");
    // Seconds between tries, so a window waiting through them would wait
    // far longer than one step takes even on a slow or loaded machine.
    let pause = Duration::from_millis(1500);
    // Locked for longer than the pin tries, so it fails each try.
    let other = locked_by_another_writer(root, (pause * (pin::TRIES as u32 - 1)).as_millis() as u64 + 1000);
    let (root_path, bear) = (root.to_path_buf(), cards(root, &["bear"]));
    let pinning = std::thread::spawn(move || {
        pin::RETRY_PAUSE.with(|retry| retry.set(pause));
        pin(&root_path, &bear)
    });
    // The window uses the editor's history while the pin tries. Held
    // through the tries, the window would wait for all the pauses
    // (4.5 s); let go of between them, one step at most.
    let start = std::time::Instant::now();
    let mut longest = Duration::ZERO;
    while !pinning.is_finished() && start.elapsed() < Duration::from_secs(20) {
        let asked = std::time::Instant::now();
        drop(editor.lock().unwrap());
        longest = longest.max(asked.elapsed());
        std::thread::sleep(Duration::from_millis(10));
    }
    pinning.join().unwrap();
    other.join().unwrap();
    assert!(longest < Duration::from_secs(3), "the window waited {longest:?} for the editor's history");
}

/// The set's lock, as an app that has the set open holds it.
fn open_elsewhere(root: &Path) -> crate::set_lock::SetLock {
    crate::set_lock::SetLock::acquire(root, &crate::set_lock::Holder::this_process("Other", "dev")).unwrap()
}

#[test]
fn a_set_another_app_has_open_is_pinned_as_recorded_with_its_changes_followed_live() {
    let (dir, history) = new_set();
    let root = dir.path();
    let before = head(&history);
    let lock = open_elsewhere(root);
    write(root, "card art/Bear.png", "unrecorded bear");
    let pin = pin(root, &cards(root, &["bear"]));
    assert_eq!(head(&history), before, "nothing committed in a set another app has open");
    assert_eq!(pin.commit(), Some(before));
    assert_eq!(pin.live(), ["card art/Bear.png"]);
    drop(lock);
    // Drawn with that file as it is: nothing else changed, no snapshot.
    // Dealt as the bear's (a deal of the bear would record its art).
    let mut d = deal(root, &["wolf"]);
    d.deal.cards = cards(root, &["bear"]);
    d.deal.copies = vec!["bear".into(); d.deal.copies.len()];
    d.deal.commit = pin.commit();
    d.deal.live = pin.live();
    crate::draft::store::save(root, &d).unwrap();
    assert_eq!(crate::draft::store::read(root, &d.id).unwrap().deal.live, ["card art/Bear.png"]);
    let frozen = Frozen::for_draft(root, &d);
    assert_eq!(frozen.root(), root);
    assert_eq!(frozen.unpinned_reason(), None);
    // Recorded later, then painted again: still followed live.
    history.commit("Paint").unwrap().unwrap();
    write(root, "template/template.toml", "# new\n");
    history.commit("Edit template/template.toml").unwrap().unwrap();
    write(root, "card art/Bear.png", "repainted bear");
    let frozen = Frozen::for_draft(root, &d);
    assert_ne!(frozen.root(), root);
    assert_eq!(fs::read_to_string(frozen.root().join("template/template.toml")).unwrap(), "# old\n");
    assert_eq!(fs::read_to_string(frozen.root().join("card art/Bear.png")).unwrap(), "repainted bear");
}

#[test]
fn a_set_an_editor_of_this_app_has_open_is_recorded_through_its_history() {
    let (dir, history) = new_set();
    let root = dir.path();
    let before = head(&history);
    let editor = Arc::new(Mutex::new(History::open(root).unwrap()));
    history::share(&editor);
    let _lock = open_elsewhere(root);
    write(root, "card art/Bear.png", "new bear");
    let busy = editor.lock().unwrap();
    let (root_path, bear) = (root.to_path_buf(), cards(root, &["bear"]));
    let pinning = std::thread::spawn(move || pin(&root_path, &bear));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(head(&history), before, "waits for the editor's own commit to finish");
    drop(busy);
    let pin = pinning.join().unwrap();
    assert_ne!(head(&history), before);
    assert_eq!(pin.commit(), Some(head(&history)));
    assert!(pin.live().is_empty());
    assert_eq!(history.file_at(&head(&history), "card art/Bear.png").unwrap().unwrap(), b"new bear");
}

/// Whether process `pid` is still there (its exit may take a moment to be
/// noticed).
#[cfg(unix)]
fn alive(pid: &str) -> bool {
    (0..50).all(|_| {
        let there = std::process::Command::new("kill").args(["-0", pid]).output().is_ok_and(|out| out.status.success());
        if there {
            std::thread::sleep(Duration::from_millis(20));
        }
        there
    })
}

#[test]
fn a_pin_that_gives_up_records_nothing_after() {
    let (dir, history) = new_set();
    let root = dir.path();
    let editor = Arc::new(Mutex::new(History::open(root).unwrap()));
    history::share(&editor);
    write(root, "card art/Bear.png", "new bear");
    let before = head(&history);
    // The editor's history is busy for longer than the pin may wait.
    let busy = editor.lock().unwrap();
    let pin = pin_within(root, &cards(root, &["bear"]), Duration::from_millis(300));
    assert!(matches!(&pin, Pin::Unpinned(why) if why.ends_with("took too long.")), "{pin:?}");
    drop(busy);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(head(&history), before, "nothing left running that records the set");
}

#[cfg(unix)]
#[test]
fn git_past_its_deadline_is_ended_with_what_it_started() {
    let (dir, history) = new_set();
    let pid_file = dir.path().join("slow.pid");
    // A command that runs a shell that says who it is and becomes a sleep
    // of fifteen seconds, ended when the test ends whatever happens to it.
    let slow = format!("alias.slow=!echo $$ > '{}'; exec sleep 15", pid_file.display()); // slash-ok: a path for sh
    let _ends = super::tests::Ends { dir: dir.path().to_path_buf(), pid_files: &["slow.pid"] };
    let start = std::time::Instant::now();
    let result = history::until(start + Duration::from_secs(3), || history.git(&["-c", &slow, "slow"]));
    assert!(result.unwrap_err().to_string().contains(history::TOO_LONG));
    assert!(start.elapsed() < Duration::from_secs(10), "took {:?}", start.elapsed());
    let pid = fs::read_to_string(&pid_file).unwrap();
    assert!(!alive(pid.trim()), "what git started is gone");
}

#[test]
fn a_dealt_card_in_a_subfolder_is_recorded_first() {
    let (dir, history) = new_set();
    let root = dir.path();
    write(root, "card/red/bolt.toml", "name = \"Bolt\"\n");
    history.commit("Add Bolt").unwrap().unwrap();
    write(root, "card/red/bolt.toml", "name = \"Bolt\"\nrules_text = \"Deal 3.\"\n");
    write(root, "card/wolf.toml", "name = \"Wolf\"\nrules_text = \"Haste\"\n");
    let bolt = BTreeMap::from([("bolt".to_string(), Card::named("Bolt"))]);
    let pin = pin(root, &bolt);
    let commit = pin.commit().unwrap();
    assert_eq!(
        history.file_at(&commit, "card/red/bolt.toml").unwrap().unwrap(),
        b"name = \"Bolt\"\nrules_text = \"Deal 3.\"\n"
    );
    assert_eq!(history.changed_files().unwrap(), ["card/wolf.toml"], "another card's edit waits for the editor");
}
