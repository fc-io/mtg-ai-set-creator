//! Where Play Mode's writes go, and who tells it about changes.
//!
//! - The limited set while an editor window has it open: that editor's
//!   watcher reports changes to the view (`watch.rs`), its history commits
//!   the `drafts/` and `games/` files Play Mode writes (coalesced with its
//!   other edits, which also schedules GitHub sync), and Edit Card opens
//!   the card there.
//! - The limited set while no editor has it open: Play Mode watches the
//!   set itself and commits its own writes, once they settle as the
//!   editor's do, with `card::play::commit_set_files`: only those files,
//!   never the set's lock. GitHub gets them the next time the set is open
//!   in an editor. Edit Card opens the set in an editor first.
//! - A set added to Limited's workspace ([`super::limited`]): Play Mode
//!   watches it all the time, an editor on it or not, so nothing falls
//!   between two watchers as an editor opens or closes; that editor's
//!   reports aren't needed there then. A folder is watched here once,
//!   whether the old view, Limited or both have it.
//! - The Play library: watched, and committed to its own history.
//!
//! Play Mode's own commits take the writes it is told of
//! (`DraftEvent::Changed`) and, as a second source, what its watcher sees
//! change directly in the set's `drafts/` and `games/` (a game saved in the
//! background after Play Mode moved on). A commit that fails (the set's
//! index held by another commit) is tried once more.
//!
//! The route is chosen when a write is committed, not when it happened: a
//! write waiting when an editor opens the set goes to that editor's
//! history, and one an editor was waiting on when it closed is committed
//! by it as it closes (`Workspace::editor_closed`), so nothing is lost or
//! committed twice.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use card::history;
use gpui_kit::*;

use super::super::{Workspace, switcher, watch};
use super::Simulator;
use crate::draft_view::EditorTask;

/// A folder watched, and the task taking in its bursts of changes. No
/// watcher in tests, which report changes themselves.
type Watch = (Option<notify::RecommendedWatcher>, Task<()>);

#[derive(Default)]
pub(super) struct Routes {
    /// Files Play Mode commits itself, set-relative, by set folder: no
    /// editor had the set open when they were written.
    pending: BTreeMap<PathBuf, BTreeSet<String>>,
    first: Option<Instant>,
    commit: Option<Task<()>>,
    library_first: Option<Instant>,
    library_commit: Option<Task<()>>,
    /// The sets watched, by folder: the old view's while it is picked, and
    /// Limited's `added`.
    pub(super) watches: BTreeMap<PathBuf, Watch>,
    /// Those added to Limited's workspace that are there.
    added: Vec<PathBuf>,
    library_watch: Option<Watch>,
    /// What to do once its set is open in the editor opened for it.
    waiting: Option<Subscription>,
    /// Files whose commit failed once and are being tried again: a second
    /// failure leaves them for the set's next editor, and forgets them, so
    /// a later change of one is tried again too.
    retried: BTreeSet<(PathBuf, String)>,
}

/// `path` relative to the set at `root` when it is a file Play Mode
/// writes there: a draft or game, directly in `drafts/` or `games/`, as
/// [`card::play::is_play_file`] names them (not hidden, not a save still
/// being written, never a README someone put there).
fn play_file(root: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(root).ok()?;
    let mut parts = rel.components();
    let dir = parts.next()?.as_os_str().to_str()?;
    let name = parts.next()?.as_os_str().to_str()?;
    let ours = matches!(dir, "drafts" | card::game::store::DIR) && parts.next().is_none();
    let rel = format!("{dir}/{name}");
    (ours && card::play::is_play_file(&rel)).then_some(rel)
}

/// The set folder `path` is in: the nearest one with a `set.toml`.
fn set_of(path: &Path) -> Option<PathBuf> {
    path.ancestors().skip(1).find(|dir| dir.join(card::project::SET_FILE).is_file()).map(Path::to_path_buf)
}

