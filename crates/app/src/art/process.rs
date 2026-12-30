//! Running a command for a backend (`curl`, `mflux-generate`, `codex`) on a
//! thread of its own: its input on stdin, its output collected, and the
//! process, with whatever it started, killed when the future is dropped
//! (canceled), the app quits or, with [`run_for`], when it takes too long
//! ([`KillOnDrop`]).

use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use anyhow::{anyhow, bail};
use futures::channel::oneshot;

use crate::cli_process::{Ended, KillOnDrop, Pipes, last_lines};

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
        let limit = if seconds >= 120 && seconds.is_multiple_of(60) {
            format!("{} min", seconds / 60)
        } else {
            format!("{seconds} s")
        };
        write!(f, "{} took longer than {limit} and was stopped", self.program)
    }
}

impl std::error::Error for TimedOut {}

/// A process that exited with an error, with what it wrote to stdout
/// (Codex's events, which say why).
#[derive(Debug)]
pub struct Failed {
    message: String,
    pub out: Vec<u8>,
}

impl std::fmt::Display for Failed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Failed {}

/// An API that wouldn't draw what it was asked, over its content rules,
/// with its own reason ([`readable`]).
#[derive(Debug)]
pub struct Refused(pub String);

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "refused to make this image: {}", self.0)
    }
}

impl std::error::Error for Refused {}

/// [`run`], killing the process if it runs longer than `timeout`, its
/// exit included (a [`TimedOut`] error).
pub async fn run_for(mut command: Command, input: Vec<u8>, timeout: Option<Duration>) -> anyhow::Result<Vec<u8>> {
    let program = command.get_program().to_string_lossy().into_owned();
    let (guard, Pipes { mut stdin, mut stdout, mut stderr }) = KillOnDrop::start(&mut command, timeout, &program)?;
    let running = guard.running();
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
            match running.wait()? {
                Ended::TimedOut => Err(TimedOut { program, timeout: timeout.unwrap_or_default(), out }.into()),
                Ended::Exited(status) if status.success() => Ok(out),
                Ended::Stopped => bail!("{program} was stopped"),
                Ended::Exited(status) => {
                    let body = String::from_utf8_lossy(&out);
                    let detail = [errors.trim(), body.trim()]
                        .into_iter()
                        .filter(|text| !text.is_empty())
                        .collect::<Vec<_>>()
                        .join("\n");
                    let message = format!("{program} failed ({status}): {}", last_lines(&detail, 6));
                    Err(Failed { message, out }.into())
                }
            }
        })();
        done_tx.send(result).ok();
    })?;
    let result = done_rx.await.map_err(|_| anyhow!("the {program} thread stopped"))?;
    drop(guard);
    result
}

/// What a [`TempFile`]'s name starts with, before the app's process id.
pub const TEMP_PREFIX: &str = "mtg-art-";

/// A file under the system's temporary folder, deleted when dropped.
pub struct TempFile(pub PathBuf);

