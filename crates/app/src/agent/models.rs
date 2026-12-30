//! Which backend and model answer: the agent panel's header picks one per
//! chat, Settings ▸ Agent the default. The models each CLI offers are
//! asked of it where it can say: `codex debug models` (Codex's model
//! catalog, else its `models_cache.json`) and the aliases `claude --help`
//! names for `--model`; a curated list fills in when it can't, and
//! "Custom…" takes any model id. Asking runs the CLIs, so [`detect`] runs
//! off the main thread and [`cached`] keeps what it found.
//!
//! A choice has a reasoning effort too ([`EFFORTS`]): empty is the CLI's
//! default, for Codex its config's `model_reasoning_effort`, else
//! [`CODEX_EFFORT`].

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::Value;

use super::model_options::{self, ModelOptions, Speed};
use super::{AgentBackend, claude_cli, codex_cli, stub};
use crate::settings::{self, Key};

/// Who answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Engine {
    Codex,
    Claude,
    /// The built-in stub, when no CLI is installed.
    Stub,
}

impl Engine {
    /// As the backend setting and a chat's file say it.
    pub fn id(self) -> &'static str {
        match self {
            Engine::Codex => "codex",
            Engine::Claude => "claude",
            Engine::Stub => "stub",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        match id.trim().to_lowercase().as_str() {
            "codex" => Some(Engine::Codex),
            "claude" => Some(Engine::Claude),
            "stub" => Some(Engine::Stub),
            _ => None,
        }
    }

    /// The menu's section heading.
    pub fn label(self) -> &'static str {
        match self {
            Engine::Codex => "Codex CLI",
            Engine::Claude => "Claude CLI",
            Engine::Stub => "Built-in helper",
        }
    }

    /// The header's first word.
    pub fn short(self) -> &'static str {
        match self {
            Engine::Codex => "Codex",
            Engine::Claude => "Claude",
            Engine::Stub => "Helper",
        }
    }

    /// The setting that holds its model.
    pub fn model_key(self) -> Option<Key> {
        match self {
            Engine::Codex => Some(Key::CodexModel),
            Engine::Claude => Some(Key::ClaudeModel),
            Engine::Stub => None,
        }
    }
}

/// A model to pick: its id, as the CLI takes it, and how the menu says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    pub id: String,
    pub label: String,
}

impl Model {
    fn new(id: &str, label: &str) -> Self {
        Self { id: id.to_string(), label: label.to_string() }
    }
}

/// A backend, its model, its reasoning effort and its speed; an empty
/// model or effort is the CLI's own default, [`Speed::Standard`] sends no
/// flag ([`super::model_options`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub engine: Engine,
    pub model: String,
    pub effort: String,
    pub speed: Speed,
}

impl Choice {
    pub fn new(engine: Engine, model: impl Into<String>) -> Self {
        Self { engine, model: model.into().trim().to_string(), effort: String::new(), speed: Speed::Standard }
    }

    /// At `speed` (Standard: the CLI's usual speed).
    pub fn with_speed(mut self, speed: Speed) -> Self {
        self.speed = speed;
        self
    }

    /// With reasoning effort `effort` (empty: the default).
    pub fn with_effort(mut self, effort: impl Into<String>) -> Self {
        self.effort = valid_effort(&effort.into());
        self
    }

    /// The effort the header's button shows: the one picked, else the
    /// default as the value it is (`codex_config`, Codex's config's, else
    /// [`CODEX_EFFORT`]), "default" for Claude's; none for the helper.
    pub fn effort_label(&self, codex_config: Option<&str>) -> Option<String> {
        Some(match (self.engine, self.effort.as_str()) {
            (Engine::Stub, _) => return None,
            (Engine::Codex, "") => codex_config.unwrap_or(CODEX_EFFORT).to_string(),
            (_, "") => "default".to_string(),
            (_, effort) => effort.to_string(),
        })
    }

