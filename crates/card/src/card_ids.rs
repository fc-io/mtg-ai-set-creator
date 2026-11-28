//! How print runs, booster files and the agent name a card: its **id**.
//! A card's id is its file name without `.toml` (`bolt` for
//! `card/bolt.toml` and for `card/red/bolt.toml`) while no other card file
//! in the card folder or its subfolders has that name; when several do,
//! each is named by its path in the card folder without `.toml`
//! (`red/bolt`, `blue/bolt`). So moving a card between subfolders keeps
//! its id, and older sets (no subfolders) keep every name they had.
//!
//! A reference resolves by id, else by path (`red/bolt` names
//! `card/red/bolt.toml` even when its id is `bolt`); a plain name that
//! several files share is ambiguous ([`lookup`]).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::folders;

/// One card file and the names it goes by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardId {
    pub path: PathBuf,
    /// Its path in the card folder without `.toml`: `red/bolt`.
    pub rel: String,
    /// What references use ([`crate::card_ids`]): `bolt`, or `red/bolt`
    /// when another file is called `bolt.toml` too.
    pub id: String,
}

impl CardId {
    /// The file name without `.toml`.
    pub fn stem(&self) -> &str {
        stem(&self.rel)
    }
}

/// The last part of a `/`-separated id: `red/bolt` → `bolt`.
pub fn stem(rel: &str) -> &str {
    rel.rsplit('/').next().unwrap_or(rel)
}

/// The set's card files with their ids, in [`crate::project::card_files`]'s
/// order.
pub fn ids(root: &Path) -> Vec<CardId> {
    ids_of(&folders::cards_dir(root), &crate::project::card_files(root))
}

/// The ids of `files` (card files in `cards_dir`).
pub fn ids_of(cards_dir: &Path, files: &[PathBuf]) -> Vec<CardId> {
    let rels: Vec<(PathBuf, String)> =
        files.iter().filter_map(|path| Some((path.clone(), folders::rel_id(cards_dir, path)?))).collect();
    let mut seen = HashSet::new();
    let mut shared = HashSet::new();
    for (_, rel) in &rels {
        if !seen.insert(stem(rel)) {
            shared.insert(stem(rel).to_string());
        }
    }
    rels.into_iter()
        .map(|(path, rel)| {
            let id = if shared.contains(stem(&rel)) { rel.clone() } else { stem(&rel).to_string() };
            CardId { path, rel, id }
        })
        .collect()
}

/// The file names (without `.toml`) of the set's cards.
pub fn stems(root: &Path) -> HashSet<String> {
    ids(root).iter().map(|card| card.stem().to_string()).collect()
}

/// The id of the card file at `path`.
pub fn id_of(root: &Path, path: &Path) -> Option<String> {
    ids(root).into_iter().find(|card| card.path == path).map(|card| card.id)
}

/// What a reference names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lookup<'a> {
    Found(&'a CardId),
    /// A plain name that several files share, with their ids.
    Ambiguous(Vec<&'a CardId>),
    Missing,
}

/// The card `reference` names among `ids`: by id, else by path in the card
/// folder; a plain name of several files is [`Lookup::Ambiguous`].
pub fn lookup<'a>(ids: &'a [CardId], reference: &str) -> Lookup<'a> {
    let reference = reference.trim().trim_end_matches(".toml");
    if let Some(card) =
        ids.iter().find(|card| card.id == reference).or_else(|| ids.iter().find(|card| card.rel == reference))
    {
        return Lookup::Found(card);
    }
    let shared: Vec<&CardId> = ids.iter().filter(|card| card.stem() == reference).collect();
    if shared.len() > 1 { Lookup::Ambiguous(shared) } else { Lookup::Missing }
}

/// The file of the card `reference` names ([`lookup`]), if exactly one.
pub fn card_path(root: &Path, reference: &str) -> Option<PathBuf> {
    match lookup(&ids(root), reference) {
        Lookup::Found(card) => Some(card.path.clone()),
        _ => None,
    }
}

/// Where `path` is after `moves` (files or folders, `(from, to)`): moved
/// itself, or inside a moved folder.
pub fn moved_path(path: &Path, moves: &[(PathBuf, PathBuf)]) -> PathBuf {
    for (from, to) in moves {
        if let Ok(rest) = path.strip_prefix(from) {
            return if rest.as_os_str().is_empty() { to.clone() } else { to.join(rest) };
        }
    }
    path.to_path_buf()
}

/// The ids that changed between `before` and `after` the files `moves`
/// moved, `(old, new)`: the moved cards that now go by their path, and the
/// cards whose name another file now shares (or no longer does). What the
/// print runs' references follow ([`crate::print_run::edit::rename_card`]).
pub fn changes(before: &[CardId], after: &[CardId], moves: &[(PathBuf, PathBuf)]) -> Vec<(String, String)> {
    before
        .iter()
        .filter_map(|old| {
            let path = moved_path(&old.path, moves);
            let new = after.iter().find(|card| card.path == path)?;
            (new.id != old.id).then(|| (old.id.clone(), new.id.clone()))
        })
        .collect()
}

#[cfg(test)]
#[path = "card_ids_tests.rs"]
mod tests;
