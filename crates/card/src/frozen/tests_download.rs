//! A download of old versions ([`history::download`]), with shell
//! programs standing in for `git fetch`: ended when it makes no progress,
//! never while it does, at its deadline whatever, and nothing left behind
//! but what another download left. Each says who it is (`fake.pid`, and
//! `helper.pid` for what it starts), is ended with all it started when
//! the test ends ([`Ends`]), whatever happens to the test, and would end
//! by itself within thirty seconds anyway.
use super::tests::Ends;
use crate::history;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

/// A download that runs the shell program `program` in `dir`, saying who
/// it is in `fake.pid` first.
fn fake(dir: &Path, program: &str) -> Command {
    let mut command = Command::new("sh");
    command.current_dir(dir).args(["-c", &format!("echo $$ > fake.pid; {program}")]);
    command
}

/// What ends this test's processes when it ends.
fn ends(dir: &Path) -> Ends {
    Ends { dir: dir.to_path_buf(), pid_files: &["fake.pid", "helper.pid"] }
}

/// Whether process `pid` is still there (its end may take a moment to be
/// noticed).
fn alive(pid: &str) -> bool {
    (0..50).all(|_| {
        let there = Command::new("kill").args(["-0", pid]).output().is_ok_and(|out| out.status.success());
        if there {
            std::thread::sleep(Duration::from_millis(20));
        }
        there
    })
}

const STALL: Duration = Duration::from_secs(1);

#[test]
fn a_download_that_keeps_coming_is_never_ended() {
    let dir = tempfile::tempdir().unwrap();
    let _ends = ends(dir.path());
    // Progress every 0.2 seconds for eight seconds: more than twice the
    // limit, which is fifteen times the time between lines, so a loaded
    // machine's slower lines don't look like a stall.
    let stall = Duration::from_secs(3);
    let program = "for i in $(seq 40); do printf 'Receiving objects: %d%%\\r' $i >&2; sleep 0.2; done";
    let start = Instant::now();
    history::download(fake(dir.path(), program), String::new(), dir.path(), stall).unwrap();
    assert!(start.elapsed() >= Duration::from_secs(7), "ended after {:?}", start.elapsed());
}

#[test]
fn a_download_that_stops_partway_is_ended_with_what_it_started_and_leaves_no_partial_pack() {
    let dir = tempfile::tempdir().unwrap();
    let _ends = ends(dir.path());
    fs::create_dir_all(dir.path().join("objects/pack")).unwrap();
    fs::write(dir.path().join("objects/pack/tmp_pack_other"), "another download's").unwrap();
    // Some progress and part of a pack, then nothing for longer than the
    // test allows.
    let program = "printf 'Receiving objects: 10%%\\r' >&2; \
                   p=${GIT_OBJECT_DIRECTORY:-objects}/pack; mkdir -p $p; echo part > $p/tmp_pack_ours; sleep 25";
    let start = Instant::now();
    let err = history::download(fake(dir.path(), program), String::new(), dir.path(), STALL).unwrap_err();
    assert!(err.to_string().contains(history::STALLED), "{err}");
    assert!(start.elapsed() < Duration::from_secs(15), "took {:?}", start.elapsed());
    let pid = fs::read_to_string(dir.path().join("fake.pid")).unwrap();
    assert!(!alive(pid.trim()), "what the download started is gone");
    let mut left: Vec<String> = fs::read_dir(dir.path().join("objects/pack"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    assert_eq!(left, ["tmp_pack_other"], "only the partial pack it left goes");
}

#[test]
fn a_download_that_never_answers_says_github_cant_be_reached() {
    let dir = tempfile::tempdir().unwrap();
    let _ends = ends(dir.path());
    let start = Instant::now();
    let err = history::download(fake(dir.path(), "sleep 25"), String::new(), dir.path(), STALL).unwrap_err();
    assert!(err.to_string().starts_with(history::NOT_DOWNLOADED), "{err}");
    assert!(start.elapsed() < Duration::from_secs(15), "took {:?}", start.elapsed());
}

#[test]
fn an_ended_download_returns_though_a_helper_it_started_outlives_the_end() {
    let dir = tempfile::tempdir().unwrap();
    let _ends = ends(dir.path());
    // A helper the end doesn't reach (as an MSYS transport `taskkill /T`
    // can miss on Windows): it leaves the download's process group, keeps
    // the download's stdin and stderr open, reads nothing, and lives
    // twenty seconds unless the test's end ends it.
    let program = "exec 3<&0; perl -e 'setpgrp(0, 0); sleep 20' <&3 3<&- & echo $! > helper.pid; \
                   printf 'Receiving objects: 1%%\\r' >&2; sleep 25";
    // More ids than a pipe holds, so writing them all waits on a reader.
    let input = "0123456789abcdef0123456789abcdef01234567\n".repeat(20_000);
    let start = Instant::now();
    let err = history::download(fake(dir.path(), program), input, dir.path(), STALL).unwrap_err();
    let took = start.elapsed();
    assert!(err.to_string().contains(history::STALLED), "{err}");
    // Waiting for the helper would take its twenty seconds.
    assert!(took < STALL + Duration::from_secs(9), "waited for the helper: took {took:?}");
}

/// The partial packs anywhere under `dir`: what a download left.
fn partial_packs(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(at) = stack.pop() {
        for entry in fs::read_dir(&at).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.path().is_dir() {
                stack.push(entry.path());
            } else if name.starts_with("tmp_") {
                found.push(name);
            }
        }
    }
    found.sort();
    found
}

#[test]
fn a_download_that_keeps_coming_ends_at_its_deadline_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let _ends = ends(dir.path());
    // Progress every 0.2 seconds for twenty seconds.
    let program = "for i in $(seq 100); do printf 'Receiving objects: %d%%\\r' $i >&2; sleep 0.2; done";
    let start = Instant::now();
    let deadline = start + Duration::from_secs(3);
    let err =
        history::until(deadline, || history::download(fake(dir.path(), program), String::new(), dir.path(), STALL))
            .unwrap_err();
    assert!(start.elapsed() < Duration::from_secs(10), "took {:?}", start.elapsed());
    assert!(err.to_string().contains(history::FETCH_TOO_LONG), "{err}");
}

