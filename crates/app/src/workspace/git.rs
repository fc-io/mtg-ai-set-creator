//! What a workspace does as the computer's git comes and goes
//! ([`crate::git_notice`]). Without one it opens and saves as ever, with no
//! history: its pages say why instead of loading for good
//! ([`Workspace::history_failed`]). Once git is there the history starts by
//! itself: what was edited meanwhile is the person's next version, a move
//! of the Play library that waited for git is made (`card::play::carry`),
//! and shared folders sync again.

use std::sync::{Arc, Mutex};

use card::git_check::Git;
use card::history::{self, History};
use card::play::Library;
use gpui_kit::*;

use super::*;

impl Workspace {
    /// Follows the computer's git from here on, looking for it now if this
    /// is the app's first window.
    pub(super) fn follow_git(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let subscriptions = [
            cx.observe_global::<crate::git_notice::GitWatch>(Self::git_changed),
            cx.observe_window_activation(window, |_, window, cx| {
                if window.is_window_active() {
                    // Perhaps back from installing it.
                    cx.defer(crate::git_notice::look_if_wrong);
                }
            }),
        ];
        self._subscriptions.extend(subscriptions);
        cx.defer(crate::git_notice::start);
    }

    /// Why there is no history, for its pages: [`crate::git_notice`]'s help
    /// where git is the reason.
    pub(super) fn why_no_history(&self) -> String {
        match &self.history_error {
            Some(err) => format!("This history can't be opened: {err}"),
            None => "There is no history here.".into(),
        }
    }

    /// The pages that wait for the history say why it doesn't come.
    pub(super) fn history_failed(&mut self, why: String, cx: &mut Context<Self>) {
        for item in self.all_items().cloned().collect::<Vec<_>>() {
            match item {
                TabItem::Timeline(view) => view.update(cx, |view, cx| view.set_failed(why.clone(), cx)),
                TabItem::News(view) => view.update(cx, |view, cx| view.set_failed(why.clone(), cx)),
                _ => {}
            }
        }
    }

    fn git_changed(&mut self, cx: &mut Context<Self>) {
        let Some(git) = crate::git_notice::known(cx).cloned() else { return };
        let before = self.git.replace(git.clone());
        if before.as_ref() == Some(&git) || self.is_set_editor() && !self.has_set_open() {
            return;
        }
        let lacked = |able: fn(&Git) -> bool| before.as_ref().is_some_and(|before| !able(before));
        if git.has_history() && (self.history.is_none() || lacked(Git::has_history)) {
            self.start_history_late(cx);
        }
        if git.can_share() && lacked(Git::can_share) {
            self.sync_again(cx);
        }
    }

    /// Git is here now, in a window opened without: its history starts,
    /// with what was edited meanwhile as the person's change.
    fn start_history_late(&mut self, cx: &mut Context<Self>) {
        self.write_all(cx);
        let root = self.root(cx);
        if self.kind() == WorkspaceKind::Limited {
            return;
        }
        if self.is_constructed() {
            // As opening it does: what the library puts off without git
            // is made now, then what waits is recorded.
            let task = cx.background_spawn(async move {
                let library = Library::open(&root)?;
                library.commit(None)?;
                History::open(&root)
            });
            cx.spawn(async move |this, cx| {
                let opened = task.await;
                this.update(cx, |this, cx| this.library_history_started(opened, cx)).ok();
            })
            .detach();
            return;
        }
        if self.history.is_none() {
            match History::open(&root) {
                Ok(history) => {
                    let history = Arc::new(Mutex::new(history));
                    history::share(&history);
                    self.history = Some(history);
                    self.history_error = None;
                }
                Err(err) => {
                    self.history_error = Some(format!("{err:#}"));
                    return self.history_failed(self.why_no_history(), cx);
                }
            }
        }
        // A set's first version, or the edits by their files' names.
        let first = self.history.as_ref().and_then(|history| history.lock().ok()?.head().ok()).flatten().is_none();
        self.commit_history(first.then(|| "Snapshot on opening".to_owned()), cx);
        self.migrate_flag_notes(cx);
        let root = self.root(cx);
        self.refresh_sync_status(&root, cx);
        cx.notify();
    }

    fn library_history_started(&mut self, opened: anyhow::Result<History>, cx: &mut Context<Self>) {
        match opened {
            Ok(history) => {
                self.history = Some(Arc::new(Mutex::new(history)));
                self.history_error = None;
                self.library_edited(cx);
                for root in self.sync_roots(cx) {
                    self.refresh_sync_status(&root, cx);
                }
                self.sync_history(cx);
                self.load_timeline(cx);
            }
            Err(err) => {
                eprintln!("mtg-ai-set-creator: the Play library's history: {err:#}");
                self.history_error = Some(format!("{err:#}"));
                self.history_failed(self.why_no_history(), cx);
            }
        }
        cx.notify();
    }
}

#[cfg(all(test, unix))]
#[path = "git_tests.rs"]
mod tests;