impl TempFile {
    pub fn new(suffix: &str) -> Self {
        static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let name = format!("{TEMP_PREFIX}{}-{n}{suffix}", std::process::id());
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
        return Err(http_error(status, &body));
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
        return Err(http_error(status, &body));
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

/// The error of an answer whose status isn't 2xx: a [`Refused`] when its
/// code says the content was the reason.
fn http_error(status: u16, body: &[u8]) -> anyhow::Error {
    let message = api_message(body);
    let value: serde_json::Value = serde_json::from_slice(body).unwrap_or_default();
    match value["error"]["code"].as_str() {
        Some("moderation_blocked" | "content_policy_violation") => Refused(readable(&message)).into(),
        _ => anyhow!("HTTP {status}: {message}"),
    }
}

/// The most characters of [`readable`].
const REASON_LIMIT: usize = 300;

/// A provider's reason, to show: on one line, without OpenAI's "contact us
/// … request ID …" sentence, its `safety_violations=[…]` in words, and cut
/// at [`REASON_LIMIT`] characters.
pub fn readable(reason: &str) -> String {
    let mut text = reason.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some(at) = text.find("If you believe this is an error") {
        let after = text[at..].find(". ").map(|end| text[at + end + 2..].to_string()).unwrap_or_default();
        text = format!("{}{after}", &text[..at]).trim_end().to_string();
    }
    if let Some((before, rest)) = text.split_once("safety_violations=[")
        && let Some((kinds, after)) = rest.split_once(']')
    {
        text = format!("{before}Reason: {}{after}", kinds.replace('_', " "));
    }
    match text.char_indices().nth(REASON_LIMIT) {
        Some((cut, _)) => format!("{}…", text[..cut].trim_end()),
        None => text,
    }
}

/// `curl` fetching `url`.
pub async fn get(url: &str) -> anyhow::Result<Vec<u8>> {
    let mut command = card::platform::command("curl");
    command.args(["-sS", "--fail", "--max-time", "120", "-L"]).arg(url);
    run(command, Vec::new()).await
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_refusal_gives_the_providers_reason_readably() {
        let body = br#"{"error": {"code": "moderation_blocked", "message": "Your request was rejected by the safety system. If you believe this is an error, contact us at help.openai.com and include the request ID req_0a1b. safety_violations=[sexual]."}}"#;
        let err = http_error(400, body);
        assert!(err.is::<Refused>());
        assert_eq!(
            err.to_string(),
            "refused to make this image: Your request was rejected by the safety system. Reason: sexual."
        );
        let other = http_error(429, br#"{"error": {"code": "rate_limit_exceeded", "message": "Slow down"}}"#);
        assert!(!other.is::<Refused>());
        assert_eq!(other.to_string(), "HTTP 429: Slow down");
        assert_eq!(readable("No.\n If you believe this is an error, contact us."), "No.");
        let long = readable(&"å ".repeat(500));
        assert!(long.ends_with('…') && long.chars().count() <= REASON_LIMIT + 1, "{long}");
    }

    #[cfg(unix)]
    use std::time::Instant;

    use super::*;
    #[cfg(unix)]
    use crate::cli_process::tests::{assert_killed_with_the_cli, cli_closing_its_output, pid_in, wait_for};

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

    /// The time limit covers the whole run: a CLI that closed its output
    /// but hasn't exited is stopped at the limit too.
    #[test]
    #[cfg(unix)]
    fn a_limit_stops_a_cli_that_closed_its_output() {
        let _children = crate::cli_process::tests::GUARDED_CHILDREN.read().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let started = Instant::now();
        let answer =
            run_for(Command::new(cli_closing_its_output(dir.path())), Vec::new(), Some(Duration::from_secs(2)));
        let err = futures::executor::block_on(answer).unwrap_err();
        let timed_out = err.downcast_ref::<TimedOut>().expect("a TimedOut");
        assert_eq!(timed_out.out, b"started\n");
        assert!(started.elapsed() < Duration::from_secs(4), "took {:?}", started.elapsed());
        assert_killed_with_the_cli(pid_in(&dir.path().join("pid")), dir.path());
    }

    /// Quitting kills a CLI that closed its output but hasn't exited.
    #[test]
    #[cfg(unix)]
    fn quitting_kills_a_cli_that_closed_its_output() {
        let _alone = crate::cli_process::tests::GUARDED_CHILDREN.write().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let command = Command::new(cli_closing_its_output(dir.path()));
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(futures::executor::block_on(run(command, Vec::new()))).ok());
        // Its output closed a second ago: the answer waits for it to exit.
        wait_for(&dir.path().join("waiting"));
        crate::cli_process::kill_all();
        let result = rx.recv_timeout(Duration::from_secs(2)).expect("the answer never came back");
        let err = result.unwrap_err();
        assert!(err.to_string().contains("was stopped"), "{err}");
        assert_killed_with_the_cli(pid_in(&dir.path().join("pid")), dir.path());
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
