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
//! The Codex model setting picks the model (default: Codex's own
//! configured default), the reasoning effort setting the effort (default:
//! Codex's configured `model_reasoning_effort`, else xhigh;
//! [`super::models::codex_effort_arg`]), the codex executable setting the
//! executable (`MTG_CODEX_MODEL`, `MTG_REASONING_EFFORT`, `MTG_CODEX_BIN`;
//! [`crate::settings`]).

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, OnceLock};

use anyhow::{Context as _, anyhow, bail};
use futures::FutureExt as _;
use futures::channel::{mpsc::UnboundedSender, oneshot};
use futures::future::BoxFuture;
use serde_json::Value;

use super::claude_cli::{KillOnDrop, last_lines, set_folder_there};
use super::{AgentBackend, AgentReply, AgentRequest, actions, prompt};

/// Where `codex` is often installed, for when the app is started from
/// Finder or a Linux app menu with a short `PATH` (`~/.local/bin` is where
/// the Linux installers put it).
const KNOWN_PLACES: [&str; 4] =
    ["~/.bun/bin/codex", "/opt/homebrew/bin/codex", "/usr/local/bin/codex", "~/.local/bin/codex"];

/// Added to the shared system prompt: Codex is an agent with a shell, which
/// it doesn't need here.
pub const NO_TOOLS: &str = "\n\nDon't run commands, read files or edit files: everything you need is in the message, and the app writes the files from your actions block. Answer in one message.";

/// Codex's developer instructions: the shared system prompt and
/// [`NO_TOOLS`]. AI prompt: agent-system
pub fn developer_instructions() -> String {
    format!("{}{NO_TOOLS}", prompt::SYSTEM_PROMPT)
}

pub struct CodexCliBackend {
    bin: PathBuf,
    model: Option<String>,
    /// The effort picked; `None`: the default.
    effort: Option<String>,
    name: String,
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
        Some(Self { name, bin, model, effort })
    }
}

pub(crate) fn find_codex() -> Option<PathBuf> {
    crate::find_bin::find(crate::settings::Key::CodexBin, "codex", &KNOWN_PLACES)
}

impl AgentBackend for CodexCliBackend {
    fn name(&self) -> &str {
        &self.name
    }