impl Simulator {
    /// The limited set's `file` changed: to its editor's history, or into
    /// Play Mode's own commit once edits settle.
    pub(super) fn set_file_changed(&mut self, root: PathBuf, file: String, cx: &mut Context<Self>) {
        if let Some((_, editor)) = switcher::editor_for(&root, None, cx) {
            editor.update(cx, |this, cx| this.schedule_history_commit(&[root.join(&file)], &root, cx));
            return;
        }
        self.routes.pending.entry(root).or_default().insert(file);
        let now = Instant::now();
        let first = *self.routes.first.get_or_insert(now);
        let wait = history::commit_due(first, now).saturating_duration_since(now);
        self.routes.commit = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |this, cx| this.commit_set_files(cx)).ok();
        }));
    }

    /// Commits what waits, each set's files to its editor's history if one
    /// has opened it meanwhile, else to the set's history from here.
    fn commit_set_files(&mut self, cx: &mut Context<Self>) {
        for (root, files) in self.take_pending(cx) {
            let task = cx.background_spawn({
                let (root, files) = (root.clone(), files.clone());
                async move { commit(&root, &files) }
            });
            cx.spawn(async move |this, cx| {
                let result = task.await;
                this.update(cx, |this, cx| this.committed(root, files, result, cx)).ok();
            })
            .detach();
        }
    }

    /// A commit of `files` in the set at `root` is done: on an error, they
    /// go back in the queue to be tried once more.
    fn committed(&mut self, root: PathBuf, files: Vec<String>, result: anyhow::Result<()>, cx: &mut Context<Self>) {
        let Err(err) = result else {
            for file in files {
                self.routes.retried.remove(&(root.clone(), file));
            }
            return;
        };
        let (again, given_up): (Vec<String>, Vec<String>) =
            files.into_iter().partition(|file| self.routes.retried.insert((root.clone(), file.clone())));
        for file in given_up {
            self.routes.retried.remove(&(root.clone(), file));
        }
        eprintln!(
            "mtg-ai-set-creator: Play Mode can't commit in {}: {err:#}{}",
            root.display(),
            if again.is_empty() { "; the set's next editor commits them" } else { "; trying again" }
        );
        for file in again {
            self.set_file_changed(root.clone(), file, cx);
        }
    }

    /// The waiting files no editor took over, by set; the editors' handed
    /// to them.
    fn take_pending(&mut self, cx: &mut App) -> Vec<(PathBuf, Vec<String>)> {
        self.routes.first = None;
        self.routes.commit = None;
        let mut own = Vec::new();
        for (root, files) in std::mem::take(&mut self.routes.pending) {
            if let Some((_, editor)) = switcher::editor_for(&root, None, cx) {
                let paths: Vec<PathBuf> = files.iter().map(|file| root.join(file)).collect();
                editor.update(cx, |this, cx| this.schedule_history_commit(&paths, &root, cx));
            } else {
                own.push((root, files.into_iter().collect()));
            }
        }
        own
    }

    /// The library changed: commit it once edits settle.
    pub(super) fn library_changed(&mut self, cx: &mut Context<Self>) {
        let now = Instant::now();
        let first = *self.routes.library_first.get_or_insert(now);
        let wait = history::commit_due(first, now).saturating_duration_since(now);
        self.routes.library_commit = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |this, cx| {
                this.routes.library_first = None;
                if let Some(library) = this.view.read(cx).library().cloned() {
                    cx.background_spawn(async move { commit_library(&library) }).detach();
                }
            })
            .ok();
        }));
    }

    /// Commits everything waiting, here and now: the window closes or the
    /// app quits.
    pub(super) fn commit_now(&mut self, cx: &mut App) {
        for (root, files) in self.take_pending(cx) {
            if let Err(err) = commit(&root, &files) {
                eprintln!("mtg-ai-set-creator: Play Mode can't commit in {}: {err:#}", root.display());
            }
        }
        self.routes.library_first = None;
        self.routes.library_commit = None;
        if let Some(library) = self.view.read(cx).library() {
            commit_library(library);
        }
    }

    /// Watches the limited set at `root` (none: stops).
    pub(super) fn watch_limited(&mut self, root: Option<PathBuf>, cx: &mut Context<Self>) {
        // Play Mode's set is the folder it plays in, whatever its set.toml is.
        if let Some(root) = &root {
            card::links::opened(root);
        }
        self.watch_sets(root, cx);
    }

    /// Watches `added`, the sets in Limited's workspace, and no longer those
    /// taken out of it.
    pub(super) fn watch_added(&mut self, added: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.routes.added = added;
        let limited = self.view.read(cx).limited().map(Path::to_path_buf);
        self.watch_sets(limited, cx);
    }

    /// Watches the old view's set `limited` and those added, each once: one
    /// watched already stays so, with what it is about to report.
    fn watch_sets(&mut self, limited: Option<PathBuf>, cx: &mut Context<Self>) {
        let wanted: BTreeSet<PathBuf> = limited.into_iter().chain(self.routes.added.iter().cloned()).collect();
        self.routes.watches.retain(|root, _| wanted.contains(root));
        for root in wanted {
            if self.watches(&root) {
                continue;
            }
            let of = root.clone();
            if let Some(watch) = self.watch(&root, cx, move |this, paths, cx| this.limited_changed(&of, paths, cx)) {
                self.routes.watches.insert(root, watch);
            }
        }
    }

    /// Whether the set at `root` is watched from here.
    pub(super) fn watches(&self, root: &Path) -> bool {
        self.routes.watches.contains_key(root)
    }

    pub(super) fn watch_library(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.view.read(cx).library().map(|library| library.root().to_path_buf()) else { return };
        self.routes.library_watch = self.watch(&root, cx, |this, paths, cx| {
            this.view.update(cx, |view, cx| view.library_changed(&paths, cx));
            this.limited_library_changed(cx);
            this.library_changed(cx);
        });
    }

    fn watch(
        &mut self,
        root: &Path,
        cx: &mut Context<Self>,
        changed: impl Fn(&mut Self, HashSet<PathBuf>, &mut Context<Self>) + 'static,
    ) -> Option<Watch> {
        // As the editors' in tests: a watcher's thread can't wake the
        // test scheduler's tasks.
        if cfg!(test) {
            return Some((None, Task::ready(())));
        }
        let (tx, mut rx) = futures::channel::mpsc::unbounded();
        let watcher = match watch::start(root, tx) {
            Ok(watcher) => watcher,
            Err(err) => {
                eprintln!("mtg-ai-set-creator: Play Mode can't watch {}: {err}", root.display());
                return None;
            }
        };
        let task = cx.spawn(async move |this, cx| {
            let executor = cx.background_executor().clone();
            let mut since = Instant::now();
            while let Some(paths) = watch::next_burst(&mut rx, since, |wait| executor.timer(wait)).await {
                if this.update(cx, |this, cx| changed(this, paths, cx)).is_err() {
                    break;
                }
                since = Instant::now();
            }
        });
        Some((Some(watcher), task))
    }

    /// Files of the set at `root`, watched here, changed: Limited's
    /// workspace follows, and the old view while no editor has the set open
    /// (that one's watcher tells it otherwise).
    pub(super) fn limited_changed(&mut self, root: &Path, paths: HashSet<PathBuf>, cx: &mut Context<Self>) {
        // Writes no event named (a game saved in the background, a file from
        // outside) are committed too; one named twice is committed once. With
        // an editor open it is the editor's commit, asked for here as well:
        // it may close before its own watcher has told it.
        let mut files: Vec<String> = paths.iter().filter_map(|path| play_file(root, path)).collect();
        files.sort();
        for file in files {
            self.set_file_changed(root.to_path_buf(), file, cx);
        }
        self.limited_set_files(root, &paths, cx);
        let elsewhere = self.view.read(cx).limited() != Some(root);
        if elsewhere || switcher::editor_for(root, None, cx).is_some() {
            return;
        }
        let read_with_set =
            [card::folders::keywords_dir(root), root.join(card::lang::LOCALES_DIR), root.join(card::card_types::DIR)];
        let set_changed = paths.contains(&root.join(card::project::SET_FILE))
            || paths.iter().any(|path| read_with_set.iter().any(|dir| path.starts_with(dir)));
        let set = set_changed.then(|| card::project::load_set(root).ok()).flatten();
        let cards = card::folders::cards_dir(root);
        let cards_changed = paths
            .iter()
            .any(|path| card::project::is_card_file(path) || (path.starts_with(&cards) && path.extension().is_none()));
        self.view.update(cx, |view, cx| view.files_changed(&paths, set, cards_changed, cx));
    }

    /// Edit Card: in the editor that has the card's set open, else in one
    /// opened on the set as File ▸ Open Recent opens it (an empty editor
    /// window's, else a new window; asking first if another app has the
    /// set open), once the set is open.
    pub(super) fn open_card(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if !card::project::is_card_file(&path) {
            return;
        }
        let Some(root) = set_of(&path) else { return };
        self.in_editor(&root, EditorTask::Open(path, None), cx);
    }

    /// One of Play Mode's buttons that go to an editor: in the set at
    /// `root`, or, for what needs no set (another set, Set Up AI), in
    /// whichever editor window there is.
    pub(super) fn editor_task(&mut self, root: Option<PathBuf>, task: EditorTask, cx: &mut Context<Self>) {
        let anywhere = matches!(task, EditorTask::OpenSet | EditorTask::AddMagicSet | EditorTask::SetUpAi);
        match root {
            Some(root) if !anywhere => self.in_editor(&root, task, cx),
            root => {
                let here = root.and_then(|root| switcher::editor_for(&root, None, cx));
                let editor =
                    here.or_else(|| switcher::any_editor(cx)).or_else(|| new_editor(crate::project_root(), cx));
                if let Some((handle, editor)) = editor {
                    show(handle, editor, task, cx);
                }
            }
        }
    }

    /// Does `task` in the editor that has the set at `root` open, else in
    /// one opened on it ([`Self::open_card`]), once it is.
    fn in_editor(&mut self, root: &Path, task: EditorTask, cx: &mut Context<Self>) {
        let root = card::platform::canonical_or_same(root);
        let opened = match switcher::editor_for(&root, None, cx) {
            Some(editor) => Some(editor),
            None => match switcher::editor_without_set(cx) {
                Some((handle, editor)) => {
                    let to = root.clone();
                    handle
                        .update(cx, |_, window, cx| editor.update(cx, |this, cx| this.switch_to(to, window, cx)))
                        .ok();
                    Some((handle, editor))
                }
                None => new_editor(root.clone(), cx),
            },
        };
        let Some((handle, editor)) = opened else { return };
        if ready(&editor, &root, cx) {
            self.routes.waiting = None;
            return show(handle, editor, task, cx);
        }
        self.routes.waiting = Some(cx.observe(&editor, move |this, editor, cx| {
            if ready(&editor, &root, cx) {
                this.routes.waiting = None;
                let task = task.clone();
                cx.defer(move |cx| show(handle, editor, task, cx));
            }
        }));
    }
}

