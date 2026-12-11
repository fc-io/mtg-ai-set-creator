//! The stub runs the app beside it with its arguments, standard input and
//! output and exit code: a shell script stands in for the app.
#![cfg(unix)]

use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Stdio};

#[test]
fn runs_the_app_beside_it_with_its_args_stdio_and_exit_code() {
    let dir = tempfile::tempdir().unwrap();
    let stub = dir.path().join("mtg-ai-set-creator-cli");
    std::fs::copy(env!("CARGO_BIN_EXE_mtg-ai-set-creator-cli"), &stub).unwrap();
    let app = dir.path().join("mtg-ai-set-creator");
    std::fs::write(
        &app,
        "#!/bin/sh\nfor a in \"$@\"; do echo \"arg:$a\"; done\nread line; echo \"in:$line\"\necho oops >&2\nexit 3\n",
    )
    .unwrap();
    std::fs::set_permissions(&app, std::fs::Permissions::from_mode(0o755)).unwrap();

    let mut child = Command::new(&stub)
        .args(["render", "My Set/with spaces", ""])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"hello\n").unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout), "arg:render\narg:My Set/with spaces\narg:\nin:hello\n");
    assert_eq!(String::from_utf8_lossy(&out.stderr), "oops\n");
    assert_eq!(out.status.code(), Some(3));
}

#[test]
fn says_so_when_the_app_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    let stub = dir.path().join("mtg-ai-set-creator-cli");
    std::fs::copy(env!("CARGO_BIN_EXE_mtg-ai-set-creator-cli"), &stub).unwrap();
    let out = Command::new(&stub).arg("--version").output().unwrap();
    assert_eq!(out.status.code(), Some(127));
    assert!(String::from_utf8_lossy(&out.stderr).contains("couldn't run"));
}
