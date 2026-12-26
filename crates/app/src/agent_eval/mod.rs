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
pub mod decks;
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

use crate::agent::ran::Usage;
use crate::agent::{AgentBackend, AgentContext, AgentReply, AgentRequest};
use case::Case;
use report::{CaseReport, Report};
use snapshot::Snapshot;

pub const USAGE: &str = "agent-eval [--backend auto|codex|claude|stub|scripted] [--model <id>] [--effort <effort>] \
[--cases <id>,…] [--tag <tag>] [--repair on|off] [--memory on|off] [--self-review on|off] [--tools on|off] [--without <part>,…] [--judge] [--compare <report.json>] [--evals <dir>] [--results <dir>] [--timeout <s>] \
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
    /// Check the answer's changes and send one repair round for the
    /// problems it brought, as the panel does (`agent/check.rs`).
    pub repair: bool,
    /// Give the agent its memory of the set: the Agent Instructions, and in a case
    /// with a history the recent changes, who wrote what and the rejected
    /// changes (`agent/memory`); off, to measure what they gain.
    pub memory: bool,
    /// Review each answer once before writing it, as the panel does with
    /// Settings ▸ Agent ▸ Review answers before writing them
    /// (`agent/self_review.rs`).
    pub self_review: bool,
    /// Give the agent the app's read-only tools (`agent/tools`).
    pub tools: bool,
    pub compare: Option<PathBuf>,
    pub timeout: Duration,
    /// Keep each case's set copy (its path is printed).
    pub keep: bool,
    /// Parts of the request to leave out, by key (`set map`, `voice`,
    /// `examples`), to measure what they bring.
    pub without: Vec<String>,
}

