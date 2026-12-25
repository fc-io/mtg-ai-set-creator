//! Syncing a shared set (`sync::engine`) and the status bar's cloud. A
//! shared set syncs when it opens and when it closes (switching sets, on
//! quit for a few seconds), a while after edits stop (the "minutes after
//! the last edit" setting, 2 by default), every five minutes to bring in
//! others' changes, and on Sync Now (the cloud). Syncs run in the
//! background; files they bring in reach the open tabs through the
//! watcher. A merge that needs a person opens the Resolve changes tab.
//! What a sync left out of the app's own `.mtg/` (`sync::app_dir`) is
//! told in the status bar.

use std::time::{Duration, SystemTime};

use sync::engine::{self, Outcome, Status};
use sync::git::{Auth, Repo};

use super::sync_access::{self, ReadOnly};
use super::sync_notice;
use super::*;
use crate::github::dialog::{GithubDialog, Mode};
use crate::github::{POLL, account};
use crate::settings::{self as app_settings, Key};
use crate::theme;

/// What went wrong with the last sync.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Problem {
    Offline,
    SignIn(String),
    Failed(String),
}

/// The workspace's sync state.
#[derive(Default)]
pub(super) struct SyncState {
    pub(super) status: Status,
    pub(super) running: bool,
    pub(super) last_sync: Option<SystemTime>,
    pub(super) problem: Option<Problem>,
    /// The next automatic sync.
    timer: Option<Task<()>>,
    /// A status refresh waiting for edits to settle.
    status_task: Option<Task<()>>,
    /// The GitHub dialog, while it's open.
    pub(super) dialog: Option<Entity<GithubDialog>>,
    /// A sync found conflicts: open the Resolve tab on the next frame.
    pending_resolve: bool,
    /// The repository the set syncs with, when shared (for the menus).
    pub(super) remote: Option<String>,
    /// Known this session: the account may only read the repository
    /// (`sync_access`), so syncs don't push.
    pub(super) read_only: Option<ReadOnly>,
    /// The set opened with a conflict waiting: the banner offering
    /// Resolve Now (`sync_notice`), until it's opened or dismissed.
    pub(super) banner: bool,
    /// Force Sync's confirmation, while it's open (`force_sync`).
    pub(super) force: Option<super::force_sync::ForceConfirm>,
    /// A GitHub copy not syncing yet: its `owner/name` (`sync_copy`).
    pub(super) copy: Option<(String, String)>,
    /// Its banner, unless Not Now was said (in the set's session).
    pub(super) copy_banner: bool,
}

/// The token, for a remote on github.com.
fn auth() -> Option<Auth> {
    account::token().map(Auth::new)
}

fn auto_sync() -> bool {
    app_settings::get_bool(Key::AutoSync)
}

impl Workspace {
    fn is_shared(&self, cx: &App) -> bool {
        card::history::is_shared(&self.root(cx))
    }

    /// A set opened: its status, and a sync soon if it's shared.
    pub(super) fn github_project_opened(&mut self, cx: &mut Context<Self>) {
        self.sync = SyncState::default();
        self.sync.banner = sync::conflict::MergeState::load(&self.root(cx)).is_some();
        self.sync.copy_banner = !super::session::load_sync_not_now(&self.root(cx));
        self.refresh_sync_status(cx);
        if self.is_shared(cx) {
            self.check_access(cx);
            if auto_sync() {
                self.schedule_sync(Duration::from_secs(3), cx);
            }
        }
    }

    /// The set is closing (another opens in the window): sync it one last
    /// time, in the background.
    pub(super) fn github_project_closing(&mut self, cx: &mut Context<Self>) {
        let (Some(history), true) = (self.history.clone(), self.is_shared(cx) && auto_sync()) else { return };
        let root = self.root(cx);
        let push = self.sync.read_only.is_none();
        cx.background_spawn(async move {
            let outcome = engine::sync_with(&Repo::new(&root), &history, auth().as_ref(), push);
            if !matches!(outcome, Outcome::Synced { .. }) {
                eprintln!("mtg-ai-set-creator: sync on closing {}: {outcome:?}", root.display());
            }
        })
        .detach();
    }

