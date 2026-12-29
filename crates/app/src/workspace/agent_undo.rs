//! ↶ Undo this reply and ↷ Redo under an agent's answer, in the set's
//! editor (`docs/agent.md`, "Undo and Redo"); on the Play library
//! `constructed/agent.rs` does both. An Undo keeps in each chip how to make
//! its change again ([`Back`]), and a Redo makes them in the answer's
//! order: only where the file still is as the Undo left it, so nothing
//! changed since is ever written over.

use std::path::Path;

use anyhow::Context as _;
use gpui_kit::*;

use super::history::describe_reply;
use super::{Workspace, WorkspaceKind};
use crate::agent::{Applied, Back, Redone};

/// Why a file changed since the Undo isn't put back.
const CHANGED: &str = "it changed since the undo";
const GONE: &str = "it isn't there any more";

/// Whether two texts of a file are the same but for the card's number,
/// which the app itself keeps in order (`card::numbering`).
fn same(a: &str, b: &str) -> bool {
    let lines = |text: &'_ str| -> Vec<String> {
        text.lines().filter(|line| !line.starts_with("collector_number")).map(str::to_owned).collect()
    };
    a == b || lines(a) == lines(b)
}

impl Workspace {
    /// Saves what waits and records it as the person's own step, before
    /// `applied`'s files are written ([`Self::commit_first`]): whether it could.
    fn settle_reply(&mut self, what: &str, applied: &[Applied], cx: &mut Context<Self>) -> bool {
        self.write_all(cx);
        let root = self.root(cx);
        let files: Vec<String> = applied
            .iter()
            .flat_map(|change| std::iter::once(change.path.as_path()).chain(change.renamed_from()))
            // A folder of decks is in no version, only what is in it.
            .filter(|path| !path.is_dir())
            .filter_map(|path| card::paths::try_rel(&root, path))
            .collect();
        // Never over an edit the history couldn't record.
        self.commit_first(what, &files)
    }

    /// Undoes what an agent reply changed, last first: updated cards get
    /// their text from before the reply back, created cards go to the
    /// archive, renamed files go back (a run of renames together). Changes
    /// made since are committed first, so nothing is lost. Each change
    /// undone keeps how to make it again ([`Applied::back`]).
    pub fn undo_agent_reply(&mut self, applied: &mut [Applied], window: &mut Window, cx: &mut Context<Self>) -> usize {
        if self.kind() == WorkspaceKind::Limited {
            return self.undo_limited_reply(applied, cx);
        }
        if !self.settle_reply("undo this reply", applied, cx) {
            return 0;
        }
        match self.kind() {
            WorkspaceKind::Set => {}
            WorkspaceKind::Constructed => return self.undo_play_reply(applied, window, cx),
            // Its decks are their events' ([`Self::undo_limited_reply`]).
            WorkspaceKind::Limited => return 0,
        }
        let mut undone = 0;
        let changed: Vec<usize> = (0..applied.len()).rev().filter(|&ix| applied[ix].back.is_none()).collect();
        let renamed: Vec<bool> = applied.iter().map(|chip| chip.verb == "Renamed").collect();
        for run in changed.chunk_by(|&a, &b| renamed[a] && renamed[b]) {
            if renamed[run[0]] {
                let chips: Vec<&Applied> = run.iter().map(|&ix| &applied[ix]).collect();
                let back = self.undo_agent_renames(&chips, window, cx);
                for (&ix, _) in run.iter().zip(back).filter(|(_, back)| *back) {
                    applied[ix].back = Some(Back::Moved);
                    undone += 1;
                }
                continue;
            }
            for &ix in run {
                undone += usize::from(self.undo_change(&mut applied[ix], window, cx));
            }
        }
        self.reply_written("Undo", &applied.iter().collect::<Vec<_>>(), window, cx);
        undone
    }

