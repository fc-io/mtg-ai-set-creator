//! The set's history (`card::history`, a git repository of the app's own
//! in `<set>/.mtg/history.git`): a snapshot when the set opens, a commit
//! after each agent reply that changed files ("Agent: created
//! card/x.toml", with who asked and which AI: `crate::attribution`), one
//! after each burst of other changes
//! ("Edit card/y.toml": `history::commit_due`, 5 s after the last change,
//! 60 s after the first at most), one for each deletion, archive restore
//! and version restore, and one on quit. Every text tab lists the versions
//! of its file ([`Workspace::sync_history`]) and can restore one, and an
//! agent reply can be undone ([`Workspace::undo_agent_reply`]). Automatic
//! commits run in the background; restoring and undoing commit first, so
//! what they replace stays in the history.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use card::attribution::AgentMark;
use card::history::{self, History};
use card::project as files;
use gpui_kit::*;

use super::histories::InHistory;
use super::{TabItem, Workspace};
use crate::agent::Applied;

pub type SharedHistory = Arc<Mutex<History>>;

/// An agent's change the history couldn't record yet: its message and
/// mark (`Workspace::history_agent`).
type PendingAgent = (Option<String>, AgentMark);

/// Commits what changed: with `message`, or described from the files;
/// an agent change when `agent` says who asked and which AI.
pub(super) fn commit(
    history: &SharedHistory,
    message: Option<&str>,
    agent: Option<&AgentMark>,
) -> anyhow::Result<Option<String>> {
    let history = history.lock().map_err(|_| anyhow::anyhow!("the history is poisoned"))?;
    let changed = history.changed_files()?;
    if changed.is_empty() {
        return Ok(None);
    }
    let message =
        message.map(String::from).unwrap_or_else(|| history::describe_changes(history.root(), "Edit", &changed));
    history.commit_as(&message, agent)
}

/// [`commit`], waiting a moment (`history::LOCK_WAIT`) for another git
/// that has the index, as background commits and Restore and Undo do: the
/// history taken for each try alone (`history::retrying`), so a commit on
/// the UI thread waits for one try at most, never for all of them.
pub(super) fn commit_waiting(
    history: &SharedHistory,
    message: Option<&str>,
    agent: Option<&AgentMark>,
) -> anyhow::Result<Option<String>> {
    history::retrying(|| commit(history, message, agent))
}

/// "Agent: created card/x.toml, updated card/y.toml".
pub fn describe_reply(applied: &[Applied], root: &Path) -> Option<String> {
    let parts: Vec<String> = applied
        .iter()
        .filter(|applied| {
            matches!(applied.verb, "Created" | "Copied" | "Updated" | "Archived" | "Renamed" | "Restored")
        })
        .map(|applied| {
            // With `/` on every OS, as the history names files.
            let rel = |path: &Path| card::paths::rel(root, path);
            let file = rel(&applied.path);
            match applied.renamed_from() {
                Some(from) => format!("renamed {} to {file}", rel(from)),
                None => format!("{} {file}", applied.verb.to_lowercase()),
            }
        })
        .collect();
    match parts.len() {
        0 => None,
        1..=3 => Some(format!("Agent: {}", parts.join(", "))),
        count => Some(format!("Agent: {}, and {} more", parts[..2].join(", "), count - 2)),
    }
}

impl Workspace {
    /// Who asks for the agent's and art's changes in this set
    /// ([`crate::attribution::requester`]).
    pub fn requester(&self, cx: &App) -> String {
        crate::attribution::requester(&self.root(cx), cx)
    }

    /// Opens the set's history and records the set as it is.
    pub(super) fn open_history(&mut self, root: &Path, cx: &mut Context<Self>) {
        self.history_idle = None;
        self.history_first_change = None;
        self.history_agent = None;
        self.history_logs = Default::default();
        self.history_error = None;
        self.history = match History::open(root) {
            Ok(history) => {
                let history = Arc::new(Mutex::new(history));
                // Play Mode's pins commit through it (`card::frozen::pin`).
                history::share(&history);
                Some(history)
            }
            Err(err) => {
                // Said once the set is open (`open_claimed`) and by the
                // history's pages.
                eprintln!("mtg-ai-set-creator: no history: {err:#}");
                self.history_error = Some(format!("{err:#}"));
                None
            }
        };
        // With the flag notes of older versions moved into their threads.
        self.snapshot_and_migrate(root, cx);
    }

