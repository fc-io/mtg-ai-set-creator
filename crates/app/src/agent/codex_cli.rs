//! A backend that asks the locally installed, already signed-in OpenAI
//! Codex CLI: `codex exec --json` in a read-only sandbox, run in the
//! project folder. It shares the Claude backend's system prompt (as Codex's
//! developer instructions), user prompt ([`super::prompt`]) and action
//! protocol ([`super::actions`]): Codex only answers with text, and the app
//! carries out the answer's actions. The sandbox keeps Codex from writing
//! any file itself.
//!
//! Codex's JSONL events hold whole messages, not deltas, so each message
//! streams into the panel when it is done.
//!
//! Each chat has a session of its own ([`super::session`]): its first
//! message starts one (its id comes in the `thread.started` event), later
//! ones go on with `codex exec resume <id>`, which takes no `--sandbox`
//! or `-C`: the sandbox is set with `-c sandbox_mode="read-only"` and the
//! folder is the process's. Requests without a chat or for a fresh value
//! stay `--ephemeral`, as every request was before.
//!
//! The Codex model setting picks the model (default: Codex's own
//! configured default), the reasoning effort setting the effort (default:
//! Codex's configured `model_reasoning_effort`, else xhigh;
//! [`super::models::codex_effort_arg`]), the codex executable setting the
//! executable (`MTG_CODEX_MODEL`, `MTG_REASONING_EFFORT`, `MTG_CODEX_BIN`;
//! [`crate::settings`]).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;

use anyhow::bail;
use futures::FutureExt as _;
use futures::channel::mpsc::UnboundedSender;
use futures::future::BoxFuture;
use serde_json::Value;

use super::session::{Mode, SessionCli, Turn};
use super::{AgentBackend, AgentReply, AgentRequest};
use crate::cli_process::{last_lines, set_folder_there, stream_lines};

/// Where `codex` is often installed, for when the app is started from
/// Finder or a Linux app menu with a short `PATH` (`~/.local/bin` is where
/// the Linux installers put it).
const KNOWN_PLACES: [&str; 4] =
    ["~/.bun/bin/codex", "/opt/homebrew/bin/codex", "/usr/local/bin/codex", "~/.local/bin/codex"];

/// Added to the shared system prompt: Codex is an agent with a shell, which
/// it doesn't need here.
pub const NO_TOOLS: &str = "\n\nDon't run commands, read files or edit files: everything you need is in the message, and the app writes the files from your actions block. Answer in one message.";

/// Added instead of [`NO_TOOLS`] when the agent has the app's read-only
/// tools ([`super::tools`]): those only, not the shell.
pub const ONLY_OUR_TOOLS: &str = "\n\nThere is no shell: everything else you need is in the message or in the mtg_set tools, and the app writes the files from your actions block. Answer in one message.";

/// Codex's developer instructions: the shared system prompt and
/// [`NO_TOOLS`], or with `tools` the prompt with the tools' paragraph and
/// [`ONLY_OUR_TOOLS`]. AI prompt: agent-system
pub fn developer_instructions(tools: bool) -> String {
    let rule = if tools { ONLY_OUR_TOOLS } else { NO_TOOLS };
    format!("{}{rule}", super::tools::system_prompt(tools))
}

/// The instructions of a set's agent, Constructed's or Limited's.
fn instructions(tools: bool, play: bool, limited: bool) -> String {
    match play {
        _ if limited => format!("{}{NO_TOOLS}", super::limited::system_prompt()),
        true => {
            let rule = if tools { ONLY_OUR_TOOLS } else { NO_TOOLS };
            format!("{}{rule}", super::play::system_prompt(tools))
        }
        false => developer_instructions(tools),
    }
}

pub struct CodexCliBackend {
    cli: CodexRun,
    name: String,
}

/// How the backend runs `codex`.
#[derive(Clone)]
struct CodexRun {
    bin: PathBuf,
    model: Option<String>,
    /// The effort picked; `None`: the default.
    effort: Option<String>,
    /// Give it the app's read-only tools ([`super::tools`]).
    tools: bool,
    /// In Constructed ([`super::play`]), with its instructions and the
    /// tools over the open format (its folder; "" for none), without a
    /// shell.
    play: Option<String>,
    /// In Limited ([`super::limited`]), with its instructions, no tools and
    /// no shell: what they read has what the table hides.
    limited: bool,
}

