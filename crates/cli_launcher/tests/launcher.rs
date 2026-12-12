//! The stub runs the app beside it with its arguments, standard input and
//! output and exit code: a shell script stands in for the app.
#![cfg(unix)]

use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, MutexGuard};

/// Held while a test writes an executable and while one starts a process.
/// A process forked while another test holds a file open for writing
/// inherits that descriptor until it execs; exec'ing the file meanwhile
/// fails with "Text file busy" (ETXTBSY) on Linux, even from its own
/// temp dir. `spawn` returns once the child has exec'd, so with this lock
/// no fork overlaps an open write.
static EXEC_FILES: Mutex<()> = Mutex::new(());

fn exec_files() -> MutexGuard<'static, ()> {
    EXEC_FILES.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Writes an executable at `path`, closed before this returns.
fn write_exe(path: &Path, bytes: &[u8]) {
    let _lock = exec_files();
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o755).open(path).unwrap();
    file.write_all(bytes).unwrap();
    file.sync_all().unwrap();
    // Exactly 0o755, whatever the umask.
    file.set_permissions(std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// This test's own copy of the stub in `dir`.
fn stub_in(dir: &Path) -> PathBuf {
    let stub = dir.join("mtg-ai-set-creator-cli");
    write_exe(&stub, &std::fs::read(env!("CARGO_BIN_EXE_mtg-ai-set-creator-cli")).unwrap());
    stub
}

fn spawn(command: &mut Command) -> Child {
    let _lock = exec_files();
    command.spawn().unwrap()
}

#[test]
fn runs_the_app_beside_it_with_its_args_stdio_and_exit_code() {
    let dir = tempfile::tempdir().unwrap();
    let stub = stub_in(dir.path());
    write_exe(
        &dir.path().join("mtg-ai-set-creator"),
        b"#!/bin/sh\nfor a in \"$@\"; do echo \"arg:$a\"; done\nread line; echo \"in:$line\"\necho oops >&2\nexit 3\n",
    );

    let mut child = spawn(
        Command::new(&stub)
            .args(["render", "My Set/with spaces", ""])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped()),
    );
    child.stdin.take().unwrap().write_all(b"hello\n").unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout), "arg:render\narg:My Set/with spaces\narg:\nin:hello\n");
    assert_eq!(String::from_utf8_lossy(&out.stderr), "oops\n");
    assert_eq!(out.status.code(), Some(3));
}

#[test]
fn says_so_when_the_app_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    let stub = stub_in(dir.path());
    let child =
        spawn(Command::new(&stub).arg("--version").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()));
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(127));
    assert!(String::from_utf8_lossy(&out.stderr).contains("couldn't run"));
}