    /// `codex:gpt-6.2-sol`, as a chat's file keeps it.
    pub fn key(&self) -> String {
        format!("{}:{}", self.engine.id(), self.model)
    }

    pub fn parse(key: &str) -> Option<Self> {
        let (engine, model) = key.split_once(':').unwrap_or((key, ""));
        Some(Self::new(Engine::from_id(engine)?, model))
    }

    /// "Codex · gpt-6.2-sol": the header's label. The CLI's default shows
    /// as the model it is, when known.
    pub fn label(&self, default: Option<&str>) -> String {
        let model = match (self.engine, self.model.as_str(), default) {
            (Engine::Stub, _, _) => return Engine::Stub.label().to_string(),
            (_, "", Some(default)) => default.to_string(),
            (_, "", None) => "default".to_string(),
            (_, model, _) => model.to_string(),
        };
        format!("{} · {model}", self.engine.short())
    }
}

/// The reasoning efforts both CLIs take, least first: Codex's
/// `model_reasoning_effort` (its model catalog lists them per model) and
/// Claude's `--effort`. Codex's `ultra` (on some models) is left out: it
/// hands work to sub-agents, which the app turns off.
pub const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

/// Codex's effort when its config names none.
pub const CODEX_EFFORT: &str = "xhigh";

/// `effort` if it is one of [`EFFORTS`] (any case), else empty: the
/// default.
pub fn valid_effort(effort: &str) -> String {
    let effort = effort.trim().to_lowercase();
    match EFFORTS.contains(&effort.as_str()) {
        true => effort,
        false => String::new(),
    }
}

/// The reasoning effort setting (`MTG_REASONING_EFFORT`), empty for the
/// default or a value no CLI takes.
pub fn effort_setting() -> String {
    valid_effort(&settings::get(Key::ReasoningEffort))
}

/// What `engine`'s default effort is, as its menu entry says it: Codex's
/// as the value it is, "xhigh (your Codex default)" when its config
/// (`codex_config`) names it, else "xhigh (default)"; "Claude's default".
pub fn default_effort_label(engine: Engine, codex_config: Option<&str>) -> String {
    match (engine, codex_config) {
        (Engine::Codex, Some(effort)) => format!("{effort} (your Codex default)"),
        (Engine::Codex, None) => format!("{CODEX_EFFORT} (default)"),
        (Engine::Claude, _) => "Claude's default".to_string(),
        (Engine::Stub, _) => "default".to_string(),
    }
}

/// Codex's models when it can't be asked. Codex's own list (its catalog)
/// is used when it can.
pub const CODEX_FALLBACK: [&str; 6] =
    ["gpt-6.2-sol", "gpt-6.2-astra", "gpt-6.1-terra", "gpt-6.1-sol", "gpt-6-sol", "gpt-5.6-sol"];

/// Claude's aliases (each the latest of its family) and full model ids.
pub const CLAUDE_FALLBACK: [(&str, &str); 8] = [
    ("fable", "fable (latest Fable)"),
    ("opus", "opus (latest Opus)"),
    ("sonnet", "sonnet (latest Sonnet)"),
    ("haiku", "haiku (latest Haiku)"),
    ("claude-fable-5-1", "claude-fable-5-1"),
    ("claude-opus-5-5", "claude-opus-5-5"),
    ("claude-sonnet-5-5", "claude-sonnet-5-5"),
    ("claude-haiku-5-5", "claude-haiku-5-5"),
];

/// The models Codex lists (not the hidden ones) in its model catalog:
/// `codex debug models`, or its `models_cache.json`.
pub fn codex_from_catalog(json: &str) -> Vec<Model> {
    let Ok(value) = serde_json::from_str::<Value>(json) else { return Vec::new() };
    let models = value.get("models").and_then(Value::as_array).or_else(|| value.as_array());
    models
        .into_iter()
        .flatten()
        .filter(|model| model.get("visibility").and_then(Value::as_str).is_none_or(|v| v == "list"))
        .filter_map(|model| {
            let id = model.get("slug").and_then(Value::as_str)?;
            let name = model.get("display_name").and_then(Value::as_str).unwrap_or(id);
            let label = match name.eq_ignore_ascii_case(id) {
                true => id.to_string(),
                false => format!("{id} ({name})"),
            };
            Some(Model { id: id.to_string(), label })
        })
        .collect()
}