impl CodexCliBackend {
    /// The backend, if a `codex` executable can be found.
    pub fn detect() -> Option<Self> {
        let effort = super::models::effort_setting();
        Self::with_model(crate::settings::get_opt(crate::settings::Key::CodexModel), Some(effort))
    }

    /// The backend with `model` and reasoning `effort` (`None` or empty:
    /// Codex's default), if a `codex` executable can be found.
    pub fn with_model(model: Option<String>, effort: Option<String>) -> Option<Self> {
        let bin = find_codex()?;
        let effort = effort.filter(|effort| !effort.is_empty());
        let mut name = format!("Codex CLI · {}", model.as_deref().unwrap_or("default"));
        if let Some(effort) = &effort {
            name.push_str(&format!(" · {effort}"));
        }
        Some(Self {
            name,
            cli: CodexRun { bin, model, effort, tools: super::tools::enabled(), play: None, limited: false },
        })
    }
}

pub(crate) fn find_codex() -> Option<PathBuf> {
    crate::find_bin::find(crate::settings::Key::CodexBin, "codex", &KNOWN_PLACES)
}

impl CodexCliBackend {
    /// With the app's read-only tools or without, whatever the setting says.
    pub fn with_tools(mut self, tools: bool) -> Self {
        self.cli.tools = tools;
        self
    }
}

impl AgentBackend for CodexCliBackend {
    fn name(&self) -> &str {
        &self.name
    }

    fn reply(&self, request: AgentRequest) -> BoxFuture<'static, anyhow::Result<AgentReply>> {
        let mut cli = self.cli.clone();
        // No effort picked: the one the request's kind asks for, if any.
        if cli.effort.is_none() {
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

impl SessionCli for CodexRun {
    fn kind(&self) -> &'static str {
        "codex"
    }

    fn label(&self) -> &'static str {
        "Codex"
    }

    fn instructions(&self) -> String {
        instructions(self.tools, self.play.is_some(), self.limited)
    }

    fn reads_files(&self) -> bool {
        // With the app's tools, the shell is off ([`SHELL_FEATURES`]).
        !self.tools && self.play.is_none() && !self.limited
    }

    fn run(
        &self,
        cwd: &Path,
        mode: Mode,
        input: String,
        stream: Option<UnboundedSender<String>>,
    ) -> BoxFuture<'static, anyhow::Result<Turn>> {
        let CodexRun { bin, model, effort: picked, tools, play, limited } = self.clone();
        let cwd = cwd.to_path_buf();
        async move {
            let configured = super::models::codex_config_effort();
            let effort = super::models::codex_effort_arg(picked.as_deref(), configured.as_deref());
            let options =
                Options { model: model.as_deref(), effort: effort.as_deref(), tools, play: play.as_deref(), limited };
            run(&bin, options, &mode, &cwd, input, stream).await
        }
        .boxed()
    }
}

/// What a run asks with besides the prompt: `None` leaves it to Codex's
/// config.
#[derive(Clone, Copy, Default)]
struct Options<'a> {
    model: Option<&'a str>,
    /// `model_reasoning_effort`, as [`super::models::codex_effort_arg`]
    /// gives it.
    effort: Option<&'a str>,
    /// The app's read-only tools ([`super::tools`]).
    tools: bool,
    /// Constructed's open format ([`super::play`]).
    play: Option<&'a str>,
    /// Limited's ([`super::limited`]).
    limited: bool,
}

/// Codex features turned off for the app's runs: it only answers with
/// text, so it needs no plugins, apps, hooks, browser or computer use, and
/// no sub-agents. Codex refuses to start on a feature name it doesn't
/// know, so only those `codex features list` names are passed.
const DISABLED_FEATURES: [&str; 9] = [
    "plugins",
    "apps",
    "hooks",
    "computer_use",
    "browser_use",
    "in_app_browser",
    "multi_agent",
    "memories",
    "skill_mcp_dependency_install",
];

/// The shell, turned off when the agent has the app's tools: it reads
/// through them, inside the set only, not with commands of its own.
const SHELL_FEATURES: [&str; 2] = ["shell_tool", "unified_exec"];

/// `--disable` for the shell features this `codex` knows.
pub(crate) fn shell_off_args(known_features: &[String]) -> Vec<String> {
    let known = SHELL_FEATURES.into_iter().filter(|feature| known_features.iter().any(|known| known == feature));
    known.flat_map(|feature| ["--disable".to_string(), feature.to_string()]).collect()
}