/// The backend `choice` stands for (none for `scripted`, which is per case).
fn backend(options: &Options) -> anyhow::Result<Option<Arc<dyn AgentBackend>>> {
    use crate::agent::{claude_cli::ClaudeCliBackend, codex_cli::CodexCliBackend};
    let effort = options.effort.clone().or_else(|| Some(crate::agent::models::effort_setting()));
    let codex = || {
        let model = options.model.clone().or_else(|| crate::settings::get_opt(crate::settings::Key::CodexModel));
        CodexCliBackend::with_model(model, effort.clone())
            .map(|b| Arc::new(b.with_tools(options.tools)) as Arc<dyn AgentBackend>)
    };
    let claude = || {
        let model = options.model.clone().or_else(|| crate::settings::get_opt(crate::settings::Key::ClaudeModel));
        ClaudeCliBackend::with_model(model, effort.clone())
            .map(|b| Arc::new(b.with_tools(options.tools)) as Arc<dyn AgentBackend>)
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

/// A case's scripted answers (the first, a repair round's and a
/// self-review's), read as
/// an LLM's would be.
struct Scripted(case::Scripted);

impl AgentBackend for Scripted {
    fn name(&self) -> &str {
        "Scripted"
    }

    fn reply(&self, request: AgentRequest) -> BoxFuture<'static, anyhow::Result<AgentReply>> {
        let message = &request.message;
        let answer = if message.starts_with(crate::agent::check::REPAIR_REQUEST) {
            self.0.repair.clone().unwrap_or_else(|| "Nothing to fix.".into())
        } else if message.starts_with(crate::agent::self_review::REVIEW_REQUEST) {
            self.0.review.clone().unwrap_or_else(|| crate::agent::self_review::NO_CHANGES.into())
        } else {
            self.0.answer.clone()
        };
        async move { Ok(crate::agent::actions::parse_reply(&request.context, &answer)) }.boxed()
    }
}

/// What the agent knows of a set, as `Workspace::agent_context` builds it: the set,
/// its cards on disk and the open file. No other sets (a run must not
/// depend on the machine's recent sets).
pub fn context(root: &Path, open: Option<&str>, tabs: &[String]) -> anyhow::Result<AgentContext> {
    let set = card::project::load_set(root)?;
    let cards = card::project::card_files(root)
        .into_iter()
        .filter_map(|path| {
            let text = std::fs::read_to_string(&path).ok()?;
            Some((path, set.parse_card(&text).ok()?))
        })
        .collect();
    let mut context = AgentContext { root: root.to_path_buf(), set, cards, ..Default::default() };
    for tab in tabs {
        let path = root.join(tab);
        anyhow::ensure!(path.is_file(), "the tab {tab} isn't there");
        context.open_tabs.push(path);
    }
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

/// `request` answered by `backend` (and reviewed once before it counts,
/// with `review`: [`crate::agent::self_review::reply`]), given up after
/// `timeout` (dropping the answer kills the CLI).
fn ask(
    backend: &dyn AgentBackend,
    request: AgentRequest,
    review: bool,
    timeout: Duration,
) -> anyhow::Result<AgentReply> {
    let (tx, rx) = futures::channel::oneshot::channel::<()>();
    std::thread::spawn(move || {
        std::thread::sleep(timeout);
        tx.send(()).ok();
    });
    let reply = Box::pin(crate::agent::self_review::reply(backend, request, review));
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
    let scripted;
    let backend: &dyn AgentBackend = match backend {
        Some(backend) => backend,
        None => {
            let answer = case.scripted.as_ref().context("the case has no [scripted] answer")?;
            scripted = Scripted(answer.clone());
            &scripted
        }
    };
    if let Some(play) = &case.play {
        let ask = Exchange { case, options, backend };
        return decks::run(case, play, options, &ask, work, report);
    }
    let root = work.join(&case.id);
    case::copy_set(&case.fixture_dir(&options.evals), &root)?;
    case::write_history(&root, &case.history)?;
    case::write_files(&root, &case.files)?;
    let root = card::platform::canonical_or_same(&root);
    let before = Snapshot::take(&root)?;
    let message = case.message(&root)?;
    let start = || {
        let mut start = context(&root, case.open.as_deref(), &case.tabs)?;
        start.without.clone_from(&options.without);
        Ok(start)
    };
    let (_, answer) = Exchange { case, options, backend }.run(&root, &start, &message, report)?;
    let after = Snapshot::take(&root)?;
    report.broken_files = after.broken.difference(&before.broken).cloned().collect();
    use card::lint::Severity;
    let art = snapshot::is_art_prompt_lint;
    report.new_errors = after.new_lints(&before, |id, severity| severity == Severity::Error && !art(id));
    report.new_warnings = after.new_lints(&before, |id, severity| severity == Severity::Warn && !art(id));
    report.new_art_prompt_lints = after.new_lints(&before, |id, severity| severity != Severity::Info && art(id));
    report.new_overflows = after.new_overflows(&before);
    report.checks = case.checks.iter().map(|check| check.run(&before, &after)).collect();
    if options.judge {
        let message = judge::message(&message, &answer, case.judge_notes.as_deref(), &before, &after);
        let request = AgentRequest {
            context: context(&root, None, &[])?,
            message,
            history: Vec::new(),
            stream: None,
            chat: None,
        };
        match ask(backend, request, false, options.timeout) {
            Ok(answer) => report.judge = judge::parse(&answer.text),
            Err(err) => eprintln!("{}: the judge failed: {err:#}", case.id),
        }
    }
    Ok(())
}

/// A case's request and answer: what the panel does with a message, on the
/// folder `root` (a set's, or a Play library's).
pub(crate) struct Exchange<'a> {
    case: &'a Case,
    options: &'a Options,
    backend: &'a dyn AgentBackend,
}

impl Exchange<'_> {
    /// Asks `message` with the `context` of the files as they are, writes
    /// the answer's changes and repairs them once; what they were, and the
    /// answer's text.
    fn run(
        &self,
        root: &Path,
        context: &dyn Fn() -> anyhow::Result<AgentContext>,
        message: &str,
        report: &mut CaseReport,
    ) -> anyhow::Result<(Vec<crate::agent::Applied>, String)> {
        let Exchange { case, options, backend } = *self;
        // The stream only for the tool calls' status (`agent::tools::Calls`).
        let (stream, mut chunks) = futures::channel::mpsc::unbounded();
        let mut start = context()?;
        // Real cards as examples, as the panel looks them up for a model.
        let decks = start.play.is_some();
        if backend.wants_examples() && !decks {
            start.examples = crate::agent::examples::collect(&start, message);
        }
        let request = AgentRequest {
            context: remembering(start, case, message, options.memory),
            message: message.to_string(),
            history: Vec::new(),
            stream: Some(stream),
            chat: None,
        };
        report.prompt = crate::agent::prompt::plan(&request.context, &request.history, &request.message).summary();
        let started = Instant::now();
        let reply = ask(backend, request, options.self_review && !decks, options.timeout);
        report.seconds = (started.elapsed().as_secs_f64() * 10.0).round() / 10.0;
        while let Ok(chunk) = chunks.try_recv() {
            if let Some(status) = crate::agent::tools::status_of(&chunk) {
                report.tool_calls = status.to_string();
            }
        }
        let reply = reply?;
        report.usage = reply.usage;
        report.review = reply.review.as_ref().map(report::Review::of);
        if let Some(ran) = &reply.ran {
            report.model.clone_from(&ran.model);
            report.tool.clone_from(&ran.tool);
            report.effort = match ran.effort.as_str() {
                // Codex given no effort runs its config's.
                "default" if ran.tool.starts_with("codex") => crate::agent::models::codex_config_effort()
                    .map(|effort| format!("{effort} (Codex's config)"))
                    .unwrap_or_else(|| ran.effort.clone()),
                _ => ran.effort.clone(),
            };
        }
        report.answer = reply.text.chars().take(1_000).collect();
        report.actions = reply.actions.len();
        report.salvaged = reply.bad_json.is_some() || reply.cut_off.is_some();
        report.failed_actions = reply.errors.clone();
        let mut outcome = crate::agent::apply_files::apply(root, reply.actions.clone());
        report.failed_actions.extend(std::mem::take(&mut outcome.failed));
        commit_answer(root, case, message, &outcome.applied);
        if options.repair {
            self.repair(root, context, (message, &reply), &mut outcome, report)?;
        }
        report.changes = outcome
            .applied
            .iter()
            .map(|chip| {
                let mut line = format!("{} {}", chip.verb, card::paths::rel(root, &chip.path));
                if !chip.changes.is_empty() {
                    line.push_str(&format!(" ({})", chip.changes.join(", ")));
                }
                line
            })
            .chain(outcome.art.iter().map(|(path, n)| format!("Art asked for {} ×{n}", card::paths::rel(root, path))))
            .collect();
        Ok((outcome.applied, reply.text))
    }

    /// The panel's check-and-repair step (`agent/panel/repair.rs`): checks
    /// what the answer wrote (`check::check`) and, when it brought problems,
    /// sends one repair round (`check::repair_request`) with the request and
    /// the answer as the chat's history, writes its answer, and checks again
    /// against the files as they were before the first answer.
    fn repair(
        &self,
        root: &Path,
        context: &dyn Fn() -> anyhow::Result<AgentContext>,
        (message, reply): (&str, &AgentReply),
        outcome: &mut crate::agent::apply_files::Outcome,
        report: &mut CaseReport,
    ) -> anyhow::Result<()> {
        use crate::agent::{Role, check};
        let Exchange { case, options, backend } = *self;
        // What the answer asked of decks and wasn't there to write, too.
        let refused = reply.actions.iter().filter_map(|action| match action {
            crate::agent::AgentAction::Play(edit) => crate::agent::play::check::not_made(&edit.file, &edit.refused),
            _ => None,
        });
        let found = crate::agent::play::check::merged(check::check(root, &outcome.applied), refused.collect());
        let asked = check::count(&found);
        if asked == 0 {
            return Ok(());
        }
        let request = AgentRequest {
            context: remembering(context()?, case, message, options.memory),
            message: check::repair_request(&found),
            history: vec![(Role::User, message.to_string()), (Role::Agent, reply.text.clone())],
            stream: None,
            chat: None,
        };
        let started = Instant::now();
        let answer = ask(backend, request, false, options.timeout);
        let seconds = (started.elapsed().as_secs_f64() * 10.0).round() / 10.0;
        report.seconds += seconds;
        let mut repair = report::Repair { asked, left: asked, seconds, ..Default::default() };
        match answer {
            Ok(answer) => {
                repair.usage = answer.usage;
                report.usage = add_usage(report.usage, answer.usage);
                report.failed_actions.extend(answer.errors.iter().map(|err| format!("repair: {err}")));
                report.salvaged |= answer.bad_json.is_some() || answer.cut_off.is_some();
                report.actions += answer.actions.len();
                let more = crate::agent::apply_files::apply(root, answer.actions);
                report.failed_actions.extend(more.failed.into_iter().map(|err| format!("repair: {err}")));
                outcome.applied.extend(more.applied);
                outcome.art.extend(more.art);
                repair.left = check::count(&check::check(root, &outcome.applied));
            }
            Err(err) => repair.error = Some(format!("{err:#}")),
        }
        report.repair = Some(repair);
        Ok(())
    }
}

