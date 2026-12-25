//! Running a command for a backend (`curl`, `mflux-generate`, `codex`) on a
//! thread of its own: its input on stdin, its output collected, and the
//! process, with whatever it started ([`Process`]), killed when the future
//! is dropped (canceled), the app quits or, with [`run_for`], when it
//! takes too long.

use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context as _, anyhow, bail};
use futures::channel::oneshot;

use crate::cli_process::{KillOnDrop, Process, last_lines};

/// Runs `command` with `input` on stdin; its stdout if it exits with 0,
/// else an error with the end of its stderr (and stdout, where HTTP error
/// bodies go with `curl --fail-with-body`).
pub async fn run(command: Command, input: Vec<u8>) -> anyhow::Result<Vec<u8>> {
    run_for(command, input, None).await
}

/// A process [`run_for`] stopped for taking too long, with what it wrote
/// to stdout until then (Codex's thread id, say).
#[derive(Debug)]
pub struct TimedOut {
    pub program: String,
    pub timeout: Duration,
    pub out: Vec<u8>,
}

impl std::fmt::Display for TimedOut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let seconds = self.timeout.as_secs();
        let limit =
            if seconds >= 120 && seconds % 60 == 0 { format!("{} min", seconds / 60) } else { format!("{seconds} s") };
        write!(f, "{} took longer than {limit} and was stopped", self.program)
    }
}

impl std::error::Error for TimedOut {}

