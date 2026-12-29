//! A backend that asks the locally installed, already signed-in Claude
//! Code CLI: `claude -p --output-format stream-json` with every tool turned
//! off, run in the project folder. The prompt ([`super::prompt`]) holds the
//! set, its cards and the open card; the answer's text streams into the
//! panel, and its ```actions block ([`super::actions`]) becomes the
//! [`AgentAction`](super::AgentAction)s the workspace carries out. The CLI
//! itself never writes a file.
//!
//! Each chat has a session of its own ([`super::session`]): its first
//! message starts one with `--session-id <a new UUID>`, later ones go on
//! with `--resume <it>`, every flag that isolates the run passed each time.
//! Requests without a chat or for a fresh value pass
//! `--no-session-persistence`, as every request did before.
//!
//! The Claude model setting picks the model (default `sonnet`), the
//! reasoning effort setting `--effort` (default: none passed, Claude's
//! own), the claude executable setting the executable
//! (`MTG_CLAUDE_MODEL`, `MTG_REASONING_EFFORT`, `MTG_CLAUDE_BIN`;
//! [`crate::settings`]).

use std::path::{Path, PathBuf};

use anyhow::bail;
use futures::FutureExt as _;
use futures::channel::mpsc::UnboundedSender;
use futures::future::BoxFuture;
use serde_json::Value;

pub use crate::cli_process::kill_all;
use crate::cli_process::{last_lines, set_folder_there, stream_lines};

use super::session::{Mode, SessionCli, Turn};
use super::{AgentBackend, AgentReply, AgentRequest};

/// Where `claude` is often installed, for when the app is started from
/// Finder or a Linux app menu with a short `PATH` (`~/.local/bin` is where
/// the Linux installers put it).
const KNOWN_PLACES: [&str; 4] =
    ["/opt/homebrew/bin/claude", "/usr/local/bin/claude", "~/.claude/local/claude", "~/.local/bin/claude"];

pub struct ClaudeCliBackend {
    cli: ClaudeRun,
    name: String,
}

/// How the backend runs `claude`.
#[derive(Clone)]
struct ClaudeRun {
    bin: PathBuf,
    model: String,
    /// `--effort`; `None`: Claude's default.
    effort: Option<String>,
    /// Give it the app's read-only tools ([`super::tools`]).
    tools: bool,
    /// In Constructed ([`super::play`]), with its instructions and the
    /// tools over the open format (its folder; "" for none).
    play: Option<String>,
    /// In Limited ([`super::limited`]), with its instructions and no tools:
    /// what they read has what the table hides.
    limited: bool,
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
        Some(Self {
            name,
            cli: ClaudeRun { bin, model, effort, tools: super::tools::enabled(), play: None, limited: false },
        })
    }
}

pub(crate) fn find_claude() -> Option<PathBuf> {
    crate::find_bin::find(crate::settings::Key::ClaudeBin, "claude", &KNOWN_PLACES)
}

impl ClaudeCliBackend {
    /// With the app's read-only tools or without, whatever the setting says.
    pub fn with_tools(mut self, tools: bool) -> Self {
        self.cli.tools = tools;
        self
    }
}

impl AgentBackend for ClaudeCliBackend {
    fn name(&self) -> &str {
        &self.name
    }

    fn reply(&self, request: AgentRequest) -> BoxFuture<'static, anyhow::Result<AgentReply>> {
        let mut cli = self.cli.clone();
        // No effort picked: the one the request's kind asks for, if any.
        if cli.effort.is_none() && super::models::cached().is_none_or(|found| found.claude_effort) {
            cli.effort = super::request_kind::effort_for(&request.context, &request.message).map(String::from);
        }
        cli.play = request.context.play.as_ref().map(|play| play.collection.clone().unwrap_or_default());
        cli.limited = request.context.limited.is_some();
        cli.tools &= !cli.limited;
        async move { super::session::reply(&cli, request).await }.boxed()
    }

    fn wants_examples(&self) -> bool {
        true
    }
}

