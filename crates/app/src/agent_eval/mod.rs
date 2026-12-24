//! `mtg-ai-set-creator agent-eval`: the agent's eval suite
//! (`docs/agent-evals.md`). Each case (`evals/cases/*.toml`, [`case`])
//! copies a fixture set to a temporary folder, sends its request through
//! the panel's pipeline (the backend's `reply`, so `prompt::SYSTEM_PROMPT`,
//! `prompt::user_prompt` and `actions::parse_reply`), writes the answer's
//! actions with [`crate::agent::apply_files`] and scores the result
//! ([`checks`], [`report`]). Real backends cost money and time: tests use
//! the `scripted` backend, which answers with the case's own
//! `[scripted] answer`.

pub mod case;
pub mod checks;
pub mod judge;
pub mod report;
pub mod snapshot;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context as _, bail};
use futures::FutureExt as _;
use futures::future::BoxFuture;

use crate::agent::{AgentBackend, AgentContext, AgentReply, AgentRequest};
use case::Case;
use report::{CaseReport, Report};
use snapshot::Snapshot;

pub const USAGE: &str = "agent-eval [--backend auto|codex|claude|stub|scripted] [--model <id>] [--effort <effort>] \
[--cases <id>,…] [--tag <tag>] [--judge] [--compare <report.json>] [--evals <dir>] [--results <dir>] [--timeout <s>] \
[--keep] [--list]";

/// Which backend answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// The Codex CLI if installed, else the Claude CLI.
    Auto,
    Codex,
    Claude,
    /// The app's stub (no LLM; a few fixed phrasings).
    Stub,
    /// Each case's `[scripted] answer`.
    Scripted,
}

impl Choice {
    pub fn parse(name: &str) -> anyhow::Result<Choice> {
        Ok(match name {
            "auto" => Choice::Auto,
            "codex" => Choice::Codex,
            "claude" => Choice::Claude,
            "stub" => Choice::Stub,
            "scripted" => Choice::Scripted,
            other => bail!("unknown backend {other} (auto, codex, claude, stub or scripted)"),
        })
    }

    fn label(self) -> &'static str {
        match self {
            Choice::Auto => "auto",
            Choice::Codex => "codex",
            Choice::Claude => "claude",
            Choice::Stub => "stub",
            Choice::Scripted => "scripted",
        }
    }
}

/// What a run is asked to do.
#[derive(Clone, Debug)]
pub struct Options {
    /// Holds `cases/` and `fixtures/`.
    pub evals: PathBuf,
    pub results: PathBuf,
    pub backend: Choice,
    pub model: Option<String>,
    pub effort: Option<String>,
    /// Only these case ids (all when empty).
    pub cases: Vec<String>,
    pub tag: Option<String>,
    pub judge: bool,
    pub compare: Option<PathBuf>,
    pub timeout: Duration,
    /// Keep each case's set copy (its path is printed).
    pub keep: bool,
}

/// The backend `choice` stands for (none for `scripted`, which is per case).
fn backend(options: &Options) -> anyhow::Result<Option<Arc<dyn AgentBackend>>> {
    use crate::agent::{claude_cli::ClaudeCliBackend, codex_cli::CodexCliBackend};
    let effort = options.effort.clone().or_else(|| Some(crate::agent::models::effort_setting()));
    let codex = || {
        let model = options.model.clone().or_else(|| crate::settings::get_opt(crate::settings::Key::CodexModel));
        CodexCliBackend::with_model(model, effort.clone()).map(|b| Arc::new(b) as Arc<dyn AgentBackend>)
    };
    let claude = || {
        let model = options.model.clone().or_else(|| crate::settings::get_opt(crate::settings::Key::ClaudeModel));
        ClaudeCliBackend::with_model(model, effort.clone()).map(|b| Arc::new(b) as Arc<dyn AgentBackend>)
    };
    Ok(match options.backend {
        Choice::Scripted => None,
        Choice::Stub => Some(Arc::new(crate::agent::stub::StubBackend)),
        Choice::Codex => Some(codex().context("no `codex` executable found")?),
        Choice::Claude => Some(claude().context("no `claude` executable found")?),
        Choice::Auto => Some(
            codex()
                .or_else(claude)
                .context("neither `codex` nor `claude` is installed; use --backend stub or scripted")?,
        ),
    })
}