/// [`run`], killing the process if it runs longer than `timeout` (a
/// [`TimedOut`] error).
pub async fn run_for(mut command: Command, input: Vec<u8>, timeout: Option<Duration>) -> anyhow::Result<Vec<u8>> {
    let program = command.get_program().to_string_lossy().into_owned();
    let mut process = Process::spawn(&mut command).with_context(|| format!("couldn't start {program}"))?;
    let (mut stdin, mut stdout, mut stderr) = process.pipes();
    let child = Arc::new(Mutex::new(Some(process)));
    let guard = KillOnDrop::new(child.clone());
    let finished = Arc::new(AtomicBool::new(false));
    let timed_out = Arc::new(AtomicBool::new(false));
    if let Some(timeout) = timeout {
        let (child, finished, timed_out) = (child.clone(), finished.clone(), timed_out.clone());
        std::thread::Builder::new().name("art-timeout".into()).spawn(move || {
            let deadline = Instant::now() + timeout;
            while !finished.load(Ordering::Relaxed) {
                if Instant::now() >= deadline {
                    // Killed, not taken: the reader still waits for it.
                    if let Some(process) = child.lock().ok().as_mut().and_then(|child| child.as_mut()) {
                        timed_out.store(true, Ordering::Relaxed);
                        process.kill();
                    }
                    return;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        })?;
    }
    let (done_tx, done_rx) = oneshot::channel();
    let name = program.clone();
    std::thread::Builder::new().name("art-process".into()).spawn(move || {
        let program = name;
        let result = (|| -> anyhow::Result<Vec<u8>> {
            // Write stdin on its own thread, so a large output can't block it.
            let writer = std::thread::spawn(move || {
                stdin.write_all(&input).ok();
            });
            let errors = std::thread::spawn(move || {
                let mut text = String::new();
                stderr.read_to_string(&mut text).ok();
                text
            });
            let mut out = Vec::new();
            stdout.read_to_end(&mut out)?;
            writer.join().ok();
            let errors = errors.join().unwrap_or_default();
            let status = child.lock().ok().and_then(|mut child| child.take()).map(Process::wait).transpose()?;
            match status {
                _ if timed_out.load(Ordering::Relaxed) => {
                    Err(TimedOut { program, timeout: timeout.unwrap_or_default(), out }.into())
                }
                Some(status) if status.success() => Ok(out),
                // Taken by the guard: canceled.
                None => bail!("{program} was stopped"),
                Some(status) => {
                    let body = String::from_utf8_lossy(&out);
                    let detail = [errors.trim(), body.trim()]
                        .into_iter()
                        .filter(|text| !text.is_empty())
                        .collect::<Vec<_>>()
                        .join("\n");
                    bail!("{program} failed ({status}): {}", last_lines(&detail, 6))
                }
            }
        })();
        finished.store(true, Ordering::Relaxed);
        done_tx.send(result).ok();
    })?;
    let result = done_rx.await.map_err(|_| anyhow!("the {program} thread stopped"))?;
    drop(guard);
    result
}

/// A file under the system's temporary folder, deleted when dropped.
pub struct TempFile(pub PathBuf);

impl TempFile {
    pub fn new(suffix: &str) -> Self {
        static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let name = format!("mtg-art-{}-{n}{suffix}", std::process::id());
        TempFile(std::env::temp_dir().join(name))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        std::fs::remove_file(&self.0).ok();
    }
}

/// `curl` posting `body` (JSON, from a temporary file) to `url` with
/// `headers`; the answer's body if its status is 2xx, else an error with
/// the API's message. The headers go in on stdin (`-H @-`), so an API key
/// never shows in the process list.
pub async fn post_json(url: &str, headers: &[String], body: &serde_json::Value) -> anyhow::Result<Vec<u8>> {
    let file = TempFile::new(".json");
    std::fs::write(file.path(), serde_json::to_vec(body)?)?;
    let mut command = card::platform::command("curl");
    command
        .args(["-sS", "--max-time", "300", "-w", "\n%{http_code}", "-X", "POST", "-H", "@-"])
        .arg("--data-binary")
        .arg(format!("@{}", file.path().display()))
        .arg(url);
    let mut input = headers.join("\n");
    input.push_str("\nContent-Type: application/json\n");
    let out = run(command, input.into_bytes()).await;
    drop(file);
    let (status, body) = split_status(&out?)?;
    if !(200..300).contains(&status) {
        bail!("HTTP {status}: {}", api_message(&body));
    }
    Ok(body)
}

/// `curl` posting a multipart form to `url` with `headers` (on stdin, as
/// [`post_json`]): `fields` as text (each from a temporary file, so long
/// prompts and quotes need no escaping) and `files` as `name=@path`.
pub async fn post_form(
    url: &str,
    headers: &[String],
    fields: &[(&str, String)],
    files: &[(&str, &Path)],
) -> anyhow::Result<Vec<u8>> {
    let mut command = card::platform::command("curl");
    command.args(["-sS", "--max-time", "300", "-w", "\n%{http_code}", "-H", "@-"]);
    let mut temps = Vec::new();
    for (name, value) in fields {
        let file = TempFile::new(".txt");
        std::fs::write(file.path(), value)?;
        command.arg("-F").arg(format!("{name}=<{}", file.path().display()));
        temps.push(file);
    }
    for (name, path) in files {
        command.arg("-F").arg(format!("{name}=@{}", path.display()));
    }
    command.arg(url);
    let out = run(command, format!("{}\n", headers.join("\n")).into_bytes()).await;
    drop(temps);
    let (status, body) = split_status(&out?)?;
    if !(200..300).contains(&status) {
        bail!("HTTP {status}: {}", api_message(&body));
    }
    Ok(body)
}

/// The body and the status `-w "\n%{http_code}"` put after it.
fn split_status(out: &[u8]) -> anyhow::Result<(u16, Vec<u8>)> {
    let at = out.iter().rposition(|&b| b == b'\n').ok_or_else(|| anyhow!("no HTTP status"))?;
    let status = std::str::from_utf8(&out[at + 1..])?.trim().parse()?;
    Ok((status, out[..at].to_vec()))
}

/// The message in an API's error body: OpenAI's `error.message`, fal's
/// `detail` (a string or a list of `{msg}`), or the start of the body.
pub fn api_message(body: &[u8]) -> String {
    let text = String::from_utf8_lossy(body);
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return text.chars().take(300).collect::<String>().trim().to_string();
    };
    let detail = &value["detail"];
    value["error"]["message"]
        .as_str()
        .or_else(|| value["error"].as_str())
        .or_else(|| value["message"].as_str())
        .or_else(|| detail.as_str())
        .map(String::from)
        .or_else(|| {
            let messages: Vec<&str> = detail.as_array()?.iter().filter_map(|d| d["msg"].as_str()).collect();
            (!messages.is_empty()).then(|| messages.join("; "))
        })
        .unwrap_or_else(|| text.chars().take(300).collect())
}

/// `curl` fetching `url`.
pub async fn get(url: &str) -> anyhow::Result<Vec<u8>> {
    let mut command = card::platform::command("curl");
    command.args(["-sS", "--fail", "--max-time", "120", "-L"]).arg(url);
    run(command, Vec::new()).await
}

#[cfg(test)]
mod tests {
    use super::*;

    // These two run `cat`, `sh` and `sleep`, which Windows lacks.
    #[test]
    #[cfg(unix)]
    fn collects_output_and_reports_failures() {
        let _children = crate::cli_process::tests::GUARDED_CHILDREN.read().unwrap_or_else(|e| e.into_inner());
        let out = futures::executor::block_on(run(Command::new("cat"), b"hello".to_vec())).unwrap();
        assert_eq!(out, b"hello");
        let mut failing = Command::new("sh");
        failing.args(["-c", "echo oops >&2; exit 3"]);
        let err = futures::executor::block_on(run(failing, Vec::new())).unwrap_err();
        assert!(err.to_string().contains("oops"), "{err}");
    }

    #[test]
    #[cfg(unix)]
    fn kills_what_runs_too_long() {
        let _children = crate::cli_process::tests::GUARDED_CHILDREN.read().unwrap_or_else(|e| e.into_inner());
        let mut slow = Command::new("sh");
        slow.args(["-c", "echo started; exec sleep 10"]);
        let started = Instant::now();
        let err = futures::executor::block_on(run_for(slow, Vec::new(), Some(Duration::from_millis(300)))).unwrap_err();
        assert!(err.to_string().contains("took longer"), "{err}");
        assert!(started.elapsed() < Duration::from_secs(5));
        let timed_out = err.downcast_ref::<TimedOut>().expect("a TimedOut");
        assert_eq!(timed_out.out, b"started\n", "what it wrote before it was stopped");
    }

    /// A fake CLI that starts a process of its own (as npm's `node
    /// codex.js` starts the real `codex`), which says its id in `pid`, then
    /// writes `late` after 6 s unless it is killed; the CLI waits for it.
    #[cfg(unix)]
    fn cli_with_a_child(dir: &Path) -> Command {
        let (pid, late) = (dir.join("pid"), dir.join("late"));
        let body = format!(
            "sh -c 'echo $$ > \"$0\"; sleep 6; echo late > \"$1\"' '{}' '{}' &\necho started\nwait",
            pid.display(),
            late.display()
        );
        Command::new(crate::cli_process::tests::fake_cli(dir, "cli", &body))
    }

    /// The id in `path`, once the CLI's own process has written it.
    #[cfg(unix)]
    fn pid_in(path: &Path) -> i32 {
        let started = Instant::now();
        loop {
            if let Some(pid) = std::fs::read_to_string(path).ok().and_then(|text| text.trim().parse().ok()) {
                return pid;
            }
            assert!(started.elapsed() < Duration::from_secs(20), "the CLI's own process didn't start");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// The CLI's own process `pid` was killed with it: it never writes
    /// `late`. Checked once it is gone, or (killed, but not yet reaped by
    /// the system) once it would have written.
    #[cfg(unix)]
    fn assert_killed_with_the_cli(pid: i32, dir: &Path) {
        let deadline = Instant::now() + Duration::from_secs(7);
        // SAFETY: signal 0 only asks whether the process is there.
        while Instant::now() < deadline && unsafe { libc::kill(pid, 0) } == 0 {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!dir.join("late").exists(), "what the CLI started went on after it was killed");
    }

    #[test]
    #[cfg(unix)]
    fn dropping_the_answer_kills_what_the_cli_started() {
        let _children = crate::cli_process::tests::GUARDED_CHILDREN.read().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let mut answer = Box::pin(run(cli_with_a_child(dir.path()), Vec::new()));
        assert!(futures::FutureExt::now_or_never(&mut answer).is_none(), "still running");
        let pid = pid_in(&dir.path().join("pid"));
        drop(answer);
        assert_killed_with_the_cli(pid, dir.path());
    }

    #[test]
    #[cfg(unix)]
    fn a_timeout_kills_what_the_cli_started() {
        let _children = crate::cli_process::tests::GUARDED_CHILDREN.read().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let started = Instant::now();
        let answer = run_for(cli_with_a_child(dir.path()), Vec::new(), Some(Duration::from_secs(2)));
        let err = futures::executor::block_on(answer).unwrap_err();
        let timed_out = err.downcast_ref::<TimedOut>().expect("a TimedOut");
        assert_eq!(timed_out.out, b"started\n");
        // Its output closed with it, rather than when its child was done.
        assert!(started.elapsed() < Duration::from_secs(5), "took {:?}", started.elapsed());
        assert_killed_with_the_cli(pid_in(&dir.path().join("pid")), dir.path());
    }

    #[test]
    #[cfg(unix)]
    fn quitting_kills_what_the_cli_started() {
        let _alone = crate::cli_process::tests::GUARDED_CHILDREN.write().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let command = cli_with_a_child(dir.path());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(futures::executor::block_on(run(command, Vec::new()))).ok());
        let pid = pid_in(&dir.path().join("pid"));
        let killed = Instant::now();
        // Again, should the CLI be quicker to start its child than `run` to
        // guard it.
        let result = loop {
            crate::cli_process::kill_all();
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(result) => break result,
                Err(_) => assert!(killed.elapsed() < Duration::from_secs(4), "the answer never came back"),
            }
        };
        let err = result.unwrap_err();
        assert!(err.to_string().contains("was stopped"), "{err}");
        assert_killed_with_the_cli(pid, dir.path());
    }

    /// Ctrl-C in the terminal running the app: the CLI, in a group of its
    /// own, doesn't get it, so the app, ended by it, kills it first. This
    /// test binary plays the app ([`ended_by_ctrl_c`]).
    #[test]
    #[cfg(unix)]
    fn ctrl_c_kills_what_the_cli_started() {
        use std::os::unix::process::ExitStatusExt as _;
        let dir = tempfile::tempdir().unwrap();
        let app = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "art::process::tests::ended_by_ctrl_c", "--ignored", "--test-threads=1"])
            .env("CLI_PROCESS_TEST_CTRL_C", dir.path())
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        assert_eq!(app.signal(), Some(libc::SIGINT), "{app:?}");
        assert_killed_with_the_cli(pid_in(&dir.path().join("pid")), dir.path());
    }

    /// The app in [`ctrl_c_kills_what_the_cli_started`]: runs the CLI and
    /// gets Ctrl-C, the answer still waiting (not dropped).
    #[test]
    #[cfg(unix)]
    #[ignore = "run by ctrl_c_kills_what_the_cli_started"]
    fn ended_by_ctrl_c() {
        let Some(dir) = std::env::var_os("CLI_PROCESS_TEST_CTRL_C").map(PathBuf::from) else { return };
        let mut answer = Box::pin(run(cli_with_a_child(&dir), Vec::new()));
        assert!(futures::FutureExt::now_or_never(&mut answer).is_none(), "still running");
        pid_in(&dir.join("pid"));
        std::mem::forget(answer);
        // SAFETY: a plain system call.
        unsafe { libc::raise(libc::SIGINT) };
        std::thread::sleep(Duration::from_secs(10));
    }

    #[test]
    fn says_a_long_limit_in_minutes() {
        let stopped =
            |seconds| TimedOut { program: "codex".into(), timeout: Duration::from_secs(seconds), out: Vec::new() };
        assert_eq!(stopped(1200).to_string(), "codex took longer than 20 min and was stopped");
        assert_eq!(stopped(90).to_string(), "codex took longer than 90 s and was stopped");
    }

    #[test]
    fn reads_statuses_and_api_messages() {
        let (status, body) = split_status(b"{\"a\": 1}\n201").unwrap();
        assert_eq!((status, body.as_slice()), (201, b"{\"a\": 1}".as_slice()));
        assert_eq!(api_message(br#"{"error": {"message": "Incorrect API key"}}"#), "Incorrect API key");
        assert_eq!(api_message(br#"{"detail": "Unauthorized"}"#), "Unauthorized");
        assert_eq!(api_message(br#"{"detail": [{"msg": "bad size"}]}"#), "bad size");
        assert_eq!(api_message(b"Bad gateway"), "Bad gateway");
    }

    #[test]
    fn temp_files_go_away() {
        let file = TempFile::new(".txt");
        std::fs::write(file.path(), "x").unwrap();
        let path = file.path().to_path_buf();
        drop(file);
        assert!(!path.exists());
    }
}
