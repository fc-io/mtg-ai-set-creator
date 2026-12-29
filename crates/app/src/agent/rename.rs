//! The agent renaming files (`docs/agent.md`, "Renaming files"):
//! `rename_card` renames a card file, its art versions and part overrides
//! and every reference to it following (`card::rename`); `rename_lore` a
//! lore page, the cards that link it following.
//!
//! An answer's renames are read before its other actions ([`scan`]), so
//! those may name a renamed card by its old name or its new one, before or
//! after the rename in the answer. Every action of the answer then names
//! the file by its new path ([`Renames::finish`]). The renames are made
//! after the answer's changes to the files ([`order`]; in the last batch
//! of a big answer, `actions::batches`), so a card's new name is written
//! before its file follows it; until then the changes go to the old
//! paths, as they do in an answer's list while a rename isn't written
//! yet ([`super::review::decide`]).
//!
//! A new name must be free now: no file of the set has it (one another
//! rename of the answer frees doesn't count), and no other rename of the
//! answer gives it. A card renamed twice in one answer (`a → b`, then
//! `b → c`) is renamed once, `a → c`; renamed back, not at all.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail};
use card::folders;
use serde_json::Value;

use super::{AgentAction, AgentContext};

/// The rename actions.
pub const TYPES: [&str; 2] = ["rename_card", "rename_lore"];
/// The most renames one answer may make. They don't count toward
/// [`super::actions::MAX_ACTIONS`] (a set's every card file is a few
/// hundred) and are carried out together, in one batch.
pub const MAX_RENAMES: usize = 500;

/// An answer's renames: each file as it is now and its new path, in the
/// answer's order, with the action that asked.
#[derive(Clone, Debug, Default)]
pub struct Renames {
    list: Vec<(PathBuf, PathBuf, usize)>,
}

/// Whether two paths are the same file on a disk that ignores case.
fn same(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

impl Renames {
    /// The card file a new name the answer gives names, as the file is
    /// now: `sveda.toml`, `card/sveda.toml` (or, when no card file has
    /// that name, `sveda` for `card/red/sveda.toml`) → `card/singe.toml`.
    fn card_by_new_name(&self, context: &AgentContext, filename: &str) -> Option<PathBuf> {
        let file = super::actions::card_file_name(filename).ok()?;
        let exact = folders::cards_dir(&context.root).join(&file);
        if let Some((from, _, _)) = self.list.iter().find(|(_, to, _)| same(to, &exact)) {
            return Some(from.clone());
        }
        if file.contains('/') || exact.exists() {
            return None;
        }
        let named =
            |to: &PathBuf| to.file_name().is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case(&file));
        let mut found = self.list.iter().filter(|(_, to, _)| named(to));
        match (found.next(), found.next()) {
            (Some((from, _, _)), None) => Some(from.clone()),
            _ => None,
        }
    }

    /// The card file `filename` names, as it is now: a new name of the
    /// answer's, else an existing card file ([`super::actions::card_path`]),
    /// whether or not the answer renames it.
    pub fn card_path(&self, context: &AgentContext, filename: &str) -> anyhow::Result<PathBuf> {
        if let Some(path) = self.card_by_new_name(context, filename) {
            return Ok(path);
        }
        super::actions::card_path(context, filename)
    }

    /// The lore page `path` (as an action names it) is now, when it is a
    /// new name the answer gives one: as a path in `lore/`.
    pub fn lore_by_new_name(&self, context: &AgentContext, path: &str) -> Option<String> {
        let page = card::lore::checked_path(&context.root, path).ok()?;
        let (from, _, _) = self.list.iter().find(|(_, to, _)| same(to, &page))?;
        let lore = folders::lore_dir(&context.root);
        card::paths::try_rel(&lore, from)
    }

    /// Where the file now at `path` goes, if the answer renames it.
    pub fn new_path(&self, path: &Path) -> Option<PathBuf> {
        self.list.iter().find(|(from, _, _)| from == path).map(|(_, to, _)| to.clone())
    }

    /// Points `actions` at their files' new paths.
    pub fn finish(&self, actions: &mut [AgentAction]) {
        if self.list.is_empty() {
            return;
        }
        for action in actions {
            repath(action, &|path| self.new_path(path));
        }
    }

    /// Records the rename asked by action `ix` of the file now at `from`
    /// to `to`: one that replaces an earlier rename of the file returns
    /// that one's action, whose rename this now is.
    fn add(&mut self, from: PathBuf, to: PathBuf, ix: usize) -> Option<usize> {
        let earlier = self.list.iter().position(|(file, _, _)| *file == from).map(|at| self.list.remove(at).2);
        if to != from {
            self.list.push((from, to, ix));
        }
        earlier
    }

    /// The file (other than `from`) the answer already gives the name `to`.
    fn taken_by(&self, from: &Path, to: &Path) -> Option<&Path> {
        self.list.iter().find(|(file, new, _)| file != from && same(new, to)).map(|(file, _, _)| file.as_path())
    }
}

