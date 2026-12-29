//! Limited's workspace ([`super::super::limited`]) in Play Mode's window.
//! While it is being built a development switch opens it: with
//! `MTG_LIMITED_WORKSPACE=1`, Play Mode ▸ Limited shows it in place of the
//! old view; without, nothing leads here. Step 9 of its plan takes the
//! switch away, and the old view with it.

use std::collections::HashSet;
use std::path::Path;

use super::*;
use crate::workspace::games::LimitedEvent;

/// Turned on by a test.
#[cfg(test)]
pub(crate) struct On;
#[cfg(test)]
impl Global for On {}

/// Whether Play Mode ▸ Limited opens the workspace.
pub(crate) fn is_on(_cx: &App) -> bool {
    #[cfg(test)]
    return _cx.has_global::<On>();
    #[cfg(not(test))]
    std::env::var("MTG_LIMITED_WORKSPACE").is_ok_and(|on| on == "1")
}

fn simulator(cx: &App) -> Option<(AnyWindowHandle, Entity<Simulator>)> {
    let (handle, _, simulator) = cx.try_global::<PlayModeWindow>()?.0.as_ref()?;
    Some((*handle, simulator.upgrade()?))
}

/// Shows Limited's workspace in Play Mode's window, which is open. Later:
/// a menu may be updating the window now.
pub(super) fn show(cx: &mut App) {
    cx.defer(|cx| {
        let Some((handle, simulator)) = simulator(cx) else { return };
        handle.update(cx, |_, window, cx| simulator.update(cx, |this, cx| this.show_limited(window, cx))).ok();
    });
}

/// Back to Play Mode's other pages.
pub(super) fn hide(cx: &mut App) {
    cx.defer(|cx| {
        if let Some((_, simulator)) = simulator(cx) {
            simulator.update(cx, |this, cx| this.hide_limited(cx));
        }
    });
}

/// Files of the set at `root` changed on the disk, as the editor that has it
/// open saw.
pub(crate) fn set_files_changed(root: &Path, paths: &HashSet<PathBuf>, cx: &mut App) {
    if let Some((_, simulator)) = simulator(cx) {
        simulator.update(cx, |this, cx| this.limited_set_files(root, paths, cx));
    }
}

/// Opens Play Mode on Limited's workspace, whatever the switch says.
#[cfg(feature = "screenshot")]
pub(crate) fn open_limited_workspace(cx: &mut App) {
    let editors = switcher::open_sets(None, cx);
    match open_window(None, false, editors, None, cx) {
        Ok(_) => show(cx),
        Err(err) => eprintln!("mtg-ai-set-creator: can't open Play Mode: {err:#}"),
    }
}

/// Play Mode's window and Limited's workspace while it shows.
pub(crate) fn shown(cx: &App) -> Option<(AnyWindowHandle, Entity<Workspace>)> {
    let (handle, simulator) = simulator(cx)?;
    Some((handle, simulator.read(cx).shown_limited()?))
}

impl Simulator {
    pub(super) fn shown_limited(&self) -> Option<Entity<Workspace>> {
        self.limited.clone().filter(|_| self.limited_shown)
    }

    fn show_limited(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The old pages' games and Constructed's go out of sight.
        self.view.update(cx, |view, cx| view.leave_games(cx));
        let workspace = match &self.limited {
            Some(workspace) => workspace.clone(),
            None => self.make_limited(window, cx),
        };
        self.limited_shown = true;
        workspace.update(cx, |workspace, cx| {
            workspace.sync_game_visibility(true, cx);
            workspace.focus_active_tab(window, cx);
        });
        cx.notify();
    }

    fn hide_limited(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.limited_shown)
            && let Some(workspace) = &self.limited
        {
            workspace.update(cx, |workspace, cx| workspace.sync_game_visibility(false, cx));
            cx.notify();
        }
    }

    fn make_limited(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<Workspace> {
        let library = self.view.read(cx).library().cloned();
        let candidates = candidates(&switcher::open_sets(None, cx));
        #[cfg(test)]
        let backend = std::sync::Arc::new(crate::agent::stub::StubBackend);
        #[cfg(not(test))]
        let backend = crate::agent::choose_backend();
        let workspace = cx.new(|cx| Workspace::limited(library, &candidates, backend, window, cx));
        let follow = cx.subscribe(&workspace, |this, _, event: &LimitedEvent, cx| match event {
            LimitedEvent::Changed(root, file) => this.set_file_changed(root.clone(), file.clone(), cx),
            LimitedEvent::Open(path) => this.open_card(path.clone(), cx),
            LimitedEvent::Editor(root, task) => this.editor_task(Some(root.clone()), task.clone(), cx),
            LimitedEvent::Library => this.library_changed(cx),
        });
        self._subscriptions.push(follow);
        self.limited = Some(workspace.clone());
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
        cx.defer(move |cx| {
            let Some((handle, _)) = simulator(cx) else { return };
            handle
                .update(cx, |_, window, cx| {
                    workspace.update(cx, |workspace, cx| workspace.limited_sets_changed(window, cx))
                })
                .ok();
        });
    }

    /// Files of a set changed on the disk while Play Mode watches it: the
    /// old view's set for now. Step 8 watches every added set.
    pub(super) fn limited_set_files(&mut self, root: &Path, paths: &HashSet<PathBuf>, cx: &mut Context<Self>) {
        if let Some(workspace) = &self.limited {
            workspace.update(cx, |workspace, cx| workspace.limited_files_changed(root, paths, cx));
        }
    }
}