/// The aliases `claude --help` names in `--model`'s help ('fable',
/// 'opus', …).
pub fn claude_aliases_from_help(help: &str) -> Vec<String> {
    let Some(start) = help.find("--model") else { return Vec::new() };
    // The option's paragraph: up to the next option.
    let rest = &help[start + "--model".len()..];
    let end = rest.find("\n  -").unwrap_or(rest.len());
    let mut out = Vec::new();
    for part in rest[..end].split('\'').skip(1).step_by(2) {
        let alias = part.trim();
        let plain = !alias.is_empty() && alias.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
        if plain && !out.iter().any(|known| known == alias) {
            out.push(alias.to_string());
        }
    }
    out
}

/// Claude's models: the aliases its help names, then the curated ones.
pub fn claude_models(aliases: &[String]) -> Vec<Model> {
    let mut out: Vec<Model> = aliases
        .iter()
        .map(|alias| {
            let label = CLAUDE_FALLBACK.iter().find(|(id, _)| id == alias).map_or(alias.as_str(), |(_, label)| label);
            Model::new(alias, label)
        })
        .collect();
    for (id, label) in CLAUDE_FALLBACK {
        if !out.iter().any(|model| model.id == id) {
            out.push(Model::new(id, label));
        }
    }
    out
}

/// The `model` in Codex's config (`$CODEX_HOME/config.toml`, else
/// `~/.codex/config.toml`): what "default" means for Codex.
pub fn codex_default_model() -> Option<String> {
    config_model(&codex_config()?)
}

/// The `model_reasoning_effort` in Codex's config, if it names one.
pub fn codex_config_effort() -> Option<String> {
    config_effort(&codex_config()?)
}

/// Codex's config file's text.
pub fn codex_config() -> Option<String> {
    std::fs::read_to_string(codex_home()?.join("config.toml")).ok()
}

/// The `model` in Codex's config text.
pub fn config_model(config: &str) -> Option<String> {
    config_string(config, "model")
}

/// The `model_reasoning_effort` in Codex's config text, lowercase.
pub fn config_effort(config: &str) -> Option<String> {
    config_string(config, "model_reasoning_effort").map(|effort| effort.to_lowercase())
}

/// The `service_tier` in Codex's config text ("fast", "flex"), lowercase.
pub fn config_service_tier(config: &str) -> Option<String> {
    config_string(config, "service_tier").map(|tier| tier.to_lowercase())
}

fn config_string(config: &str, key: &str) -> Option<String> {
    let table = config.parse::<toml::Table>().ok()?;
    let value = table.get(key)?.as_str()?.trim();
    (!value.is_empty()).then(|| value.to_string())
}

/// The effort a Codex run passes (`-c model_reasoning_effort=…`): the one
/// picked; with none, nothing when Codex's config names one (Codex reads
/// it), else [`CODEX_EFFORT`], so the default is what the header says.
pub fn codex_effort_arg(picked: Option<&str>, configured: Option<&str>) -> Option<String> {
    match (picked.map(str::trim).filter(|effort| !effort.is_empty()), configured) {
        (Some(picked), _) => Some(picked.to_string()),
        (None, Some(_)) => None,
        (None, None) => Some(CODEX_EFFORT.to_string()),
    }
}

pub(crate) fn codex_home() -> Option<PathBuf> {
    std::env::var_os("CODEX_HOME").map(PathBuf::from).or_else(|| dirs::home_dir().map(|home| home.join(".codex")))
}