    /// Undoes one change that isn't a rename; whether it did.
    fn undo_change(&mut self, change: &mut Applied, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match (change.verb, &change.before) {
            ("Restored", _) => {
                let done = self.undo_agent_restore(change, window, cx);
                if done {
                    change.back = Self::restored_entry(change).map(|id| Back::Entry(id.to_owned()));
                }
                done
            }
            // A file [`Self::archive_agent_file`] took, with what went with it.
            ("Archived", None) => self.undo_agent_archive(change, window, cx),
            ("Commented on", _) => match self.turn_agent_comment(change, false, cx) {
                Ok(()) => {
                    change.back = change.after.clone().map(Back::File);
                    true
                }
                Err(err) => {
                    self.notice = Some(format!("Couldn't take the comment back: {err:#}").into());
                    false
                }
            },
            ("Updated" | "Archived", Some(before)) => {
                let now = self.current_text(&change.path, cx);
                self.write_text(&change.path, before, window, cx);
                change.back = match now {
                    // Put back by hand already: the answer's own.
                    Some(now) if same(&now, before) => change.after.clone().map(Back::Text),
                    Some(now) => Some(Back::Text(now)),
                    None => Some(Back::File(before.clone())),
                };
                true
            }
            ("Created" | "Copied", _) => match self.archive_reply_file(&change.path, window, cx) {
                Ok(id) => {
                    change.back = Some(Back::Entry(id));
                    true
                }
                Err(err) => {
                    self.notice = Some(format!("Couldn't remove {}: {err}", change.path.display()).into());
                    false
                }
            },
            _ => false,
        }
    }

    /// Brings a file an answer archived back to its place, with what went
    /// along and the print runs it was in; whether it could.
    fn undo_agent_archive(&mut self, change: &mut Applied, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let name = card::paths::rel(&self.root(cx), &change.path);
        let restored =
            crate::agent::set_step::archived_as(change).context("it isn't in the archive any more").and_then(|entry| {
                anyhow::ensure!(!change.path.exists(), "another file has its place by now");
                self.restore_agent_archived(&entry, window, cx)
            });
        match restored {
            Ok(_) => {
                let text = self.current_text(&change.path, cx).unwrap_or_default();
                change.back = Some(Back::File(text));
                if name.starts_with(card::folders::KEYWORDS_DIR) {
                    self.files_changed([change.path.clone()].into(), window, cx);
                }
                true
            }
            Err(err) => {
                self.notice = Some(format!("Couldn't bring {name} back: {err:#}").into());
                false
            }
        }
    }

