//! What a CLI run actually ran with, for the answer's history commit
//! (`crate::attribution`, `docs/agent.md`, "Who asked, and which AI"): the
//! model's real id (not an alias such as `opus`), the thinking level and
//! the CLI's version.
//!
//! - Claude: its stream-json `system` `init` event names the model and
//!   `claude_code_version` ([`claude`]).
//! - Codex: `codex exec --json` names neither, so they come from the run's
//!   rollout file, `$CODEX_HOME/sessions/YYYY/MM/DD/rollout-…-<thread
//!   id>.jsonl`: its last `turn_context` has the model and effort, its
//!   `session_meta` the `cli_version` ([`codex`]).
//!
//! When the CLI doesn't say, the model is what was asked for, the effort
//! the configured one or "default", and the version `<cli> --version`'s.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde_json::Value;

/// What a run says it ran with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RanWith {
    /// The model's id as the CLI reported it, else as asked for.
    pub model: String,
    /// The reasoning effort, "default" when none was given.
    pub effort: String,
    /// "Claude Code 2.1.311", "codex-cli 0.177.3"; empty if unknown.
    pub tool: String,
}

/// What a run used, as the CLI reported it: tokens, and (Claude) the cost.
/// The eval runner reports it ([`crate::agent_eval`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Usage {
    pub input_tokens: u64,
    /// Of `input_tokens`, read from the provider's cache.
    pub cached_input_tokens: u64,
    pub output_tokens: u64,
    /// In US dollars, when the CLI says (Claude's `total_cost_usd`).
    pub cost_usd: Option<f64>,
}

impl Usage {
    /// From Codex's `turn.completed` event or Claude's `result` event: its
    /// `usage` (and `total_cost_usd`); none when it has no `usage`.
    pub fn of_event(event: &Value) -> Option<Usage> {
        let usage = event.get("usage").filter(|usage| usage.is_object())?;
        let n = |key: &str| usage[key].as_u64().unwrap_or(0);
        // Claude counts cached input apart from `input_tokens`.
        let cached = n("cached_input_tokens") + n("cache_read_input_tokens");
        let claude_extra = n("cache_read_input_tokens") + n("cache_creation_input_tokens");
        Some(Usage {
            input_tokens: n("input_tokens") + claude_extra,
            cached_input_tokens: cached,
            output_tokens: n("output_tokens"),
            cost_usd: event["total_cost_usd"].as_f64(),
        })
    }
}

/// The effort a CLI was given, else "default".
fn effort_or_default(effort: Option<&str>) -> String {
    effort.map(str::trim).filter(|effort| !effort.is_empty()).unwrap_or("default").to_string()
}

/// The first line `<bin> --version` prints, asked once per program.
pub fn version(bin: &Path) -> Option<String> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, Option<String>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Mutex::default);
    if let Some(known) = cache.lock().ok()?.get(bin) {
        return known.clone();
    }
    let found = crate::find_bin::command(bin)
        .arg("--version")
        .stdin(std::process::Stdio::null())
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8_lossy(&output.stdout).lines().next().map(|line| line.trim().to_string()))
        .filter(|line| !line.is_empty());
    cache.lock().ok()?.insert(bin.to_path_buf(), found.clone());
    found
}

/// "Claude Code 2.1.311" from `claude --version`'s "2.1.311 (Claude Code)"
/// or the init event's bare "2.1.311".
pub fn claude_tool(version: &str) -> String {
    let number = version.split_whitespace().next().unwrap_or_default();
    format!("Claude Code {number}")
}

/// What Claude's stream-json events say: the `init` event's model and
/// version, else an `assistant` message's model.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClaudeSeen {
    pub model: Option<String>,
    pub version: Option<String>,
}

impl ClaudeSeen {
    /// Takes in one event.
    pub fn take(&mut self, event: &Value) {
        let text = |value: &Value| value.as_str().map(str::trim).filter(|s| !s.is_empty()).map(String::from);
        match event["type"].as_str() {
            Some("system") if event["subtype"] == "init" => {
                self.model = text(&event["model"]).or(self.model.take());
                self.version = text(&event["claude_code_version"]).or(self.version.take());
            }
            Some("assistant") if self.model.is_none() => self.model = text(&event["message"]["model"]),
            _ => {}
        }
    }

    /// The run's [`RanWith`]: `alias` and `effort` as asked, `bin`'s
    /// version when the events gave none.
    pub fn ran(self, alias: &str, effort: Option<&str>, bin: &Path) -> RanWith {
        let version = self.version.or_else(|| version(bin));
        RanWith {
            model: self.model.unwrap_or_else(|| alias.to_string()),
            effort: effort_or_default(effort),
            tool: version.as_deref().map(claude_tool).unwrap_or_default(),
        }
    }
}

