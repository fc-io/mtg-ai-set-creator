//! Cards, lore pages and keywords put into the set's archive by an answer
//! (`archive_files`), each as deleting it in the sidebar does and restorable
//! from the Archive. Up to [`ASKS_OVER`] go at once; for more the app says
//! how many and which under the answer and waits: only the person's yes to
//! that question ([`Question`]) archives them. Every card of a set is the
//! person's own to delete.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, bail, ensure};
use serde_json::Value;

use super::review::FieldChange;
use super::set_step::{SetEdit, SetStep};
use super::{AgentAction, AgentContext};

/// The most files an answer archives without asking.
pub const ASKS_OVER: usize = 10;

/// What the question starts and ends with, between them a line a file.
const ASKS: &str = "Nothing is archived yet: that is ";
const YES: &str = "Archive them all? Answer yes or no.";

/// The app's question its last answer ended with: which files the person
/// may be saying yes to.
#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    /// Relative to the set.
    pub files: Vec<String>,
}

impl Question {
    /// The question an answer's text ends with, if it asks one.
    pub fn in_answer(text: &str) -> Option<Question> {
        let from = text.rfind(ASKS)?;
        let asked = text[from..].trim_end().strip_suffix(YES)?;
        // "- Shock (card/shock.toml)"
        let file = |line: &str| Some(line.strip_prefix("- ")?.strip_suffix(')')?.rsplit_once(" (")?.1.to_owned());
        let files: Vec<String> = asked.lines().filter_map(file).collect();
        (!files.is_empty()).then_some(Question { files })
    }

    /// For a request: what the person may be answering.
    pub fn facts(&self) -> String {
        format!(
            "\n# The app's last question, which the user may be answering now\nWhether to archive {} files. Only if \
             they say yes, answer with {{\"type\": \"archive_files\", \"confirmed\": true}}; if they say no, nothing is \
             archived; if they talk about something else, leave it.\n",
            self.files.len()
        )
    }
}

/// The file `name` of an action: a card's file or name, a lore page
/// (`lore/world.md`, `characters/keiga.md`) or a keyword (`keywords/swarm.toml`
/// or its name).
fn file_of(
    context: &AgentContext,
    name: &str,
    card: &dyn Fn(&str) -> anyhow::Result<PathBuf>,
) -> anyhow::Result<PathBuf> {
    let root = &context.root;
    let bare = name.trim().trim_start_matches("./");
    let wanted = |text: &str| card::fold::fold(text).to_lowercase();
    // A keyword by its file, or by its name.
    let keyword = |name: &str| {
        let (entries, stem) = (card::keywords::files::list(root), name.trim_end_matches(".toml"));
        let named = |entry: &card::keywords::files::KeywordEntry| {
            entry.id.eq_ignore_ascii_case(stem) || wanted(&entry.keyword.name) == wanted(stem)
        };
        entries.into_iter().find(named).map(|entry| entry.path)
    };
    if let Some(name) = bare.strip_prefix(card::folders::KEYWORDS_DIR).and_then(|name| name.strip_prefix('/')) {
        return keyword(name).with_context(|| format!("there is no keyword {name}"));
    }
    if bare.ends_with(".md") || bare.starts_with("lore/") {
        let path = card::lore::checked_path(root, bare.trim_start_matches("lore/"))?;
        ensure!(path.is_file(), "there is no lore page {name}");
        return Ok(path);
    }
    match card(bare) {
        Ok(path) if path.is_file() => return Ok(path),
        _ => {}
    }
    let called: Vec<&PathBuf> = (context.cards.iter())
        .filter(|(_, card)| [card.full_name(), card.name.clone()].iter().any(|own| wanted(own) == wanted(bare)))
        .map(|(path, _)| path)
        .collect();
    match called.as_slice() {
        [path] => Ok((*path).clone()),
        [] => keyword(bare).with_context(|| format!("there is no card, lore page or keyword {name}")),
        several => {
            let files: Vec<String> = several.iter().map(|path| card::paths::rel(root, path)).collect();
            bail!("several cards are called {name}: say which file ({})", files.join(", "))
        }
    }
}

/// What a file is called: the card's name, the page's title.
fn title(context: &AgentContext, path: &Path) -> String {
    let card = context.cards.iter().find(|(own, _)| own == path).map(|(_, card)| card.full_name());
    let keyword = || {
        let entries = card::keywords::files::list(&context.root);
        entries.into_iter().find(|entry| entry.path == path).map(|entry| entry.keyword.name)
    };
    let page = || {
        let text = std::fs::read_to_string(path).ok().filter(|_| path.extension().is_some_and(|ext| ext == "md"))?;
        text.lines().find_map(|line| line.strip_prefix("# ")).map(|title| title.trim().to_owned())
    };
    card.or_else(keyword)
        .or_else(page)
        .unwrap_or_else(|| path.file_stem().unwrap_or_default().to_string_lossy().into_owned())
}

/// Reads an answer's `archive_files`, together: a step for each file, or,
/// when they are many and nobody said yes, none and the question in `said`.
pub fn parse_actions(
    context: &AgentContext,
    actions: &[&Value],
    card: &dyn Fn(&str) -> anyhow::Result<PathBuf>,
    said: &mut Vec<String>,
) -> anyhow::Result<Vec<AgentAction>> {
    let mut names = Vec::new();
    let mut confirmed = false;
    for action in actions {
        names.extend(super::tools::names(action.get("files").or_else(|| action.get("filename"))));
        confirmed |= action.get("confirmed").and_then(Value::as_bool).unwrap_or(false);
    }
    let asked = context.question.as_ref().filter(|_| confirmed);
    if names.is_empty() {
        let Some(asked) = asked else { bail!("no file is named") };
        names.clone_from(&asked.files);
    }
    let mut paths: Vec<PathBuf> = Vec::new();
    for name in &names {
        let path = file_of(context, name, card)?;
        if !paths.contains(&path) {
            paths.push(path);
        }
    }
    let cards = paths.iter().filter(|path| card::project::is_card_file(path)).count();
    ensure!(
        cards < context.cards.len() || cards <= 1,
        "that is every card of the set: delete them yourself in the sidebar if you mean to"
    );
    let files: Vec<String> = paths.iter().map(|path| card::paths::rel(&context.root, path)).collect();
    // A yes is to the files the question named, no others.
    let agreed = asked.is_some_and(|asked| files.iter().all(|file| asked.files.contains(file)));
    if files.len() > ASKS_OVER && !agreed {
        let mut question = format!("{ASKS}{} files.\n", files.len());
        for (path, file) in paths.iter().zip(&files) {
            let _ = writeln!(question, "- {} ({file})", title(context, path));
        }
        said.push(format!("{question}\n{YES}"));
        return Ok(Vec::new());
    }
    let step = |(path, file): (&PathBuf, &String)| {
        let change = FieldChange {
            field: "•".into(),
            before: None,
            after: Some("Moved to the archive, where it can be restored".into()),
        };
        let edit = SetEdit {
            step: SetStep::Archive { file: file.clone() },
            title: title(context, path),
            changes: vec![change],
        };
        AgentAction::Step(Box::new(edit))
    };
    Ok(paths.iter().zip(&files).map(step).collect())
}

/// Whether `message` is a plain yes or no, for the stub.
pub fn yes_or_no(message: &str) -> Option<bool> {
    match message.trim().trim_end_matches(['.', '!']).to_lowercase().as_str() {
        "yes" | "yes please" | "ja" | "ja tack" | "archive them" | "arkivera dem" => Some(true),
        "no" | "no thanks" | "nej" | "nej tack" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
#[path = "archiving_tests.rs"]
mod tests;