    /// The file at `path` into the archive; its entry.
    fn archive_reply_file(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<String> {
        let name = self
            .current_text(path, cx)
            .filter(|_| !card::print_run::is_print_file(path))
            .and_then(|text| card::Card::from_toml(&text).ok())
            .map(|card| card.name);
        Ok(self.archive_path(path, name, Vec::new(), window, cx)?.id)
    }

    /// Makes what [`Self::undo_agent_reply`] undid again, in the answer's
    /// order, as one step of the history. A change whose file isn't as the
    /// Undo left it is left alone and said; `None` when nothing could be
    /// written at all (the status bar says why).
    pub fn redo_agent_reply(
        &mut self,
        applied: &mut [Applied],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Redone> {
        if self.kind() == WorkspaceKind::Limited {
            return Some(self.redo_limited_reply(applied, cx));
        }
        if !self.settle_reply("redo this reply", applied, cx) {
            return None;
        }
        match self.kind() {
            WorkspaceKind::Set => {}
            WorkspaceKind::Constructed => return Some(self.redo_play_reply(applied, window, cx)),
            WorkspaceKind::Limited => return None,
        }
        let root = self.root(cx);
        let mut redone = Redone::default();
        let mut made = Vec::new();
        let undone: Vec<usize> = (0..applied.len()).filter(|&ix| applied[ix].back.is_some()).collect();
        let moved = |ix: usize| applied[ix].back == Some(Back::Moved);
        let runs: Vec<Vec<usize>> = undone.chunk_by(|&a, &b| moved(a) && moved(b)).map(<[usize]>::to_vec).collect();
        for run in runs {
            let results: Vec<anyhow::Result<()>> = if applied[run[0]].back == Some(Back::Moved) {
                let chips: Vec<&Applied> = run.iter().map(|&ix| &applied[ix]).collect();
                let why = "its file is gone, or another has its new name by now";
                let made = self.redo_agent_renames(&chips, window, cx).into_iter();
                made.map(|made| if made { Ok(()) } else { Err(anyhow::anyhow!(why)) }).collect()
            } else {
                run.iter().map(|&ix| self.redo_change(&mut applied[ix], window, cx)).collect()
            };
            for (ix, result) in run.into_iter().zip(results) {
                match result {
                    Ok(()) => {
                        applied[ix].back = None;
                        redone.done += 1;
                        made.push(ix);
                    }
                    Err(err) => redone.left.push(format!("{} ({err:#})", card::paths::rel(&root, &applied[ix].path))),
                }
            }
        }
        self.reply_written("Redo", &made.iter().map(|&ix| &applied[ix]).collect::<Vec<_>>(), window, cx);
        Some(redone)
    }

    /// Makes one undone change that isn't a rename again.
    fn redo_change(&mut self, change: &mut Applied, window: &mut Window, cx: &mut Context<Self>) -> anyhow::Result<()> {
        let now = self.current_text(&change.path, cx);
        match change.back.as_ref() {
            Some(Back::Text(text)) => {
                // Made again by hand already.
                let now = now.context(GONE)?;
                if same(&now, text) {
                    return Ok(());
                }
                anyhow::ensure!(change.before.as_ref().is_some_and(|before| same(&now, before)), CHANGED);
                self.write_text(&change.path, text, window, cx);
                anyhow::ensure!(self.current_text(&change.path, cx).as_ref() == Some(text), "it couldn't be written");
            }
            Some(Back::File(_)) if change.verb == "Archived" && change.before.is_none() => {
                let file = card::paths::rel(&self.root(cx), &change.path);
                now.context(GONE)?;
                // Archived again, it is another entry.
                change.moved = self.archive_agent_file(&file, window, cx)?.0.moved;
            }
            Some(Back::File(_)) if change.verb == "Commented on" => self.turn_agent_comment(change, true, cx)?,
            Some(Back::File(text)) => {
                anyhow::ensure!(now.as_ref().is_none_or(|now| same(now, text)), CHANGED);
                if now.is_some() {
                    self.archive_reply_file(&change.path, window, cx)?;
                }
            }
            Some(Back::Entry(id)) => self.take_back_from_archive(id, &change.path, cx)?,
            Some(Back::Moved | Back::Play(_)) | None => {}
        }
        Ok(())
    }

    /// The tree and the previews after `applied` was undone or made again,
    /// and the history's step: "Undo Agent: …", "Redo Agent: …", which the
    /// agent's memory reads (`agent::memory::rejected`).
    fn reply_written(&mut self, what: &str, applied: &[&Applied], window: &mut Window, cx: &mut Context<Self>) {
        self.refresh_entries_from(cx);
        let root = self.root(cx);
        // What the whole set is read by: its card types, goals and settings.
        let type_dir = root.join(card::card_types::DIR);
        let of_set = |path: &Path| {
            path.starts_with(&type_dir) || crate::agent::set_settings::is_settings(&card::paths::rel(&root, path))
        };
        let types: std::collections::HashSet<_> =
            applied.iter().filter(|chip| of_set(&chip.path)).map(|chip| chip.path.clone()).collect();
        if !types.is_empty() {
            self.files_changed(types, window, cx);
        }
        let applied: Vec<Applied> = applied.iter().map(|chip| (*chip).clone()).collect();
        let message = describe_reply(&applied, &root).map(|message| format!("{what} {message}"));
        self.commit_history(message, cx);
        cx.notify();
    }
}