/// Whether `editor` has the set at `root` open (not still asking).
fn ready(editor: &Entity<Workspace>, root: &Path, cx: &App) -> bool {
    let this = editor.read(cx);
    this.has_set_open() && this.root(cx) == root
}

/// A new editor window on the set at `root`.
fn new_editor(root: PathBuf, cx: &mut App) -> Option<(AnyWindowHandle, Entity<Workspace>)> {
    match crate::open_set_window(root, cx) {
        Ok(opened) => {
            // A watcher's thread can't wake a test's tasks.
            #[cfg(test)]
            opened.1.update(cx, |this, _| {
                this._watcher = None;
                this._watch_task = None;
            });
            Some(opened)
        }
        Err(err) => {
            eprintln!("mtg-ai-set-creator: can't open a window: {err:#}");
            None
        }
    }
}

/// Does `task` in `editor`, its window in front.
fn show(handle: AnyWindowHandle, editor: Entity<Workspace>, task: EditorTask, cx: &mut App) {
    handle
        .update(cx, |_, window, cx| {
            window.activate_window();
            editor.update(cx, |this, cx| match task {
                EditorTask::Open(path, line) => this.open_at_line(path, line, window, cx),
                EditorTask::SetPage => this.open_overview(window, cx),
                EditorTask::NewBoosters => this.new_boosters(window, cx),
                EditorTask::SizeRuns(path, n) => this.size_runs_of(path, n, window, cx),
                EditorTask::OpenSet => this.show_switcher(window, cx),
                EditorTask::AddMagicSet => this.add_magic_set(window, cx),
                EditorTask::SetUpAi => crate::ai_gate::open_setup(window, cx),
            });
        })
        .ok();
}

