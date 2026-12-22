//! Running the CLIs the agent and the art backends use (`claude`,
//! `codex`, `curl`, `mflux-generate`) as child processes: each guarded so
//! it is killed when its answer is dropped (cancelled) or the app quits
//! ([`KillOnDrop`], [`kill_all`]), and the agent's streamed line by line
//! ([`stream_lines`]).

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, Weak};

use anyhow::{Context as _, anyhow, bail};
use futures::channel::oneshot;

/// Kills the child when the answer is dropped (cancelled) before it's done.
pub(crate) struct KillOnDrop(Arc<Mutex<Option<Child>>>);

/// Every child a [`KillOnDrop`] guards, so quitting can kill them all
/// ([`kill_all`]): the app exits without dropping its tasks.
static GUARDED: Mutex<Vec<Weak<Mutex<Option<Child>>>>> = Mutex::new(Vec::new());

impl KillOnDrop {
    pub(crate) fn new(child: Arc<Mutex<Option<Child>>>) -> Self {
        if let Ok(mut guarded) = GUARDED.lock() {
            guarded.retain(|child| child.strong_count() > 0);
            guarded.push(Arc::downgrade(&child));
        }
        Self(child)
    }
}

/// Kills every CLI child still running (the agent's and the art's), when
/// the app quits.
pub fn kill_all() {
    let guarded = GUARDED.lock().map(|mut guarded| std::mem::take(&mut *guarded)).unwrap_or_default();
    for child in guarded.iter().filter_map(Weak::upgrade) {
        if let Some(mut child) = child.lock().ok().and_then(|mut child| child.take()) {
            child.kill().ok();
            child.wait().ok();
        }
    }
}

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.lock().ok().and_then(|mut child| child.take()) {
            child.kill().ok();
            child.wait().ok();
        }
    }
}

/// The CLIs run in the set's folder; when it isn't there, spawning fails
/// with "No such file or directory", which reads as if the CLI were
/// missing. Says what is.
pub(crate) fn set_folder_there(cwd: &Path) -> anyhow::Result<()> {
    if !cwd.is_dir() {
        bail!("the set's folder {} isn't there; open a set with File ▸ Open Set Folder…", cwd.display());
    }
    Ok(())
}

pub(crate) fn last_lines(text: &str, count: usize) -> String {
    let lines: Vec<_> = text.lines().collect();
    lines[lines.len().saturating_sub(count)..].join("\n")
}

/// Runs `command` (which starts `bin`) with `input` on stdin, on a thread
/// of its own; the future only waits for it. Each line it writes to stdout
/// goes to `on_line` with `state`; when stdout closes and the process has
/// exited, `finish` makes the answer from `state` and its stderr. Stdin is
/// written and stderr read on threads of their own, so a CLI that writes a
/// lot to one while the other is full can't block it. The process is
/// killed if the future is dropped first, or the app quits. `label` names
/// it in errors ("the Claude CLI thread stopped") and its thread.
pub(crate) async fn stream_lines<S, T>(
    mut command: Command,
    bin: &Path,
    label: &'static str,
    input: String,
    mut state: S,
    mut on_line: impl FnMut(&mut S, &str) + Send + 'static,
    finish: impl FnOnce(S, &str) -> anyhow::Result<T> + Send + 'static,
) -> anyhow::Result<T>
where
    S: Send + 'static,
    T: Send + 'static,
{
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("couldn't start {}", bin.display()))?;
    let mut stdin = child.stdin.take().expect("piped stdin");
    let stdout = child.stdout.take().expect("piped stdout");
    let mut stderr = child.stderr.take().expect("piped stderr");
    let child = Arc::new(Mutex::new(Some(child)));
    let guard = KillOnDrop::new(child.clone());

    let (done_tx, done_rx) = oneshot::channel();
    std::thread::Builder::new().name(label.to_lowercase().replace(' ', "-")).spawn(move || {
        let result = (|| {
            let writer = std::thread::spawn(move || {
                // A CLI that stops reading has failed; its stderr says why.
                stdin.write_all(input.as_bytes()).ok();
            });
            let errors = std::thread::spawn(move || {
                let mut text = String::new();
                stderr.read_to_string(&mut text).ok();
                text
            });
            for line in BufReader::new(stdout).lines() {
                on_line(&mut state, &line?);
            }
            writer.join().ok();
            let errors = errors.join().unwrap_or_default();
            if let Some(mut child) = child.lock().ok().and_then(|mut child| child.take()) {
                child.wait().ok();
            }
            finish(state, &errors)
        })();
        done_tx.send(result).ok();
    })?;
    let answer = done_rx.await.map_err(|_| anyhow!("the {label} thread stopped"))?;
    drop(guard);
    answer
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// [`kill_all`] kills every guarded child in the process: the test of
    /// it takes this for writing, tests that run guarded children for
    /// reading, so it never kills theirs.
    pub(crate) static GUARDED_CHILDREN: std::sync::RwLock<()> = std::sync::RwLock::new(());

    /// A fake CLI at `dir/name`: a shell script running `body`.
    #[cfg(unix)]
    pub(crate) fn fake_cli(dir: &Path, name: &str, body: &str) -> std::path::PathBuf {
        use std::os::unix::fs::PermissionsExt as _;
        let bin = dir.join(name);
        std::fs::write(&bin, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        bin
    }

    #[cfg(unix)]
    #[test]
    fn quitting_kills_the_guarded_children() {
        let _alone = GUARDED_CHILDREN.write().unwrap_or_else(|e| e.into_inner());
        let child = Command::new("sleep").arg("30").spawn().unwrap();
        let pid = child.id();
        let child = Arc::new(Mutex::new(Some(child)));
        let guard = KillOnDrop::new(child.clone());
        kill_all();
        assert!(child.lock().unwrap().is_none());
        // Gone: `kill -0` finds no such process.
        let alive = Command::new("kill").args(["-0", &pid.to_string()]).stderr(Stdio::null()).status().unwrap();
        assert!(!alive.success());
        drop(guard);
    }

    #[test]
    fn says_when_the_set_folder_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        assert!(set_folder_there(dir.path()).is_ok());
        let err = set_folder_there(&dir.path().join("gone")).unwrap_err().to_string();
        assert!(err.contains("isn't there") && err.contains("gone"), "{err}");
    }

    #[test]
    fn keeps_the_last_lines() {
        assert_eq!(last_lines("a\nb\nc", 2), "b\nc");
        assert_eq!(last_lines("a", 6), "a");
        assert_eq!(last_lines("", 6), "");
    }

    /// A CLI that fills its stderr pipe before it closes stdout finishes,
    /// rather than waiting forever for stderr to be read.
    #[cfg(unix)]
    #[test]
    fn a_cli_writing_much_to_stderr_still_finishes() {
        let _children = GUARDED_CHILDREN.read().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let bin = fake_cli(
            dir.path(),
            "noisy",
            "cat > /dev/null\necho first\nhead -c 300000 /dev/zero | tr '\\0' x >&2\necho >&2\necho last",
        );
        let run = stream_lines(
            Command::new(&bin),
            &bin,
            "Noisy CLI",
            "x".repeat(300_000),
            Vec::new(),
            |lines: &mut Vec<String>, line| lines.push(line.to_string()),
            |lines, stderr| Ok((lines, stderr.len())),
        );
        let (lines, stderr) = futures::executor::block_on(run).unwrap();
        assert_eq!(lines, ["first", "last"]);
        assert_eq!(stderr, 300_001);
    }
}
