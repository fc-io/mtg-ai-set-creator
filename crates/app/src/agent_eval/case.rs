//! An eval case: one TOML file under `evals/cases/` (`docs/agent-evals.md`):
//! the set it starts from, the files it adds, the request, the card open
//! in the editor, the checks that score the answer and, for the scripted
//! backend, the answer to give.

use std::path::{Path, PathBuf};

use anyhow::Context as _;
use serde::{Deserialize, Serialize};

use super::checks::Check;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    /// The case's name in reports; the file's stem when left out.
    #[serde(default)]
    pub id: String,
    /// One line on what it asks.
    pub title: String,
    /// The set it starts from, relative to the evals folder
    /// (`fixtures/ember-goals`, `../examples/sample-set`).
    pub fixture: String,
    /// Files written into the copy before the request (a card with a
    /// lint to fix), relative to the set.
    #[serde(default)]
    pub files: Vec<SetupFile>,
    /// The set's history before the request, oldest first: each step
    /// writes its files and commits them, as the agent's answer to its
    /// `prompt` or as the user's edit ([`write_history`]). The fixture
    /// as copied is the first commit, the user's; the case's `files`
    /// come after the steps, not committed (edits the history hasn't
    /// taken in yet).
    #[serde(default)]
    pub history: Vec<HistoryStep>,
    /// The message, as a person would type it in the agent panel.
    #[serde(default)]
    pub request: String,
    /// A request the app builds instead of `request`: `fill-gaps`, the set
    /// page's "✦ Fill skeleton gaps" ([`Case::message`]).
    #[serde(default)]
    pub preset: Option<String>,
    /// The card or lore page open in the editor (the active tab),
    /// relative to the set.
    #[serde(default)]
    pub open: Option<String>,
    /// Other card files open in tabs, relative to the set ("the cards I'm
    /// working on").
    #[serde(default)]
    pub tabs: Vec<String>,
    /// Free labels (`design`, `translation`), for `--tag`.
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub checks: Vec<Check>,
    /// What the judge should weigh besides the rubric ([`super::judge`]).
    #[serde(default)]
    pub judge_notes: Option<String>,
    /// A case about decks: the Play library made of the fixture's set, and
    /// the checks of its decks ([`super::decks`]).
    #[serde(default)]
    pub play: Option<super::decks::Play>,
    /// The answer the `scripted` backend gives for this case.
    #[serde(default)]
    pub scripted: Option<Scripted>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SetupFile {
    pub path: String,
    pub text: String,
}