/// The MCP servers in the user's Codex config (`$CODEX_HOME/config.toml`,
/// else `~/.codex/config.toml`), so each can be turned off: `-c
/// mcp_servers={}` merges with the config instead of replacing it.
pub(crate) fn configured_mcp_servers() -> Vec<String> {
    super::models::codex_config().map(|text| mcp_server_names(&text)).unwrap_or_default()
}

fn mcp_server_names(config: &str) -> Vec<String> {
    config
        .parse::<toml::Table>()
        .ok()
        .and_then(|table| table.get("mcp_servers")?.as_table().cloned())
        .map(|servers| servers.keys().cloned().collect())
        .unwrap_or_default()
}

/// `codex features list`'s output: a `name  stage  true|false` row per
/// feature; empty when it fails.
pub(crate) fn features_list(bin: &Path) -> String {
    crate::find_bin::command(bin)
        .args(["features", "list"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
        .unwrap_or_default()
}

/// The feature names in [`features_list`]'s output.
fn feature_names(list: &str) -> Vec<String> {
    list.lines().filter_map(|line| line.split_whitespace().next().map(String::from)).collect()
}

/// The features this `codex` knows (`codex features list`), asked once
/// per executable: they change only with the CLI.
pub(crate) fn known_features(bin: &Path) -> Vec<String> {
    static KNOWN: Mutex<BTreeMap<PathBuf, Vec<String>>> = Mutex::new(BTreeMap::new());
    if let Some(known) = KNOWN.lock().ok().and_then(|known| known.get(bin).cloned()) {
        return known;
    }
    let found = feature_names(&features_list(bin));
    // One that failed is asked again.
    if let Ok(mut known) = KNOWN.lock()
        && !found.is_empty()
    {
        known.insert(bin.to_path_buf(), found.clone());
    }
    found
}

/// The overrides that isolate a run from the user's Codex setup: no notify
/// hook, no MCP servers, no plugins or other tools. The sign-in and (unless
/// the app picks them) the model and the reasoning effort still come from
/// the user's config. A server
/// whose name needs quoting can't be named in a `-c` path (Codex doesn't
/// read quoted keys there), so it stays as configured.
pub(crate) fn isolation_args(mcp_servers: &[String], known_features: &[String]) -> Vec<String> {
    let mut args: Vec<String> = vec!["-c".into(), "notify=[]".into()];
    for name in mcp_servers {
        if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
            eprintln!("Codex MCP server “{name}” can't be turned off for the agent's runs");
            continue;
        }
        args.push("-c".into());
        args.push(format!("mcp_servers.{name}.enabled=false"));
    }
    for feature in DISABLED_FEATURES {
        if known_features.iter().any(|known| known == feature) {
            args.push("--disable".into());
            args.push(feature.into());
        }
    }
    args
}

/// The app's MCP server for the set at `cwd`, its tools only, with
/// `tools` ([`super::tools::codex_args`]); nothing without.
fn tools_args(tools: bool, play: Option<&str>, cwd: &Path) -> Vec<String> {
    match tools.then(|| super::tools::Server::for_request(cwd, play)).flatten() {
        Some(server) => super::tools::codex_args(&server),
        None => Vec::new(),
    }
}

/// The command line, without the prompt (which goes on stdin): `exec`
/// for a new session (`--ephemeral` for none), `exec resume <id>` to go
/// on with one. Resuming takes no `--sandbox` or `-C`: the sandbox is set
/// in the config and the folder is the process's.
fn args(options: Options, cwd: &Path, isolation: Vec<String>, mode: &Mode) -> Vec<String> {
    let instructions = instructions(options.tools, options.play.is_some(), options.limited);
    let mut args: Vec<String> = match mode {
        Mode::Resume(_) => vec!["exec".into(), "resume".into()],
        _ => vec!["exec".into()],
    };
    args.extend(["--json", "--skip-git-repo-check"].map(String::from));
    // Codex may look, but never write: the app applies the actions.
    match mode {
        Mode::OneShot => args.extend(["--ephemeral", "--sandbox", "read-only"].map(String::from)),
        Mode::New => args.extend(["--sandbox", "read-only"].map(String::from)),
        Mode::Resume(_) => args.extend(["-c", "sandbox_mode=\"read-only\""].map(String::from)),
    }
    args.extend(["-c", "approval_policy=\"never\""].map(String::from));
    args.extend(isolation);
    args.extend(tools_args(options.tools, options.play, cwd));
    args.push("-c".into());
    // A JSON string is a valid TOML basic string.
    args.push(format!("developer_instructions={}", Value::from(instructions)));
    if !matches!(mode, Mode::Resume(_)) {
        args.push("-C".into());
        args.push(cwd.display().to_string());
    }
    if let Some(model) = options.model {
        args.push("-m".into());
        args.push(model.into());
    }
    if let Some(effort) = options.effort {
        args.push("-c".into());
        args.push(format!("model_reasoning_effort={}", Value::from(effort)));
    }
    if let Mode::Resume(id) = mode {
        args.push(id.clone());
    }
    args.push("-".into());
    args
}

/// Runs the CLI on `input` as `mode` says and returns the answer (its
/// last message) and its session, sending each message to `stream` as it
/// completes. The process runs on a thread of its own; the future only
/// waits for it.
async fn run(
    bin: &Path,
    options: Options<'_>,
    mode: &Mode,
    cwd: &Path,
    input: String,
    stream: Option<UnboundedSender<String>>,
) -> anyhow::Result<Turn> {
    set_folder_there(cwd)?;
    // With the tools, a server of the user's named as ours is replaced, not turned off.
    let mut servers = configured_mcp_servers();
    servers.retain(|name| !options.tools || name != super::tools::SERVER);
    let known = known_features(bin);
    let mut isolation = isolation_args(&servers, &known);
    if options.tools || options.play.is_some() || options.limited {
        let off = shell_off_args(&known);
        // Its sandbox lets a shell read any file, the hidden packs' too.
        anyhow::ensure!(
            !options.limited || !off.is_empty(),
            "This version of Codex can't be run without its shell, which could read the packs and picks the table \
             hides. Update Codex, or choose Claude for this chat."
        );
        isolation.extend(off);
    }
    let mut command = crate::find_bin::command(bin);
    command.args(args(options, cwd, isolation, mode)).current_dir(cwd);
    let mode = mode.clone();
    let (model, effort) = (options.model.map(String::from), options.effort.map(String::from));
    let ran_bin = bin.to_path_buf();
    let on_line = move |events: &mut Events, line: &str| {
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            return;
        };
        if let Some(message) = events.take(&event)
            && let Some(stream) = &stream
        {
            stream.unbounded_send(message).ok();
        }
    };
    let finish = move |events: Events, errors: &str| {
        let session = match &mode {
            Mode::OneShot => None,
            Mode::New => events.thread.clone(),
            Mode::Resume(id) => events.thread.clone().or_else(|| Some(id.clone())),
        };
        // What it ran with, from its rollout file ([`super::ran`]).
        let sessions = super::ran::codex_sessions();
        let ran = super::ran::codex(
            sessions.as_deref(),
            events.thread.as_deref(),
            model.as_deref(),
            effort.as_deref(),
            &ran_bin,
        );
        let usage = events.usage;
        Ok(Turn { answer: events.finish(errors)?, session, ran: Some(ran), usage })
    };
    stream_lines(command, bin, "Codex CLI", input, Events::default(), on_line, finish).await
}