impl SessionCli for ClaudeRun {
    fn kind(&self) -> &'static str {
        "claude"
    }

    fn label(&self) -> &'static str {
        "Claude"
    }

    fn instructions(&self) -> String {
        system_prompt(self.play.is_some(), self.limited, self.tools)
    }

    fn reads_files(&self) -> bool {
        false
    }

    fn run(
        &self,
        cwd: &Path,
        mode: Mode,
        input: String,
        stream: Option<UnboundedSender<String>>,
    ) -> BoxFuture<'static, anyhow::Result<Turn>> {
        let ClaudeRun { bin, model, effort, tools, play, limited } = self.clone();
        let cwd = cwd.to_path_buf();
        async move {
            let server = tools.then(|| super::tools::Server::for_request(&cwd, play.as_deref())).flatten();
            let options = Options {
                model: &model,
                effort: effort.as_deref(),
                tools: server.as_ref(),
                play: play.is_some(),
                limited,
            };
            run(&bin, options, &mode, &cwd, input, stream).await
        }
        .boxed()
    }
}

/// A new session's id: a version 4 UUID, from the time, the process, a
/// count and the standard library's random hash keys.
pub(crate) fn new_session_id() -> String {
    use std::hash::{BuildHasher as _, Hasher as _};
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let mut random = std::collections::hash_map::RandomState::new().build_hasher();
    random.write_u64(COUNT.fetch_add(1, Ordering::Relaxed));
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let mut hasher = blake3::Hasher::new();
    hasher.update(&nanos.to_le_bytes());
    hasher.update(&std::process::id().to_le_bytes());
    hasher.update(&random.finish().to_le_bytes());
    let mut bytes: [u8; 16] = hasher.finalize().as_bytes()[..16].try_into().expect("16 bytes");
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..])
}

/// What a run asks with besides the prompt.
#[derive(Clone, Copy)]
struct Options<'a> {
    model: &'a str,
    /// `--effort`; `None`: Claude's default.
    effort: Option<&'a str>,
    /// The app's MCP server, when the agent has its tools.
    tools: Option<&'a super::tools::Server>,
    /// Constructed's ([`super::play`]).
    play: bool,
    /// Limited's ([`super::limited`]).
    limited: bool,
}

/// The instructions of a set's agent, Constructed's or Limited's.
fn system_prompt(play: bool, limited: bool, tools: bool) -> String {
    match (play, limited) {
        (_, true) => super::limited::system_prompt(),
        (true, _) => super::play::system_prompt(tools),
        _ => super::tools::system_prompt(tools),
    }
}

impl<'a> Options<'a> {
    #[cfg(test)]
    fn plain(model: &'a str, effort: Option<&'a str>) -> Self {
        Self { model, effort, tools: None, play: false, limited: false }
    }
}

/// The command line, without the prompt (which goes on stdin): `effort`
/// only when one is picked; for [`Mode::New`], `--session-id new_id`;
/// with the tools, our MCP server and only its tools allowed.
fn args(options: Options, mode: &Mode, new_id: &str) -> Vec<String> {
    let Options { model, effort, tools, play, limited } = options;
    let system = system_prompt(play, limited, tools.is_some());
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
        &system,
        // No built-in tools: the app applies the answer's actions.
        "--tools",
        "",
        // Nothing from the user's or the project's settings, no MCP
        // servers, no skills.
        "--setting-sources",
        "",
        "--strict-mcp-config",
        "--disable-slash-commands",
    ]
    .map(String::from)
    .into();
    // Our read-only server, the only one (`--strict-mcp-config`), and only its tools.
    if let Some(server) = tools {
        args.extend(super::tools::claude_args(server));
    }
    // The chat's session, or none saved.
    match mode {
        Mode::OneShot => args.push("--no-session-persistence".into()),
        Mode::New => args.extend(["--session-id".into(), new_id.into()]),
        Mode::Resume(id) => args.extend(["--resume".into(), id.clone()]),
    }
    if let Some(effort) = effort {
        args.push("--effort".into());
        args.push(effort.into());
    }
    args
}

