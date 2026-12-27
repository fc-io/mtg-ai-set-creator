//! Syncing a shared set (`sync::engine`) and the status bar's cloud. A
//! shared set syncs when it opens and when it closes (switching sets, on
//! quit for a few seconds), a while after edits stop (the "minutes after
//! the last edit" setting, 2 by default), every five minutes to bring in
//! others' changes, and on Sync Now (the cloud). Syncs run in the
//! background; files they bring in reach the open tabs through the
//! watcher. A merge that needs a person opens the Resolve changes tab.
//! What a sync left out of the app's own `.mtg/` (`sync::app_dir`) is
//! told in the status bar. A window may sync several folders, Constructed's
//! collections ([`super::sync_roots`]): each by itself, as a set's.

use std::path::{Path, PathBuf};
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
    /// The GitHub dialog, while it's open: the window's, whichever folder
    /// it is about (`dialog_root`).
    pub(super) dialog: Option<Entity<GithubDialog>>,
    pub(super) dialog_root: Option<PathBuf>,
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
    /// Force Sync's confirmation, while it's open (`force_sync`): the
    /// window's, as the dialog.
    pub(super) force: Option<super::force_sync::ForceConfirm>,
    /// A GitHub copy not syncing yet: its `owner/name` (`sync_copy`).
    pub(super) copy: Option<(String, String)>,
    /// Its banner, unless Not Now was said (in the set's session).
    pub(super) copy_banner: bool,
}

impl SyncState {
    /// Whether something is wrong that a person has to look at: a conflict,
    /// a merge left half-done, a sign-in or a failure. Not being offline,
    /// which passes, nor read-only.
    pub(super) fn trouble(&self) -> bool {
        self.status.shared
            && (self.status.conflicts > 0
                || self.status.unfinished.is_some()
                || matches!(self.problem, Some(Problem::SignIn(_) | Problem::Failed(_))))
    }
}

/// The token, for a remote on github.com.
fn auth() -> Option<Auth> {
    account::token().map(Auth::new)
}

fn auto_sync() -> bool {
    app_settings::get_bool(Key::AutoSync)
}

impl Workspace {
    /// The window's folders open: where each stands, and a sync soon of the
    /// shared ones.
    pub(super) fn github_project_opened(&mut self, cx: &mut Context<Self>) {
        self.sync = SyncState::default();
        for root in self.sync_roots(cx) {
            self.sync_opened(&root, cx);
        }
    }

    /// The set or collection at `root` opened: its status, and a sync soon if
    /// it's shared.
    pub(super) fn sync_opened(&mut self, root: &Path, cx: &mut Context<Self>) {
        *self.sync_of_mut(root) = SyncState {
            banner: sync::conflict::MergeState::load(root).is_some(),
            copy_banner: !super::session::load_sync_not_now(root),
            ..Default::default()
        };
        self.refresh_sync_status(root, cx);
        if card::history::is_shared(root) {
            self.check_access(root, cx);
            if auto_sync() {
                self.schedule_sync(root, Duration::from_secs(3), cx);
            }
        }
    }

    /// Git can share now, and couldn't: where each shared folder stands,
    /// and a sync of it.
    pub(super) fn sync_again(&mut self, cx: &mut Context<Self>) {
        for root in self.sync_roots(cx) {
            if card::history::is_shared(&root) {
                self.sync_of_mut(&root).problem = None;
                self.check_access(&root, cx);
                if auto_sync() {
                    self.schedule_sync(&root, Duration::from_secs(1), cx);
                }
            }
        }
    }

    /// The shared folders, to sync a last time without the window: each
    /// one's work.
    fn last_syncs(&self, cx: &App) -> Vec<(PathBuf, impl FnOnce() -> Outcome + Send + 'static + use<>)> {
        let shared = self.sync_roots(cx).into_iter().filter(|root| auto_sync() && card::history::is_shared(root));
        shared
            .filter_map(|root| {
                let history = self.history_of(&root)?;
                let push = self.sync_of(&root).read_only.is_none();
                let (at, record) = (root.clone(), self.record_before_sync(&root));
                Some((root, move || {
                    let _busy = card::play::Busy::new(&at);
                    record();
                    engine::sync_with(&Repo::new(&at), &history, auth().as_ref(), push)
                }))
            })
            .collect()
    }