/// What the JSONL events said so far.
#[derive(Default)]
struct Events {
    /// The agent's messages, in order.
    messages: Vec<String>,
    error: Option<String>,
    completed: bool,
    /// The session's id, from `thread.started`.
    thread: Option<String>,
    /// The tokens, from `turn.completed`.
    usage: Option<super::ran::Usage>,
    /// The tool calls so far, for the status line ([`super::tools::Calls`]).
    calls: super::tools::Calls,
}

impl Events {
    /// Takes in one event; returns the text to stream, if any.
    fn take(&mut self, event: &Value) -> Option<String> {
        match event["type"].as_str()? {
            "thread.started" => {
                self.thread = event["thread_id"].as_str().filter(|id| !id.is_empty()).map(String::from);
                None
            }
            "item.started" if event["item"]["type"] == "mcp_tool_call" => {
                let item = &event["item"];
                let tool = format!("{}.{}", item["server"].as_str()?, item["tool"].as_str()?);
                self.calls.take(&tool).map(|status| super::tools::status_chunk(&status))
            }
            "item.completed" if event["item"]["type"] == "agent_message" => {
                let text = event["item"]["text"].as_str()?.to_string();
                let piece = if self.messages.is_empty() { text.clone() } else { format!("\n\n{text}") };
                self.messages.push(text);
                Some(piece)
            }
            "turn.completed" => {
                self.completed = true;
                self.usage = super::ran::Usage::of_event(event).or(self.usage);
                None
            }
            "turn.failed" => {
                self.error = event["error"]["message"].as_str().map(String::from);
                None
            }
            "error" => {
                self.error = event["message"].as_str().map(String::from);
                None
            }
            _ => None,
        }
    }