/// A Codex run's [`RanWith`]: from the rollout file of `thread` under
/// `sessions` when there is one, else `model` (`None`: Codex's config's)
/// and `effort` as asked, and `bin`'s version.
pub fn codex(
    sessions: Option<&Path>,
    thread: Option<&str>,
    model: Option<&str>,
    effort: Option<&str>,
    bin: &Path,
) -> RanWith {
    let seen = sessions.zip(thread).and_then(|(sessions, thread)| rollout(sessions, thread)).unwrap_or_default();
    let config = super::models::codex_config();
    let configured = config.as_deref().and_then(super::models::config_model);
    let model = seen.model.or(model.map(String::from)).or(configured).unwrap_or_default();
    RanWith {
        model,
        effort: effort_or_default(seen.effort.as_deref().or(effort)),
        tool: seen.version.map(|v| format!("codex-cli {v}")).or_else(|| version(bin)).unwrap_or_default(),
    }
}

/// `$CODEX_HOME/sessions`.
pub fn codex_sessions() -> Option<PathBuf> {
    Some(super::models::codex_home()?.join("sessions"))
}

/// What a Codex rollout says.
#[derive(Default)]
struct Rollout {
    model: Option<String>,
    effort: Option<String>,
    version: Option<String>,
}

/// How many days of `sessions/YYYY/MM/DD` folders [`rollout`] looks in,
/// newest first (a resumed chat's file stays in the day it began).
const DAYS_SEARCHED: usize = 400;

/// The rollout of `thread`: its last `turn_context`'s model and effort
/// and its `session_meta`'s `cli_version`.
fn rollout(sessions: &Path, thread: &str) -> Option<Rollout> {
    let file = rollout_file(sessions, thread)?;
    let mut found = Rollout::default();
    for line in std::fs::read_to_string(file).ok()?.lines() {
        // Most lines are messages; only these two kinds are parsed.
        if !line.contains("\"turn_context\"") && !line.contains("\"session_meta\"") {
            continue;
        }
        let Ok(event) = serde_json::from_str::<Value>(line) else { continue };
        let payload = &event["payload"];
        let text = |key: &str| payload[key].as_str().map(str::trim).filter(|s| !s.is_empty()).map(String::from);
        match event["type"].as_str() {
            Some("turn_context") => {
                found.model = text("model").or(found.model.take());
                found.effort = text("effort").or(found.effort.take());
            }
            Some("session_meta") => found.version = text("cli_version").or(found.version.take()),
            _ => {}
        }
    }
    Some(found)
}

/// The rollout file of `thread`, found once: a resumed chat's stays put.
fn rollout_file(sessions: &Path, thread: &str) -> Option<PathBuf> {
    static FOUND: Mutex<Option<HashMap<(PathBuf, String), PathBuf>>> = Mutex::new(None);
    let key = (sessions.to_path_buf(), thread.to_string());
    let known = FOUND.lock().ok().and_then(|found| found.as_ref()?.get(&key).cloned());
    if let Some(file) = known.filter(|file| file.is_file()) {
        return Some(file);
    }
    let suffix = format!("-{thread}.jsonl");
    let file =
        days(sessions).into_iter().take(DAYS_SEARCHED).find_map(|day| {
            std::fs::read_dir(day).ok()?.flatten().map(|entry| entry.path()).find(|path| {
                path.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.ends_with(&suffix))
            })
        })?;
    if let Ok(mut found) = FOUND.lock() {
        found.get_or_insert_with(HashMap::new).insert(key, file.clone());
    }
    Some(file)
}