/// Commits a set's Play Mode files to its history, nothing else.
fn commit(root: &Path, files: &[String]) -> anyhow::Result<()> {
    let message = history::describe("Play Mode: save", files);
    if let card::play::SetCommit::Deferred(holder) = card::play::commit_set_files(root, files, &message)? {
        // Another app has the set open: its editor commits them.
        eprintln!("mtg-ai-set-creator: {} is open in {holder:?}; it commits Play Mode's files", root.display());
    }
    Ok(())
}

fn commit_library(library: &card::play::Library) {
    if let Err(err) = library.commit(None) {
        eprintln!("mtg-ai-set-creator: the Play library: {err:#}");
    }
}

#[cfg(test)]
mod tests {
    use super::play_file;
    use std::path::Path;

    #[test]
    fn only_saved_draft_and_game_files_are_play_modes() {
        let root = Path::new("/sets/Alone");
        let of = |rel: &str| play_file(root, &root.join(rel));
        assert_eq!(of("drafts/123-abc.json").as_deref(), Some("drafts/123-abc.json"));
        assert_eq!(of("games/9.json").as_deref(), Some("games/9.json"));
        let odd = ["drafts/README.md", "games/notes.txt", "drafts/con.json", "games/a:b.json", "drafts/.json"];
        let elsewhere = ["card/a.toml", "drafts", "games/a/b.json", "decks/burn.toml"];
        let unfinished = ["drafts/.123.partial", "games/.x.json", "games/x.partial", "games/x.json.partial"];
        for not in odd.into_iter().chain(elsewhere).chain(unfinished) {
            assert_eq!(of(not), None, "{not}");
        }
        assert_eq!(play_file(root, Path::new("/elsewhere/drafts/1.json")), None);
    }
}