/// A case's scripted answer, read as an LLM's would be.
struct Scripted(String);

impl AgentBackend for Scripted {
    fn name(&self) -> &str {
        "Scripted"
    }

    fn reply(&self, request: AgentRequest) -> BoxFuture<'static, anyhow::Result<AgentReply>> {
        let answer = self.0.clone();
        async move { Ok(crate::agent::actions::parse_reply(&request.context, &answer)) }.boxed()
    }
}

/// What the agent knows, as `Workspace::agent_context` builds it: the set,
/// its cards on disk and the open file. No other sets (a run must not
/// depend on the machine's recent sets).
pub fn context(root: &Path, open: Option<&str>) -> anyhow::Result<AgentContext> {
    let set = card::project::load_set(root)?;
    let cards = card::project::card_files(root)
        .into_iter()
        .filter_map(|path| {
            let text = std::fs::read_to_string(&path).ok()?;
            Some((path, set.parse_card(&text).ok()?))
        })
        .collect();
    let mut context = AgentContext { root: root.to_path_buf(), set, cards, ..Default::default() };
    if let Some(open) = open {
        let path = root.join(open);
        let text = std::fs::read_to_string(&path).with_context(|| format!("the open file {open} isn't there"))?;
        if card::lore::is_page(root, &path) {
            context.open_lore = Some((path, text));
        } else {
            context.active = Some((path, text));
        }
    }
    Ok(context)
}

/// `request` answered by `backend`, given up after `timeout` (dropping the
/// answer kills the CLI).
fn ask(backend: &dyn AgentBackend, request: AgentRequest, timeout: Duration) -> anyhow::Result<AgentReply> {
    let (tx, rx) = futures::channel::oneshot::channel::<()>();
    std::thread::spawn(move || {
        std::thread::sleep(timeout);
        tx.send(()).ok();
    });
    let reply = backend.reply(request);
    match futures::executor::block_on(futures::future::select(reply, rx)) {
        futures::future::Either::Left((reply, _)) => reply,
        futures::future::Either::Right(_) => bail!("timed out after {} s", timeout.as_secs()),
    }
}

/// Runs one case in a copy of its fixture under `work`; never fails, a
/// problem is the case's error.
pub fn run_case(case: &Case, options: &Options, backend: Option<&dyn AgentBackend>, work: &Path) -> CaseReport {
    let mut report = CaseReport { id: case.id.clone(), title: case.title.clone(), ..Default::default() };
    if let Err(err) = run_case_in(case, options, backend, work, &mut report) {
        report.error = Some(format!("{err:#}"));
    }
    report.score = report::score(&report);
    report.passed = report::passed(&report);
    report
}

fn run_case_in(
    case: &Case,
    options: &Options,
    backend: Option<&dyn AgentBackend>,
    work: &Path,
    report: &mut CaseReport,
) -> anyhow::Result<()> {
    let root = work.join(&case.id);
    case::copy_set(&case.fixture_dir(&options.evals), &root)?;
    case::write_files(&root, &case.files)?;
    let root = card::platform::canonical_or_same(&root);
    let before = Snapshot::take(&root)?;
    let scripted;
    let backend: &dyn AgentBackend = match backend {
        Some(backend) => backend,
        None => {
            let answer = case.scripted.as_ref().context("the case has no [scripted] answer")?;
            scripted = Scripted(answer.answer.clone());
            &scripted
        }
    };
    let message = case.message(&root)?;
    let request = AgentRequest {
        context: context(&root, case.open.as_deref())?,
        message: message.clone(),
        history: Vec::new(),
        stream: None,
        chat: None,
    };
    let started = Instant::now();
    let reply = ask(backend, request, options.timeout);
    report.seconds = (started.elapsed().as_secs_f64() * 10.0).round() / 10.0;
    let reply = reply?;
    report.usage = reply.usage;
    report.answer = reply.text.chars().take(1_000).collect();
    report.actions = reply.actions.len();
    report.salvaged = reply.bad_json.is_some() || reply.cut_off.is_some();
    report.failed_actions = reply.errors.clone();
    let outcome = crate::agent::apply_files::apply(&root, reply.actions.clone());
    report.failed_actions.extend(outcome.failed);
    report.changes = outcome
        .applied
        .iter()
        .map(|chip| {
            let mut line = format!("{} {}", chip.verb, card::paths::rel(&root, &chip.path));
            if !chip.changes.is_empty() {
                line.push_str(&format!(" ({})", chip.changes.join(", ")));
            }
            line
        })
        .chain(outcome.art.iter().map(|(path, n)| format!("Art asked for {} ×{n}", card::paths::rel(&root, path))))
        .collect();
    let after = Snapshot::take(&root)?;
    report.broken_files = after.broken.difference(&before.broken).cloned().collect();
    use card::lint::Severity;
    let art = snapshot::is_art_prompt_lint;
    report.new_errors = after.new_lints(&before, |id, severity| severity == Severity::Error && !art(id));
    report.new_warnings = after.new_lints(&before, |id, severity| severity == Severity::Warn && !art(id));
    report.new_art_prompt_lints = after.new_lints(&before, |id, severity| severity != Severity::Info && art(id));
    report.checks = case.checks.iter().map(|check| check.run(&before, &after)).collect();
    if options.judge {
        let message = judge::message(&message, &reply.text, case.judge_notes.as_deref(), &before, &after);
        let request =
            AgentRequest { context: context(&root, None)?, message, history: Vec::new(), stream: None, chat: None };
        match ask(backend, request, options.timeout) {
            Ok(answer) => report.judge = judge::parse(&answer.text),
            Err(err) => eprintln!("{}: the judge failed: {err:#}", case.id),
        }
    }
    Ok(())
}