/// Runs the CLI on `input` as `mode` says and returns the whole answer
/// and its session, sending its text to `stream` as it arrives. The
/// process runs on a thread of its own; the future only waits for it.
async fn run(
    bin: &Path,
    options: Options<'_>,
    mode: &Mode,
    cwd: &Path,
    input: String,
    stream: Option<UnboundedSender<String>>,
) -> anyhow::Result<Turn> {
    set_folder_there(cwd)?;
    let new_id = new_session_id();
    let mut command = crate::find_bin::command(bin);
    command.args(args(options, mode, &new_id)).current_dir(cwd).env_remove("CLAUDECODE");
    let mode = mode.clone();
    let (model, effort, ran_bin) = (options.model.to_string(), options.effort.map(String::from), bin.to_path_buf());
    let on_line = move |events: &mut Events, line: &str| {
        if let Some(delta) = events.take(line)
            && let Some(stream) = &stream
        {
            stream.unbounded_send(delta).ok();
        }
    };
    let finish = move |mut events: Events, errors: &str| {
        let ran = std::mem::take(&mut events.seen).ran(&model, effort.as_deref(), &ran_bin);
        events.finish(&mode, new_id, errors).map(|turn| Turn { ran: Some(ran), ..turn })
    };
    stream_lines(command, bin, "Claude CLI", input, Events::default(), on_line, finish).await
}

/// What the stream-json events said so far.
#[derive(Default)]
struct Events {
    /// The answer's text, streamed.
    answer: String,
    /// The final `result` event.
    result: Option<Value>,
    /// The session id the events give (each has it; `system` `init` first).
    session: Option<String>,
    /// The model and version they name ([`super::ran`]).
    seen: super::ran::ClaudeSeen,
    /// The tool calls so far, for the status line ([`super::tools::Calls`]).
    calls: super::tools::Calls,
    /// A tool was called since the last text: the next text is a new
    /// message, a paragraph of its own.
    after_tool: bool,
}

impl Events {
    /// Takes in one line of output; returns the text to stream, if any.
    fn take(&mut self, line: &str) -> Option<String> {
        let event = serde_json::from_str::<Value>(line).ok()?;
        self.seen.take(&event);
        if let Some(id) = event["session_id"].as_str().filter(|id| !id.is_empty()) {
            self.session = Some(id.to_string());
        }
        if let Some(tool) = tool_use(&event) {
            self.after_tool = true;
            return self.calls.take(tool).map(|status| super::tools::status_chunk(&status));
        }
        let mut delta = text_delta(&event).map(str::to_string);
        if let Some(text) = delta.as_mut().filter(|_| self.after_tool) {
            self.after_tool = false;
            if !self.answer.is_empty() {
                text.insert_str(0, "\n\n");
            }
        }
        if let Some(delta) = &delta {
            self.answer.push_str(delta);
        }
        if event["type"] == "result" {
            self.result = Some(event);
        }
        delta
    }

    /// The answer, and the session it is in (`new_id` passed for a new
    /// one, when the events didn't say); a one-shot run's names none.
    fn finish(self, mode: &Mode, new_id: String, stderr: &str) -> anyhow::Result<Turn> {
        let usage = self.result.as_ref().and_then(super::ran::Usage::of_event);
        let answer = finish(self.answer, self.result, stderr)?;
        let session = match mode {
            Mode::OneShot => None,
            Mode::New => self.session.or(Some(new_id)),
            Mode::Resume(id) => self.session.or_else(|| Some(id.clone())),
        };
        Ok(Turn { answer, session, ran: None, usage })
    }
}

