//! The agent's renames ([`AgentAction::Rename`], `docs/agent.md`,
//! "Renaming files"): card files with the art versions and part overrides
//! named after them ([`card::rename`]), and lore pages. The references
//! follow as for the file tree's moves ([`card::moves::fixups`]: print
//! runs' and boosters' card ids, cards' `art` paths and `lore` links), and
//! so do open tabs.
//!
//! A batch's renames are carried out together, before the rest of it
//! ([`Workspace::apply_agent_batch`]): the set's files are read once for
//! hundreds of renames, and the batch is one history commit. Undo moves
//! the files back, the references following again.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use card::rename::CardRename;
use gpui_kit::*;

use super::archive::relative;
use super::{TabItem, Workspace};
use crate::agent::{AgentAction, Applied};

impl Workspace {
    /// Carries out `renames` (the batch's [`AgentAction::Rename`]s), a chip
    /// each in `applied`. Returns those that couldn't be made, new path →
    /// old, so the batch's other actions go to the file where it is; the
    /// notice says why.
    pub(super) fn apply_agent_renames(
        &mut self,
        renames: Vec<AgentAction>,
        applied: &mut Vec<Applied>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> HashMap<PathBuf, PathBuf> {
        let renames: Vec<(PathBuf, PathBuf)> = renames
            .into_iter()
            .filter_map(|action| match action {
                AgentAction::Rename { from, to } => Some((from, to)),
                _ => None,
            })
            .collect();
        if renames.is_empty() {
            return HashMap::new();
        }
        let root = self.root(cx);
        self.write_all(cx);
        let before = card::card_ids::ids(&root);
        let cards_dir = card::folders::cards_dir(&root);
        let (cards, pages): (Vec<_>, Vec<_>) = renames.into_iter().partition(|(from, _)| from.starts_with(&cards_dir));
        let mut unmade: HashMap<PathBuf, PathBuf> = HashMap::new();
        let mut errors: Vec<String> = Vec::new();
        let mut fail = |from: &Path, to: &Path, why: String| {
            errors.push(format!("{} ({why})", relative(&root, from).unwrap_or_default()));
            unmade.insert(to.to_path_buf(), from.to_path_buf());
        };
        // Every card with what goes with it, worked out at once.
        let plans = card::rename::plan(&root, &cards, &|path| self.current_text(path, cx));
        let mut done: Vec<(CardRename, Vec<(PathBuf, PathBuf)>)> = Vec::new();
        for plan in plans {
            if !plan.from.is_file() {
                fail(&plan.from, &plan.to, "it isn't there any more".into());
                continue;
            }
            match plan.apply() {
                Ok(moves) => done.push((plan, moves)),
                Err(err) => fail(&plan.from, &plan.to, err.to_string()),
            }
        }
        let mut pages_done: Vec<(PathBuf, PathBuf)> = Vec::new();
        for (from, to) in pages {
            if to.exists() {
                fail(&from, &to, "its new name is taken".into());
                continue;
            }
            match card::moves::move_path(&from, &to) {
                Ok(()) => pages_done.push((from, to)),
                Err(err) => fail(&from, &to, err.to_string()),
            }
        }
        let moves: Vec<(PathBuf, PathBuf)> =
            done.iter().flat_map(|(_, moves)| moves.iter().cloned()).chain(pages_done.iter().cloned()).collect();
        self.follow_moves(&moves, cx);
        let fixups = card::moves::fixups(&root, &moves, &before, &|path| self.current_text(path, cx));
        for (path, text) in &fixups.texts {
            self.write_text(path, text, window, cx);
        }
        // Review threads follow the ids (and back on undo, below).
        card::reviews::follow_ids(&root, &fixups.card_ids);
        if moves.iter().any(|(from, _)| from.starts_with(root.join(card::card_parts::PARTS_DIR))) {
            card_render::invalidate_template(&root);
        }
        for (_, moves) in
            done.into_iter().chain(pages_done.into_iter().map(|moved| (CardRename::default(), vec![moved])))
        {
            let Some((from, to)) = moves.first().cloned() else { continue };
            let mut chip = Applied::new("Renamed", to);
            let with = card::rename::describe_with(&root, &moves);
            let from = relative(&root, &from).unwrap_or_default();
            chip.changes = vec![if with.is_empty() { format!("from {from}") } else { format!("from {from}, {with}") }];
            chip.moved = moves;
            applied.push(chip);
        }
        if !errors.is_empty() {
            let n = errors.len();
            let plural = if n == 1 { "" } else { "s" };
            self.notice = Some(format!("Couldn't rename {n} file{plural}: {}", errors.join(", ")).into());
        }
        self.save_session(cx);
        self.refresh_entries_soon(cx);
        unmade
    }

    /// Undoes the renames of `chips` (latest first): their files go back,
    /// the references following. Whether each was undone.
    pub(super) fn undo_agent_renames(
        &mut self,
        chips: &[&Applied],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<bool> {
        let moves: Vec<_> = chips.iter().map(|chip| chip.moved.clone()).collect();
        self.move_back(&moves, |_| true, window, cx)
    }

    /// Makes the renames of `chips`, undone before, again (in the answer's
    /// order). Whether each was: not one whose file is gone, or whose new
    /// name another file has by now.
    pub(super) fn redo_agent_renames(
        &mut self,
        chips: &[&Applied],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<bool> {
        let turned = |chip: &&Applied| chip.moved.iter().rev().map(|(from, to)| (to.clone(), from.clone())).collect();
        let moves: Vec<Vec<(PathBuf, PathBuf)>> = chips.iter().map(turned).collect();
        // The renamed file itself is the last, moved first.
        let free = |moves: &[(PathBuf, PathBuf)]| moves.last().is_some_and(|(to, from)| from.exists() && !to.exists());
        self.move_back(&moves, free, window, cx)
    }

    /// Moves files back, each of `moves` a chip's `(from, to)`, those
    /// that `may` when their turn comes, the references following.
    /// Whether each was moved.
    fn move_back(
        &mut self,
        moves: &[Vec<(PathBuf, PathBuf)>],
        may: impl Fn(&[(PathBuf, PathBuf)]) -> bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<bool> {
        let root = self.root(cx);
        self.write_all(cx);
        let before = card::card_ids::ids(&root);
        let mut back: Vec<(PathBuf, PathBuf)> = Vec::new();
        let mut undone = Vec::new();
        for moves in moves {
            let moved = if may(moves) { card::rename::undo(moves) } else { Vec::new() };
            undone.push(!moved.is_empty());
            back.extend(moved);
        }
        if back.is_empty() {
            return undone;
        }
        self.follow_moves(&back, cx);
        let fixups = card::moves::fixups(&root, &back, &before, &|path| self.current_text(path, cx));
        for (path, text) in &fixups.texts {
            self.write_text(path, text, window, cx);
        }
        card::reviews::follow_ids(&root, &fixups.card_ids);
        if back.iter().any(|(_, to)| to.starts_with(root.join(card::card_parts::PARTS_DIR))) {
            card_render::invalidate_template(&root);
        }
        self.save_session(cx);
        undone
    }

    /// Open tabs, the tree's selection and art being drawn for a card
    /// follow `moves` (done on disk).
    fn follow_moves(&mut self, moves: &[(PathBuf, PathBuf)], cx: &mut Context<Self>) {
        if moves.is_empty() {
            return;
        }
        let to: HashMap<&Path, &Path> = moves.iter().map(|(from, to)| (from.as_path(), to.as_path())).collect();
        for job in &mut self.art_jobs {
            if let Some(new) = to.get(job.card.as_path()) {
                job.card = new.to_path_buf();
            }
        }
        for tab in self.all_items() {
            if let TabItem::Card(tab) = tab {
                let path = tab.read(cx).path().to_path_buf();
                if let Some(new) = to.get(path.as_path()) {
                    tab.update(cx, |tab, _| tab.set_path(new.to_path_buf()));
                }
            }
        }
        if let Some(new) = self.tree_selected.as_deref().and_then(|selected| to.get(selected)) {
            self.tree_selected = Some(new.to_path_buf());
        }
        cx.notify();
    }
}