/// The `YYYY/MM/DD` folders under `sessions`, newest first.
fn days(sessions: &Path) -> Vec<PathBuf> {
    let sorted = |dir: &Path| -> Vec<PathBuf> {
        let mut dirs: Vec<PathBuf> =
            std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        dirs.sort();
        dirs.reverse();
        dirs
    };
    let mut days = Vec::new();
    for year in sorted(sessions) {
        for month in sorted(&year) {
            days.extend(sorted(&month));
        }
    }
    days
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn usage_from_codex_and_claude_events() {
        let codex = json!({"type": "turn.completed", "usage": {"input_tokens": 900, "cached_input_tokens": 600, "output_tokens": 80}});
        assert_eq!(
            Usage::of_event(&codex),
            Some(Usage { input_tokens: 900, cached_input_tokens: 600, output_tokens: 80, cost_usd: None })
        );
        let claude = json!({"type": "result", "total_cost_usd": 0.012, "usage": {"input_tokens": 10,
            "cache_read_input_tokens": 500, "cache_creation_input_tokens": 90, "output_tokens": 40}});
        assert_eq!(
            Usage::of_event(&claude),
            Some(Usage { input_tokens: 600, cached_input_tokens: 500, output_tokens: 40, cost_usd: Some(0.012) })
        );
        assert_eq!(Usage::of_event(&json!({"type": "turn.completed"})), None);
    }

    #[test]
    fn claude_says_the_model_behind_its_alias_and_its_version() {
        // As `claude -p --output-format stream-json --verbose --model opus` prints them.
        let events = [
            json!({"type": "system", "subtype": "init", "model": "claude-opus-4-5-20251101",
                   "claude_code_version": "2.1.311", "session_id": "s"}),
            json!({"type": "assistant", "message": {"model": "claude-opus-4-5-20251101", "content": []}}),
            json!({"type": "result", "is_error": false, "result": "OK"}),
        ];
        let mut seen = ClaudeSeen::default();
        events.iter().for_each(|event| seen.take(event));
        let ran = seen.ran("opus", None, Path::new("/nonexistent/claude"));
        assert_eq!(
            ran,
            RanWith {
                model: "claude-opus-4-5-20251101".into(),
                effort: "default".into(),
                tool: "Claude Code 2.1.311".into()
            }
        );
        // Without an init event: the assistant message's model.
        let mut seen = ClaudeSeen::default();
        seen.take(&events[1]);
        assert_eq!(seen.ran("opus", Some("high"), Path::new("/nonexistent")).model, "claude-opus-4-5-20251101");
        // Nothing said: the alias, still traceable.
        let ran = ClaudeSeen::default().ran("opus", Some("high"), Path::new("/nonexistent"));
        assert_eq!((ran.model.as_str(), ran.effort.as_str(), ran.tool.as_str()), ("opus", "high", ""));
        assert_eq!(claude_tool("2.1.311 (Claude Code)"), "Claude Code 2.1.311");
    }

    #[test]
    fn codex_says_its_model_effort_and_version_in_the_runs_rollout() {
        let dir = tempfile::tempdir().unwrap();
        let sessions = dir.path();
        let day = sessions.join("2026/12/14");
        std::fs::create_dir_all(&day).unwrap();
        std::fs::create_dir_all(sessions.join("2026/12/13")).unwrap();
        let lines = [
            json!({"type": "session_meta", "payload": {"id": "abc", "cli_version": "0.177.3"}}),
            json!({"type": "turn_context", "payload": {"model": "gpt-5.1-codex", "effort": "medium"}}),
            json!({"type": "turn_context", "payload": {"model": "gpt-5.2-codex", "effort": "high"}}),
        ];
        let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
        std::fs::write(day.join("rollout-2026-12-14T05-24-12-abc.jsonl"), text).unwrap();
        std::fs::write(day.join("rollout-2026-12-14T05-00-00-other.jsonl"), "").unwrap();
        let ran = codex(Some(sessions), Some("abc"), None, Some("low"), Path::new("/nonexistent/codex"));
        assert_eq!(
            ran,
            RanWith { model: "gpt-5.2-codex".into(), effort: "high".into(), tool: "codex-cli 0.177.3".into() }
        );
        // A later turn of the chat: its file, as it is now. A message that
        // mentions turn_context is not one.
        let more = [
            json!({"type": "response_item", "payload": {"text": "a \"turn_context\" in a message"}}),
            json!({"type": "turn_context", "payload": {"model": "gpt-5.3-codex", "effort": "xhigh"}}),
        ];
        let more: String = more.iter().map(|line| format!("{line}\n")).collect();
        let file = day.join("rollout-2026-12-14T05-24-12-abc.jsonl");
        std::fs::write(&file, std::fs::read_to_string(&file).unwrap() + &more).unwrap();
        let ran = codex(Some(sessions), Some("abc"), None, None, Path::new("/nonexistent/codex"));
        assert_eq!((ran.model.as_str(), ran.effort.as_str()), ("gpt-5.3-codex", "xhigh"));
        // No rollout: as asked.
        let ran = codex(Some(sessions), Some("gone"), Some("gpt-5.3"), None, Path::new("/nonexistent/codex"));
        assert_eq!((ran.model.as_str(), ran.effort.as_str()), ("gpt-5.3", "default"));
    }
}