/// Each installed backend and its models, in the menu's order; the
/// built-in helper only when no CLI is installed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Available {
    pub engines: Vec<(Engine, Vec<Model>)>,
    /// Codex's configured default model.
    pub codex_default: Option<String>,
    /// Codex's configured reasoning effort.
    pub codex_effort: Option<String>,
    /// Whether the installed `claude` takes `--effort` (its help names it).
    pub claude_effort: bool,
    /// What each model the CLIs describe offers (Codex's catalog), by
    /// backend and model id.
    pub options: Vec<(Engine, String, ModelOptions)>,
    /// `claude --version`, when it says.
    pub claude_version: Option<(u32, u32, u32)>,
    /// The Claude models with a fast mode ([`model_options::claude_fast_models`]).
    pub claude_fast: Vec<String>,
}

impl Available {
    pub fn models(&self, engine: Engine) -> &[Model] {
        self.engines.iter().find(|(e, _)| *e == engine).map_or(&[], |(_, models)| models.as_slice())
    }

    /// The model the header shows for `engine`'s default.
    pub fn default_model(&self, engine: Engine) -> Option<&str> {
        match engine {
            Engine::Codex => self.codex_default.as_deref(),
            _ => None,
        }
    }

    /// Without asking the CLIs: the curated lists for those installed.
    pub fn fallback(codex: bool, claude: bool) -> Self {
        let mut engines = Vec::new();
        if codex {
            engines.push((Engine::Codex, CODEX_FALLBACK.iter().map(|id| Model::new(id, id)).collect()));
        }
        if claude {
            engines.push((Engine::Claude, claude_models(&[])));
        }
        if engines.is_empty() {
            engines.push((Engine::Stub, Vec::new()));
        }
        Self { engines, claude_effort: claude, ..Self::default() }
    }

    /// What `engine`'s `model` offers, if its CLI said.
    pub fn options(&self, engine: Engine, model: &str) -> Option<&ModelOptions> {
        self.options.iter().find(|(e, id, _)| *e == engine && id == model).map(|(_, _, options)| options)
    }

    /// Whether the header offers a reasoning effort for `engine`.
    pub fn has_effort(&self, engine: Engine) -> bool {
        match engine {
            Engine::Codex => true,
            Engine::Claude => self.claude_effort,
            Engine::Stub => false,
        }
    }
}

/// What a menu of `engine`'s models lists, in order: for Codex its
/// default first (id "", "gpt-6.2-astra (default)" when its config names
/// one), without the list's own entry for that model, then `list`.
pub fn entries(engine: Engine, list: &[Model], default: Option<&str>) -> Vec<Model> {
    let mut out = Vec::new();
    if engine == Engine::Codex {
        out.push(Model::new("", &default.map_or("Default".into(), |model| format!("{model} (default)"))));
    }
    out.extend(list.iter().filter(|model| engine != Engine::Codex || Some(model.id.as_str()) != default).cloned());
    out
}

/// How long a CLI may take to say its models.
const ASK_TIMEOUT: Duration = Duration::from_secs(10);

/// Runs `bin` with `args` and returns its output, or `None` if it fails
/// or takes longer than [`ASK_TIMEOUT`]. The CLI is guarded as the
/// agent's are, so quitting kills it ([`crate::cli_process::kill_all`]):
/// asked at launch, it would otherwise outlive a quick quit.
fn ask(bin: &Path, args: &[&str]) -> Option<String> {
    ask_within(bin, args, ASK_TIMEOUT)
}

/// [`ask`], with `timeout` for the whole run, its exit included. Stopped,
/// the CLI is killed with whatever it started, as the art's and the bots'
/// are ([`crate::art::process::run_for`]).
fn ask_within(bin: &Path, args: &[&str], timeout: Duration) -> Option<String> {
    let mut command = crate::find_bin::command(bin);
    command.args(args);
    let out = futures::executor::block_on(crate::art::process::run_for(command, Vec::new(), Some(timeout))).ok()?;
    String::from_utf8(out).ok()
}