    fn reply(&self, request: AgentRequest) -> BoxFuture<'static, anyhow::Result<AgentReply>> {
        let bin = self.bin.clone();
        let model = self.model.clone();
        let picked = self.effort.clone();
        async move {
            let AgentRequest { context, message, history, stream } = request;
            let input = prompt::user_prompt(&context, &history, &message);
            let configured = super::models::codex_config_effort();
            let effort = super::models::codex_effort_arg(picked.as_deref(), configured.as_deref());
            let options = Options { model: model.as_deref(), effort: effort.as_deref() };
            let answer = run(&bin, options, &context.root, input, stream).await?;
            Ok(actions::parse_reply(&context, &answer))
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

/// The MCP servers in the user's Codex config (`$CODEX_HOME/config.toml`,
/// else `~/.codex/config.toml`), so each can be turned off: `-c
/// mcp_servers={}` merges with the config instead of replacing it.
pub(crate) fn configured_mcp_servers() -> Vec<String> {
    let home =
        std::env::var_os("CODEX_HOME").map(PathBuf::from).or_else(|| dirs::home_dir().map(|home| home.join(".codex")));
    let Some(text) = home.and_then(|home| std::fs::read_to_string(home.join("config.toml")).ok()) else {
        return Vec::new();
    };
    mcp_server_names(&text)
}

fn mcp_server_names(config: &str) -> Vec<String> {
    config
        .parse::<toml::Table>()
        .ok()
        .and_then(|table| table.get("mcp_servers")?.as_table().cloned())
        .map(|servers| servers.keys().cloned().collect())
        .unwrap_or_default()
}

/// The features this `codex` knows (`codex features list`), asked once.
pub(crate) fn known_features(bin: &Path) -> &'static [String] {
    static KNOWN: OnceLock<Vec<String>> = OnceLock::new();
    KNOWN.get_or_init(|| {
        crate::find_bin::command(bin)
            .args(["features", "list"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map(|out| {
                String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .filter_map(|line| line.split_whitespace().next().map(String::from))
                    .collect()
            })
            .unwrap_or_default()
    })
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

/// The command line, without the prompt (which goes on stdin).
fn args(options: Options, cwd: &Path, isolation: Vec<String>) -> Vec<String> {
    let instructions = developer_instructions();
    let mut args: Vec<String> = [
        "exec",
        "--json",
        "--skip-git-repo-check",
        "--ephemeral",
        // Codex may look, but never write: the app applies the actions.
        "--sandbox",
        "read-only",
        "-c",
        "approval_policy=\"never\"",
    ]
    .map(String::from)
    .into();
    args.extend(isolation);
    args.push("-c".into());
    // A JSON string is a valid TOML basic string.
    args.push(format!("developer_instructions={}", Value::from(instructions)));
    args.push("-C".into());
    args.push(cwd.display().to_string());
    if let Some(model) = options.model {
        args.push("-m".into());
        args.push(model.into());
    }
    if let Some(effort) = options.effort {
        args.push("-c".into());
        args.push(format!("model_reasoning_effort={}", Value::from(effort)));
    }
    args.push("-".into());
    args
}

/// Runs the CLI on `input` and returns the answer (its last message),
/// sending each message to `stream` as it completes. The process runs on a
/// thread of its own; the future only waits for it.
async fn run(
    bin: &Path,
    options: Options<'_>,
    cwd: &Path,
    input: String,
    stream: Option<UnboundedSender<String>>,
) -> anyhow::Result<String> {
    set_folder_there(cwd)?;
    let mut child = crate::find_bin::command(bin)
        .args(args(options, cwd, isolation_args(&configured_mcp_servers(), known_features(bin))))
        .current_dir(cwd)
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
    std::thread::Builder::new().name("codex-cli".into()).spawn(move || {
        let result = (|| {
            stdin.write_all(input.as_bytes())?;
            drop(stdin);
            let mut events = Events::default();
            for line in BufReader::new(stdout).lines() {
                let Ok(event) = serde_json::from_str::<Value>(&line?) else {
                    continue;
                };
                if let Some(message) = events.take(&event) {
                    if let Some(stream) = &stream {
                        stream.unbounded_send(message).ok();
                    }
                }
            }
            let mut errors = String::new();
            stderr.read_to_string(&mut errors).ok();
            if let Some(mut child) = child.lock().ok().and_then(|mut child| child.take()) {
                child.wait().ok();
            }
            events.finish(&errors)
        })();
        done_tx.send(result).ok();
    })?;
    let answer = done_rx.await.map_err(|_| anyhow!("the Codex CLI thread stopped"))?;
    drop(guard);
    answer
}

/// What the JSONL events said so far.
#[derive(Default)]
struct Events {
    /// The agent's messages, in order.
    messages: Vec<String>,
    error: Option<String>,
    completed: bool,
}

impl Events {
    /// Takes in one event; returns the text to stream, if any.
    fn take(&mut self, event: &Value) -> Option<String> {
        match event["type"].as_str()? {
            "item.completed" if event["item"]["type"] == "agent_message" => {
                let text = event["item"]["text"].as_str()?.to_string();
                let piece = if self.messages.is_empty() { text.clone() } else { format!("\n\n{text}") };
                self.messages.push(text);
                Some(piece)
            }
            "turn.completed" => {
                self.completed = true;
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
    }

    #[test]
    fn passes_the_prompt_as_toml_and_the_model_only_when_set() {
        let args = args(Options::default(), Path::new("/tmp/set"), Vec::new());
        assert!(!args.contains(&"-m".to_string()));
        assert!(!args.iter().any(|arg| arg.starts_with("model_reasoning_effort")));
        assert!(args.windows(2).any(|pair| pair == ["--sandbox", "read-only"]));
        let instructions = args.iter().find_map(|arg| arg.strip_prefix("developer_instructions=")).unwrap();
        let parsed: toml::Value = toml::from_str(&format!("x = {instructions}")).unwrap();
        assert!(parsed["x"].as_str().unwrap().starts_with(prompt::SYSTEM_PROMPT));
        let model = Options { model: Some("gpt-5"), ..Options::default() };
        assert!(super::args(model, Path::new("/tmp"), Vec::new()).windows(2).any(|pair| pair == ["-m", "gpt-5"]));
    }

    #[test]
    fn passes_the_reasoning_effort_only_when_set() {
        let options = Options { effort: Some("high"), ..Options::default() };
        let args = args(options, Path::new("/tmp/set"), Vec::new());
        assert!(args.windows(2).any(|pair| pair == ["-c", "model_reasoning_effort=\"high\""]), "{args:?}");
        // The value is TOML, as `-c` reads it.
        let value = args.iter().find_map(|arg| arg.strip_prefix("model_reasoning_effort=")).unwrap();
        let parsed: toml::Value = toml::from_str(&format!("x = {value}")).unwrap();
        assert_eq!(parsed["x"].as_str(), Some("high"));
    }

    #[test]
    fn says_when_the_set_folder_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let gone = dir.path().join("gone");
        let reply =
            futures::executor::block_on(run(Path::new("/bin/sh"), Options::default(), &gone, String::new(), None));
        let err = reply.unwrap_err().to_string();
        assert!(err.contains("isn't there") && !err.contains("couldn't start"), "{err}");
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
}
