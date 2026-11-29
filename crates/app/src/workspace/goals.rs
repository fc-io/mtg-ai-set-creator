//! The set's goals in `goals.toml` ([`card::goals`]): Set ▸ Edit Goals
//! (and the set page's Edit Goals) opens it, on its Preview, the goal
//! settings ([`crate::goals_view`]), made first from the template when the
//! set has none; a set from before keeps its goals in `set.toml`'s
//! `[targets]`, which move into `goals.toml` when it opens.

use card::goals;
use gpui_kit::*;

use super::Workspace;

actions!(workspace, [EditGoals]);

impl Workspace {
    /// Opens `goals.toml`, making it first if the set has none.
    pub(super) fn open_goals(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let path = root.join(goals::GOALS_FILE);
        if !path.exists() {
            if let Err(err) = card::project::atomic_write(&path, &goals::template()) {
                self.notice = Some(format!("Couldn't make goals.toml: {err}").into());
                cx.notify();
                return;
            }
            self.refresh_entries_from(cx);
        }
        self.open_path(path, window, cx);
    }

    /// A set from before `goals.toml`: its `set.toml`'s `[targets]` move
    /// there ([`card::goals::migrate`]) in a history commit of their own
    /// (the history is held meanwhile, so the opening snapshot can't take
    /// half of it). What to tell the user, if anything happened.
    pub(super) fn migrate_goals(&mut self, root: &std::path::Path, cx: &mut Context<Self>) -> Option<String> {
        if !goals::needs_migration(root) {
            return None;
        }
        let history = self.history.clone();
        let guard = history.as_ref().and_then(|history| history.lock().ok());
        let snapshot = |message: &str| {
            if let Some(history) = &guard
                && history.changed_files().is_ok_and(|changed| !changed.is_empty())
                && let Err(err) = history.commit_by(message, card::history::Author::You)
            {
                eprintln!("mtg-ai-set-creator: history: {err:#}");
            }
        };
        snapshot("Snapshot on opening");
        let told = match goals::migrate(root) {
            Ok(Some(goals::Migrated::Moved)) => Some("Moved the goals from set.toml to goals.toml".to_string()),
            Ok(Some(goals::Migrated::Dropped)) => {
                Some("Took the old goals out of set.toml: goals.toml has the set's goals".to_string())
            }
            Ok(None) => None,
            Err(err) => Some(format!("Couldn't move the goals out of set.toml: {err:#}")),
        };
        snapshot("Move the set's goals to goals.toml");
        drop(guard);
        self.project.update(cx, |project, _| project.reload_set());
        self.refresh_entries_from(cx);
        told
    }
}