/// One commit of a case's [`Case::history`].
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HistoryStep {
    /// The agent's answer to this request; left out, the user's edit.
    #[serde(default)]
    pub prompt: Option<String>,
    /// The commit's summary; left out, as the app writes one ("Agent:
    /// updated card/x.toml", "Edit card/x.toml").
    #[serde(default)]
    pub message: Option<String>,
    pub files: Vec<SetupFile>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scripted {
    /// The whole answer, text and actions block, as a model would write it.
    pub answer: String,
    /// The answer to a repair round (`--repair on`), if any.
    #[serde(default)]
    pub repair: Option<String>,
    /// The answer to the self-review (`--self-review on`); left out,
    /// `NO CHANGES`.
    #[serde(default)]
    pub review: Option<String>,
}

impl Case {
    pub fn parse(text: &str, stem: &str) -> anyhow::Result<Case> {
        let mut case: Case = toml::from_str(text)?;
        if case.id.trim().is_empty() {
            case.id = stem.to_string();
        }
        match case.preset.as_deref() {
            None => anyhow::ensure!(!case.request.trim().is_empty(), "the request is empty"),
            Some("fill-gaps") => {}
            Some(other) => anyhow::bail!("unknown preset {other} (fill-gaps)"),
        }
        Ok(case)
    }

    /// The message to send for the set at `root`: `request`, or the one
    /// its preset builds, as the app would (`workspace/fill_gaps.rs`:
    /// up to five cards for the biggest gaps against the goals).
    pub fn message(&self, root: &Path) -> anyhow::Result<String> {
        if self.preset.as_deref() != Some("fill-gaps") {
            return Ok(self.request.clone());
        }
        let set = card::project::load_set(root)?;
        let cards: Vec<card::Card> = card::project::card_files(root)
            .iter()
            .filter_map(|path| set.parse_card(&std::fs::read_to_string(path).ok()?).ok())
            .collect();
        let report = card::design::Report::of(&set, cards.iter());
        let gaps = report.gaps();
        let missing: i64 = gaps.iter().map(|gap| gap.missing().max(0)).sum();
        anyhow::ensure!(missing > 0, "the fixture has no gaps to fill");
        Ok(crate::agent::prompt::fill_gaps_request(
            missing.clamp(1, 5),
            None,
            &card::design::goals_summary(&report.targets),
            &card::design::gap_summary(&gaps, 8),
        ))
    }

    /// The fixture's folder.
    pub fn fixture_dir(&self, evals: &Path) -> PathBuf {
        evals.join(&self.fixture)
    }
}

/// Every `*.toml` in `dir`, by file name.
pub fn load_all(dir: &Path) -> anyhow::Result<Vec<Case>> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
        .with_context(|| format!("couldn't read {}", dir.display()))? // slash-ok: a folder on this machine
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
        .collect();
    paths.sort();
    paths
        .iter()
        .map(|path| {
            let text = std::fs::read_to_string(path)?;
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            Case::parse(&text, &stem).with_context(|| format!("{}", path.display())) // slash-ok: a file on this machine
        })
        .collect()
}

/// Names a copy of folder `from` would leave out: rebuildable or large
/// (`card art/`, `export/`) or the app's own (`.mtg/`, `.git/`).
const SKIPPED: [&str; 4] = ["card art", "export", ".mtg", ".git"];

/// Copies the set at `from` to `to`, without [`SKIPPED`] folders.
pub fn copy_set(from: &Path, to: &Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from).with_context(|| format!("no fixture at {}", from.display()))? {
        // slash-ok: above, a folder on this machine
        let entry = entry?;
        let name = entry.file_name();
        if SKIPPED.iter().any(|skip| name == *skip) {
            continue;
        }
        let target = to.join(&name);
        if entry.file_type()?.is_dir() {
            copy_set(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// The mark of an agent commit asked `prompt`, in a case's history and
/// for the answers the runner writes.
pub fn eval_mark(prompt: &str) -> card::attribution::AgentMark {
    card::attribution::AgentMark::new("codex", "eval", "Eval <eval@example.invalid>").with_prompt(prompt)
}

/// Gives the set at `root` the history `steps` describe: the set as it is
/// first, then each step's files, committed as the agent's or the user's.
/// Nothing for no steps (the set has no history, as before).
pub fn write_history(root: &Path, steps: &[HistoryStep]) -> anyhow::Result<()> {
    if steps.is_empty() {
        return Ok(());
    }
    let history = card::history::History::open(root)?;
    history.commit("Open the set")?;
    for step in steps {
        write_files(root, &step.files)?;
        let files: Vec<String> = step.files.iter().map(|file| file.path.clone()).collect();
        let message = match (&step.message, &step.prompt) {
            (Some(message), _) => message.clone(),
            (None, Some(_)) => card::history::describe("Agent: updated", &files),
            (None, None) => card::history::describe("Edit", &files),
        };
        let mark = step.prompt.as_deref().map(eval_mark);
        history.commit_as(&message, mark.as_ref())?;
    }
    Ok(())
}

/// Writes the case's [`SetupFile`]s into the set at `root`.
pub fn write_files(root: &Path, files: &[SetupFile]) -> anyhow::Result<()> {
    for file in files {
        anyhow::ensure!(
            !file.path.contains("..") && !Path::new(&file.path).is_absolute(),
            "{}: outside the set",
            file.path
        );
        let path = root.join(&file.path);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&path, &file.text)?;
    }
    Ok(())
}