/// Asks the installed CLIs for their models (blocking: run it off the
/// main thread) and keeps the answer for [`cached`].
pub fn detect() -> Available {
    let mut found = Available::fallback(false, false);
    found.engines.clear();
    if let Some(bin) = codex_cli::find_codex() {
        let json = ask(&bin, &["debug", "models"]).filter(|json| !codex_from_catalog(json).is_empty()).or_else(|| {
            let json = std::fs::read_to_string(codex_home()?.join("models_cache.json")).ok()?;
            Some(json).filter(|json| !codex_from_catalog(json).is_empty())
        });
        let catalog = json.as_deref().map(codex_from_catalog);
        let options = json.as_deref().map(model_options::codex_catalog_options).unwrap_or_default();
        found.options.extend(options.into_iter().map(|(id, options)| (Engine::Codex, id, options)));
        let models = catalog.unwrap_or_else(|| CODEX_FALLBACK.iter().map(|id| Model::new(id, id)).collect());
        found.engines.push((Engine::Codex, models));
        found.codex_default = codex_default_model();
        found.codex_effort = codex_config_effort();
    }
    if let Some(bin) = claude_cli::find_claude() {
        let help = ask(&bin, &["--help"]);
        let aliases = help.as_deref().map(claude_aliases_from_help).unwrap_or_default();
        found.engines.push((Engine::Claude, claude_models(&aliases)));
        // Unknown when the help can't be read: assume a current CLI.
        found.claude_effort = help.is_none_or(|help| claude_takes_effort(&help));
        found.claude_version = ask(&bin, &["--version"]).as_deref().and_then(model_options::claude_version);
        found.claude_fast =
            model_options::claude_json().as_deref().map(model_options::claude_fast_models).unwrap_or_default();
    }
    if found.engines.is_empty() {
        found.engines.push((Engine::Stub, Vec::new()));
    }
    *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some(found.clone());
    found
}

/// Whether `claude --help` names `--effort`.
pub fn claude_takes_effort(help: &str) -> bool {
    help.contains("--effort ")
}

static CACHE: Mutex<Option<Available>> = Mutex::new(None);

