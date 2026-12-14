//! Flag notes from older versions (`flag = "Too strong?"`) moved into the
//! cards' review threads (`card::flag_notes`, `docs/card-format.md`): when
//! a set opens (in the background task of its opening snapshot) and when
//! a sync brings card files in, one history commit for all of them.

use std::path::{Path, PathBuf};

use gpui_kit::*;

use super::Workspace;

impl Workspace {
    /// Records the set at `root` as it is ("Snapshot on opening"), then
    /// moves its flag notes into their threads.
    pub(super) fn snapshot_and_migrate(&mut self, root: &Path, cx: &mut Context<Self>) {
        self.history_idle = None;
        self.history_first_change = None;
        self.run_migration(root.to_path_buf(), Some("Snapshot on opening"), cx);
    }

    /// Moves the set's flag notes into their threads, if it has any.
    pub(super) fn migrate_flag_notes(&mut self, cx: &mut Context<Self>) {
        let root = self.root(cx);
        self.run_migration(root, None, cx);
    }

    fn run_migration(&mut self, root: PathBuf, snapshot: Option<&'static str>, cx: &mut Context<Self>) {
        let Some(history) = self.history.clone() else { return };
        let task = cx.background_spawn(async move {
            if let Some(message) = snapshot
                && let Err(err) = super::history::commit(&history, Some(message), None)
            {
                eprintln!("mtg-ai-set-creator: history: {err:#}");
            }
            // After (or before) any other commit, never beside one.
            let _history = history.lock().map_err(|_| anyhow::anyhow!("the history is poisoned"))?;
            card::flag_notes::migrate(&root)
        });
        cx.spawn(async move |this, cx| {
            let changed = task.await.unwrap_or_else(|err| {
                eprintln!("mtg-ai-set-creator: moving flag notes: {err:#}");
                Vec::new()
            });
            this.update(cx, |this, cx| {
                if !changed.is_empty() {
                    this.reviews_changed(cx);
                    this.refresh_entries_from(cx);
                    this.sync_filter_facts(cx);
                }
                if snapshot.is_some() || !changed.is_empty() {
                    this.sync_history(cx);
                    this.load_timeline(cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
