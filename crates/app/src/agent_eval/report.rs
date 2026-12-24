//! A run's report: every case's metrics and score, the run's overall
//! score, as JSON (to compare with later) and Markdown (to read), and the
//! summary table printed at the end; `--compare` adds the change against
//! an earlier report.

use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use super::checks::CheckResult;
use super::judge::JudgeScore;
use crate::agent::ran::Usage;

pub const REPORT_VERSION: u32 = 1;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Report {
    pub version: u32,
    /// Local time the run started, `2026-12-24 14:05:09`.
    pub started: String,
    /// The backend's name as the panel shows it ("Codex CLI · default").
    pub backend: String,
    /// The model, effort and CLI the first answer reported.
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub effort: String,
    #[serde(default)]
    pub tool: String,
    /// The checkout's commit, `+dirty` when it has changes.
    pub commit: String,
    pub judge: bool,
    /// The app's check-and-repair round ran after each answer.
    #[serde(default)]
    pub repair: bool,
    /// The agent had its memory of the set (`--memory`).
    #[serde(default = "yes")]
    pub memory: bool,
    /// Each answer was reviewed once before it was written
    /// (`agent/self_review.rs`).
    #[serde(default)]
    pub self_review: bool,
    /// The agent had the app's read-only tools.
    #[serde(default)]
    pub tools: bool,
    pub cases: Vec<CaseReport>,
    pub overall: Overall,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Overall {
    /// The mean of the cases' scores, 0–100.
    pub score: f64,
    pub passed: usize,
    pub total: usize,
    pub seconds: f64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
    /// The judge's mean, 1–5, over the cases it scored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub judge: Option<f64>,
}

/// What the app's check-and-repair step did after the answer
/// (`agent/check.rs`): the problems it found, how many were left after
/// the one repair round, and what the round cost.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct Repair {
    pub asked: usize,
    pub left: usize,
    pub seconds: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<Usage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// What reviewing the answer before writing it did
/// (`agent/self_review.rs`): `kept`, `corrected`, `unparsed` or
/// `failed: …`, and what the review cost (in the case's time and tokens
/// too).
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct Review {
    pub outcome: String,
    pub seconds: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<Usage>,
}

impl Review {
    pub fn of(review: &crate::agent::self_review::Review) -> Review {
        use crate::agent::self_review::Outcome;
        let outcome = match &review.outcome {
            Outcome::Kept => "kept".to_string(),
            Outcome::Corrected => "corrected".to_string(),
            Outcome::Unparsed => "unparsed".to_string(),
            Outcome::Failed(err) => format!("failed: {err}"),
        };
        Review { outcome, seconds: review.seconds, usage: review.usage }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct CaseReport {
    pub id: String,
    pub title: String,
    /// 0–100 ([`score`]).
    pub score: f64,
    /// Every check passed, and the answer was clean: no salvage, no failed
    /// actions, no broken files, no new lint errors.
    pub passed: bool,
    /// The backend failed (or timed out): nothing to score.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub seconds: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<Usage>,
    /// The model, effort and CLI the answer reported running with.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub effort: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tool: String,
    /// The tool calls the answer made, as the status line says them
    /// ("Looking up 3 cards, 1 Scryfall search"); empty for none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tool_calls: String,
    /// How many actions the answer's block held.
    pub actions: usize,
    /// Its JSON broke and the actions before the break were salvaged, or it
    /// was cut off.
    pub salvaged: bool,
    /// Actions that failed: in parsing (the chat's errors) or on writing.
    pub failed_actions: Vec<String>,
    /// Card files that don't parse after the answer (and did before).
    pub broken_files: Vec<String>,
    pub new_errors: Vec<String>,
    pub new_warnings: Vec<String>,
    pub new_art_prompt_lints: Vec<String>,
    /// Cards whose text doesn't fit at a readable size any more (or new
    /// cards whose text doesn't).
    #[serde(default)]
    pub new_overflows: Vec<String>,
    /// The repair round, when one ran ([`Repair`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repair: Option<Repair>,
    /// The self-review, when one ran ([`Review`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<Review>,
    pub checks: Vec<CheckResult>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub judge: Option<JudgeScore>,
    /// What it wrote, a chip each ("Created card/ember_hound.toml").
    pub changes: Vec<String>,
    /// The answer's text, without its actions block (cut at 1,000 characters).
    pub answer: String,
    /// The request's parts and their sizes in characters, as the budget
    /// left them (`prompt::plan`'s summary), without the system prompt.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub prompt: String,
}

/// A case's score, 0–100: 70% the share of its checks that passed, 30%
/// hygiene, which starts at 1 and loses 0.25 for a salvaged or cut-off
/// answer and per broken file, 0.1 per failed action and new lint error,
/// and 0.05 per new warning, new art prompt lint and card whose text no
/// longer fits. A failed run is 0.
pub fn score(case: &CaseReport) -> f64 {
    if case.error.is_some() {
        return 0.0;
    }
    let passed = case.checks.iter().filter(|check| check.passed).count();
    let checks = if case.checks.is_empty() { 1.0 } else { passed as f64 / case.checks.len() as f64 };
    let n = |lines: &[String]| super::snapshot::count(lines) as f64;
    let hygiene = 1.0
        - if case.salvaged { 0.25 } else { 0.0 }
        - 0.25 * case.broken_files.len() as f64
        - 0.1 * case.failed_actions.len() as f64
        - 0.1 * n(&case.new_errors)
        - 0.05 * n(&case.new_warnings)
        - 0.05 * n(&case.new_art_prompt_lints)
        - 0.05 * case.new_overflows.len() as f64;
    let score = 100.0 * (0.7 * checks + 0.3 * hygiene.clamp(0.0, 1.0));
    (score * 10.0).round() / 10.0
}

/// Whether the case passed ([`CaseReport::passed`]).
pub fn passed(case: &CaseReport) -> bool {
    case.error.is_none()
        && case.checks.iter().all(|check| check.passed)
        && !case.salvaged
        && case.failed_actions.is_empty()
        && case.broken_files.is_empty()
        && case.new_errors.is_empty()
}

impl Report {
    /// Works out [`Overall`] from the cases.
    pub fn total_up(&mut self) {
        let cases = &self.cases;
        let total = cases.len();
        let costs: Vec<f64> = cases.iter().filter_map(|case| case.usage?.cost_usd).collect();
        let judged: Vec<f64> = cases.iter().filter_map(|case| case.judge.as_ref().map(JudgeScore::mean)).collect();
        self.overall = Overall {
            score: if total == 0 {
                0.0
            } else {
                round1(cases.iter().map(|case| case.score).sum::<f64>() / total as f64)
            },
            passed: cases.iter().filter(|case| case.passed).count(),
            total,
            seconds: round1(cases.iter().map(|case| case.seconds).sum()),
            input_tokens: cases.iter().filter_map(|case| case.usage).map(|usage| usage.input_tokens).sum(),
            output_tokens: cases.iter().filter_map(|case| case.usage).map(|usage| usage.output_tokens).sum(),
            cost_usd: (!costs.is_empty()).then(|| costs.iter().sum()),
            judge: (!judged.is_empty()).then(|| round1(judged.iter().sum::<f64>() / judged.len() as f64)),
        };
    }

    /// The summary table, a row per case, then the overall line; with
    /// `before`, each score's change.
    pub fn table(&self, before: Option<&Report>) -> String {
        let mut out = String::new();
        let width = self.cases.iter().map(|case| case.id.chars().count()).max().unwrap_or(4).max(4);
        let _ = writeln!(
            out,
            "{:<width$}  {:>5}  {:>6}  {:>6}  {:>4}  {:>5}  {:>3}  {:>6}  {:>6}  {:>6}  result",
            "case", "score", "Δ", "checks", "fail", "lints", "fit", "repair", "secs", "tokens"
        );
        for case in &self.cases {
            let passed = case.checks.iter().filter(|check| check.passed).count();
            let lints = super::snapshot::count(&case.new_errors) + super::snapshot::count(&case.new_warnings);
            let tokens =
                case.usage.map(|usage| (usage.input_tokens + usage.output_tokens).to_string()).unwrap_or("–".into());
            let delta = before
                .and_then(|before| before.case(&case.id))
                .map(|was| delta(case.score - was.score))
                .unwrap_or_default();
            let repair = case.repair.as_ref().map(|repair| format!("{}→{}", repair.asked, repair.left));
            let result = match (&case.error, case.passed) {
                (Some(err), _) => format!("ERROR {}", first_line(err)),
                (None, true) => "pass".into(),
                (None, false) => format!("FAIL {}", failure_summary(case)),
            };
            let _ = writeln!(
                out,
                "{:<width$}  {:>5.1}  {:>6}  {:>6}  {:>4}  {:>5}  {:>3}  {:>6}  {:>6.1}  {:>6}  {result}",
                case.id,
                case.score,
                delta,
                format!("{passed}/{}", case.checks.len()),
                case.failed_actions.len(),
                lints,
                case.new_overflows.len(),
                repair.unwrap_or("–".into()),
                case.seconds,
                tokens,
            );
        }
        let overall = &self.overall;
        let delta =
            before.map(|before| format!(" ({})", delta(overall.score - before.overall.score))).unwrap_or_default();
        let _ = write!(
            out,
            "overall {:.1}{delta} · {}/{} passed · {:.0} s · {} tokens in, {} out",
            overall.score, overall.passed, overall.total, overall.seconds, overall.input_tokens, overall.output_tokens
        );
        if let Some(cost) = overall.cost_usd {
            let _ = write!(out, " · ${cost:.2}");
        }
        if let Some(judge) = overall.judge {
            let _ = write!(out, " · judge {judge:.1}/5");
        }
        out.push('\n');
        out
    }

    pub fn case(&self, id: &str) -> Option<&CaseReport> {
        self.cases.iter().find(|case| case.id == id)
    }

    /// The report as Markdown: what ran, the table, then each case.
    pub fn markdown(&self, before: Option<(&Report, &str)>) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "# Agent eval: {}\n", self.started);
        let _ = writeln!(out, "- Backend: {}", self.backend);
        if !self.model.is_empty() {
            let _ = writeln!(out, "- Model: {} · effort {} · {}", self.model, self.effort, self.tool);
        }
        let _ = writeln!(out, "- Commit: {}", self.commit);
        let _ = writeln!(out, "- Judge: {}", if self.judge { "on" } else { "off" });
        let _ = writeln!(out, "- Check and repair: {}", if self.repair { "on" } else { "off" });
        let _ = writeln!(out, "- Memory: {}", if self.memory { "on" } else { "off" });
        let _ = writeln!(out, "- Self-review: {}", if self.self_review { "on" } else { "off" });
        let _ = writeln!(out, "- Lookup tools: {}", if self.tools { "on" } else { "off" });
        if let Some((_, path)) = before {
            let _ = writeln!(out, "- Compared with: {path}");
        }
        let _ = writeln!(out, "\n```\n{}```\n", self.table(before.map(|(report, _)| report)));
        for case in &self.cases {
            let _ = writeln!(out, "## {} ({:.1}{})\n", case.id, case.score, if case.passed { ", pass" } else { "" });
            let _ = writeln!(out, "{}\n", case.title);
            if let Some(err) = &case.error {
                let _ = writeln!(out, "**Error:** {err}\n");
                continue;
            }
            for check in &case.checks {
                let mark = if check.passed { "✓" } else { "✗" };
                let detail = if check.detail.is_empty() { String::new() } else { format!(" — {}", check.detail) };
                let _ = writeln!(out, "- {mark} {}{detail}", check.check);
            }
            let list = |out: &mut String, label: &str, lines: &[String]| {
                if !lines.is_empty() {
                    let _ = writeln!(out, "- {label}: {}", lines.join("; "));
                }
            };
            list(&mut out, "Failed actions", &case.failed_actions);
            list(&mut out, "Broken files", &case.broken_files);
            list(&mut out, "New lint errors", &case.new_errors);
            list(&mut out, "New warnings", &case.new_warnings);
            list(&mut out, "New art prompt lints", &case.new_art_prompt_lints);
            list(&mut out, "Text that doesn't fit", &case.new_overflows);
            if let Some(repair) = &case.repair {
                let error = repair.error.as_deref().map(|err| format!(" (failed: {err})")).unwrap_or_default();
                let _ = writeln!(
                    out,
                    "- Repair round: {} problems asked, {} left, {:.1} s{error}",
                    repair.asked, repair.left, repair.seconds
                );
            }
            if let Some(review) = &case.review {
                let _ = writeln!(out, "- Self-review: {}, {:.1} s", review.outcome, review.seconds);
            }
            if !case.tool_calls.is_empty() {
                let _ = writeln!(out, "- Tools: {}", case.tool_calls);
            }
            if case.salvaged {
                let _ = writeln!(out, "- The actions block was salvaged or cut off");
            }
            if let Some(judge) = &case.judge {
                let _ = writeln!(
                    out,
                    "- Judge: design {}, templating {}, lore {} — {}",
                    judge.design, judge.templating, judge.lore, judge.notes
                );
            }
            let _ = writeln!(out, "- {} actions in {:.1} s", case.actions, case.seconds);
            if !case.prompt.is_empty() {
                let _ = writeln!(out, "\nThe request's parts (characters):\n\n```\n{}```", case.prompt);
            }
            if !case.changes.is_empty() {
                let _ = writeln!(out, "\nChanges:\n");
                for change in &case.changes {
                    let _ = writeln!(out, "- {change}");
                }
            }
            if !case.answer.trim().is_empty() {
                let _ = writeln!(out, "\nAnswer:\n\n> {}\n", case.answer.trim().replace('\n', "\n> "));
            } else {
                out.push('\n');
            }
        }
        out
    }
}

fn round1(n: f64) -> f64 {
    (n * 10.0).round() / 10.0
}

fn delta(n: f64) -> String {
    match n {
        n if n.abs() < 0.05 => "=".into(),
        n => format!("{n:+.1}"),
    }
}

fn first_line(text: &str) -> &str {
    let line = text.lines().next().unwrap_or_default();
    match line.char_indices().nth(60) {
        Some((at, _)) => &line[..at],
        None => line,
    }
}

/// What failed, in a few words: the first failing check, or the hygiene.
fn failure_summary(case: &CaseReport) -> String {
    if let Some(check) = case.checks.iter().find(|check| !check.passed) {
        return first_line(&check.check).to_string();
    }
    let mut parts = Vec::new();
    if case.salvaged {
        parts.push("salvaged".to_string());
    }
    if !case.failed_actions.is_empty() {
        parts.push(format!("{} failed actions", case.failed_actions.len()));
    }
    if !case.broken_files.is_empty() {
        parts.push(format!("{} broken files", case.broken_files.len()));
    }
    if !case.new_errors.is_empty() {
        parts.push("new lint errors".into());
    }
    parts.join(", ")
}

fn yes() -> bool {
    true
}