/// What [`detect`] found last, if it ran.
pub fn cached() -> Option<Available> {
    CACHE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// A named CLI becoming unavailable isn't an opt-in to offline shortcuts.
pub(super) fn needs_provider() -> bool {
    matches!(Engine::from_id(&settings::get(Key::AgentBackend)), Some(Engine::Claude | Engine::Codex))
}

/// The default choice, from Settings ▸ Agent: the backend setting (on
/// Automatic, the first installed of Codex and Claude), its model and the
/// reasoning effort.
pub fn default_choice() -> Choice {
    let installed = |engine| match engine {
        Engine::Codex => codex_cli::find_codex().is_some(),
        Engine::Claude => claude_cli::find_claude().is_some(),
        Engine::Stub => true,
    };
    let wanted = Engine::from_id(&settings::get(Key::AgentBackend));
    let engine = match wanted {
        Some(engine) if installed(engine) => engine,
        Some(_) => Engine::Stub,
        None => [Engine::Codex, Engine::Claude].into_iter().find(|&e| installed(e)).unwrap_or(Engine::Stub),
    };
    let model = engine.model_key().map(settings::get).unwrap_or_default();
    Choice::new(engine, model).with_effort(effort_setting())
}

/// The backend for `choice`; the stub when its CLI isn't installed.
pub fn backend_for(choice: &Choice) -> Arc<dyn AgentBackend> {
    let model = Some(choice.model.clone()).filter(|model| !model.is_empty());
    let effort = Some(choice.effort.clone()).filter(|effort| !effort.is_empty());
    let found: Option<Arc<dyn AgentBackend>> = match choice.engine {
        Engine::Codex => {
            codex_cli::CodexCliBackend::with_model(model, effort).map(|b| Arc::new(b) as Arc<dyn AgentBackend>)
        }
        Engine::Claude => {
            claude_cli::ClaudeCliBackend::with_model(model, effort).map(|b| Arc::new(b) as Arc<dyn AgentBackend>)
        }
        Engine::Stub => None,
    };
    found.unwrap_or_else(|| Arc::new(stub::StubBackend))
}

/// Makes `choice` the default in Settings ▸ Agent (`settings.toml`): the
/// backend, its model and the reasoning effort.
pub fn save_default(choice: &Choice) -> anyhow::Result<()> {
    for (key, value) in default_values(choice) {
        settings::set(key, value.as_deref())?;
    }
    Ok(())
}

/// The settings `choice` as the default writes: the backend, its model
/// and (not for the helper) the effort (`None`: back to the setting's
/// default, out of the file).
pub fn default_values(choice: &Choice) -> Vec<(Key, Option<String>)> {
    let value = |key: Key, value: &str| {
        let value = value.trim();
        (!value.is_empty() && value != key.default()).then(|| value.to_string())
    };
    let mut out = vec![(Key::AgentBackend, value(Key::AgentBackend, choice.engine.id()))];
    out.extend(choice.engine.model_key().map(|key| (key, value(key, &choice.model))));
    if choice.engine != Engine::Stub {
        out.push((Key::ReasoningEffort, value(Key::ReasoningEffort, &choice.effort)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const CATALOG: &str = r#"{"models": [
        {"slug": "gpt-6.2-sol", "display_name": "GPT-6.2-Sol", "visibility": "list"},
        {"slug": "gpt-reserve", "display_name": "GPT-Reserve", "visibility": "hide"},
        {"slug": "gpt-6-luna", "display_name": "GPT-6 Luna", "visibility": "list"},
        {"slug": "no-visibility"},
        {"display_name": "No slug"}]}"#;

    /// Quitting kills a CLI still saying its models (`codex debug models`
    /// at launch), as it does the agent's: it would outlive the app.
    #[cfg(unix)]
    #[test]
    fn quitting_kills_a_cli_asked_for_its_models() {
        let _alone = crate::cli_process::tests::GUARDED_CHILDREN.write().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("pid");
        let bin = crate::cli_process::tests::fake_cli(
            dir.path(),
            "slow",
            &format!("echo $$ > '{}'\nexec sleep 10", pid_file.display()),
        );
        let started = std::time::Instant::now();
        let asking = std::thread::spawn(move || ask(&bin, &["debug", "models"]));
        while std::fs::read_to_string(&pid_file).map_or(true, |pid| pid.trim().is_empty()) {
            assert!(started.elapsed() < Duration::from_secs(5), "the CLI didn't start");
            std::thread::sleep(Duration::from_millis(20));
        }
        let pid = std::fs::read_to_string(&pid_file).unwrap().trim().to_string();
        // Again until the answer is back: the CLI can say its id a moment
        // before `ask` has it guarded, and a quit then would miss it.
        while !asking.is_finished() {
            crate::cli_process::kill_all();
            assert!(started.elapsed() < Duration::from_secs(5), "waited for the CLI: {:?}", started.elapsed());
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(asking.join().unwrap(), None);
        let alive =
            std::process::Command::new("kill").args(["-0", &pid]).stderr(std::process::Stdio::null()).status().unwrap();
        assert!(!alive.success(), "the CLI outlived the quit");
    }

    /// As npm's `codex` is `node codex.js` running the real `codex`: the
    /// CLI's own process holds the output open, and is stopped with it.
    #[cfg(unix)]
    #[test]
    fn a_cli_asked_for_its_models_answers_or_is_stopped_with_what_it_started() {
        use crate::cli_process::tests::{GUARDED_CHILDREN, fake_cli};
        let _children = GUARDED_CHILDREN.read().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let quick = fake_cli(dir.path(), "quick", "echo noise >&2\necho '{}'");
        assert_eq!(ask(&quick, &["debug", "models"]).as_deref(), Some("{}\n"));
        let failing = fake_cli(dir.path(), "failing", "echo '{}'\nexit 3");
        assert_eq!(ask(&failing, &[]), None);

        let pid_file = dir.path().join("pid");
        let slow = fake_cli(dir.path(), "slow", &format!("sleep 10 &\necho $! > '{}'\nwait", pid_file.display()));
        let started = std::time::Instant::now();
        assert_eq!(ask_within(&slow, &[], Duration::from_millis(1500)), None);
        assert!(started.elapsed() < Duration::from_secs(6), "waited for the CLI: {:?}", started.elapsed());
        let pid = std::fs::read_to_string(&pid_file).unwrap().trim().to_string();
        assert!(!pid.is_empty(), "the CLI didn't start a process of its own");
        // Killed, though the system may take a moment to clear it away.
        let alive = || {
            let status =
                std::process::Command::new("kill").args(["-0", &pid]).stderr(std::process::Stdio::null()).status();
            status.unwrap().success()
        };
        while alive() {
            assert!(started.elapsed() < Duration::from_secs(8), "what the CLI started outlived it");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// The limit covers the CLI's exit too: one that closed its output but
    /// hasn't exited is stopped at the limit, not waited for.
    #[cfg(unix)]
    #[test]
    fn a_cli_asked_for_its_models_that_closed_its_output_is_stopped_at_the_limit() {
        use crate::cli_process::tests::{GUARDED_CHILDREN, assert_killed_with_the_cli, cli_closing_its_output, pid_in};
        let _children = GUARDED_CHILDREN.read().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let started = std::time::Instant::now();
        assert_eq!(ask_within(&cli_closing_its_output(dir.path()), &[], Duration::from_secs(2)), None);
        assert!(started.elapsed() < Duration::from_secs(4), "waited for the CLI: {:?}", started.elapsed());
        assert_killed_with_the_cli(pid_in(&dir.path().join("pid")), dir.path());
    }

    #[test]
    fn codex_lists_the_catalogs_visible_models() {
        let models = codex_from_catalog(CATALOG);
        let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["gpt-6.2-sol", "gpt-6-luna", "no-visibility"]);
        // The display name only when it says more than the id.
        assert_eq!(models[0].label, "gpt-6.2-sol");
        assert_eq!(models[1].label, "gpt-6-luna (GPT-6 Luna)");
        assert!(codex_from_catalog("not json").is_empty());
        assert!(codex_from_catalog("{}").is_empty());
    }

    #[test]
    fn claude_reads_its_aliases_from_the_help() {
        let help = "  --mcp-config <configs...>  Load MCP servers\n  --model <model>  Model for the current session. \
                    Provide\n      an alias for the latest model (e.g.\n      'fable', 'opus', or 'sonnet') or a\n      \
                    model's full name.\n  -n, --name <name>  Set a 'display name'\n";
        assert_eq!(claude_aliases_from_help(help), ["fable", "opus", "sonnet"]);
        assert!(claude_aliases_from_help("no such option").is_empty());
        // The curated list fills in after them, without repeats.
        let models = claude_models(&claude_aliases_from_help(help));
        let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(&ids[..4], ["fable", "opus", "sonnet", "haiku"]);
        assert!(ids.contains(&"claude-opus-5-5"));
        assert_eq!(ids.len(), CLAUDE_FALLBACK.len());
        // An alias the list doesn't know is kept, as it is.
        let models = claude_models(&["mythos".to_string()]);
        assert_eq!(models[0], Model::new("mythos", "mythos"));
    }

    #[test]
    fn codexs_default_is_listed_once_and_marked() {
        let list: Vec<Model> = CODEX_FALLBACK.iter().map(|id| Model::new(id, id)).collect();
        let entries = entries(Engine::Codex, &list, Some("gpt-6.2-astra"));
        assert_eq!(entries[0], Model::new("", "gpt-6.2-astra (default)"));
        assert_eq!(entries.iter().filter(|m| m.label.contains("gpt-6.2-astra")).count(), 1);
        assert_eq!(entries.len(), list.len());
        assert_eq!(super::entries(Engine::Codex, &list, None)[0], Model::new("", "Default"));
        assert_eq!(super::entries(Engine::Claude, &claude_models(&[]), None).len(), CLAUDE_FALLBACK.len());
    }

    #[test]
    fn the_fallback_has_the_installed_clis_else_the_helper() {
        let both = Available::fallback(true, true);
        assert_eq!(both.engines.iter().map(|(e, _)| *e).collect::<Vec<_>>(), [Engine::Codex, Engine::Claude]);
        assert_eq!(both.models(Engine::Codex).len(), CODEX_FALLBACK.len());
        assert!(both.models(Engine::Stub).is_empty());
        let none = Available::fallback(false, false);
        assert_eq!(none.engines, [(Engine::Stub, Vec::new())]);
    }

    #[test]
    fn a_choice_round_trips_as_a_key_and_labels_the_header() {
        let choice = Choice::new(Engine::Claude, " opus ");
        assert_eq!(choice.key(), "claude:opus");
        assert_eq!(Choice::parse("claude:opus"), Some(choice.clone()));
        assert_eq!(Choice::parse("codex"), Some(Choice::new(Engine::Codex, "")));
        assert_eq!(Choice::parse("gemini:pro"), None);
        assert_eq!(choice.label(None), "Claude · opus");
        assert_eq!(Choice::new(Engine::Codex, "").label(Some("gpt-6.2-astra")), "Codex · gpt-6.2-astra");
        assert_eq!(Choice::new(Engine::Codex, "").label(None), "Codex · default");
        assert_eq!(Choice::new(Engine::Stub, "").label(None), "Built-in helper");
    }

    #[test]
    fn a_default_choice_is_written_to_settings_toml_and_read_back() {
        let mut text = String::new();
        for (key, value) in default_values(&Choice::new(Engine::Claude, "opus")) {
            text = settings::Settings::edit(&text, key, value.as_deref()).unwrap();
        }
        let read = settings::Settings::parse(&text);
        assert_eq!(read.get(Key::AgentBackend), Some("claude"));
        assert_eq!(read.get(Key::ClaudeModel), Some("opus"));
        assert!(text.contains("[agent]"), "{text}");
        // Codex's default model leaves the key out; the backend stays.
        for (key, value) in default_values(&Choice::new(Engine::Codex, "")) {
            text = settings::Settings::edit(&text, key, value.as_deref()).unwrap();
        }
        let read = settings::Settings::parse(&text);
        assert_eq!((read.get(Key::AgentBackend), read.get(Key::CodexModel)), (Some("codex"), None));
        assert_eq!(read.get(Key::ClaudeModel), Some("opus"), "the other backend's model is kept");
        // The stub has no model.
        assert_eq!(default_values(&Choice::new(Engine::Stub, "")), [(Key::AgentBackend, Some("stub".into()))]);
    }

    #[test]
    fn model_settings_are_model_lists() {
        assert_eq!(Key::CodexModel.kind(), settings::Kind::Model(Engine::Codex));
        assert_eq!(Key::ClaudeModel.kind(), settings::Kind::Model(Engine::Claude));
    }

    #[test]
    fn codex_default_comes_from_its_config() {
        assert_eq!(
            config_model("model = \"gpt-6.2-astra\"\nmodel_reasoning_effort = \"xhigh\"\n").as_deref(),
            Some("gpt-6.2-astra")
        );
        assert_eq!(config_model("[profiles.x]\nmodel = \"y\"\n"), None);
        assert_eq!(config_model("model = \"\"\n"), None);
    }
}