    /// On quit: push what's waiting, for a few seconds at most.
    pub(super) fn github_quit(&mut self, cx: &App) {
        let (Some(history), true) = (self.history.clone(), self.is_shared(cx) && auto_sync()) else { return };
        let root = self.root(cx);
        let push = self.sync.read_only.is_none();
        let (done, wait) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            engine::sync_with(&Repo::new(&root), &history, auth().as_ref(), push);
            done.send(()).ok();
        });
        wait.recv_timeout(Duration::from_secs(5)).ok();
    }

    /// Files changed: the status again, and a sync once edits stop.
    pub(super) fn github_edited(&mut self, cx: &mut Context<Self>) {
        if !self.is_shared(cx) {
            return;
        }
        self.sync.status_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(800)).await;
            this.update(cx, |this, cx| this.refresh_sync_status(cx)).ok();
        }));
        if auto_sync() && !self.sync.running {
            let minutes = app_settings::get_u32(Key::SyncDelay).max(1);
            self.schedule_sync(Duration::from_secs(u64::from(minutes) * 60), cx);
        }
    }

    fn schedule_sync(&mut self, after: Duration, cx: &mut Context<Self>) {
        self.sync.timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(after).await;
            this.update(cx, |this, cx| this.sync_now(cx)).ok();
        }));
    }

    /// Looks at where the set stands (no network).
    pub(super) fn refresh_sync_status(&mut self, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let task = cx.background_spawn(async move {
            let repo = Repo::new(&root);
            let remote = card::history::is_shared(&root).then(|| repo.config("remote.origin.url")).flatten();
            (engine::status(&repo), remote, sync::setup::github_copy(&root))
        });
        cx.spawn(async move |this, cx| {
            let (status, remote, copy) = task.await;
            this.update(cx, |this, cx| {
                this.sync.status = status;
                this.sync.remote = remote;
                this.sync.copy = copy;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Syncs now, in the background.
    pub(super) fn sync_now(&mut self, cx: &mut Context<Self>) {
        let Some(history) = self.history.clone() else { return };
        if self.sync.running || !self.is_shared(cx) {
            return;
        }
        self.write_all(cx);
        let root = self.root(cx);
        let identity = account::get(cx).identity();
        // Read-only: ask GitHub again first, and push only once it may.
        let known_read_only = self.sync.read_only.is_some();
        self.sync.running = true;
        self.sync.timer = None;
        cx.notify();
        let task = cx.background_spawn(async move {
            let repo = Repo::new(&root);
            if let Some(identity) = identity {
                sync::setup::set_identity(&repo, &identity).ok();
            }
            let checked = known_read_only.then(|| sync_access::check(&root)).flatten();
            let push = sync_access::may_push(known_read_only, checked.as_ref());
            (engine::sync_with(&repo, &history, auth().as_ref(), push), checked)
        });
        cx.spawn(async move |this, cx| {
            let (outcome, checked) = task.await;
            this.update(cx, |this, cx| {
                this.sync.running = false;
                if known_read_only {
                    this.sync.read_only = sync_access::after_check(this.sync.read_only.take(), checked);
                }
                this.sync_finished(outcome, cx);
            })
            .ok();
        })
        .detach();
    }

    /// Takes in a sync's outcome: the status, a notice, the Resolve tab.
    pub(super) fn sync_finished(&mut self, outcome: Outcome, cx: &mut Context<Self>) {
        self.sync.problem = None;
        // A notice what came in can't replace (new conflicts).
        let mut told_conflicts = false;
        match outcome {
            Outcome::Synced { pulled, pushed } => {
                if pushed {
                    self.sync.read_only = None;
                }
                if !self.took_in(&pulled, cx) && pushed {
                    self.notice = Some("Synced with GitHub".into());
                }
            }
            // Theirs came in, mine stay here: ask GitHub to be sure.
            Outcome::ReadOnly { pulled } => {
                self.took_in(&pulled, cx);
                if self.sync.read_only.is_none() {
                    self.sync.read_only = Some(ReadOnly::from_remote(self.sync.remote.as_deref()));
                    self.check_access(cx);
                }
            }
            // Everything else synced. New conflicts (not only the ones left
            // for later) open the page.
            Outcome::Conflicts { count, pulled, pushed } => {
                if pushed {
                    self.sync.read_only = None;
                }
                self.took_in(&pulled, cx);
                if count > self.sync.status.conflicts {
                    self.notice = Some(
                        format!(
                            "{count} file{} changed on both sides: kept as yours here until you choose (the ⚠ in \
                             the status bar); everything else synced",
                            if count == 1 { "" } else { "s" }
                        )
                        .into(),
                    );
                    self.sync.pending_resolve = true;
                    told_conflicts = true;
                }
                self.reload_resolve(cx);
            }
            // The status says so (`sync_notice`); its click explains.
            Outcome::Unfinished(_) => {}
            Outcome::Offline(_) => self.sync.problem = Some(Problem::Offline),
            Outcome::Refused(err) => self.sync.problem = Some(Problem::SignIn(err)),
            Outcome::Failed(err) => self.sync.problem = Some(Problem::Failed(err)),
        }
        // What the clone or a sync left out (of the app's own folder; links
        // it didn't create), unless new conflicts are told: then at the
        // next sync, as it stays noted until taken.
        if !told_conflicts && let Some(text) = sync::app_dir::describe(&sync::app_dir::take_left_out(&self.root(cx))) {
            self.notice = Some(text.into());
        }
        self.refresh_sync_status(cx);
        if auto_sync() && self.is_shared(cx) {
            self.schedule_sync(POLL, cx);
        }
        cx.notify();
    }

    /// A sync went through (pushing or not): its time, and a notice of
    /// what came in; whether anything did.
    fn took_in(&mut self, pulled: &[String], cx: &mut Context<Self>) -> bool {
        self.sync.last_sync = Some(SystemTime::now());
        if !pulled.is_empty() {
            let cards = pulled.iter().filter(|file| file.ends_with(".toml")).count();
            self.notice = Some(
                match (pulled.len(), cards) {
                    (1, _) => format!("Synced: {} came in from GitHub", pulled[0]),
                    (n, 0) => format!("Synced: {n} files came in from GitHub"),
                    (n, c) => format!("Synced: {n} files came in from GitHub ({c} cards or settings)"),
                }
                .into(),
            );
            self.refresh_entries_from(cx);
            // An older app's flag notes, into the threads.
            if pulled.iter().any(|file| file.ends_with(".toml")) {
                self.migrate_flag_notes(cx);
            }
        }
        self.sync_history(cx);
        self.load_timeline(cx);
        !pulled.is_empty()
    }

    /// The cloud's words, color and tooltip: how the set stands with GitHub,
    /// with the folders kept on this computer beside them
    /// ([`Self::render_sync_status`]).
    pub(super) fn sync_status_words(&self, cx: &App) -> (String, Hsla, String) {
        let colors = theme::colors(cx);
        let shared = self.sync.status.shared;
        let warn: Hsla = rgb(0xdec184).into();
        let ok: Hsla = rgb(0xa1c181).into();
        let status = &self.sync.status;
        let copy = self.copy_status();
        let (label, color, tip): (String, Hsla, String) = if let Some((label, tip)) = copy.clone() {
            (label, colors.text_muted, tip)
        } else if !shared {
            ("☁ Share".into(), colors.text_placeholder, "Share this set on GitHub to work on it with others".into())
        } else if self.sync.running {
            ("⟳ Syncing…".into(), colors.text_muted, "Syncing with GitHub".into())
        } else if let Some(op) = status.unfinished {
            (
                sync_notice::unfinished_label(op),
                warn,
                format!("Someone ran git {} in the set's folder and didn't finish it: click for what to do", op.name()),
            )
        } else if status.conflicts > 0 {
            (
                sync_notice::conflict_label(status.conflicts, status.conflicts_since, sync_notice::now()),
                warn,
                format!(
                    "{} file(s) changed on both sides: yours stay here, theirs on GitHub, and everything else keeps \
                     syncing. Click to choose what to keep",
                    status.conflicts
                ),
            )
        } else if let Some(problem) = &self.sync.problem {
            match problem {
                Problem::Offline => (
                    format!(
                        "☁ Offline{}",
                        if status.outgoing > 0 { format!(" · ↑ {}", status.outgoing) } else { String::new() }
                    ),
                    colors.text_muted,
                    "Can't reach GitHub; edits are kept and sync when it's back. Click to try now".into(),
                ),
                Problem::SignIn(err) => ("⚠ Sign in to sync".into(), warn, format!("GitHub refused: {err}")),
                Problem::Failed(err) => ("⚠ Sync failed".into(), warn, format!("{err} (click to try again)")),
            }
        } else if let Some(read_only) = &self.sync.read_only {
            let (label, tip) = read_only.label(status.outgoing);
            (label, colors.text_muted, tip)
        } else if status.outgoing > 0 || status.incoming > 0 {
            let mut parts = Vec::new();
            if status.outgoing > 0 {
                parts.push(format!("↑ {} change{}", status.outgoing, if status.outgoing == 1 { "" } else { "s" }));
            }
            if status.incoming > 0 {
                parts.push(format!("↓ {} incoming", status.incoming));
            }
            (parts.join(" "), colors.text_muted, "Not yet synced: click to sync now".into())
        } else {
            let ago = self
                .sync
                .last_sync
                .map(|at| crate::recent::ago(at.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs())))
                .map(|ago| format!(" {ago}"))
                .unwrap_or_default();
            (format!("✓ Synced{ago}"), ok, "Up to date with GitHub: click to sync now".into())
        };
        // A folder kept in a link's place, said all along
        // (`sync::link_folders`).
        let tip = match sync::link_folders::kept_tip(&status.kept_folders) {
            Some(kept) if shared && copy.is_none() => format!("{tip}. {kept}"),
            _ => tip,
        };
        // And in the bar itself, not only on hover.
        let label = match sync_notice::kept_label(&status.kept_folders) {
            Some(kept) if shared && copy.is_none() => format!("{label} · {kept}"),
            _ => label,
        };
        (label, color, tip)
    }

    /// The cloud: how the set stands with GitHub, and what clicking does.
    pub(super) fn render_sync_status(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let colors = theme::colors(cx);
        let status = &self.sync.status;
        let copy = self.copy_status();
        let (label, color, tip) = self.sync_status_words(cx);
        let copy = copy.is_some();
        let unfinished = status.unfinished;
        let conflicts = status.conflicts > 0;
        let sign_in = matches!(self.sync.problem, Some(Problem::SignIn(_)));
        let read_only = self.sync.problem.is_none() && self.sync.read_only.is_some();
        Some(
            div()
                .id("sync-status")
                .px_1p5()
                .rounded(px(4.))
                .text_color(color)
                .hover(|el| el.bg(colors.ghost_element_hover))
                .cursor_pointer()
                .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(window, cx))
                .on_click(cx.listener(move |this, _, window, cx| {
                    if copy {
                        this.turn_on_syncing(window, cx);
                    } else if let Some(op) = unfinished {
                        this.open_github_dialog(Mode::Unfinished(op), window, cx);
                    } else if conflicts {
                        this.sync.banner = false;
                        this.open_resolve(window, cx);
                    } else if sign_in {
                        this.open_github_dialog(Mode::SignIn, window, cx);
                    } else if read_only {
                        this.open_github_dialog(Mode::ReadOnly, window, cx);
                        this.check_access(cx);
                    } else {
                        this.sync_now_or_share(window, cx);
                    }
                }))
                .child(label)
                .into_any_element(),
        )
    }

    /// Opens the Resolve tab a sync asked for, once a window is at hand
    /// (called while drawing; the tab opens after the frame).
    pub(super) fn take_pending_resolve(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.sync.pending_resolve) {
            cx.defer_in(window, |this, window, cx| this.open_resolve(window, cx));
        }
    }
}