/// `action`'s file paths (an update's, art's, opening's, a lore page's)
/// changed where `map` gives another.
pub fn repath(action: &mut AgentAction, map: &dyn Fn(&Path) -> Option<PathBuf>) {
    let path = match action {
        AgentAction::UpdateCard { path, .. }
        | AgentAction::GenerateArt { path, .. }
        | AgentAction::WriteLore { path, .. }
        | AgentAction::Open(path) => path,
        AgentAction::CreateCard { .. }
        | AgentAction::UpdateCardType { .. }
        | AgentAction::PrintFiles(_)
        | AgentAction::Rename { .. }
        | AgentAction::RestoreArchived { .. }
        | AgentAction::Step(_)
        | AgentAction::Play(_)
        | AgentAction::Limited(_) => return,
    };
    if let Some(new) = map(path) {
        *path = new;
    }
}

/// New path → the path before, for each of `renames`
/// ([`AgentAction::Rename`]s; other actions are passed over).
pub fn back_map(renames: &[AgentAction]) -> HashMap<PathBuf, PathBuf> {
    renames
        .iter()
        .filter_map(|action| match action {
            AgentAction::Rename { from, to } => Some((to.clone(), from.clone())),
            _ => None,
        })
        .collect()
}

/// One step of carrying out a batch of actions ([`order`]).
pub enum Step {
    Action(AgentAction),
    /// The batch's renames, made together.
    Renames(Vec<AgentAction>),
}

/// The order a batch of `actions` is carried out in: as given when it has
/// no renames. With renames, the changes to files that are there (card
/// updates, lore pages, print files) first, at the paths the files have
/// until the renames (a card's new name is written before its file
/// follows it, and the rename's changes to the card aren't written over);
/// then the renames, together; then new cards, art and tabs, at the new
/// paths.
pub fn order(actions: Vec<AgentAction>) -> Vec<Step> {
    let (renames, rest): (Vec<_>, Vec<_>) =
        actions.into_iter().partition(|action| matches!(action, AgentAction::Rename { .. }));
    if renames.is_empty() {
        return rest.into_iter().map(Step::Action).collect();
    }
    let back = back_map(&renames);
    let (before, after): (Vec<_>, Vec<_>) = rest.into_iter().partition(|action| {
        matches!(
            action,
            AgentAction::UpdateCard { .. }
                | AgentAction::WriteLore { .. }
                | AgentAction::UpdateCardType { .. }
                | AgentAction::PrintFiles(_)
        )
    });
    let mut steps: Vec<Step> = before
        .into_iter()
        .map(|mut action| {
            repath(&mut action, &|path| back.get(path).cloned());
            Step::Action(action)
        })
        .collect();
    steps.push(Step::Renames(renames));
    steps.extend(after.into_iter().map(Step::Action));
    steps
}

