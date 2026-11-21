//! The set's history (`card::history`, a git repository of the app's own
//! in `<set>/.mtg/history.git`): a snapshot when the set opens, a commit
//! after each agent reply that changed files ("Agent: created
//! cards/x.toml"), one [`IDLE_COMMIT_DELAY`] after the last other change
//! ("Edit cards/y.toml"), and one on quit. Card tabs list the versions of
//! their card ([`Workspace::sync_history`]) and can restore one, and an
//! agent reply can be undone ([`Workspace::undo_agent_reply`]). Automatic
//! commits run in the background; restoring and undoing commit first, so
//! what they replace stays in the history.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use card::history::{self, History};
use card::project as files;
use gpui_kit::*;

use super::{TabItem, Workspace};
use crate::agent::Applied;

/// How long after the last change edits are committed.
pub const IDLE_COMMIT_DELAY: Duration = Duration::from_secs(30);
/// How many versions a card tab lists.
const HISTORY_LENGTH: usize = 20;

pub type SharedHistory = Arc<Mutex<History>>;

/// Commits what changed: with `message`, or described from the files.
fn commit(history: &SharedHistory, message: Option<&str>) -> anyhow::Result<Option<String>> {
    let history = history.lock().map_err(|_| anyhow::anyhow!("the history is poisoned"))?;
    let changed = history.changed_files()?;
    if changed.is_empty() {
        return Ok(None);
    }
    let message = message.map(String::from).unwrap_or_else(|| history::describe("Edit", &changed));
    history.commit(&message)
}

/// "Agent: created cards/x.toml, updated cards/y.toml".
pub fn describe_reply(applied: &[Applied], root: &Path) -> Option<String> {
    let parts: Vec<String> = applied
        .iter()
        .filter(|applied| matches!(applied.verb, "Created" | "Updated"))
        .map(|applied| {
            let file = applied.path.strip_prefix(root).unwrap_or(&applied.path);
            format!("{} {}", applied.verb.to_lowercase(), file.display())
        })
        .collect();
    match parts.len() {
        0 => None,
        1..=3 => Some(format!("Agent: {}", parts.join(", "))),
        count => Some(format!("Agent: {}, and {} more", parts[..2].join(", "), count - 2)),
    }
}

impl Workspace {
    /// Opens the set's history and records the set as it is.
    pub(super) fn open_history(&mut self, root: &Path, cx: &mut Context<Self>) {
        self.history_idle = None;
        self.history = match History::open(root) {
            Ok(history) => Some(Arc::new(Mutex::new(history))),
            Err(err) => {
                self.notice = Some(format!("No history for this set: {err:#}").into());
                None
            }
        };
        self.commit_history(Some("Snapshot on opening".into()), cx);
    }

    /// Commits what changed in the background, then lists the versions in
    /// the card tabs again.
    pub(super) fn commit_history(&mut self, message: Option<String>, cx: &mut Context<Self>) {
        let Some(history) = self.history.clone() else { return };
        self.history_idle = None;
        let task = cx.background_spawn(async move { commit(&history, message.as_deref()) });
        cx.spawn(async move |this, cx| {
            if let Err(err) = task.await {
                eprintln!("mtg-ai-set-creator: history: {err:#}");
            }
            this.update(cx, |this, cx| this.sync_history(cx)).ok();
        })
        .detach();
    }

    /// Commits now, on this thread (on quit, before restoring).
    pub(super) fn commit_history_now(&mut self, message: Option<&str>) {
        self.history_idle = None;
        if let Some(history) = &self.history
            && let Err(err) = commit(history, message)
        {
            eprintln!("mtg-ai-set-creator: history: {err:#}");
        }
    }

