//! What you're working on, besides the open card and the other tabs
//! (which go in already: the open card whole, the tabs' cards chosen in
//! full, [`super::relevance`]): the text selected in the open card, and
//! the cards opened and edited lately. The selection goes in whole (up to
//! [`SELECTION_CHARS`]); the recent cards are a line each, and whole
//! (within [`WORKING_CHARS`]) when the message points at them ("the
//! cards I just edited", "these", "the last ones"). Cards already whole
//! in the request (the open card, the `@` files, the chosen cards) are
//! left out.
//!
//! The recent cards come from the window (the files opened since the set
//! opened, [`AgentContext::recent`]) and the set's history (the card
//! files of the latest commits, [`collect_edited`], read off the main
//! thread as the earlier versions are).

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use super::AgentContext;
use super::relevance::Ranked;

/// How many recently opened and recently edited cards are named, each.
pub const RECENT_CARDS: usize = 5;
/// The most characters the recent cards take in full.
pub const WORKING_CHARS: usize = 8_000;
/// The most characters of the selection.
pub const SELECTION_CHARS: usize = 2_000;
/// How many of the history's latest commits are read for edited cards.
const COMMITS: usize = 30;

/// Words with which a message points at recent work.
const POINTING: [&str; 12] = [
    "recent",
    "recently",
    "just",
    "last",
    "these",
    "those",
    "earlier",
    "edited",
    "opened",
    "working on",
    "i was",
    "the ones",
];

/// The card files the set's latest commits changed (not deleted), newest
/// first, at most [`RECENT_CARDS`]; none without a history. Reads git:
/// call it off the main thread.
pub fn collect_edited(root: &Path) -> Vec<PathBuf> {
    if root.as_os_str().is_empty() {
        return Vec::new();
    }
    let Ok(history) = card::history::History::open(root) else { return Vec::new() };
    let Ok(commits) = history.log(0, COMMITS) else { return Vec::new() };
    let mut out: Vec<PathBuf> = Vec::new();
    for commit in commits {
        for (status, file) in commit.files {
            let path = root.join(&file);
            let card = file.ends_with(".toml")
                && file.split('/').any(|part| card::folders::is_cards_dir_name(std::ffi::OsStr::new(part)));
            if status != 'D' && card && path.is_file() && !out.contains(&path) {
                out.push(path);
            }
        }
        if out.len() >= RECENT_CARDS {
            break;
        }
    }
    out.truncate(RECENT_CARDS);
    out
}

/// The part for `message`: the selection, and the recent cards not
/// already whole in the request (`chosen` and the open card, the `@`
/// files and the other tabs); nothing when there is none of either.
pub fn section(context: &AgentContext, message: &str, chosen: &[Ranked]) -> String {
    let mut out = String::new();
    if let Some(selection) = context.selection.as_deref().map(str::trim).filter(|text| !text.is_empty()) {
        let open = context.active.as_ref().map(|(path, _)| super::prompt::file_name(path)).unwrap_or_default();
        let text: String = selection.chars().take(SELECTION_CHARS).collect();
        let cut = if selection.chars().count() > SELECTION_CHARS { " (cut)" } else { "" };
        let _ = writeln!(out, "Selected in the open card ({open}){cut}; \"this\" may mean it:\n```\n{text}\n```");
    }
    let mut whole: BTreeSet<PathBuf> = chosen.iter().map(|ranked| ranked.path.clone()).collect();
    whole.extend(context.active.iter().map(|(path, _)| path.clone()));
    whole.extend(context.open_tabs.iter().cloned());
    whole.extend(context.references.iter().map(|attachment| context.root.join(&attachment.rel)));
    let lower = message.to_lowercase();
    let pointed = POINTING.iter().any(|word| card::lore::mentions(&lower, word));
    let mut full_chars = 0;
    for (label, paths) in [("Opened lately", &context.recent), ("Edited lately", &context.edited)] {
        let cards: Vec<(&PathBuf, &card::Card)> = paths
            .iter()
            .filter(|path| !whole.contains(*path))
            .filter_map(|path| context.cards.iter().find(|(p, _)| p == path).map(|(p, card)| (p, card)))
            .take(RECENT_CARDS)
            .collect();
        if cards.is_empty() {
            continue;
        }
        let _ = writeln!(out, "{label} (newest first):");
        for (path, card) in cards {
            let file = super::prompt::file_name(path);
            let text = std::fs::read_to_string(path).unwrap_or_default();
            if pointed && full_chars + text.chars().count() <= WORKING_CHARS && !text.trim().is_empty() {
                full_chars += text.chars().count();
                let _ = writeln!(out, "- {file}:\n```toml\n{}\n```", text.trim());
            } else {
                let line =
                    [card.type_line.as_deref(), card.rarity.as_deref()].into_iter().flatten().collect::<Vec<_>>();
                let _ = writeln!(out, "- {file} | {} | {}", card.full_name(), line.join(" | "));
            }
        }
    }
    if out.is_empty() {
        return out;
    }
    format!("\n# What you're working on, besides the open card and its tabs\n{out}")
}