#[test]
fn a_download_that_fails_by_itself_leaves_no_partial_pack() {
    let dir = tempfile::tempdir().unwrap();
    let _ends = ends(dir.path());
    let program = "p=${GIT_OBJECT_DIRECTORY:-objects}/pack; mkdir -p $p; echo part > $p/tmp_pack_ours; \
                   printf 'Receiving objects: 10%%\\r' >&2; echo 'connection reset' >&2; exit 1";
    let err = history::download(fake(dir.path(), program), String::new(), dir.path(), STALL).unwrap_err();
    assert!(err.to_string().starts_with(history::NOT_DOWNLOADED), "{err}");
    assert_eq!(partial_packs(dir.path()), Vec::<String>::new());
}

#[test]
fn another_downloads_partial_pack_is_never_removed() {
    let dir = tempfile::tempdir().unwrap();
    let _ends = ends(dir.path());
    // Another download's partial pack appears meanwhile, quiet, as one
    // waiting on GitHub; this one stalls and is ended.
    let program = "mkdir -p objects/pack; echo other > objects/pack/tmp_pack_other; \
                   touch -t 202001010000 objects/pack/tmp_pack_other; \
                   printf 'Receiving objects: 10%%\\r' >&2; sleep 25";
    let err = history::download(fake(dir.path(), program), String::new(), dir.path(), STALL).unwrap_err();
    assert!(err.to_string().contains(history::STALLED), "{err}");
    assert_eq!(partial_packs(dir.path()), ["tmp_pack_other"]);
}

#[test]
fn a_download_asked_to_stop_stops() {
    let dir = tempfile::tempdir().unwrap();
    let _ends = ends(dir.path());
    let program = "for i in $(seq 100); do printf 'Receiving objects: %d%%\\r' $i >&2; sleep 0.2; done";
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let asked = {
        let stop = stop.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(500));
            stop.store(true, std::sync::atomic::Ordering::Relaxed);
        })
    };
    let start = Instant::now();
    let err =
        history::cancellable(stop, || history::download(fake(dir.path(), program), String::new(), dir.path(), STALL))
            .unwrap_err();
    asked.join().unwrap();
    assert!(start.elapsed() < Duration::from_secs(8), "took {:?}", start.elapsed());
    assert!(err.to_string().contains(history::FETCH_TOO_LONG), "{err}");
}