/// `context` with what the panel reads from the set's history when a
/// message is sent (the earlier versions, the memory), for a case with a
/// history; as it is for one without.
fn remembering(mut context: AgentContext, case: &Case, message: &str, memory: bool) -> AgentContext {
    if !case.history.is_empty() {
        context.versions = crate::agent::card_history::collect(&context, message);
    }
    if memory {
        context.memory = crate::agent::memory::collect(&context, message);
    }
    context
}

/// Commits what an answer wrote as the agent's, as the panel does, in a
/// case with a history (so the repair round sees who wrote what).
fn commit_answer(root: &Path, case: &Case, message: &str, applied: &[crate::agent::Applied]) {
    if case.history.is_empty() || applied.is_empty() {
        return;
    }
    let Ok(history) = card::history::History::open(root) else { return };
    let files: Vec<String> = applied.iter().map(|chip| card::paths::rel(root, &chip.path)).collect();
    let summary = card::history::describe("Agent: updated", &files);
    if let Err(err) = history.commit_as(&summary, Some(&case::eval_mark(message))) {
        eprintln!("{}: couldn't commit the answer: {err:#}", case.id);
    }
}

/// Two runs' tokens together.
fn add_usage(a: Option<Usage>, b: Option<Usage>) -> Option<Usage> {
    match (a, b) {
        (Some(a), Some(b)) => Some(Usage {
            input_tokens: a.input_tokens + b.input_tokens,
            cached_input_tokens: a.cached_input_tokens + b.cached_input_tokens,
            output_tokens: a.output_tokens + b.output_tokens,
            cost_usd: match (a.cost_usd, b.cost_usd) {
                (None, None) => None,
                (a, b) => Some(a.unwrap_or(0.0) + b.unwrap_or(0.0)),
            },
        }),
        (a, b) => a.or(b),
    }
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
        repair: options.repair,
        memory: options.memory,
        self_review: options.self_review,
        tools: options.tools,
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
    // What the answers ran with, from the first that said.
    if let Some(case) = report.cases.iter().find(|case| !case.model.is_empty()) {
        (report.model, report.effort, report.tool) = (case.model.clone(), case.effort.clone(), case.tool.clone());
    }
    if options.keep {
        eprintln!("the sets are kept in {}", work.display()); // slash-ok: a folder on this machine
    } else {
        std::fs::remove_dir_all(&work).ok();
    }
    report.total_up();
    Ok(report)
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
    let without = flags
        .value("--without")?
        .map(|list| list.split(',').map(|key| key.trim().to_string()).filter(|key| !key.is_empty()).collect())
        .unwrap_or_default();
    let repair = match flags.value("--repair")?.as_deref() {
        None => crate::settings::get_bool(crate::settings::Key::CheckChanges),
        Some("on") => true,
        Some("off") => false,
        Some(other) => bail!("--repair takes on or off, not {other}"),
    };
    let memory = match flags.value("--memory")?.as_deref() {
        None | Some("on") => true,
        Some("off") => false,
        Some(other) => bail!("--memory takes on or off, not {other}"),
    };
    let self_review = match flags.value("--self-review")?.as_deref() {
        None => crate::settings::get_bool(crate::settings::Key::ReviewAnswers),
        Some("on") => true,
        Some("off") => false,
        Some(other) => bail!("--self-review takes on or off, not {other}"),
    };
    let tools = match flags.value("--tools")?.as_deref() {
        None => crate::agent::tools::enabled(),
        Some("on") => true,
        Some("off") => false,
        Some(other) => bail!("--tools takes on or off, not {other}"),
    };
    let timeout = flags.number("--timeout", 1..=7200u64, || "--timeout takes seconds, 1 to 7200".into())?;
    let options = Options {
        model: flags.value("--model")?,
        effort: flags.value("--effort")?,
        tag: flags.value("--tag")?,
        compare: flags.value("--compare")?.map(PathBuf::from),
        judge: flags.switch("--judge"),
        repair,
        memory,
        self_review,
        tools,
        keep: flags.switch("--keep"),
        timeout: Duration::from_secs(timeout.unwrap_or(600)),
        evals,
        results,
        backend,
        cases,
        without,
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