    /// Files changed: commit them once nothing has changed for a while.
    pub(super) fn schedule_history_commit(&mut self, paths: &[PathBuf], root: &Path, cx: &mut Context<Self>) {
        let recorded = paths.iter().any(|path| {
            let Ok(relative) = path.strip_prefix(root) else { return false };
            let first = relative.components().next().map(|part| part.as_os_str().to_string_lossy());
            !matches!(first.as_deref(), Some(history::APP_DIR | "export" | ".git") | None)
        });
        if !recorded || self.history.is_none() {
            return;
        }
        self.history_idle = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(IDLE_COMMIT_DELAY).await;
            this.update(cx, |this, cx| {
                this.write_all(cx);
                this.commit_history(None, cx);
            })
            .ok();
        }));
    }

    /// Lists each card tab's versions (in the background).
    pub(super) fn sync_history(&mut self, cx: &mut Context<Self>) {
        let Some(history) = self.history.clone() else { return };
        let root = self.root(cx);
        let tabs: Vec<(Entity<crate::card_tab::CardTab>, String)> = self
            .tabs
            .iter()
            .filter_map(|tab| match tab {
                TabItem::Card(tab) if tab.read(cx).is_card() => {
                    let path = tab.read(cx).path().strip_prefix(&root).ok()?.to_string_lossy().into_owned();
                    Some((tab.clone(), path))
                }
                _ => None,
            })
            .collect();
        let files: Vec<String> = tabs.iter().map(|(_, file)| file.clone()).collect();
        let logs = cx.background_spawn(async move {
            let history = history.lock().ok()?;
            Some(
                files
                    .iter()
                    .map(|file| history.file_log(file, HISTORY_LENGTH).unwrap_or_default())
                    .collect::<Vec<_>>(),
            )
        });
        cx.spawn(async move |_, cx| {
            let Some(logs) = logs.await else { return };
            for ((tab, _), log) in tabs.into_iter().zip(logs) {
                tab.update(cx, |tab, cx| tab.set_history(log, cx));
            }
        })
        .detach();
    }

    /// Puts the card at `path` back as commit `id` had it; the restore is a
    /// commit of its own.
    pub(super) fn restore_version(&mut self, path: &Path, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(history) = self.history.clone() else { return };
        let root = self.root(cx);
        let Ok(file) = path.strip_prefix(&root).map(|file| file.to_string_lossy().into_owned()) else {
            return;
        };
        self.write_all(cx);
        self.commit_history_now(None);
        let old = history.lock().ok().and_then(|history| history.file_at(id, &file).ok().flatten());
        let Some(text) = old.and_then(|bytes| String::from_utf8(bytes).ok()) else {
            self.notice = Some(format!("{file} isn't in that version").into());
            cx.notify();
            return;
        };
        let short = &id[..id.len().min(7)];
        self.write_text(path, &text, window, cx);
        self.commit_history(Some(format!("Restore {file} from {short}")), cx);
        self.notice = Some(format!("Restored {file} from {short}").into());
        cx.notify();
    }

    /// Writes `text` to the card at `path`, through its tab if it is open.
    pub(super) fn write_text(&mut self, path: &Path, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        match self.card_tab_for(path, cx) {
            Some(tab) => tab.update(cx, |tab, cx| {
                tab.set_text(text, window, cx);
                tab.write_now(cx);
            }),
            None => {
                if let Err(err) = files::atomic_write(path, text) {
                    self.notice = Some(format!("Couldn't write {}: {err}", path.display()).into());
                }
            }
        }
    }

    /// Undoes what an agent reply changed: updated cards get their text
    /// from before the reply back, created cards go to the Trash. Changes
    /// made since are committed first, so nothing is lost.
    pub fn undo_agent_reply(&mut self, applied: &[Applied], window: &mut Window, cx: &mut Context<Self>) -> usize {
        self.write_all(cx);
        self.commit_history_now(None);
        let mut undone = 0;
        for change in applied.iter().rev() {
            match (change.verb, &change.before) {
                ("Updated", Some(before)) => {
                    self.write_text(&change.path, before, window, cx);
                    undone += 1;
                }
                ("Created", _) => {
                    if let Some(ix) = self.tabs.iter().position(|tab| tab.path(cx) == change.path.as_path()) {
                        self.close_tab(ix, window, cx);
                    }
                    match super::file_tree::move_to_trash(&change.path) {
                        Ok(()) => undone += 1,
                        Err(err) => {
                            self.notice = Some(format!("Couldn't remove {}: {err}", change.path.display()).into())
                        }
                    }
                }
                _ => {}
            }
        }
        self.refresh_entries_from(cx);
        let root = self.root(cx);
        let message = describe_reply(applied, &root).map(|message| format!("Undo {message}"));
        self.commit_history(message, cx);
        cx.notify();
        undone
    }
}

#[cfg(test)]
mod tests {
    use super::{Applied, Path, describe_reply};

    #[test]
    fn describes_replies() {
        let root = Path::new("/set");
        let applied = |verb, file: &str| Applied::new(verb, root.join(file));
        assert_eq!(
            describe_reply(&[applied("Created", "cards/a.toml"), applied("Opened", "cards/b.toml")], root).as_deref(),
            Some("Agent: created cards/a.toml")
        );
        let many: Vec<_> = (0..5).map(|i| applied("Updated", &format!("cards/{i}.toml"))).collect();
        assert_eq!(
            describe_reply(&many, root).as_deref(),
            Some("Agent: updated cards/0.toml, updated cards/1.toml, and 3 more")
        );
        assert_eq!(describe_reply(&[applied("Opened", "cards/b.toml")], root), None);
    }
}
