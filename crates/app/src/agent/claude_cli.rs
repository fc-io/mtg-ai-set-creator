//! A backend that asks the locally installed, already signed-in Claude
//! Code CLI: `claude -p --output-format stream-json` with every tool turned
//! off, run in the project folder. The prompt ([`super::prompt`]) holds the
//! set, its cards and the open card; the answer's text streams into the
//! panel, and its ```actions block ([`super::actions`]) becomes the
//! [`AgentAction`](super::AgentAction)s the workspace carries out. The CLI
//! itself never writes a file.
//!
//! The Claude model setting picks the model (default `sonnet`), the
//! reasoning effort setting `--effort` (default: none passed, Claude's
//! own), the claude executable setting the executable
//! (`MTG_CLAUDE_MODEL`, `MTG_REASONING_EFFORT`, `MTG_CLAUDE_BIN`;
//! [`crate::settings`]).

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::{Arc, Mutex, Weak};

use anyhow::{Context as _, anyhow, bail};
use futures::FutureExt as _;
use futures::channel::{mpsc::UnboundedSender, oneshot};
use futures::future::BoxFuture;
use serde_json::Value;

use super::{AgentBackend, AgentReply, AgentRequest, actions, prompt};

/// Where `claude` is often installed, for when the app is started from
/// Finder or a Linux app menu with a short `PATH` (`~/.local/bin` is where
/// the Linux installers put it).
const KNOWN_PLACES: [&str; 4] =
    ["/opt/homebrew/bin/claude", "/usr/local/bin/claude", "~/.claude/local/claude", "~/.local/bin/claude"];

pub struct ClaudeCliBackend {
    bin: PathBuf,
    model: String,
    /// `--effort`; `None`: Claude's default.
    effort: Option<String>,
    name: String,
}

impl ClaudeCliBackend {
    /// The backend, if a `claude` executable can be found.
    pub fn detect() -> Option<Self> {
        Self::with_model(None, Some(super::models::effort_setting()))
    }

    /// The backend with `model` (`None`: the Claude model setting) and
    /// reasoning `effort` (`None` or empty: Claude's default), if a
    /// `claude` executable can be found. A `claude` too old for `--effort`
    /// ([`super::models::Available::claude_effort`]) gets none.
    pub fn with_model(model: Option<String>, effort: Option<String>) -> Option<Self> {
        let bin = find_claude()?;
        let model = model.unwrap_or_else(|| crate::settings::get(crate::settings::Key::ClaudeModel));
        let supported = super::models::cached().is_none_or(|found| found.claude_effort);
        let effort = effort.filter(|effort| !effort.is_empty() && supported);
        let mut name = format!("Claude CLI · {model}");
        if let Some(effort) = &effort {
            name.push_str(&format!(" · {effort}"));
        }
        Some(Self { name, bin, model, effort })
    }
}

pub(crate) fn find_claude() -> Option<PathBuf> {
    crate::find_bin::find(crate::settings::Key::ClaudeBin, "claude", &KNOWN_PLACES)
}

impl AgentBackend for ClaudeCliBackend {
    fn name(&self) -> &str {
        &self.name
    }

    fn reply(&self, request: AgentRequest) -> BoxFuture<'static, anyhow::Result<AgentReply>> {
        let bin = self.bin.clone();
        let model = self.model.clone();
        let effort = self.effort.clone();
        async move {
            let AgentRequest { context, message, history, stream } = request;
            let input = prompt::user_prompt(&context, &history, &message);
            let answer = run(&bin, &model, effort.as_deref(), &context.root, input, stream).await?;
            Ok(actions::parse_reply(&context, &answer))
        }
        .boxed()
    }
}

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

/// The command line, without the prompt (which goes on stdin): `effort`
/// only when one is picked.
fn args(model: &str, effort: Option<&str>) -> Vec<String> {
    let mut args: Vec<String> = [
        "-p",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        "--model",
        model,
        // AI prompt: agent-system
        "--system-prompt",
        prompt::SYSTEM_PROMPT,
        // No tools at all: the app applies the answer's actions.
        "--tools",
        "",
        // Nothing from the user's or the project's settings, no MCP
        // servers, no skills, no saved session.
        "--setting-sources",
        "",
        "--strict-mcp-config",
        "--disable-slash-commands",
        "--no-session-persistence",
    ]
    .map(String::from)
    .into();
    if let Some(effort) = effort {
        args.push("--effort".into());
        args.push(effort.into());
    }
    args
}