    /// The set is closing (another opens in the window), or the window with
    /// its collections: sync what's shared one last time, in the background.
    pub(super) fn github_project_closing(&mut self, cx: &mut Context<Self>) {
        for (root, sync) in self.last_syncs(cx) {
            cx.background_spawn(async move {
                let outcome = sync();
                if !matches!(outcome, Outcome::Synced { .. }) {
                    eprintln!("mtg-ai-set-creator: sync on closing {}: {outcome:?}", root.display());
                }
            })
            .detach();
        }
    }

    /// On quit: push what's waiting, for a few seconds at most.
    pub(super) fn github_quit(&mut self, cx: &App) {
        let syncs = self.last_syncs(cx);
        let count = syncs.len();
        let (done, wait) = std::sync::mpsc::channel();
        for (_, sync) in syncs {
            let done = done.clone();
            std::thread::spawn(move || {
                sync();
                done.send(()).ok();
            });
        }
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        for _ in 0..count {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            if wait.recv_timeout(left).is_err() {
                break;
            }
        }
    }

    /// Files of the folder at `root` changed: the status again, and a sync
    /// once edits stop.
    pub(super) fn github_edited(&mut self, root: &Path, cx: &mut Context<Self>) {
        if !card::history::is_shared(root) {
            return;
        }
        let at = root.to_path_buf();
        self.sync_of_mut(root).status_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(800)).await;
            this.update(cx, |this, cx| this.refresh_sync_status(&at, cx)).ok();
        }));
        if auto_sync() && !self.sync_of(root).running {
            let minutes = app_settings::get_u32(Key::SyncDelay).max(1);
            self.schedule_sync(root, Duration::from_secs(u64::from(minutes) * 60), cx);
        }
    }

    fn schedule_sync(&mut self, root: &Path, after: Duration, cx: &mut Context<Self>) {
        let at = root.to_path_buf();
        self.sync_of_mut(root).timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(after).await;
            this.update(cx, |this, cx| this.sync_now(&at, cx)).ok();
        }));
    }

    /// Looks at where the folder at `root` stands (no network).
    pub(super) fn refresh_sync_status(&mut self, root: &Path, cx: &mut Context<Self>) {
        let (root, at) = (root.to_path_buf(), root.to_path_buf());
        let task = cx.background_spawn(async move {
            let repo = Repo::new(&root);
            let remote = card::history::is_shared(&root).then(|| repo.config("remote.origin.url")).flatten();
            (engine::status(&repo), remote, sync::setup::github_copy(&root))
        });
        cx.spawn(async move |this, cx| {
            let (status, remote, copy) = task.await;
            this.update(cx, |this, cx| {
                let state = this.sync_of_mut(&at);
                state.status = status;
                state.remote = remote;
                state.copy = copy;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Syncs the folder at `root` now, in the background.
    pub(super) fn sync_now(&mut self, root: &Path, cx: &mut Context<Self>) {
        if self.sync_of(root).running || !card::history::is_shared(root) {
            return;
        }
        let Some(history) = self.history_of(root) else { return };
        self.write_all(cx);
        let (root, at) = (root.to_path_buf(), root.to_path_buf());
        let identity = account::get(cx).identity();
        let record = self.record_before_sync(&root);
        // Read-only: ask GitHub again first, and push only once it may.
        let state = self.sync_of_mut(&root);
        let known_read_only = state.read_only.is_some();
        state.running = true;
        state.timer = None;
        cx.notify();
        let busy = card::play::Busy::new(&root);
        let task = cx.background_spawn(async move {
            let _busy = busy;
            record();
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
                let state = this.sync_of_mut(&at);
                state.running = false;
                if known_read_only {
                    state.read_only = sync_access::after_check(state.read_only.take(), checked);
                }
                this.sync_finished(&at, outcome, cx);
            })
            .ok();
        })
        .detach();
    }

    /// Takes in the outcome of a sync of the folder at `root`: the status, a
    /// notice, the Resolve tab.
    pub(super) fn sync_finished(&mut self, root: &Path, outcome: Outcome, cx: &mut Context<Self>) {
        let root = &self.follow_collection_name(root, cx);
        let named = self.sync_name(root).map(|name| format!("{name}: ")).unwrap_or_default();
        self.sync_of_mut(root).problem = None;
        // A notice what came in can't replace (new conflicts).
        let mut told_conflicts = false;
        match outcome {
            Outcome::Synced { pulled, pushed } => {
                if pushed {
                    self.sync_of_mut(root).read_only = None;
                }
                if !self.took_in(root, &pulled, cx) && pushed {
                    self.notice = Some(match self.sync_name(root) {
                        Some(name) => format!("Synced {name} with GitHub").into(),
                        None => "Synced with GitHub".into(),
                    });
                }
            }
            // Theirs came in, mine stay here: ask GitHub to be sure.
            Outcome::ReadOnly { pulled } => {
                self.took_in(root, &pulled, cx);
                let state = self.sync_of_mut(root);
                if state.read_only.is_none() {
                    state.read_only = Some(ReadOnly::from_remote(state.remote.as_deref()));
                    self.check_access(root, cx);
                }
            }
            // Everything else synced. New conflicts (not only the ones left
            // for later) open the page.
            Outcome::Conflicts { count, pulled, pushed } => {
                if pushed {
                    self.sync_of_mut(root).read_only = None;
                }
                self.took_in(root, &pulled, cx);
                if count > self.sync_of(root).status.conflicts {
                    self.notice = Some(
                        format!(
                            "{named}{count} file{} changed on both sides: kept as yours here until you choose (the ⚠ in \
                             the status bar); everything else synced",
                            if count == 1 { "" } else { "s" }
                        )
                        .into(),
                    );
                    self.sync_of_mut(root).pending_resolve = true;
                    told_conflicts = true;
                }
                self.reload_resolve(cx);
            }
            // The status says so (`sync_notice`); its click explains.
            Outcome::Unfinished(_) => {}
            Outcome::Offline(_) => self.sync_of_mut(root).problem = Some(Problem::Offline),
            Outcome::Refused(err) => self.sync_of_mut(root).problem = Some(Problem::SignIn(err)),
            Outcome::Failed(err) => self.sync_of_mut(root).problem = Some(Problem::Failed(err)),
        }
        // What the clone or a sync left out (of the app's own folder; links
        // it didn't create), unless new conflicts are told: then at the
        // next sync, as it stays noted until taken.
        if !told_conflicts && let Some(text) = sync::app_dir::describe(&sync::app_dir::take_left_out(root)) {
            self.notice = Some(format!("{named}{}", self.sync_kind().say(&text)).into());
        }
        self.refresh_sync_status(root, cx);
        if auto_sync() && card::history::is_shared(root) {
            self.schedule_sync(root, POLL, cx);
        }
        cx.notify();
    }

    /// A sync went through (pushing or not): its time, and a notice of
    /// what came in; whether anything did.
    fn took_in(&mut self, root: &Path, pulled: &[String], cx: &mut Context<Self>) -> bool {
        self.sync_of_mut(root).last_sync = Some(SystemTime::now());
        if let (Some(name), false) = (self.sync_name(root), pulled.is_empty()) {
            self.notice = Some(match pulled {
                [one] => format!("Synced {name}: {one} came in from GitHub").into(),
                more => format!("Synced {name}: {} files came in from GitHub", more.len()).into(),
            });
            self.library_edited(cx);
        } else if !pulled.is_empty() {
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

    /// The cloud's words, color and tooltip: how the set or collection at
    /// `root` stands with GitHub, with the folders kept on this computer
    /// beside them ([`Self::render_sync_status`]).
    pub(super) fn sync_status_words(&self, root: &Path, cx: &App) -> (String, Hsla, String) {
        let colors = theme::colors(cx);
        let state = self.sync_of(root);
        let kind = self.sync_kind();
        let shared = state.status.shared;
        let warn: Hsla = rgb(0xdec184).into();
        let ok: Hsla = rgb(0xa1c181).into();
        let status = &state.status;
        let copy = self.copy_status(root);
        let real = card::magic_set::is_real(root);
        let (label, color, tip): (String, Hsla, String) = if real {
            // Gray: nothing of it is uploaded, whatever the folder is
            // tied to.
            ("☁ Share".into(), colors.text_placeholder.opacity(0.5), card::magic_set::NOT_SHAREABLE.into())
        } else if let Some((label, tip)) = copy.clone() {
            (label, colors.text_muted, tip)
        } else if !shared {
            ("☁ Share".into(), colors.text_placeholder, kind.say("Share this set on GitHub to work on it with others"))
        } else if let Some(git) = crate::git_notice::no_sharing(cx) {
            let label =
                if matches!(git, card::git_check::Git::Old(_)) { "⚠ Git is too old" } else { "⚠ Git needed" };
            (label.into(), warn, format!("{} Click for what to do", git.headline()))
        } else if state.running {
            ("⟳ Syncing…".into(), colors.text_muted, "Syncing with GitHub".into())
        } else if let Some(op) = status.unfinished {
            (
                sync_notice::unfinished_label(op),
                warn,
                kind.say(&format!(
                    "Someone ran git {} in the set's folder and didn't finish it: click for what to do",
                    op.name()
                )),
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
        } else if let Some(problem) = &state.problem {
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
                Problem::Failed(err) => {
                    ("⚠ Sync failed".into(), warn, format!("{} (click to try again)", kind.say(err)))
                }
            }
        } else if let Some(read_only) = &state.read_only {
            let (label, tip) = read_only.label(status.outgoing);
            (label, colors.text_muted, kind.say(&tip))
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
            let ago = state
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

    /// The status bar's cloud: how the set, or the collection of the active
    /// tab, stands with GitHub, and what clicking does; in Constructed also
    /// another collection something is wrong with, by its name.
    pub(super) fn render_sync_status(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let active = self.sync_root(cx);
        let own = active.as_deref().map(|root| {
            let (label, color, tip) = self.sync_status_words(root, cx);
            self.render_sync_item("sync-status", root, label, color, tip, cx)
        });
        let other = self
            .other_trouble(cx)
            .map(|(root, label, color, tip)| self.render_sync_item("sync-status-other", &root, label, color, tip, cx));
        (own.is_some() || other.is_some())
            .then(|| div().flex().flex_row().flex_none().gap_1().children(other).children(own).into_any_element())
    }

    /// The first collection besides the active tab's that a person has to look
    /// at: its words with its name, and in the tooltip which others.
    pub(super) fn other_trouble(&self, cx: &App) -> Option<(PathBuf, String, Hsla, String)> {
        let active = self.sync_root(cx);
        let roots = self.sync_roots(cx).into_iter().filter(|root| Some(root) != active.as_ref());
        let mut troubled = roots.filter(|root| self.is_constructed() && self.sync_of(root).trouble());
        let root = troubled.next()?;
        let (label, color, tip) = self.sync_status_words(&root, cx);
        let name = self.sync_name(&root)?;
        let more: Vec<String> = troubled.filter_map(|root| self.sync_name(&root)).collect();
        let tip = match more.is_empty() {
            true => tip,
            false => format!("{tip}. Also: {}", more.join(", ")),
        };
        Some((root, format!("⚠ {name}: {}", label.trim_start_matches("⚠ ")), color, tip))
    }

    fn render_sync_item(
        &self,
        id: &'static str,
        root: &Path,
        label: String,
        color: Hsla,
        tip: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = theme::colors(cx);
        let root = root.to_path_buf();
        div()
            .id(id)
            .px_1p5()
            .rounded(px(4.))
            .text_color(color)
            .hover(|el| el.bg(colors.ghost_element_hover))
            .cursor_pointer()
            .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(window, cx))
            .on_click(cx.listener(move |this, _, window, cx| this.sync_clicked(&root, window, cx)))
            .child(label)
            .test_support()
            .into_any_element()
    }

    /// A click on the cloud of the folder at `root`: what helps with what
    /// it says.
    pub(super) fn sync_clicked(&mut self, root: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.sync_of(root);
        let status = &state.status;
        if crate::git_notice::no_sharing(cx).is_some() {
            // It says what is missing, and how to get it.
            self.github_dialog_on(Mode::Share, Some(root), window, cx);
        } else if self.copy_status(root).is_some() {
            self.turn_on_syncing(root, window, cx);
        } else if let Some(op) = status.unfinished {
            self.github_dialog_on(Mode::Unfinished(op), Some(root), window, cx);
        } else if status.conflicts > 0 {
            self.sync_of_mut(root).banner = false;
            self.open_resolve(root, window, cx);
        } else if matches!(state.problem, Some(Problem::SignIn(_))) {
            self.github_dialog_on(Mode::SignIn, Some(root), window, cx);
        } else if state.problem.is_none() && state.read_only.is_some() {
            self.github_dialog_on(Mode::ReadOnly, Some(root), window, cx);
            self.check_access(root, cx);
        } else {
            self.sync_now_or_share(root, window, cx);
        }
    }

    /// Opens the Resolve tab a sync asked for, once a window is at hand
    /// (called while drawing; the tab opens after the frame).
    pub(super) fn take_pending_resolve(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for root in self.sync_roots(cx) {
            if self.sync_of(&root).pending_resolve {
                self.sync_of_mut(&root).pending_resolve = false;
                cx.defer_in(window, move |this, window, cx| this.open_resolve(&root, window, cx));
            }
        }
    }
}

#[cfg(test)]
#[path = "sync_run_tests.rs"]
pub(super) mod tests;