/// The checkout's short commit, `+dirty` with uncommitted changes; the
/// build's commit outside a checkout.
fn commit(dir: &Path) -> String {
    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .args(args)
            .current_dir(dir)
            .output()
            .ok()
            .filter(|out| out.status.success())
            .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
    };
    match git(&["rev-parse", "--short", "HEAD"]) {
        Some(sha) => match git(&["status", "--porcelain"]) {
            Some(status) if !status.is_empty() => format!("{sha}+dirty"),
            _ => sha,
        },
        None => crate::build_info::current().commit.to_string(),
    }
}

/// A new folder for a run's set copies: one per run, also when runs
/// overlap in one process (tests).
fn work_dir() -> PathBuf {
    static RUNS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = RUNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis();
    std::env::temp_dir().join(format!("mtg-agent-eval-{}-{now}-{n}", std::process::id()))
}

/// Runs the cases `options` picks and returns the report (not saved).
pub fn run(options: &Options) -> anyhow::Result<Report> {
    let mut cases = case::load_all(&options.evals.join("cases"))?;
    if !options.cases.is_empty() {
        for id in &options.cases {
            anyhow::ensure!(cases.iter().any(|case| &case.id == id), "no case {id}");
        }
        cases.retain(|case| options.cases.contains(&case.id));
    }
    if let Some(tag) = &options.tag {
        cases.retain(|case| case.tags.contains(tag));
    }
    anyhow::ensure!(!cases.is_empty(), "no cases to run");
    let backend = backend(options)?;
    let name = backend.as_ref().map(|backend| backend.name().to_string()).unwrap_or("Scripted".into());
    let work = work_dir();
    let mut report = Report {
        version: report::REPORT_VERSION,
        started: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        backend: name,
        commit: commit(&options.evals),
        judge: options.judge,
        ..Default::default()
    };
    for (n, case) in cases.iter().enumerate() {
        eprintln!("[{}/{}] {}: {}", n + 1, cases.len(), case.id, case.title);
        let result = run_case(case, options, backend.as_deref(), &work);
        if let Some(err) = &result.error {
            eprintln!("    error: {err}");
        }
        report.cases.push(result);
    }
    // What the answers ran with, from the first run that said.
    if let Some(ran) = ran_with(options, backend.as_deref()) {
        (report.model, report.effort, report.tool) = (ran.model, ran.effort, ran.tool);
    }
    if options.keep {
        eprintln!("the sets are kept in {}", work.display()); // slash-ok: a folder on this machine
    } else {
        std::fs::remove_dir_all(&work).ok();
    }
    report.total_up();
    Ok(report)
}

