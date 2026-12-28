//! What an answer does to a set that isn't the writing of a card or a page
//! ([`SetStep`]): a comment in a card's review thread. Each is an item of
//! its own in the answer's list, with Undo and Redo
//! (`workspace/agent_steps.rs`).

use std::path::Path;

use anyhow::{Context as _, ensure};
use card::reviews::{self, AGENT_AUTHOR, Author, Kind};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::review::FieldChange;
use super::{AgentAction, AgentContext, Applied};

/// Paths are relative to the set, with `/`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum SetStep {
    /// `text` as the agent's comment in the review thread of the card
    /// `file`, whose flag stays as it is.
    Comment { file: String, text: String },
    /// The files into the archive, each as deleting it in the sidebar does
    /// ([`super::archiving`]).
    Archive { files: Vec<String> },
    /// The file with `text`, made if it isn't there: the goals or the set's
    /// settings changed, or (`restored`) a card, page or either as an earlier
    /// version had it, which the check then leaves as it was.
    Write {
        file: String,
        text: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        restored: bool,
    },
    /// The app's own one-click fixes of `lints` (every kind when empty) on
    /// the cards `files` ([`super::set_lints`]).
    FixLints { files: Vec<String>, lints: Vec<String> },
}

/// A step, as its answer's list shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct SetEdit {
    pub step: SetStep,
    pub title: String,
    pub changes: Vec<FieldChange>,
}

impl SetStep {
    /// What it is, in the list.
    pub fn label(&self) -> &'static str {
        match self {
            SetStep::Comment { .. } => "Comment",
            SetStep::Archive { .. } => "To the archive",
            SetStep::Write { restored: true, .. } => "Earlier version",
            SetStep::Write { .. } => "Changed",
            SetStep::FixLints { .. } => "Fix lints",
        }
    }

    /// The file it is about.
    pub fn file(&self) -> &str {
        match self {
            SetStep::Comment { file, .. } | SetStep::Write { file, .. } => file,
            // One card's opens it.
            SetStep::FixLints { files, .. } | SetStep::Archive { files } => match files.as_slice() {
                [file] => file,
                _ => "",
            },
        }
    }
}

/// `reply_to_review` on the card at `path`.
pub fn comment(context: &AgentContext, path: &Path, action: &Value) -> anyhow::Result<AgentAction> {
    let text = action.get("text").and_then(Value::as_str).map(str::trim).unwrap_or_default();
    ensure!(!text.is_empty(), "reply_to_review has no text");
    let title = context.cards.iter().find(|(own, _)| own == path).map(|(_, card)| card.full_name());
    let change = FieldChange { field: "comment".into(), before: None, after: Some(text.to_owned()) };
    Ok(AgentAction::Step(Box::new(SetEdit {
        step: SetStep::Comment { file: card::paths::rel(&context.root, path), text: text.to_owned() },
        title: title.unwrap_or_else(|| path.file_stem().unwrap_or_default().to_string_lossy().into_owned()),
        changes: vec![change],
    })))
}

/// What a set others share is told under an answer that comments, once.
pub fn note(context: &AgentContext, actions: &[AgentAction]) -> Option<&'static str> {
    let comments = |action: &AgentAction| matches!(action, AgentAction::Step(edit) if matches!(edit.step, SetStep::Comment { .. }));
    (actions.iter().any(comments) && card::history::is_shared(&context.root))
        .then_some("The set is shared, so the others see the comment once it syncs.")
}

/// Writes the comment; its chip, which keeps the file and its text for Undo
/// and Redo.
pub fn write_comment(root: &Path, file: &str, text: &str) -> anyhow::Result<Applied> {
    let path = root.join(file);
    ensure!(path.is_file(), "{file} isn't there any more");
    let author = Author { login: None, name: Some(AGENT_AUTHOR.into()) };
    let written = reviews::write(root, &path, &author, text, card::archive::now(), Kind::Comment)?;
    let mut chip = Applied::new("Commented on", path);
    chip.after = Some(std::fs::read_to_string(&written).context("the comment can't be read")?);
    chip.moved = vec![(written.clone(), written)];
    Ok(chip)
}

/// Takes the comment `chip` made out of its thread again, or puts it back.
pub fn turn_comment(root: &Path, chip: &Applied, back: bool) -> anyhow::Result<()> {
    let (file, _) = chip.moved.first().context("it has no comment")?;
    let rel = card::paths::try_rel(root, file).filter(|rel| reviews::is_comment_file(rel));
    ensure!(rel.is_some(), "that isn't a comment of the set");
    match (back, &chip.after) {
        (false, _) => std::fs::remove_file(file).context("the comment isn't there any more"),
        (true, Some(text)) => {
            ensure!(!file.exists(), "the comment is there already");
            card::links::create_dir_all(file.parent().context("a comment has a folder")?)?;
            Ok(card::project::atomic_write(file, text)?)
        }
        (true, None) => anyhow::bail!("its text isn't known any more"),
    }
}

/// The chip of `file` given `text`, `before` until now (`None`: made by it).
pub fn written(root: &Path, file: &str, before: Option<String>, text: String, changes: Vec<String>) -> Applied {
    let verb = if before.is_some() { "Updated" } else { "Created" };
    Applied { changes, before, after: Some(text), ..Applied::new(verb, root.join(file)) }
}

/// What differs between two texts of `file`, for its chip.
pub fn changed(file: &str, before: &str, text: &str) -> Vec<String> {
    match file.ends_with(".toml") {
        true => super::actions::field_changes(before, text),
        false => super::lore::line_changes(before, text),
    }
}

/// Moves the card at `file` with what goes with it, or another file alone,
/// to the archive, print runs and booster files changed after it
/// (`card::archive_fixups`); its chip, and what changed in them.
/// `texts`: the open tabs'.
pub fn archive(
    root: &Path,
    file: &str,
    texts: &card::archive_fixups::Texts,
) -> anyhow::Result<(Applied, Vec<card::archive::Fixup>)> {
    use card::archive::Archive;
    use card::archive_fixups::{self, Change};
    let path = root.join(file);
    ensure!(path.is_file(), "{file} isn't there any more");
    let (name, with, fixups) = match card::project::is_card_file(&path) {
        true => {
            let (card, with) = archive_fixups::card_with(root, &path, texts);
            let id = card::card_ids::id_of(root, &path);
            let id = id.unwrap_or_else(|| path.file_stem().unwrap_or_default().to_string_lossy().into_owned());
            (card.map(|card| card.name), with, Change::RemoveCards(vec![id]).fixups(root, texts))
        }
        false => (None, Vec::new(), Vec::new()),
    };
    let archive = Archive::new(root);
    let entry = archive.archive_with(file, with, name, fixups.clone())?;
    let mut chip = Applied::new("Archived", path.clone());
    chip.moved = vec![(archive.entry_dir(&entry.id), path)];
    archive_fixups::write(root, &fixups)?;
    Ok((chip, fixups))
}

/// The archive entry an "Archived" chip of [`archive`]'s put its file in;
/// none for a print file's, which keeps its text.
pub fn archived_as(chip: &Applied) -> Option<String> {
    let (entry, _) = chip.moved.first().filter(|_| chip.verb == "Archived" && chip.before.is_none())?;
    Some(entry.file_name()?.to_string_lossy().into_owned())
}

#[cfg(test)]
#[path = "set_step_tests.rs"]
pub(crate) mod tests;
