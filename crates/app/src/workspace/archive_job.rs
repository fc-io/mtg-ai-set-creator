//! Archiving, restoring and deleting from the archive off the UI thread
//! ([`Workspace::run_archive_job`]): the window writes the tabs, takes
//! their texts and closes what goes, then one background task commits
//! what changed, works out the fix-ups ([`card::archive_fixups`]), moves
//! the files, writes the fix-ups and commits that, the history's steps in
//! the order they always had. One job runs at a time; another waits for
//! it ([`Workspace::when_archive_free`]).

use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::{Arc, Mutex};

use card::archive::Fixup;
use card::archive_fixups::Texts;
use gpui_kit::*;

use super::history::commit;
use super::{TabItem, Workspace, WorkspaceKind};

type ArchiveOp = Box<dyn FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>)>;

/// The archive job running, the ones waiting, and the archive being read
/// for the tree's count and the Archive tab.
#[derive(Default)]
pub(super) struct ArchiveJobs {
    busy: bool,
    queue: VecDeque<ArchiveOp>,
    load: Option<Task<()>>,
    /// Held by the job's background task while it runs.
    running: Arc<Mutex<()>>,
}

impl ArchiveJobs {
    /// Waits for the job's background work to end, so quitting or opening
    /// another set doesn't stop it halfway through moving files.
    pub(super) fn wait_for_running(&self) {
        drop(self.running.lock());
    }

    /// Another set opened: what waits was for the last one.
    pub(super) fn clear_queue(&mut self) {
        self.queue.clear();
    }
}

/// Whether a job commits to the history: the snapshot before and its own
/// message after.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Commits {
    Yes,
    No,
}

impl Workspace {
    /// Runs `op` now, or once the archive job running and those waiting
    /// before it are done.
    pub(super) fn when_archive_free(
        &mut self,
        op: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.archive_jobs.busy {
            self.archive_jobs.queue.push_back(Box::new(op));
        } else {
            op(self, window, cx);
        }
    }

    /// Whether an archive job is running (tests wait on it).
    #[cfg(test)]
    pub(super) fn archive_busy(&self) -> bool {
        self.archive_jobs.busy
    }

    /// The open text tabs' texts, by path, for a job's fix-ups: none of a
    /// tab that couldn't read its file ([`CardTab::file_text`]), whose
    /// file is then read as it is (and a file that can't be read gets no
    /// fix-up).
    pub(super) fn open_texts(&self, cx: &App) -> Texts {
        let open: HashMap<_, _> = self
            .all_items()
            .filter_map(|tab| match tab {
                TabItem::Card(tab) => {
                    let tab = tab.read(cx);
                    Some((tab.path().to_path_buf(), tab.file_text(cx)?))
                }
                _ => None,
            })
            .collect();
        Texts::new(open)
    }

    /// Says `notice`, then runs `work` in the background, after a snapshot
    /// commit of what changed (with [`Commits::Yes`]); `work` returns its
    /// result and the message of the commit that follows it. `done` takes
    /// the result back in the window; then the tabs' versions, the tree,
    /// the art versions and the archive are read again, and the next job
    /// waiting starts. The caller has written the tabs.
    pub(super) fn run_archive_job<T: Send + 'static>(
        &mut self,
        notice: String,
        commits: Commits,
        work: impl FnOnce() -> anyhow::Result<(T, String)> + Send + 'static,
        done: impl FnOnce(&mut Self, anyhow::Result<T>, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.archive_jobs.busy = true;
        self.notice = Some(notice.into());
        cx.notify();
        let history = self.history.clone().filter(|_| commits == Commits::Yes);
        if history.is_some() {
            // The snapshot takes what the idle commit would have.
            self.history_idle = None;
            self.history_first_change = None;
        }
        let running = self.archive_jobs.running.clone();
        let task = cx.background_spawn(async move {
            let _running = running.lock();
            let commit = |message: Option<&str>| {
                if let Some(history) = &history
                    && let Err(err) = commit(history, message, None)
                {
                    eprintln!("mtg-ai-set-creator: history: {err:#}");
                }
            };
            commit(None);
            let (value, message) = work()?;
            commit(Some(&message));
            Ok(value)
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |this, window, cx| {
                this.archive_jobs.busy = false;
                done(this, result, window, cx);
                if commits == Commits::Yes {
                    this.sync_history(cx);
                    this.load_timeline(cx);
                    for tab in this.all_items() {
                        if let TabItem::Card(tab) = tab {
                            tab.update(cx, |tab, cx| tab.refresh_art_versions(cx));
                        }
                    }
                    this.refresh_entries_soon(cx);
                }
                this.reload_archive_view(cx);
                cx.notify();
                this.next_archive_op(window, cx);
            })
            .ok();
        })
        .detach();
    }

    /// Starts what waits, until one of them starts a job.
    fn next_archive_op(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        while !self.archive_jobs.busy {
            let Some(op) = self.archive_jobs.queue.pop_front() else { break };
            op(self, window, cx);
        }
    }

    /// After a job wrote `fixups`: an open tab on one of the files takes
    /// its new text. A tab edited while the job ran keeps the edit, with
    /// `redo` applied to it (`None`: nothing to change), written at once.
    pub(super) fn sync_fixed_tabs(
        &mut self,
        root: &Path,
        fixups: &[Fixup],
        redo: impl Fn(&Fixup, &str) -> Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for fixup in fixups {
            let Some(tab) = self.card_tab_for(&root.join(&fixup.file), cx) else { continue };
            // A tab that couldn't read its file takes the file as written.
            let Some(now) = tab.read(cx).file_text(cx) else {
                tab.update(cx, |tab, cx| tab.reload_from_disk(window, cx));
                continue;
            };
            let text = if now == fixup.before {
                Some(fixup.after.clone())
            } else if now == fixup.after {
                None
            } else {
                redo(fixup, &now)
            };
            tab.update(cx, |tab, cx| match text {
                Some(text) if text != now => {
                    tab.set_text(&text, window, cx);
                    tab.write_now(cx);
                }
                // The file has the new text: the tab takes it as written.
                _ => tab.reload_from_disk(window, cx),
            });
        }
    }

    /// Counts the archive and reloads the Archive tab, reading it in the
    /// background.
    pub(super) fn reload_archive_view(&mut self, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let kind = self.kind();
        let listing = cx.background_spawn(async move {
            match kind {
                WorkspaceKind::Set => crate::archive_view::Listing::read(&root),
                WorkspaceKind::Constructed => crate::archive_view::Listing::read_decks(&root),
                WorkspaceKind::Limited => Default::default(),
            }
        });
        self.archive_jobs.load = Some(cx.spawn(async move |this, cx| {
            let listing = listing.await;
            this.update(cx, |this, cx| {
                this.archive_count = listing.entries.len();
                for tab in this.all_items() {
                    if let TabItem::Archive(view) = tab {
                        view.update(cx, |view, cx| view.set_listing(listing.clone(), cx));
                    }
                }
                cx.notify();
            })
            .ok();
        }));
    }
}