/// Runs the CLI on `input` and returns the whole answer, sending its text
/// to `stream` as it arrives. The process runs on a thread of its own; the
/// future only waits for it.
async fn run(
    bin: &Path,
    model: &str,
    effort: Option<&str>,
    cwd: &Path,
    input: String,
    stream: Option<UnboundedSender<String>>,
) -> anyhow::Result<String> {
    set_folder_there(cwd)?;
    let mut child = crate::find_bin::command(bin)
        .args(args(model, effort))
        .current_dir(cwd)
        .env_remove("CLAUDECODE")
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
    std::thread::Builder::new().name("claude-cli".into()).spawn(move || {
        let result = (|| {
            stdin.write_all(input.as_bytes())?;
            drop(stdin);
            let mut answer = String::new();
            let mut result = None;
            for line in BufReader::new(stdout).lines() {
                let Ok(event) = serde_json::from_str::<Value>(&line?) else {
                    continue;
                };
                if let Some(delta) = text_delta(&event) {
                    answer.push_str(delta);
                    if let Some(stream) = &stream {
                        stream.unbounded_send(delta.to_string()).ok();
                    }
                }
                if event["type"] == "result" {
                    result = Some(event);
                }
            }
            let mut errors = String::new();
            stderr.read_to_string(&mut errors).ok();
            if let Some(mut child) = child.lock().ok().and_then(|mut child| child.take()) {
                child.wait().ok();
            }
            finish(answer, result, &errors)
        })();
        done_tx.send(result).ok();
    })?;
    let answer = done_rx.await.map_err(|_| anyhow!("the Claude CLI thread stopped"))?;
    drop(guard);
    answer
}

/// The text in a streamed `content_block_delta` event.
fn text_delta(event: &Value) -> Option<&str> {
    if event["type"] != "stream_event" {
        return None;
    }
    let inner = &event["event"];
    (inner["type"] == "content_block_delta" && inner["delta"]["type"] == "text_delta")
        .then(|| inner["delta"]["text"].as_str())
        .flatten()
}

/// The answer from the streamed text and the final `result` event.
fn finish(streamed: String, result: Option<Value>, stderr: &str) -> anyhow::Result<String> {
    let Some(result) = result else {
        let stderr = stderr.trim();
        if stderr.is_empty() {
            bail!("the Claude CLI stopped without an answer");
        }
        bail!("the Claude CLI failed: {}", last_lines(stderr, 6));
    };
    let text = result["result"].as_str().unwrap_or_default().to_string();
    if result["is_error"].as_bool().unwrap_or(false) {
        let text = if text.is_empty() { result["subtype"].to_string() } else { text };
        bail!("Claude: {text}");
    }
    // The result holds the last message only; prefer it, it is complete.
    Ok(if text.is_empty() { streamed } else { text })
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[cfg(unix)]
    use std::process::Command;

    #[cfg(unix)]
    #[test]
    fn quitting_kills_the_guarded_children() {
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
    fn reads_text_deltas() {
        let event = json!({"type": "stream_event", "event": {"type": "content_block_delta", "delta": {"type": "text_delta", "text": "Hi"}}});
        assert_eq!(text_delta(&event), Some("Hi"));
        assert_eq!(text_delta(&json!({"type": "assistant"})), None);
    }

    #[test]
    fn finishes_with_the_result_or_an_error() {
        let ok = json!({"type": "result", "is_error": false, "result": "Done"});
        assert_eq!(finish("Do".into(), Some(ok), "").unwrap(), "Done");
        let err = json!({"type": "result", "is_error": true, "result": "Not logged in"});
        assert!(finish(String::new(), Some(err), "").unwrap_err().to_string().contains("Not logged in"));
        assert!(finish(String::new(), None, "boom").unwrap_err().to_string().contains("boom"));
    }

    #[test]
    fn says_when_the_set_folder_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        assert!(set_folder_there(dir.path()).is_ok());
        let gone = dir.path().join("gone");
        let err = set_folder_there(&gone).unwrap_err().to_string();
        assert!(err.contains("isn't there") && err.contains("gone"), "{err}");
        let reply = futures::executor::block_on(run(Path::new("/bin/sh"), "sonnet", None, &gone, String::new(), None));
        assert!(reply.unwrap_err().to_string().contains("isn't there"));
    }

    #[test]
    fn passes_the_effort_only_when_picked() {
        let plain = args("opus", None);
        assert!(plain.windows(2).any(|pair| pair == ["--model", "opus"]));
        assert!(!plain.iter().any(|arg| arg == "--effort"));
        let high = args("opus", Some("high"));
        assert!(high.windows(2).any(|pair| pair == ["--effort", "high"]), "{high:?}");
    }
}
