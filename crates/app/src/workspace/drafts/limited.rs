//! Limited's workspace ([`super::super::limited`]) in Play Mode's window:
//! made the first time it shows, then kept with its tabs.

use std::collections::HashSet;
use std::path::Path;

use super::*;
use crate::workspace::games::LimitedEvent;

/// Shows Limited in Play Mode's window, which is open, and does `then` in
/// it. Later: a menu may be updating the window now.
pub(super) fn show(then: impl FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static, cx: &mut App) {
    cx.defer(|cx| {
        let Some((handle, play)) = play_mode(cx) else { return };
        handle
            .update(cx, |_, window, cx| {
                let workspace = play.update(cx, |play, cx| play.show_limited(window, cx));
                workspace.update(cx, |workspace, cx| {
                    then(workspace, window, cx);
                    workspace.focus_active_tab(window, cx);
                });
            })
            .ok();
    });
}

/// Files of the set at `root` changed on the disk, as the editor that has it
/// open saw: heard only when Play Mode couldn't watch the set itself, so
/// that no change is taken in twice.
pub(crate) fn set_files_changed(root: &Path, paths: &HashSet<PathBuf>, cx: &mut App) {
    if let Some((_, play)) = play_mode(cx) {
        play.update(cx, |this, cx| {
            if !this.watches(root) {
                this.limited_set_files(root, paths, cx);
            }
        });
    }
}

/// Play Mode's window and Limited's workspace while it shows.
#[cfg(any(test, feature = "screenshot"))]
pub(crate) fn shown(cx: &App) -> Option<(AnyWindowHandle, Entity<Workspace>)> {
    let (handle, play) = play_mode(cx)?;
    let play = play.read(cx);
    Some((handle, play.limited.clone().filter(|_| play.mode == Mode::Limited)?))
}

impl PlayMode {
    pub(super) fn show_limited(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<Workspace> {
        let workspace = match &self.limited {
            Some(workspace) => workspace.clone(),
            None => self.make_limited(window, cx),
        };
        if self.kept_edits.is_some() {
            let kept = self.kept_edits.clone();
            workspace.update(cx, |workspace, cx| workspace.tell_kept_edits(kept, cx));
        }
        self.go(Mode::Limited, cx);
        workspace
    }

    fn make_limited(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<Workspace> {
        let library = self.library.clone();
        let candidates = candidates(&self.editors);
        #[cfg(test)]
        let backend = std::sync::Arc::new(crate::agent::stub::StubBackend);
        #[cfg(not(test))]
        let backend = crate::agent::choose_backend();
        // Watched before they are read, so that no change falls between.
        let sets = library.as_ref().map(|library| library.sets().0).unwrap_or_default();
        let there = sets.in_limited().filter(|set| !set.is_missing());
        self.watch_added(there.map(|set| card::platform::canonical_or_same(&set.path)).collect(), cx);
        let workspace = cx.new(|cx| Workspace::limited(library, &candidates, backend, window, cx));
        let follow = cx.subscribe(&workspace, |this, _, event: &LimitedEvent, cx| match event {
            LimitedEvent::Changed(root, file) => this.set_file_changed(root.clone(), file.clone(), cx),
            LimitedEvent::Open(path) => this.open_card(path.clone(), cx),
            LimitedEvent::Editor(root, task) => this.editor_task(Some(root.clone()), task.clone(), cx),
            LimitedEvent::Library => this.library_changed(cx),
            LimitedEvent::Sets(roots) => this.watch_added(roots.clone(), cx),
        });
        self._subscriptions.push(follow);
        self.limited = Some(workspace.clone());
        // Those it added itself, too ([`Workspace::limited`]).
        self.watch_added(workspace.read(cx).limited_roots(), cx);
        self.library_changed(cx);
        workspace
    }

    pub(super) fn limited_activated(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(workspace) = self.limited.clone() {
            workspace.update(cx, |workspace, cx| workspace.limited_activated(window, cx));
        }
    }

    /// The Play library's files changed: the list of sets may have.
    pub(super) fn limited_library_changed(&mut self, cx: &mut Context<Self>) {
        let Some(workspace) = self.limited.clone() else { return };
        let window = self.window;
        cx.defer(move |cx| {
            window
                .update(cx, |_, window, cx| {
                    workspace.update(cx, |workspace, cx| workspace.limited_sets_changed(window, cx))
                })
                .ok();
        });
    }

    /// Files of a set changed on the disk: Limited's workspace follows, if
    /// the set is in it. Later, as an editor's window may be updating now.
    pub(super) fn limited_set_files(&mut self, root: &Path, paths: &HashSet<PathBuf>, cx: &mut Context<Self>) {
        let Some(workspace) = self.limited.clone() else { return };
        let window = self.window;
        let (root, paths) = (root.to_path_buf(), paths.clone());
        cx.defer(move |cx| {
            window
                .update(cx, |_, window, cx| {
                    workspace.update(cx, |workspace, cx| workspace.limited_disk_changed(&root, &paths, window, cx))
                })
                .ok();
        });
    }
}