/// The model, effort and CLI, for the report's header: asked as a CLI
/// run would report them, without a run.
fn ran_with(options: &Options, backend: Option<&dyn AgentBackend>) -> Option<crate::agent::ran::RanWith> {
    let backend = backend?;
    let name = backend.name();
    let effort = options.effort.clone().unwrap_or_else(crate::agent::models::effort_setting);
    let effort = if effort.is_empty() { "default".to_string() } else { effort };
    if name.starts_with("Codex") {
        let bin = crate::agent::codex_cli::find_codex()?;
        Some(crate::agent::ran::codex(None, None, options.model.as_deref(), Some(&effort), &bin))
    } else {
        Some(crate::agent::ran::RanWith { model: name.to_string(), effort, tool: String::new() })
    }
}

/// Saves `report` as `<results>/<time>-<backend>.json` and `.md`; returns
/// the JSON's path.
pub fn save(report: &Report, options: &Options, before: Option<(&Report, &str)>) -> anyhow::Result<PathBuf> {
    std::fs::create_dir_all(&options.results)?;
    let stamp = report.started.replace([' ', ':'], "-");
    let stem = format!("{stamp}-{}", options.backend.label());
    let json = options.results.join(format!("{stem}.json"));
    std::fs::write(&json, serde_json::to_string_pretty(report)? + "\n")?;
    std::fs::write(options.results.join(format!("{stem}.md")), report.markdown(before))?;
    Ok(json)
}

/// The evals folder when none is given: `./evals`, else the checkout's.
fn default_evals() -> PathBuf {
    let here = PathBuf::from("evals");
    if here.join("cases").is_dir() {
        return std::path::absolute(&here).unwrap_or(here);
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../evals")
}

fn parse_args(args: &[String]) -> anyhow::Result<(Options, bool)> {
    let mut flags = crate::cli_args::Args::new(args);
    let evals = flags.value("--evals")?.map(PathBuf::from).unwrap_or_else(default_evals);
    let results = flags.value("--results")?.map(PathBuf::from).unwrap_or_else(|| evals.join("results"));
    let backend = Choice::parse(&flags.value("--backend")?.unwrap_or("auto".into()))?;
    let cases = flags
        .value("--cases")?
        .map(|list| list.split(',').map(|id| id.trim().to_string()).filter(|id| !id.is_empty()).collect())
        .unwrap_or_default();
    let timeout = flags.number("--timeout", 1..=7200u64, || "--timeout takes seconds, 1 to 7200".into())?;
    let options = Options {
        model: flags.value("--model")?,
        effort: flags.value("--effort")?,
        tag: flags.value("--tag")?,
        compare: flags.value("--compare")?.map(PathBuf::from),
        judge: flags.switch("--judge"),
        keep: flags.switch("--keep"),
        timeout: Duration::from_secs(timeout.unwrap_or(600)),
        evals,
        results,
        backend,
        cases,
    };
    let list = flags.switch("--list");
    let rest = flags.positional()?;
    anyhow::ensure!(rest.is_empty(), "unexpected {}", rest.join(" "));
    Ok((options, list))
}

/// The subcommand.
pub fn run_cli(args: &[String]) {
    let (options, list) = match parse_args(args) {
        Ok(parsed) => parsed,
        Err(err) => {
            eprintln!("agent-eval: {err:#}\nusage: mtg-ai-set-creator {USAGE}");
            std::process::exit(2);
        }
    };
    crate::cli_args::exit_on_error("agent-eval", main(&options, list));
}

fn main(options: &Options, list: bool) -> anyhow::Result<()> {
    if list {
        for case in case::load_all(&options.evals.join("cases"))? {
            println!("{:<28} {}  [{}]", case.id, case.title, case.tags.join(", "));
        }
        return Ok(());
    }
    let before = match &options.compare {
        Some(path) => {
            let text = std::fs::read_to_string(path).with_context(|| format!("couldn't read {}", path.display()))?; // slash-ok: a file on this machine
            Some(serde_json::from_str::<Report>(&text).with_context(|| format!("{} isn't a report", path.display()))?) // slash-ok: likewise
        }
        None => None,
    };
    let report = run(options)?;
    let shown = options.compare.as_ref().map(|path| path.display().to_string()); // slash-ok: a file on this machine
    let json = save(&report, options, before.as_ref().zip(shown.as_deref()))?;
    print!("{}", report.table(before.as_ref()));
    println!("report: {}", json.display()); // slash-ok: a file on this machine
    Ok(())
}