    /// The answer: the last message, which holds the actions block.
    fn finish(self, stderr: &str) -> anyhow::Result<String> {
        if let Some(error) = self.error.filter(|_| !self.completed) {
            bail!("Codex: {error}");
        }
        if let Some(answer) = self.messages.into_iter().last() {
            return Ok(answer);
        }
        let stderr = stderr.trim();
        if stderr.is_empty() {
            bail!("the Codex CLI stopped without an answer");
        }
        bail!("the Codex CLI failed: {}", last_lines(stderr, 6));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn streams_messages_and_answers_with_the_last() {
        let mut events = Events::default();
        let message = |text| json!({"type": "item.completed", "item": {"type": "agent_message", "text": text}});
        assert_eq!(events.take(&json!({"type": "turn.started"})), None);
        assert_eq!(events.take(&message("Looking.")).as_deref(), Some("Looking."));
        let reasoning = json!({"type": "item.completed", "item": {"type": "reasoning", "text": "hm"}});
        assert_eq!(events.take(&reasoning), None);
        assert_eq!(events.take(&message("Done.")).as_deref(), Some("\n\nDone."));
        events.take(&json!({"type": "turn.completed"}));
        assert_eq!(events.finish("").unwrap(), "Done.");
    }

    #[test]
    fn reports_failures() {
        let mut events = Events::default();
        events.take(&json!({"type": "turn.failed", "error": {"message": "Not logged in"}}));
        assert!(events.finish("").unwrap_err().to_string().contains("Not logged in"));
        assert!(Events::default().finish("boom").unwrap_err().to_string().contains("boom"));
        // As `codex exec resume <an id it doesn't know>` ends: no events.
        let stderr = "Error: thread/resume: thread/resume failed: no rollout found for thread id \
                      00000000-0000-4000-8000-000000000000 (code -32600)\n";
        let err = Events::default().finish(stderr).unwrap_err();
        assert_eq!(super::super::session::lost(&err), Some(super::super::session::Lost::Gone));
    }

    #[test]
    fn passes_the_prompt_as_toml_and_the_model_only_when_set() {
        let args = args(Options::default(), Path::new("/tmp/set"), Vec::new(), &Mode::OneShot);
        assert!(!args.contains(&"-m".to_string()));
        assert!(!args.iter().any(|arg| arg.starts_with("model_reasoning_effort")));
        assert!(args.windows(2).any(|pair| pair == ["--sandbox", "read-only"]));
        let instructions = args.iter().find_map(|arg| arg.strip_prefix("developer_instructions=")).unwrap();
        let parsed: toml::Value = toml::from_str(&format!("x = {instructions}")).unwrap();
        assert!(parsed["x"].as_str().unwrap().starts_with(&crate::agent::guide::whole()));
        let model = Options { model: Some("gpt-5"), ..Options::default() };
        let args = super::args(model, Path::new("/tmp"), Vec::new(), &Mode::OneShot);
        assert!(args.windows(2).any(|pair| pair == ["-m", "gpt-5"]));
    }

    #[test]
    fn a_chats_first_turn_starts_a_session_and_later_ones_resume_it() {
        let options =
            Options { model: Some("gpt-5.4-mini"), effort: Some("low"), tools: false, play: None, limited: false };
        let isolation = || isolation_args(&["node_repl".to_string()], &["plugins".to_string()]);
        let cwd = Path::new("/tmp/set");
        let pair = |args: &[String], a: &str, b: &str| args.windows(2).any(|pair| pair == [a, b]);
        // Every run: JSON, read-only, never asks, isolated, the instructions.
        let common = |args: &[String]| {
            pair(args, "-c", "approval_policy=\"never\"")
                && pair(args, "-c", "notify=[]")
                && pair(args, "-c", "mcp_servers.node_repl.enabled=false")
                && pair(args, "--disable", "plugins")
                && pair(args, "-m", "gpt-5.4-mini")
                && pair(args, "-c", "model_reasoning_effort=\"low\"")
                && args.iter().any(|arg| arg.starts_with("developer_instructions="))
                && args.iter().any(|arg| arg == "--json")
                && args.iter().any(|arg| arg == "--skip-git-repo-check")
                && args.last().map(String::as_str) == Some("-")
        };
        let first = args(options, cwd, isolation(), &Mode::New);
        assert!(common(&first), "{first:?}");
        assert_eq!(first[0], "exec");
        assert!(pair(&first, "--sandbox", "read-only") && pair(&first, "-C", "/tmp/set"), "{first:?}");
        assert!(!first.iter().any(|arg| arg == "--ephemeral" || arg == "resume"), "kept: {first:?}");

        let id = "019b2c4e-8f1a-7d23-b6c4-2e9f0a1d3c57";
        let resumed = args(options, cwd, isolation(), &Mode::Resume(id.into()));
        assert!(common(&resumed), "{resumed:?}");
        assert_eq!(resumed[..2], ["exec", "resume"]);
        assert!(pair(&resumed, "-c", "sandbox_mode=\"read-only\""), "{resumed:?}");
        // `codex exec resume` has no --sandbox, -C or --ephemeral.
        assert!(!resumed.iter().any(|arg| ["--sandbox", "-C", "--ephemeral"].contains(&arg.as_str())), "{resumed:?}");
        assert_eq!(resumed[resumed.len() - 2..], [id, "-"], "the id, then the prompt from stdin");
        // The value is TOML, as `-c` reads it.
        let value = resumed.iter().find_map(|arg| arg.strip_prefix("sandbox_mode=")).unwrap();
        assert_eq!(toml::from_str::<toml::Value>(&format!("x = {value}")).unwrap()["x"].as_str(), Some("read-only"));

        let once = args(options, cwd, isolation(), &Mode::OneShot);
        assert!(common(&once) && once.iter().any(|arg| arg == "--ephemeral"), "{once:?}");
    }

    #[test]
    fn reads_the_session_id_from_thread_started() {
        // As `codex exec --json` writes them.
        let mut events = Events::default();
        let id = "019b2c4e-8f1a-7d23-b6c4-2e9f0a1d3c57";
        assert_eq!(events.take(&json!({"type": "thread.started", "thread_id": id})), None);
        events.take(&json!({"type": "turn.started"}));
        events
            .take(&json!({"type": "item.completed", "item": {"id": "item_0", "type": "agent_message", "text": "OK"}}));
        events.take(&json!({"type": "turn.completed", "usage": {"input_tokens": 10}}));
        assert_eq!(events.thread.as_deref(), Some(id));
        assert_eq!(events.finish("").unwrap(), "OK");
    }

    #[test]
    fn passes_the_reasoning_effort_only_when_set() {
        let options = Options { effort: Some("high"), ..Options::default() };
        let args = args(options, Path::new("/tmp/set"), Vec::new(), &Mode::OneShot);
        assert!(args.windows(2).any(|pair| pair == ["-c", "model_reasoning_effort=\"high\""]), "{args:?}");
        // The value is TOML, as `-c` reads it.
        let value = args.iter().find_map(|arg| arg.strip_prefix("model_reasoning_effort=")).unwrap();
        let parsed: toml::Value = toml::from_str(&format!("x = {value}")).unwrap();
        assert_eq!(parsed["x"].as_str(), Some("high"));
    }

    #[cfg(unix)]
    #[test]
    fn runs_the_cli_streams_each_message_and_answers_with_the_last() {
        let _children = crate::cli_process::tests::GUARDED_CHILDREN.read().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let bin = crate::cli_process::tests::fake_cli(
            dir.path(),
            "codex",
            r#"case "$1" in
  features) echo 'plugins  stable  true'; exit 0;;
  --version) echo 'codex-cli 0.0.1-test'; exit 0;;
esac
cat > got-input.txt
printf '%s\n' "$@" > got-args.txt
echo '{"type":"thread.started","thread_id":"thread-test-e2e"}'
echo '{"type":"item.completed","item":{"type":"agent_message","text":"Looking."}}'
echo 'not json'
echo '{"type":"item.completed","item":{"type":"agent_message","text":"Done."}}'
echo '{"type":"turn.completed"}'"#,
        );
        let (tx, rx) = futures::channel::mpsc::unbounded();
        let options =
            Options { model: Some("gpt-test"), effort: Some("low"), tools: false, play: None, limited: false };
        let run = run(&bin, options, &Mode::New, dir.path(), "the prompt".into(), Some(tx));
        let turn = futures::executor::block_on(run).unwrap();
        assert_eq!(turn.answer, "Done.");
        assert_eq!(turn.session.as_deref(), Some("thread-test-e2e"));
        let ran = turn.ran.unwrap();
        assert_eq!((ran.model.as_str(), ran.effort.as_str()), ("gpt-test", "low"));
        let streamed: Vec<String> = futures::executor::block_on(futures::StreamExt::collect(rx));
        assert_eq!(streamed, ["Looking.", "\n\nDone."]);
        assert_eq!(std::fs::read_to_string(dir.path().join("got-input.txt")).unwrap(), "the prompt");
        let args = std::fs::read_to_string(dir.path().join("got-args.txt")).unwrap();
        assert!(args.starts_with("exec\n--json\n") && args.ends_with("\n-\n"), "{args}");
    }

    #[cfg(unix)]
    #[test]
    fn a_cli_that_fails_says_why() {
        let _children = crate::cli_process::tests::GUARDED_CHILDREN.read().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let bin = crate::cli_process::tests::fake_cli(
            dir.path(),
            "codex",
            "case \"$1\" in features|--version) exit 0;; esac\ncat > /dev/null\necho 'boom' >&2\nexit 1",
        );
        let run = run(&bin, Options::default(), &Mode::OneShot, dir.path(), "x".into(), None);
        let err = futures::executor::block_on(run).unwrap_err().to_string();
        assert_eq!(err, "the Codex CLI failed: boom");
    }

    #[test]
    fn says_when_the_set_folder_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let gone = dir.path().join("gone");
        let run = run(Path::new("/bin/sh"), Options::default(), &Mode::OneShot, &gone, String::new(), None);
        let reply = futures::executor::block_on(run);
        let err = reply.unwrap_err().to_string();
        assert!(err.contains("isn't there") && !err.contains("couldn't start"), "{err}");
    }

    #[cfg(unix)]
    #[test]
    fn asks_each_codex_for_its_features_once() {
        let dir = tempfile::tempdir().unwrap();
        let count = dir.path().join("asked");
        let fake = |name: &str, features: &str| {
            let body = format!("echo x >> '{}'\nprintf '{features}'", count.display());
            crate::cli_process::tests::fake_cli(dir.path(), name, &body)
        };
        let old = fake("codex-old", "plugins  stable  true\\n");
        let new = fake("codex-new", "plugins  stable  true\\napps  beta  false\\n");
        assert_eq!(known_features(&old), ["plugins"]);
        assert_eq!(known_features(&new), ["plugins", "apps"], "another codex is asked too");
        assert_eq!(known_features(&old), ["plugins"]);
        assert_eq!(std::fs::read_to_string(&count).unwrap().lines().count(), 2, "each asked once");
        assert_eq!(feature_names("a  stable  true\n\nb x false\n"), ["a", "b"]);
    }

    #[test]
    fn turns_off_the_users_mcp_servers_and_plugins() {
        let names = mcp_server_names(
            "model = \"x\"\n[mcp_servers.node_repl]\ncommand = \"n\"\n[mcp_servers.\"odd.name\"]\ncommand = \"o\"\n",
        );
        assert_eq!(names, ["node_repl", "odd.name"]);
        let args = isolation_args(&names, &["plugins".to_string(), "apps".to_string()]);
        assert!(args.windows(2).any(|pair| pair == ["-c", "notify=[]"]));
        assert!(args.windows(2).any(|pair| pair == ["-c", "mcp_servers.node_repl.enabled=false"]));
        assert!(!args.iter().any(|arg| arg.contains("odd.name")));
        assert!(args.windows(2).any(|pair| pair == ["--disable", "plugins"]));
        assert!(!args.iter().any(|arg| arg == "hooks"), "unknown features aren't passed");
        assert!(mcp_server_names("not toml [").is_empty());
    }
    #[test]
    fn the_tools_add_only_our_server_and_say_to_use_it() {
        let pair = |args: &[String], a: &str, b: &str| args.windows(2).any(|pair| pair == [a, b]);
        let cwd = Path::new("/tmp/set");
        let off = args(Options::default(), cwd, Vec::new(), &Mode::OneShot);
        assert!(!off.iter().any(|arg| arg.contains("mcp_servers.mtg_set")), "{off:?}");
        let instructions = |args: &[String]| {
            let value = args.iter().find_map(|arg| arg.strip_prefix("developer_instructions=")).unwrap().to_string();
            toml::from_str::<toml::Table>(&format!("x = {value}")).unwrap()["x"].as_str().unwrap().to_string()
        };
        assert!(instructions(&off).ends_with(NO_TOOLS));

        let on = Options { tools: true, ..Options::default() };
        for mode in [Mode::OneShot, Mode::New, Mode::Resume("id".into())] {
            let args = args(on, cwd, isolation_args(&["node_repl".into()], &[]), &mode);
            assert!(pair(&args, "-c", "mcp_servers.node_repl.enabled=false"), "the user's stay off: {args:?}");
            let ours: Vec<&String> = args.iter().filter(|arg| arg.starts_with("mcp_servers.mtg_set.")).collect();
            assert!(ours.iter().any(|arg| arg.starts_with("mcp_servers.mtg_set.command=")), "{args:?}");
            assert!(ours.iter().any(|arg| arg.starts_with("mcp_servers.mtg_set.enabled_tools=")), "{args:?}");
            let server_args = ours.iter().find_map(|arg| arg.strip_prefix("mcp_servers.mtg_set.args=")).unwrap();
            assert!(server_args.contains("\"mcp\"") && server_args.contains("/tmp/set"), "{server_args}");
            // Still read-only and never asking.
            assert!(pair(&args, "-c", "approval_policy=\"never\""));
            let text = instructions(&args);
            assert!(text.contains(crate::agent::tools::TOOLS_PROMPT) && text.ends_with(ONLY_OUR_TOOLS), "{text}");
        }
    }

    #[test]
    fn the_tools_turn_the_shell_off_when_codex_knows_it() {
        let known = ["shell_tool".to_string(), "plugins".to_string()];
        assert_eq!(shell_off_args(&known), ["--disable", "shell_tool"], "only the features it knows");
        assert!(shell_off_args(&[]).is_empty());
        let run =
            |tools| CodexRun { bin: "codex".into(), model: None, effort: None, tools, play: None, limited: false };
        assert!(run(false).reads_files() && !run(true).reads_files(), "no chat file to read without a shell");
        assert_ne!(run(false).instructions(), run(true).instructions(), "a new session when the setting changes");
    }

    #[test]
    fn mcp_tool_calls_set_the_status() {
        let mut events = Events::default();
        let call = |tool: &str| json!({"type": "item.started", "item": {"id": "item_1", "type": "mcp_tool_call", "server": "mtg_set", "tool": tool, "arguments": {}, "status": "in_progress"}});
        let status = events.take(&call("read_card")).unwrap();
        assert_eq!(crate::agent::tools::status_of(&status), Some("Looking up 1 card"));
        let status = events.take(&call("search_lore")).unwrap();
        assert_eq!(crate::agent::tools::status_of(&status), Some("Looking up 1 card, 1 lore search"));
        let other =
            json!({"type": "item.started", "item": {"type": "mcp_tool_call", "server": "other", "tool": "read_card"}});
        assert_eq!(events.take(&other), None);
        assert!(events.messages.is_empty(), "a status isn't part of the answer");
    }

    /// In Constructed the same run has the deck instructions and the two
    /// tools over the open format, and never a set's.
    #[test]
    fn constructed_gets_its_instructions_and_its_formats_tools() {
        let run = |play| {
            let options = Options { tools: true, play: Some(play), ..Options::default() };
            args(options, Path::new("/tmp/play"), Vec::new(), &Mode::New).join("\n")
        };
        let text = run("SWE + NOR");
        for part in [
            "[\"mcp\",\"--play\",\"/tmp/play\",\"--collection\",\"SWE + NOR\"]",
            "enabled_tools=[\"read_card\",\"search_cards\",\"how_to\",",
            "create_deck",
            "sandbox\nread-only",
        ] {
            assert!(text.contains(part), "{part} in {text}");
        }
        assert!(!text.contains("\"--set\"") && !text.contains("create_card"), "{text}");
        assert!(!run("").contains("--collection"), "with no collection open, every one's cards");
    }

    /// Limited's runs have neither the app's tools nor a word of them, and
    /// its own instructions: what a tool or a shell reads has the hidden packs.
    #[test]
    fn limited_runs_without_tools() {
        let options = Options { limited: true, ..Options::default() };
        let line = args(options, Path::new("/play"), Vec::new(), &Mode::New).join(" ");
        assert!(!line.contains("mcp_servers") && line.contains("the agent in the Limited view"), "{line}");
        let run = CodexRun { bin: "codex".into(), model: None, effort: None, tools: false, play: None, limited: true };
        assert!(!run.reads_files() && run.instructions().ends_with(NO_TOOLS));
    }
}