    /// Commits what changed in the background, then lists the versions in
    /// the card tabs again.
    pub(super) fn commit_history(&mut self, message: Option<String>, cx: &mut Context<Self>) {
        self.commit_history_as(message, None, cx);
    }

    /// [`Self::commit_history`], an agent change when `agent` is given.
    pub(super) fn commit_history_as(
        &mut self,
        message: Option<String>,
        agent: Option<AgentMark>,
        cx: &mut Context<Self>,
    ) {
        let Some(history) = self.history.clone() else { return };
        self.history_idle = None;
        self.history_first_change = None;
        if let Some(library) = self.library().cloned() {
            return self.commit_library(library, message, agent, cx);
        }
        let (message, agent, pending) = self.with_agent(message, agent);
        let kept = agent.clone().map(|mark| (message.clone(), mark));
        // In the background, so it may wait a moment for another git.
        let task = cx.background_spawn(async move { commit_waiting(&history, message.as_deref(), agent.as_ref()) });
        cx.spawn(async move |this, cx| {
            let failed = task.await.inspect_err(|err| eprintln!("mtg-ai-set-creator: history: {err:#}")).is_err();
            this.update(cx, |this, cx| {
                if failed {
                    this.keep_agent(pending.or(kept));
                }
                this.sync_history(cx);
                this.load_timeline(cx);
                this.show_history_blocked();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// [`Self::commit_history_as`] in Constructed: the library commits its
    /// own files.
    fn commit_library(
        &mut self,
        library: card::play::Library,
        message: Option<String>,
        agent: Option<AgentMark>,
        cx: &mut Context<Self>,
    ) {
        let task = cx.background_spawn(async move { library.commit_as(message.as_deref(), agent.as_ref()) });
        cx.spawn(async move |this, cx| {
            if let Err(err) = task.await {
                eprintln!("mtg-ai-set-creator: the Play library's history: {err:#}");
            }
            this.update(cx, |this, cx| {
                this.sync_history(cx);
                for root in this.sync_roots(cx) {
                    this.refresh_sync_status(&root, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// [`Self::commit_history_as`] once `first` (files being written in
    /// the background) is done.
    pub(super) fn commit_history_after(
        &mut self,
        first: Task<()>,
        message: Option<String>,
        agent: Option<AgentMark>,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            first.await;
            this.update(cx, |this, cx| this.commit_history_as(message, agent, cx)).ok();
        })
        .detach();
    }

    /// Commits now, on this thread (on quit, before restoring).
    pub(super) fn commit_history_now(&mut self, message: Option<&str>) {
        self.history_idle = None;
        self.history_first_change = None;
        let (message, agent, pending) = self.with_agent(message.map(String::from), None);
        if let Some(history) = &self.history
            && let Err(err) = commit(history, message.as_deref(), agent.as_ref())
        {
            eprintln!("mtg-ai-set-creator: history: {err:#}");
            self.keep_agent(pending);
        }
        self.show_history_blocked();
    }

    /// The next commit's message and agent: an agent's change the history
    /// couldn't record (`history_agent`) goes in it as the agent's, under
    /// the caller's message if it has one, along with whatever else
    /// changed since, as when it came. Also what was taken, to keep again
    /// if this commit fails too ([`Self::keep_agent`]).
    fn with_agent(
        &mut self,
        message: Option<String>,
        agent: Option<AgentMark>,
    ) -> (Option<String>, Option<AgentMark>, Option<PendingAgent>) {
        let pending = self.history_agent.take();
        match (agent, &pending) {
            (Some(agent), _) => (message, Some(agent), pending),
            (None, Some((kept, mark))) => (message.or_else(|| kept.clone()), Some(mark.clone()), pending),
            (None, None) => (message, None, None),
        }
    }

    /// Keeps an agent's change a commit couldn't record for the next one.
    fn keep_agent(&mut self, agent: Option<PendingAgent>) {
        if let Some(agent) = agent {
            self.history_agent.get_or_insert(agent);
        }
    }

    /// Says in the status bar when the history's commits keep failing on
    /// a lock in the way (`History::blocked_by`), naming the file; clears
    /// that once they go in again.
    fn show_history_blocked(&mut self) {
        // Never waits for another user of the history (a commit in the
        // background, a sync's merge): as it was meanwhile.
        let Some(Ok(history)) = self.history.as_ref().map(|history| history.try_lock()) else { return };
        // A set's own history: marks it cleared (a shared set's sync tells
        // them in its notes).
        if !history.is_shared() {
            let cleared = history.take_marks_cleared();
            let cleared: Vec<&str> = cleared.iter().map(String::as_str).collect();
            if let Some(text) = sync::app_dir::marks_cleared(&cleared, "is in the set's history") {
                self.notice = Some(text.into());
            }
        }
        match history.blocked_by() {
            Some(lock) => self.notice = Some(history::blocked_notice(&lock).into()),
            None if self.notice.as_deref().is_some_and(|notice| notice.starts_with(history::BLOCKED)) => {
                self.notice = None
            }
            None => {}
        }
    }

    /// Records the person's changes since the last version before Restore
    /// or Undo writes over `files` (relative to the set), waiting a moment
    /// (`history::LOCK_WAIT`) for another git that has the index: whether
    /// each of them is now as the history last recorded it. If not (the
    /// commit failed, or left one out: a merge or rebase in progress, a
    /// sync conflict holding it), says so ("Couldn't <what>: …") and the
    /// caller writes nothing.
    fn commit_first(&mut self, what: &str, files: &[String]) -> bool {
        self.history_idle = None;
        self.history_first_change = None;
        let Some(history) = self.history.clone() else { return true };
        if let Some(library) = self.library() {
            let left = library.commit(None).and_then(|_| super::histories::unrecorded(library, files));
            let why = match left {
                Ok(None) => return true,
                Ok(Some(why)) => format!("{why}, so the changes since couldn't be recorded"),
                Err(err) => format!("the changes since couldn't be recorded: {err:#}"),
            };
            self.notice = Some(format!("Couldn't {what}: {why}").into());
            return false;
        }
        let (message, agent, pending) = self.with_agent(None, None);
        let recorded = commit_waiting(&history, message.as_deref(), agent.as_ref());
        if recorded.is_err() {
            self.keep_agent(pending);
        }
        let left = recorded
            .and_then(|_| history.lock().map_err(|_| anyhow::anyhow!("the history is poisoned"))?.unrecorded(files));
        let why = match left {
            Ok(None) => return true,
            Ok(Some(why)) => format!("{why}, so the changes since the last version couldn't be recorded first"),
            Err(err) => format!("the changes since the last version couldn't be recorded first ({err:#})"),
        };
        self.notice = Some(format!("Couldn't {what}: {why}.").into());
        false
    }

    /// Files changed: commit them once the burst is over
    /// (`history::commit_due`).
    pub(super) fn schedule_history_commit(&mut self, paths: &[PathBuf], root: &Path, cx: &mut Context<Self>) {
        // The library's commits are Play Mode's (`drafts/routes.rs`).
        if self.is_constructed() {
            return;
        }
        // A print run or an old folder may have come or gone.
        self.refresh_menu_facts(cx);
        let recorded = paths.iter().any(|path| {
            let Ok(relative) = path.strip_prefix(root) else { return false };
            let first = relative.components().next().map(|part| part.as_os_str().to_string_lossy());
            !matches!(first.as_deref(), Some(history::APP_DIR | "export" | ".git") | None)
        });
        if !recorded || self.history.is_none() {
            return;
        }
        self.github_edited(root, cx);
        let now = Instant::now();
        let first = *self.history_first_change.get_or_insert(now);
        let wait = history::commit_due(first, now).saturating_duration_since(now);
        self.history_idle = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |this, cx| {
                this.write_all(cx);
                this.commit_history(None, cx);
            })
            .ok();
        }));
    }

    /// Lists each text tab's versions (in the background): as many as the
    /// tab asks for, and whether there are more.
    pub(super) fn sync_history(&mut self, cx: &mut Context<Self>) {
        let Some(histories) = self.histories(cx) else { return };
        let root = self.root(cx);
        let tabs: Vec<(Entity<crate::card_tab::CardTab>, PathBuf, usize)> = self
            .all_items()
            .filter_map(|tab| match tab {
                TabItem::Card(tab) => {
                    let tab_ref = tab.read(cx);
                    super::archive::relative(&root, tab_ref.path())?;
                    Some((tab.clone(), tab_ref.path().to_path_buf(), tab_ref.history_limit()))
                }
                _ => None,
            })
            .collect();
        let files: Vec<(PathBuf, usize)> = tabs.iter().map(|(_, path, limit)| (path.clone(), *limit + 1)).collect();
        let kept = self.history_logs.clone();
        // With each file's count of versions and whether it changed since
        // the last (one `git status` for them all). A file's versions are
        // read again only when the history may have changed them: opening a
        // tab reads its own, a commit those of the files it changed.
        let logs = cx.background_spawn(async move {
            // One reading for each history the files are in.
            let mut logs = vec![Default::default(); files.len()];
            type Asked = Vec<(usize, (String, usize))>;
            let mut by_history: Vec<(InHistory, Asked)> = Vec::new();
            for (ix, (path, limit)) in files.iter().enumerate() {
                let Some(at) = histories.of(path) else { continue };
                let entry = (ix, (at.file.clone(), *limit));
                match by_history.iter_mut().find(|(known, _)| known.root == at.root) {
                    Some((_, files)) => files.push(entry),
                    None => by_history.push((at, vec![entry])),
                }
            }
            for (at, files) in by_history {
                let history = at.history.lock().ok()?;
                let (places, files): (Vec<usize>, Vec<(String, usize)>) = files.into_iter().unzip();
                let names: Vec<String> = files.iter().map(|(file, _)| file.clone()).collect();
                let uncommitted = history.uncommitted(&names).unwrap_or_default();
                let mut kept = kept.lock().ok()?;
                let versions = history.file_versions(kept.entry(at.root).or_default(), &files);
                for ((ix, versions), file) in places.into_iter().zip(versions).zip(&names) {
                    logs[ix] = (versions.log, versions.count, uncommitted.contains(file));
                }
            }
            Some(logs)
        });
        cx.spawn(async move |_, cx| {
            let Some(logs) = logs.await else { return };
            for ((tab, _, limit), (mut log, count, uncommitted)) in tabs.into_iter().zip(logs) {
                let more = log.len() > limit;
                log.truncate(limit);
                tab.update(cx, |tab, cx| tab.set_history(log, more, count, uncommitted, cx));
            }
        })
        .detach();
    }

    /// Loads the text of `tab`'s file at commit `id` into the tab, for its
    /// History view's diff.
    pub(super) fn load_version(&mut self, tab: Entity<crate::card_tab::CardTab>, id: &str, cx: &mut Context<Self>) {
        let Some(histories) = self.histories(cx) else { return };
        let path = tab.read(cx).path().to_path_buf();
        let id = id.to_string();
        let task = cx.background_spawn({
            let id = id.clone();
            async move {
                // A copy, unlocked: in a set opened from GitHub (a partial
                // clone) an old version may come from GitHub now, and
                // commits mustn't wait for it.
                let InHistory { history, file, .. } = histories.of(&path)?;
                let history = history.lock().ok()?.clone();
                Some(
                    history.version_at(&id, &file).map(|bytes| bytes.map(|b| String::from_utf8_lossy(&b).into_owned())),
                )
            }
        });
        cx.spawn(async move |_, cx| {
            let Some(text) = task.await else { return };
            tab.update(cx, |tab, cx| match text {
                Ok(text) => tab.set_version_text(id, text, cx),
                Err(err) => tab.set_version_error(id, format!("{err:#}"), cx),
            });
        })
        .detach();
    }

    /// Puts the file at `path` back as commit `id` had it; the restore is
    /// a commit of its own.
    pub(super) fn restore_version(&mut self, path: &Path, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(histories) = self.histories(cx) else { return };
        let root = self.root(cx);
        let Some(file) = card::paths::try_rel(&root, path) else {
            return;
        };
        self.write_all(cx);
        // Never over an edit the history couldn't record.
        if !self.commit_first(&format!("restore {file}"), std::slice::from_ref(&file)) {
            cx.notify();
            return;
        }
        // Shown in History first, so here already in a partial clone.
        let at = histories.of(path);
        let old = match at.and_then(|at| at.history.lock().ok().map(|history| history.version_at(id, &at.file))) {
            Some(Err(err)) => {
                self.notice = Some(format!("Couldn't restore {file}: {err:#}").into());
                cx.notify();
                return;
            }
            old => old.and_then(Result::ok).flatten(),
        };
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

    /// Writes `text` to the file at `path`, through its tab if it is open.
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

    /// Adds `rule` to the Agent Instructions (`notes.md`, made when
    /// missing), as one history step: a rule the agent panel suggested,
    /// accepted.
    pub fn add_agent_instruction(
        &mut self,
        rule: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        let root = self.root(cx);
        let path = crate::agent::memory::notes::path(&root);
        // Never the rule alone over notes that couldn't be read.
        let now = self.text_to_change(&path, cx)?.unwrap_or_default();
        let text = crate::agent::memory::notes::edited(&now, &[rule.to_string()], &[]);
        if text == now {
            return Ok(());
        }
        self.write_text(&path, &text, window, cx);
        self.refresh_entries_from(cx);
        self.commit_history(
            Some(format!("Add an Agent Instruction to {}", crate::agent::memory::notes::NOTES_FILE)),
            cx,
        );
        cx.notify();
        Ok(())
    }

    /// Undoes what an agent reply changed, last first: updated cards get
    /// their text from before the reply back, created cards go to the
    /// archive, renamed files go back (a run of renames together). Changes
    /// made since are committed first, so nothing is lost.
    pub fn undo_agent_reply(&mut self, applied: &[Applied], window: &mut Window, cx: &mut Context<Self>) -> usize {
        self.write_all(cx);
        let root = self.root(cx);
        let files: Vec<String> = applied
            .iter()
            .flat_map(|change| std::iter::once(change.path.as_path()).chain(change.renamed_from()))
            .filter_map(|path| card::paths::try_rel(&root, path))
            .collect();
        // Never over an edit the history couldn't record.
        if !self.commit_first("undo this reply", &files) {
            return 0;
        }
        if self.is_constructed() {
            return self.undo_play_reply(applied, window, cx);
        }
        let mut undone = 0;
        let mut renamed: Vec<&Applied> = Vec::new();
        for change in applied.iter().rev() {
            if change.verb == "Renamed" {
                renamed.push(change);
                continue;
            }
            if !renamed.is_empty() {
                undone += self.undo_agent_renames(&std::mem::take(&mut renamed), window, cx);
            }
            match (change.verb, &change.before) {
                ("Restored", _) => undone += usize::from(self.undo_agent_restore(change, window, cx)),
                ("Updated" | "Archived", Some(before)) => {
                    self.write_text(&change.path, before, window, cx);
                    undone += 1;
                }
                ("Created" | "Copied", _) => {
                    let name = self
                        .current_text(&change.path, cx)
                        .filter(|_| !card::print_run::is_print_file(&change.path))
                        .and_then(|text| card::Card::from_toml(&text).ok())
                        .map(|card| card.name);
                    match self.archive_path(&change.path, name, Vec::new(), window, cx) {
                        Ok(_) => undone += 1,
                        Err(err) => {
                            self.notice = Some(format!("Couldn't remove {}: {err}", change.path.display()).into())
                        }
                    }
                }
                _ => {}
            }
        }
        if !renamed.is_empty() {
            undone += self.undo_agent_renames(&renamed, window, cx);
        }
        self.refresh_entries_from(cx);
        let root = self.root(cx);
        let type_dir = root.join(card::card_types::DIR);
        let types: std::collections::HashSet<_> =
            applied.iter().filter(|chip| chip.path.starts_with(&type_dir)).map(|chip| chip.path.clone()).collect();
        if !types.is_empty() {
            self.files_changed(types, window, cx);
        }
        let message = describe_reply(applied, &root).map(|message| format!("Undo {message}"));
        self.commit_history(message, cx);
        cx.notify();
        undone
    }
}

#[cfg(test)]
#[path = "history_lock_tests.rs"]
mod lock_tests;

#[cfg(test)]
#[path = "history_entries_tests.rs"]
mod entries_tests;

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