/// The answer's rename actions, read and checked before its others: the
/// renames, and by each one's index its action (`None` for one that
/// changes nothing, or that a later rename of the same file replaces) or
/// error.
pub fn scan(
    context: &AgentContext,
    actions: &[Value],
) -> (Renames, BTreeMap<usize, anyhow::Result<Option<AgentAction>>>) {
    let mut renames = Renames::default();
    let mut out: BTreeMap<usize, anyhow::Result<Option<AgentAction>>> = BTreeMap::new();
    for (ix, action) in actions.iter().enumerate() {
        let kind = action.get("type").and_then(Value::as_str).unwrap_or_default();
        if !TYPES.contains(&kind) {
            continue;
        }
        let checked = match kind {
            "rename_card" => check_card(context, &renames, action),
            _ => check_lore(context, &renames, action),
        };
        let result = checked.map(|(from, to)| {
            if let Some(earlier) = renames.add(from.clone(), to.clone(), ix) {
                out.insert(earlier, Ok(None));
            }
            (from != to).then_some(AgentAction::Rename { from, to })
        });
        out.insert(ix, result);
    }
    (renames, out)
}

fn text<'a>(action: &'a Value, key: &str) -> &'a str {
    action.get(key).and_then(Value::as_str).unwrap_or_default().trim()
}

/// A `rename_card`'s file as it is now and its new path.
fn check_card(context: &AgentContext, renames: &Renames, action: &Value) -> anyhow::Result<(PathBuf, PathBuf)> {
    let filename = text(action, "filename");
    let to = text(action, "to");
    if filename.is_empty() {
        bail!("rename_card without a filename");
    }
    if to.is_empty() {
        bail!("rename_card {filename} without a new name (\"to\")");
    }
    let from = renames.card_path(context, filename)?;
    let target =
        card::rename::target(&context.root, &from, to).map_err(|err| anyhow!("rename_card {filename}: {err}"))?;
    if let Some(other) = renames.taken_by(&from, &target) {
        bail!(
            "rename_card {filename}: another rename in this answer already gives {} that name ({})",
            relative(context, other),
            relative(context, &target)
        );
    }
    Ok((from, target))
}

/// A `rename_lore`'s page as it is now and its new path: `to` alone
/// (`keiga.md`) stays in the page's folder; with a `/` it is a path from
/// lore/'s top (`characters/keiga.md`, and `lore/keiga.md` or
/// `./keiga.md` for the top itself).
fn check_lore(context: &AgentContext, renames: &Renames, action: &Value) -> anyhow::Result<(PathBuf, PathBuf)> {
    let path = [text(action, "path"), text(action, "filename")].into_iter().find(|p| !p.is_empty()).unwrap_or("");
    let to = text(action, "to");
    if path.is_empty() || to.is_empty() {
        bail!("rename_lore needs the page's \"path\" and its new name, \"to\"");
    }
    let from = match renames.lore_by_new_name(context, path) {
        Some(now) => card::lore::checked_path(&context.root, &now)?,
        None => card::lore::checked_path(&context.root, path)?,
    };
    if !from.is_file() {
        bail!("rename_lore: there is no lore page {path}");
    }
    let lore = folders::lore_dir(&context.root);
    // Any `/` makes it a path from lore/'s top: `lore/x.md` and `./x.md`
    // move the page to the top, `x.md` alone renames it in its folder.
    let target = match to.trim().contains('/') {
        true => card::lore::checked_path(&context.root, to)?,
        false => {
            let checked = card::lore::checked_path(&context.root, to)?;
            let name = checked.file_name().ok_or_else(|| anyhow!("“{to}” isn't a page name"))?;
            from.parent().unwrap_or(&lore).join(name)
        }
    };
    if target != from && target.exists() {
        bail!("rename_lore {path}: {} already exists", relative(context, &target));
    }
    if let Some(other) = renames.taken_by(&from, &target) {
        bail!("rename_lore {path}: another rename in this answer already gives {} that name", relative(context, other));
    }
    Ok((from, target))
}

fn relative(context: &AgentContext, path: &Path) -> String {
    card::paths::rel(&context.root, path)
}

#[cfg(test)]
#[path = "rename_tests.rs"]
mod tests;