/// The tool a streamed `content_block_start` event starts calling.
fn tool_use(event: &Value) -> Option<&str> {
    let inner = &event["event"];
    (event["type"] == "stream_event"
        && inner["type"] == "content_block_start"
        && inner["content_block"]["type"] == "tool_use")
        .then(|| inner["content_block"]["name"].as_str())
        .flatten()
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
        // A failure before the model (a session that isn't there) has no
        // `result`, only `errors`.
        let errors: Vec<&str> = result["errors"]
            .as_array()
            .map(|errors| errors.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let text = match (text.is_empty(), errors.is_empty(), stderr.trim()) {
            (false, _, _) => text,
            (true, false, _) => errors.join("; "),
            (true, true, "") => result["subtype"].to_string(),
            (true, true, stderr) => last_lines(stderr, 6),
        };
        bail!("Claude: {text}");
    }
    // The result holds the last message only; prefer it, it is complete.
    Ok(if text.is_empty() { streamed } else { text })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[cfg(unix)]
    use crate::cli_process::tests::{GUARDED_CHILDREN, fake_cli};

    #[cfg(unix)]
    #[test]
    fn runs_the_cli_streams_its_text_and_reads_the_answer() {
        let _children = GUARDED_CHILDREN.read().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let bin = fake_cli(
            dir.path(),
            "claude",
            r#"case "$1" in --version) echo '9.9.9 (Claude Code)'; exit 0;; esac
cat > got-input.txt
echo '{"type":"system","subtype":"init","session_id":"s-1","model":"claude-test-1","claude_code_version":"9.9.9"}'
echo '{"type":"stream_event","session_id":"s-1","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"O"}}}'
echo 'not json'
echo '{"type":"stream_event","session_id":"s-1","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"K"}}}'
echo 'a warning' >&2
echo '{"type":"result","subtype":"success","is_error":false,"result":"OK","session_id":"s-1"}'"#,
        );
        let (tx, rx) = futures::channel::mpsc::unbounded();
        let run =
            run(&bin, Options::plain("sonnet", Some("high")), &Mode::New, dir.path(), "the prompt".into(), Some(tx));
        let turn = futures::executor::block_on(run).unwrap();
        assert_eq!(turn.answer, "OK");
        assert_eq!(turn.session.as_deref(), Some("s-1"));
        let ran = turn.ran.unwrap();
        assert_eq!(
            (ran.model.as_str(), ran.effort.as_str(), ran.tool.as_str()),
            ("claude-test-1", "high", "Claude Code 9.9.9")
        );
        let streamed: Vec<String> = futures::executor::block_on(futures::StreamExt::collect(rx));
        assert_eq!(streamed, ["O", "K"]);
        assert_eq!(std::fs::read_to_string(dir.path().join("got-input.txt")).unwrap(), "the prompt");
    }

    #[cfg(unix)]
    #[test]
    fn a_cli_that_fails_says_why() {
        let _children = GUARDED_CHILDREN.read().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let bin = fake_cli(
            dir.path(),
            "claude",
            "case \"$1\" in --version) exit 0;; esac\ncat > /dev/null\necho 'line 1' >&2\necho 'Not logged in' >&2\nexit 1",
        );
        let run = run(&bin, Options::plain("sonnet", None), &Mode::OneShot, dir.path(), "x".into(), None);
        let err = futures::executor::block_on(run).unwrap_err().to_string();
        assert_eq!(err, "the Claude CLI failed: line 1\nNot logged in");
        let missing = dir.path().join("no-such-claude");
        let run = super::run(&missing, Options::plain("sonnet", None), &Mode::OneShot, dir.path(), "x".into(), None);
        let err = futures::executor::block_on(run).unwrap_err().to_string();
        assert!(err.starts_with("couldn't start ") && err.contains("no-such-claude"), "{err}");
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
        // As `claude -p --resume <an id it doesn't know>` ends.
        let gone = json!({"type": "result", "subtype": "error_during_execution", "is_error": true, "result": null,
            "errors": ["No conversation found with session ID: 00000000-0000-4000-8000-000000000000"]});
        let err = finish(String::new(), Some(gone), "").unwrap_err();
        assert_eq!(
            err.to_string(),
            "Claude: No conversation found with session ID: 00000000-0000-4000-8000-000000000000"
        );
        assert_eq!(super::super::session::lost(&err), Some(super::super::session::Lost::Gone));
    }

    #[test]
    fn says_when_the_set_folder_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let gone = dir.path().join("gone");
        let run = run(Path::new("/bin/sh"), Options::plain("sonnet", None), &Mode::OneShot, &gone, String::new(), None);
        let reply = futures::executor::block_on(run);
        assert!(reply.unwrap_err().to_string().contains("isn't there"));
    }

    #[test]
    fn passes_the_effort_only_when_picked() {
        let plain = args(Options::plain("opus", None), &Mode::OneShot, "");
        assert!(plain.windows(2).any(|pair| pair == ["--model", "opus"]));
        assert!(!plain.iter().any(|arg| arg == "--effort"));
        let high = args(Options::plain("opus", Some("high")), &Mode::OneShot, "");
        assert!(high.windows(2).any(|pair| pair == ["--effort", "high"]), "{high:?}");
    }

    /// What isolates every run: no tools, settings, MCP servers or skills,
    /// and the system prompt.
    fn isolated(args: &[String]) -> bool {
        let pair = |a: &str, b: &str| args.windows(2).any(|pair| pair == [a, b]);
        pair("--tools", "")
            && pair("--setting-sources", "")
            && pair("--system-prompt", &crate::agent::guide::whole())
            && args.iter().any(|arg| arg == "--strict-mcp-config")
            && args.iter().any(|arg| arg == "--disable-slash-commands")
    }

    #[test]
    fn a_chats_first_turn_starts_a_session_and_later_ones_resume_it() {
        let id = new_session_id();
        let first = args(Options::plain("haiku", None), &Mode::New, &id);
        assert!(first.windows(2).any(|pair| pair == ["--session-id", id.as_str()]), "{first:?}");
        assert!(!first.iter().any(|arg| arg == "--no-session-persistence" || arg == "--resume"));
        let resumed = args(Options::plain("haiku", Some("low")), &Mode::Resume(id.clone()), "unused");
        assert!(resumed.windows(2).any(|pair| pair == ["--resume", id.as_str()]), "{resumed:?}");
        assert!(!resumed.iter().any(|arg| arg == "--session-id" || arg == "--no-session-persistence"));
        assert!(!resumed.iter().any(|arg| arg == "unused"));
        let once = args(Options::plain("haiku", None), &Mode::OneShot, &id);
        assert!(once.iter().any(|arg| arg == "--no-session-persistence"));
        assert!(!once.iter().any(|arg| *arg == id || arg == "--resume"));
        for args in [&first, &resumed, &once] {
            assert!(isolated(args), "{args:?}");
            assert!(args.starts_with(&["-p".to_string()]));
        }
    }

    #[test]
    fn new_session_ids_are_version_4_uuids() {
        let id = new_session_id();
        let parts: Vec<&str> = id.split('-').collect();
        assert_eq!(parts.iter().map(|part| part.len()).collect::<Vec<_>>(), [8, 4, 4, 4, 12], "{id}");
        assert!(id.chars().all(|c| c == '-' || c.is_ascii_hexdigit()));
        assert!(parts[2].starts_with('4') && "89ab".contains(&parts[3][..1]), "{id}");
        assert_ne!(new_session_id(), id);
    }

    #[test]
    fn reads_the_answer_and_the_session_id_from_the_events() {
        // As `claude -p --output-format stream-json --verbose
        // --include-partial-messages` writes them (shortened).
        let id = "5b0c1f43-27a3-4c8e-9d41-0e6f3a2b7c55";
        let lines = [
            json!({"type": "system", "subtype": "init", "session_id": id, "tools": [], "mcp_servers": []}),
            json!({"type": "stream_event", "session_id": id, "event": {"type": "content_block_delta",
                "delta": {"type": "text_delta", "text": "O"}}}),
            json!({"type": "stream_event", "session_id": id, "event": {"type": "content_block_delta",
                "delta": {"type": "text_delta", "text": "K"}}}),
            json!({"type": "result", "subtype": "success", "is_error": false, "result": "OK", "session_id": id}),
        ];
        let mut events = Events::default();
        let streamed: Vec<_> = lines.iter().filter_map(|line| events.take(&line.to_string())).collect();
        assert_eq!(streamed, ["O", "K"]);
        assert_eq!(events.take("not json"), None);
        let turn = events.finish(&Mode::New, "passed".into(), "").unwrap();
        assert_eq!(turn, Turn { answer: "OK".into(), session: Some(id.into()), ran: None, usage: None });
        // Without ids in the events: the one passed, or resumed; none for a one-shot run.
        let bare = || {
            let mut events = Events::default();
            events.take(&json!({"type": "result", "is_error": false, "result": "OK"}).to_string());
            events
        };
        assert_eq!(bare().finish(&Mode::New, "passed".into(), "").unwrap().session.as_deref(), Some("passed"));
        assert_eq!(bare().finish(&Mode::Resume("old".into()), "x".into(), "").unwrap().session.as_deref(), Some("old"));
        assert_eq!(bare().finish(&Mode::OneShot, "x".into(), "").unwrap().session, None);
    }
    #[test]
    fn the_tools_add_only_our_server_and_allow_only_its_tools() {
        let server = crate::agent::tools::Server::with_command("/bin/mtg".into(), Path::new("/sets/a"));
        let options = Options { model: "opus", effort: None, tools: Some(&server), play: false, limited: false };
        for mode in [Mode::OneShot, Mode::New, Mode::Resume("id".into())] {
            let args = args(options, &mode, "new-id");
            let pair = |a: &str, b: &str| args.windows(2).any(|pair| pair == [a, b]);
            // The built-in tools, settings and other servers stay off.
            assert!(pair("--tools", "") && pair("--setting-sources", ""), "{args:?}");
            assert!(args.iter().any(|arg| arg == "--strict-mcp-config"));
            let at = args.iter().position(|arg| arg == "--mcp-config").unwrap();
            assert_eq!(args[at + 1], crate::agent::tools::claude_mcp_config(&server));
            let at = args.iter().position(|arg| arg == "--allowedTools").unwrap();
            assert_eq!(args[at + 1], crate::agent::tools::claude_tool_names(&crate::agent::tools::TOOLS).join(","));
            assert!(args[at + 2].starts_with("--"), "a flag ends the list: {args:?}");
            let system = &args[args.iter().position(|arg| arg == "--system-prompt").unwrap() + 1];
            assert!(system.ends_with(crate::agent::tools::TOOLS_PROMPT));
        }
        let off = args(Options::plain("opus", None), &Mode::OneShot, "");
        assert!(!off.iter().any(|arg| arg == "--mcp-config" || arg == "--allowedTools"), "{off:?}");
        assert!(isolated(&off));
    }

    /// In Constructed: the deck instructions, and the two tools over the
    /// open format.
    #[test]
    fn constructed_gets_its_instructions_and_its_formats_tools() {
        let library = std::path::Path::new("/tmp/play");
        let server = crate::agent::tools::Server::for_request(library, Some("SWE + NOR")).unwrap();
        assert_eq!(server.args, ["mcp", "--play", "/tmp/play", "--collection", "SWE + NOR"]);
        let options = Options { model: "opus", effort: None, tools: Some(&server), play: true, limited: false };
        let args = args(options, &Mode::New, "new-id");
        let after = |flag: &str| &args[args.iter().position(|arg| arg == flag).unwrap() + 1];
        let tools = crate::agent::tools::claude_tool_names(&crate::agent::tools::PLAY_TOOLS).join(",");
        assert!(tools.contains("mcp__mtg_set__read_decks"), "{tools}");
        assert_eq!(*after("--allowedTools"), tools);
        let system = after("--system-prompt");
        assert!(system.contains("create_deck") && !system.contains("create_card"), "{system}");
    }

    #[test]
    fn tool_use_sets_the_status_and_the_next_text_is_a_paragraph() {
        let mut events = Events::default();
        let text = |text: &str| {
            json!({"type": "stream_event", "event": {"type": "content_block_delta", "delta": {"type": "text_delta", "text": text}}}).to_string()
        };
        let tool = json!({"type": "stream_event", "event": {"type": "content_block_start", "index": 1,
            "content_block": {"type": "tool_use", "id": "toolu_1", "name": "mcp__mtg_set__read_card", "input": {}}}})
        .to_string();
        assert_eq!(events.take(&text("Let me look.")).as_deref(), Some("Let me look."));
        let status = events.take(&tool).unwrap();
        assert_eq!(crate::agent::tools::status_of(&status), Some("Looking up 1 card"));
        assert_eq!(events.take(&text("Done")).as_deref(), Some("\n\nDone"));
        assert_eq!(events.take(&text(".")).as_deref(), Some("."));
        assert_eq!(events.answer, "Let me look.\n\nDone.");
    }

    /// Limited's runs have no tools, and its own instructions.
    #[test]
    fn limited_runs_without_tools() {
        let options = Options { limited: true, ..Options::plain("opus", None) };
        let args = args(options, &Mode::OneShot, "id");
        assert!(args.contains(&crate::agent::limited::system_prompt()));
        assert!(!args.iter().any(|arg| arg.contains("mcp__")), "{args:?}");
        assert_eq!(args[args.iter().position(|arg| arg == "--tools").unwrap() + 1], "");
    }
}
