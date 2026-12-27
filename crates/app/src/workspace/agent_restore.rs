//! The agent's `restore_archived` ([`AgentAction::RestoreArchived`],
//! `crate::agent::archived`): an archive entry put back as the Archive
//! tab's Restore does ([`Workspace::restore_archived`]), but here and now,
//! in the reply's batch and its one history commit. Its chip keeps the
//! entry's `entry.toml` and where each file went, so the reply's Undo puts
//! the entry back as it was (`Archive::unrestore`); the card fix-ups it
//! undid are chips of their own ("Updated", with the text before).

use std::path::Path;

use anyhow::Context as _;
use card::archive::Archive;
use gpui_kit::*;

use super::Workspace;
use crate::agent::Applied;

/// A "Restored" chip's first change: the archive entry it came from.
const ENTRY: &str = "archive entry ";

impl Workspace {
    /// Restores archive entry `id`: the "Restored" chip, then one
    /// "Updated" chip per file whose fix-up it undid.
    pub(super) fn restore_agent_archived(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<Vec<Applied>> {
        let root = self.root(cx);
        let archive = Archive::new(&root);
        let entry = archive.entry(id).with_context(|| format!("{id} isn't in the archive any more"))?;
        let entry_text = archive.entry_text(id).unwrap_or_default();
        self.write_all(cx);
        let plan = archive.plan_restore(&entry, |file| self.current_text(&root.join(file), cx));
        let path = archive.finish_restore(&plan).with_context(|| format!("Couldn't restore {}", entry.original))?;
        let mut chip = Applied::new("Restored", path);
        chip.before = Some(entry_text);
        chip.moved = std::iter::once((entry.original.clone(), plan.target.clone()))
            .chain(plan.with.iter().cloned())
            .map(|(from, to)| (root.join(from), root.join(to)))
            .collect();
        // The entry's id: Undo puts it back under it.
        chip.changes = vec![format!("{ENTRY}{id}")];
        if plan.renamed(&entry) {
            chip.changes.push(format!("as {} ({} was taken)", plan.target, entry.original));
        }
        let mut applied = vec![chip];
        for (file, after) in &plan.fixes {
            let path = root.join(file);
            let before = self.current_text(&path, cx).unwrap_or_default();
            self.write_text(&path, after, window, cx);
            let mut fixed = Applied::new("Updated", path);
            fixed.changes = crate::agent::actions::field_changes(&before, after);
            fixed.before = Some(before);
            applied.push(fixed);
        }
        if plan.target.starts_with(card::card_parts::PARTS_DIR)
            || plan.with.iter().any(|(_, target)| target.starts_with(card::card_parts::PARTS_DIR))
        {
            card_render::invalidate_template(&root);
        }
        self.reload_archive_view(cx);
        self.refresh_entries_soon(cx);
        Ok(applied)
    }

    /// The archive entry a "Restored" chip came from.
    pub(super) fn restored_entry(chip: &Applied) -> Option<&str> {
        chip.changes.iter().find_map(|change| change.strip_prefix(ENTRY))
    }

    /// Takes the file at `path` out of the archive again, where the Undo of
    /// a reply put it as entry `id`: to its own place, or not at all.
    pub(super) fn take_back_from_archive(
        &mut self,
        id: &str,
        path: &Path,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        let root = self.root(cx);
        let archive = Archive::new(&root);
        let entry = archive.entry(id).context("it isn't in the archive any more")?;
        let plan = archive.plan_restore(&entry, |_| None);
        anyhow::ensure!(!path.exists() && root.join(&plan.target) == path, "another file has its place by now");
        archive.finish_restore(&plan)?;
        if plan.target.starts_with(card::card_parts::PARTS_DIR) {
            card_render::invalidate_template(&root);
        }
        self.reload_archive_view(cx);
        Ok(())
    }

    /// Undoes a "Restored" chip: its files go back into the archive as the
    /// entry they came from. Whether it could.
    pub(super) fn undo_agent_restore(&mut self, chip: &Applied, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let root = self.root(cx);
        let rel = |path: &Path| card::paths::rel(&root, path);
        let moved: Vec<(String, String)> = chip.moved.iter().map(|(from, to)| (rel(from), rel(to))).collect();
        let id = Self::restored_entry(chip);
        let (Some(id), Some(text)) = (id, chip.before.as_deref()) else { return false };
        for (_, to) in &chip.moved {
            self.close_path(to, window, cx);
        }
        match Archive::new(&root).unrestore(id, text, &moved) {
            Ok(()) => {
                self.reload_archive_view(cx);
                true
            }
            Err(err) => {
                self.notice = Some(format!("Couldn't put {} back in the archive: {err:#}", rel(&chip.path)).into());
                false
            }
        }
    }
}
