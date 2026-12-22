//! Running a command for a backend (`curl`, `mflux-generate`, `codex`) on a
//! thread of its own: its input on stdin, its output collected, and the
//! process killed when the future is dropped (cancelled) or, with
//! [`run_for`], when it takes too long.

use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context as _, anyhow, bail};
use futures::channel::oneshot;

use crate::agent::claude_cli::{KillOnDrop, last_lines};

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
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("couldn't start {program}"))?;
    let mut stdin = child.stdin.take().expect("piped stdin");
    let mut stdout = child.stdout.take().expect("piped stdout");
    let mut stderr = child.stderr.take().expect("piped stderr");
    let child = Arc::new(Mutex::new(Some(child)));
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
                    if let Some(child) = child.lock().ok().as_mut().and_then(|child| child.as_mut()) {
                        timed_out.store(true, Ordering::Relaxed);
                        child.kill().ok();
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
            let status =
                child.lock().ok().and_then(|mut child| child.take()).map(|mut child| child.wait()).transpose()?;
            match status {
                _ if timed_out.load(Ordering::Relaxed) => {
                    Err(TimedOut { program, timeout: timeout.unwrap_or_default(), out }.into())
                }
                Some(status) if status.success() => Ok(out),
                // Taken by the guard: cancelled.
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
        let _children = crate::agent::claude_cli::tests::GUARDED_CHILDREN.read().unwrap_or_else(|e| e.into_inner());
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
        let _children = crate::agent::claude_cli::tests::GUARDED_CHILDREN.read().unwrap_or_else(|e| e.into_inner());
        let mut slow = Command::new("sh");
        slow.args(["-c", "echo started; exec sleep 30"]);
        let started = Instant::now();
        let err = futures::executor::block_on(run_for(slow, Vec::new(), Some(Duration::from_millis(300)))).unwrap_err();
        assert!(err.to_string().contains("took longer"), "{err}");
        assert!(started.elapsed() < Duration::from_secs(5));
        let timed_out = err.downcast_ref::<TimedOut>().expect("a TimedOut");
        assert_eq!(timed_out.out, b"started\n", "what it wrote before it was stopped");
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
