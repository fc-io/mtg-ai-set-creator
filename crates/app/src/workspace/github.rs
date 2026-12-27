//! Sharing the set on GitHub (`docs/github.md`): the commands (Share on
//! GitHub…, Open from GitHub…, Invite People…, Sync Now, Force Sync…
//! (Turn On Syncing… for a GitHub copy, in [`super::sync_copy`])
//! (its confirmation in [`super::force_sync`]), Update README,
//! Resolve Changes…), the GitHub dialog over the window ([`crate::github::dialog`])
//! and the Resolve changes tab ([`crate::github::resolve`]). Syncing
//! itself, the status bar's cloud and when a set syncs by itself are in
//! [`super::sync_run`]. In Constructed the same commands act on the collection
//! of the active tab ([`super::sync_roots`]).

use std::path::{Path, PathBuf};

use sync::conflict::MergeState;
use sync::git::Repo;

use super::*;
use crate::github::dialog::{DialogEvent, GithubDialog, Mode, SetInfo};
use crate::github::resolve::{ResolveEvent, ResolveView};

actions!(
    workspace,
    [
        ShareOnGitHub,
        OpenOnGitHub,
        OpenFromGitHub,
        InvitePeople,
        SyncNow,
        ForceSync,
        UpdateReadme,
        StopSharing,
        ResolveChanges,
        SignInToGitHub,
        RevealSetFolder,
        CopySetFolderPath,
        TurnOnSyncing
    ]
);

/// The menu's name for showing a folder in the system's file manager.
pub const REVEAL_LABEL: &str = if cfg!(target_os = "macos") {
    "Show Set Folder in Finder"
} else if cfg!(target_os = "windows") {
    "Show Set Folder in Explorer"
} else {
    "Show Set Folder"
};

impl Workspace {
    /// What the dialog needs to know of the set or collection at `root`.
    fn set_info(&self, root: Option<&Path>, cx: &App) -> SetInfo {
        let kind = self.sync_kind();
        let library = self.library().map(|library| library.root().to_path_buf()).or_else(super::drafts::library_dir);
        let Some(root) = root else { return SetInfo { kind, library, ..Default::default() } };
        let repo = Repo::new(root);
        let remote = (card::history::is_shared(root)).then(|| repo.config("remote.origin.url")).flatten();
        let name = self.sync_name(root).unwrap_or_else(|| self.project.read(cx).display_name());
        let magic_sets = self.magic_sets_of(root);
        SetInfo { name, enclosing: sync::setup::enclosing_repo(root), remote, kind, magic_sets, library }
    }

    /// The folder the dialog is about; none left once a collection is deleted.
    fn dialog_root(&self) -> Option<PathBuf> {
        self.sync.dialog_root.clone()
    }

    /// A command on the set, or on the collection of the active tab, saying so
    /// when no collection is.
    fn on_sync_root(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        act: impl FnOnce(&mut Self, &Path, &mut Window, &mut Context<Self>),
    ) {
        match self.sync_root(cx) {
            Some(root) => act(self, &root, window, cx),
            None => {
                self.notice = Some("Open a collection's cards or one of its decks first".into());
                cx.notify();
            }
        }
    }

    /// The GitHub dialog in `mode`, about the set, or the active tab's
    /// collection if there is one: to sign in or open another.
    pub(super) fn open_github_dialog(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.sync_root(cx);
        self.github_dialog_on(mode, root.as_deref(), window, cx);
    }

    /// Opens the GitHub dialog in `mode`, about the set or collection at `root`.
    pub(super) fn github_dialog_on(
        &mut self,
        mode: Mode,
        root: Option<&Path>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.switcher = None;
        self.palette = None;
        if mode == Mode::Share && root.is_some_and(card::magic_set::is_real) {
            return self.say_not_shareable(window, cx);
        }
        let info = self.set_info(root, cx);
        self.sync.dialog_root = root.map(Path::to_path_buf);
        let dialog = cx.new(|cx| GithubDialog::new(mode, info, window, cx));
        self._subscriptions.push(cx.subscribe_in(&dialog, window, |this, dialog, event: &DialogEvent, window, cx| {
            match event {
                DialogEvent::Dismiss => {
                    this.sync.dialog = None;
                    this.focus_handle.focus(window, cx);
                }
                DialogEvent::ShareTo { url } => match dialog.read(cx).copy_target() {
                    Some(to) => this.share_copy_to(url.clone(), to, dialog.clone(), window, cx),
                    None => this.share_to(url.clone(), dialog.clone(), cx),
                },
                DialogEvent::ShareCopy => this.pick_copy_folder(dialog.clone(), window, cx),
                DialogEvent::Open(path) => {
                    this.sync.dialog = None;
                    match this.is_constructed() {
                        true => this.open_in_new_window(path.clone(), cx),
                        false => this.switch_to(path.clone(), window, cx),
                    }
                }
                DialogEvent::OpenCollection(folder) => {
                    this.sync.dialog = None;
                    this.focus_handle.focus(window, cx);
                    match this.is_constructed() {
                        true => this.collection_arrived(folder, window, cx),
                        false => super::drafts::show_collection(folder.clone(), cx),
                    }
                }
                DialogEvent::StopSharing => {
                    if let Some(root) = this.dialog_root() {
                        this.stop_sharing(&root, dialog.clone(), cx);
                    }
                }
                DialogEvent::AbortUnfinished => {
                    if let Some(root) = this.dialog_root() {
                        this.abort_unfinished(&root, dialog.clone(), cx);
                    }
                }
                DialogEvent::RecheckUnfinished => {
                    if let Some(root) = this.dialog_root() {
                        this.recheck_unfinished(&root, dialog.clone(), cx);
                    }
                }
                DialogEvent::CheckAccess => {
                    this.sync.dialog = None;
                    this.focus_handle.focus(window, cx);
                    if let Some(root) = this.dialog_root() {
                        this.sync_now(&root, cx);
                    }
                }
            }
            cx.notify();
        }));
        dialog.update(cx, |dialog, cx| dialog.focus_handle(cx).focus(window, cx));
        self.sync.dialog = Some(dialog);
        cx.notify();
    }

    /// A collection from GitHub is in the library: shows it, and syncs it from
    /// here on.
    pub(crate) fn collection_arrived(&mut self, folder: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.library_edited(cx);
        self.expanded.extend(self.collection_folders(folder));
        self.open_format_cards(folder, window, cx);
        if let Some(root) = self.library().map(|library| library.collection_dir(folder)) {
            self.sync_opened(&root, cx);
        }
        let name = self.collection(folder).map_or_else(|| folder.to_owned(), |collection| collection.name.clone());
        self.notice = Some(format!("{name} is in Constructed, and syncs with GitHub from here on").into());
        cx.notify();
    }

    /// Stops sharing the collection at `root` (confirmed in the dialog).
    fn stop_sharing(&mut self, root: &Path, dialog: Entity<GithubDialog>, cx: &mut Context<Self>) {
        let Some(history) = self.history_of(root) else { return };
        if self.sync_of(root).running {
            dialog.update(cx, |dialog, cx| dialog.failed("It is syncing: try again once it's done.".into(), cx));
            return;
        }
        self.write_all(cx);
        let (root, at) = (root.to_path_buf(), root.to_path_buf());
        let record = self.record_before_sync(&root);
        let busy = card::play::Busy::new(&root);
        self.sync_of_mut(&at).running = true;
        let task = cx.background_spawn(async move {
            let _busy = busy;
            record();
            sync::setup::stop_sharing(&root, &history)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(()) => {
                        this.sync.dialog = None;
                        this.notice =
                            Some(format!("{} is no longer shared from this computer", this.sync_called(&at)).into());
                        this.sync_opened(&at, cx);
                        this.sync_history(cx);
                    }
                    Err(err) => {
                        this.sync_of_mut(&at).running = false;
                        let why = this.sync_kind().say(&format!("{err:#}"));
                        dialog.update(cx, |dialog, cx| dialog.failed(why, cx));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Shares the set or collection the dialog is about with the repository at
    /// `url`: its history into `.git`, then a first sync.
    pub(super) fn share_to(&mut self, url: String, dialog: Entity<GithubDialog>, cx: &mut Context<Self>) {
        let root = self.dialog_root().unwrap_or_else(|| self.root(cx));
        let Some(history) = self.history_of(&root) else {
            // No history without git: what is missing and how to get it.
            let why = match crate::git_notice::no_sharing(cx) {
                Some(git) => git.told(),
                None => self.sync_kind().say(&format!("This set has no history to share. {}", self.why_no_history())),
            };
            dialog.update(cx, |dialog, cx| dialog.shared(Err(why), cx));
            return;
        };
        self.write_all(cx);
        let at = root.clone();
        // A collection says what its sets are called, for whoever opens it.
        let collection = self.library().cloned().zip(self.collection_of(&root));
        let busy = card::play::Busy::new(&root);
        let identity = crate::github::account::get(cx).identity();
        let token = crate::github::account::token();
        let task = cx.background_spawn(async move {
            let _busy = busy;
            let identity = match identity {
                Some(identity) => identity,
                None => {
                    let user = sync::github::user(token.as_deref().unwrap_or_default())?;
                    sync::setup::Identity::github(&user.login, user.id, user.name.as_deref())
                }
            };
            if let Some((library, folder)) = collection {
                library.name_sets(&folder)?;
                library.commit_collection(&folder, None, None, None)?;
            }
            let moved = sync::setup::share(&root, &history, &url, &identity)?;
            if let Some(old) = moved {
                // Kept in the Trash, in case: the history now lives in .git.
                trash::delete(&old).ok();
            }
            let auth = token.map(sync::git::Auth::new);
            Ok::<_, anyhow::Error>((url, sync::engine::sync(&Repo::new(&root), &history, auth.as_ref())))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                match result {
                    Ok((url, outcome)) => {
                        dialog.update(cx, |dialog, cx| dialog.shared(Ok(url), cx));
                        this.sync_finished(&at, outcome, cx);
                    }
                    Err(err) => dialog.update(cx, |dialog, cx| dialog.shared(Err(format!("{err:#}")), cx)),
                }
                this.sync_history(cx);
                this.load_timeline(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// A set inside another repository: asks where its copy goes, for
    /// the dialog to share it there ([`Self::share_copy_to`]).
    fn pick_copy_folder(&mut self, dialog: Entity<GithubDialog>, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.root(cx).file_name().map(|name| name.to_os_string()).unwrap_or_else(|| "set".into());
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Put the Copy Here".into()),
        });
        cx.spawn_in(window, async move |_, cx| {
            let Some(folder) =
                picked.await.ok().and_then(Result::ok).flatten().and_then(|paths| paths.into_iter().next())
            else {
                return;
            };
            let to: PathBuf = folder.join(name);
            dialog
                .update_in(cx, |dialog, window, cx| {
                    if sync::setup::copy_target_free(&to) {
                        dialog.copy_to(to, window, cx);
                    } else {
                        dialog.failed(format!("{} is there already: pick another folder", to.display()), cx);
                    }
                })
                .ok();
        })
        .detach();
    }

    /// Shares a copy of the open set (one inside another repository) with
    /// `url`: copies it to `to` with its history, shares and syncs the
    /// copy, then opens it in this window (and the recent sets). The
    /// original is left as it was, and stays in the recent sets.
    fn share_copy_to(
        &mut self,
        url: String,
        to: PathBuf,
        dialog: Entity<GithubDialog>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.write_all(cx);
        self.commit_history_now(None);
        let from = self.root(cx);
        let identity = crate::github::account::get(cx).identity();
        let token = crate::github::account::token();
        let task = cx.background_spawn(async move {
            let identity = match identity {
                Some(identity) => identity,
                None => {
                    let user = sync::github::user(token.as_deref().unwrap_or_default())?;
                    sync::setup::Identity::github(&user.login, user.id, user.name.as_deref())
                }
            };
            let history = sync::setup::share_copy(&from, &to, &url, &identity)?;
            let auth = token.map(sync::git::Auth::new);
            let outcome = sync::engine::sync(&Repo::new(&to), &history, auth.as_ref());
            Ok::<_, anyhow::Error>((to, outcome))
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |this, window, cx| {
                match result {
                    Ok((to, outcome)) => {
                        this.sync.dialog = None;
                        this.switch_to(to.clone(), window, cx);
                        this.sync_finished(&this.root(cx), outcome, cx);
                        this.notice = Some(
                            format!("Now working in the shared copy at {} (the original is unchanged)", to.display())
                                .into(),
                        );
                        this.focus_handle.focus(window, cx);
                    }
                    Err(err) => dialog.update(cx, |dialog, cx| dialog.shared(Err(format!("{err:#}")), cx)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn render_github_dialog(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let dialog = self.sync.dialog.clone()?;
        Some(
            div()
                .id("github-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .pt(px(48.))
                .occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.sync.dialog = None;
                        this.focus_handle.focus(window, cx);
                        cx.notify();
                    }),
                )
                .child(div().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(dialog)),
        )
    }

    /// Shows the Resolve changes tab of the set or collection at `root`,
    /// opening it if it isn't open.
    pub(super) fn open_resolve(&mut self, root: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let same = |tab: &TabItem, cx: &App| matches!(tab, TabItem::Resolve(view) if view.read(cx).root() == root);
        if self.show_existing(same, window, cx) {
            self.reload_resolve(cx);
            return;
        }
        let item = self.new_resolve(root, window, cx);
        self.add_tab(item, window, cx);
    }

    pub(super) fn new_resolve(&mut self, root: &Path, window: &mut Window, cx: &mut Context<Self>) -> TabItem {
        let root = root.to_path_buf();
        let view = cx.new(|cx| ResolveView::new(root, cx));
        self._subscriptions.push(cx.subscribe_in(&view, window, |this, view, event: &ResolveEvent, window, cx| {
            match event {
                ResolveEvent::Finish => this.finish_merge(view.clone(), window, cx),
                ResolveEvent::ForceSync => {
                    let root = view.read(cx).root().to_path_buf();
                    this.open_force_sync(&root, cx)
                }
                ResolveEvent::Later => {
                    let path = view.read(cx).path().to_path_buf();
                    this.close_path(&path, window, cx);
                }
            }
        }));
        TabItem::Resolve(view)
    }

    /// A Resolve tab on what `session.toml` names, if a merge waits.
    pub(super) fn restore_resolve(
        &mut self,
        root: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<TabItem> {
        MergeState::load(root)?;
        Some(self.new_resolve(root, window, cx))
    }

    /// Reads the merge state again in an open Resolve tab.
    pub(super) fn reload_resolve(&mut self, cx: &mut Context<Self>) {
        for item in self.all_items().cloned().collect::<Vec<_>>() {
            if let TabItem::Resolve(view) = item {
                view.update(cx, |view, cx| view.load(cx));
            }
        }
    }

    /// Makes the merge from the choices on the Resolve page, then syncs.
    fn finish_merge(&mut self, view: Entity<ResolveView>, window: &mut Window, cx: &mut Context<Self>) {
        let root = view.read(cx).root().to_path_buf();
        let (Some(history), Some(state)) = (self.history_of(&root), MergeState::load(&root)) else { return };
        self.write_all(cx);
        let (at, busy) = (root.clone(), card::play::Busy::new(&root));
        let token = crate::github::account::token();
        let task = cx.background_spawn(async move {
            let _busy = busy;
            let repo = Repo::new(&root);
            sync::engine::finish(&repo, &history, &state)?;
            let auth = token.map(sync::git::Auth::new);
            Ok::<_, anyhow::Error>(sync::engine::sync(&repo, &history, auth.as_ref()))
        });
        self.sync_of_mut(&at).running = true;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |this, window, cx| {
                this.sync_of_mut(&at).running = false;
                match result {
                    Ok(outcome) => {
                        view.update(cx, |view, cx| view.set_finishing(false, None, cx));
                        this.sync_finished(&at, outcome, cx);
                        // All settled: the page has done its job.
                        if MergeState::load(&at).is_none() {
                            let path = view.read(cx).path().to_path_buf();
                            this.close_path(&path, window, cx);
                        }
                    }
                    Err(err) => view.update(cx, |view, cx| view.set_finishing(false, Some(format!("{err:#}")), cx)),
                }
                this.reload_resolve(cx);
                this.sync_history(cx);
                this.load_timeline(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The commands' handlers, on the workspace's root element.
    pub(super) fn github_actions(&self, root: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        root.on_action(
            cx.listener(|this, _: &ShareOnGitHub, window, cx| this.github_dialog_here(Mode::Share, window, cx)),
        )
        .on_action(cx.listener(|this, _: &OpenFromGitHub, window, cx| this.open_github_dialog(Mode::Open, window, cx)))
        .on_action(cx.listener(|this, _: &OpenOnGitHub, _, cx| {
            if let Some(page) = this.menu_state(cx).github_page() {
                cx.open_url(&page);
            }
        }))
        .on_action(cx.listener(|this, _: &InvitePeople, window, cx| this.github_dialog_here(Mode::Invite, window, cx)))
        .on_action(
            cx.listener(|this, _: &StopSharing, window, cx| this.github_dialog_here(Mode::StopSharing, window, cx)),
        )
        .on_action(
            cx.listener(|this, _: &SignInToGitHub, window, cx| this.open_github_dialog(Mode::SignIn, window, cx)),
        )
        .on_action(cx.listener(|this, _: &SyncNow, window, cx| {
            this.on_sync_root(window, cx, |this, root, window, cx| this.sync_now_or_share(root, window, cx))
        }))
        .on_action(cx.listener(|this, _: &ForceSync, window, cx| {
            this.on_sync_root(window, cx, |this, root, _, cx| this.open_force_sync(root, cx))
        }))
        .on_action(cx.listener(|this, _: &TurnOnSyncing, window, cx| {
            this.on_sync_root(window, cx, |this, root, window, cx| this.turn_on_syncing(root, window, cx))
        }))
        .on_action(cx.listener(|this, _: &UpdateReadme, window, cx| {
            this.on_sync_root(window, cx, |this, root, _, cx| this.update_readme(root, cx))
        }))
        .on_action(cx.listener(|this, _: &RevealSetFolder, _, cx| cx.reveal_path(&this.root(cx))))
        .on_action(cx.listener(|this, _: &CopySetFolderPath, _, cx| this.copy_set_folder_path(cx)))
        .on_action(cx.listener(|this, _: &ResolveChanges, window, cx| {
            this.on_sync_root(window, cx, |this, root, window, cx| this.open_resolve(root, window, cx))
        }))
    }

    /// The dialog in `mode`, on the set or the active tab's collection.
    fn github_dialog_here(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        self.on_sync_root(window, cx, |this, root, window, cx| this.github_dialog_on(mode, Some(root), window, cx));
    }

    /// GitHub ▸ Copy Set Folder Path: the set's folder on the clipboard, to
    /// `cd` into it (git, scripts).
    fn copy_set_folder_path(&mut self, cx: &mut Context<Self>) {
        let path = self.root(cx).display().to_string();
        cx.write_to_clipboard(ClipboardItem::new_string(path.clone()));
        self.notice = Some(format!("Copied {path}").into());
        cx.notify();
    }

    /// GitHub ▸ Update README: writes the shared set's README if it has
    /// none, or brings its generated part up to date (`sync::readme`),
    /// then syncs it.
    fn update_readme(&mut self, root: &Path, cx: &mut Context<Self>) {
        use sync::readme::{Change, FILE};
        let notice = if !card::history::is_shared(root) {
            self.sync_kind().say(&format!("Share the set on GitHub first; sharing writes its {FILE}"))
        } else {
            match sync::readme::update(root) {
                Ok(Change::Created) => format!("Wrote {FILE}"),
                Ok(Change::Updated) => format!("Updated {FILE}"),
                Ok(Change::Unchanged) => format!("{FILE} is up to date"),
                Ok(Change::NoMarkers) => {
                    format!("{FILE} has no generated part (its markers were removed), so it's left as it is")
                }
                Err(err) => format!("Couldn't update {FILE}: {err}"),
            }
        };
        if notice.starts_with("Wrote") || notice.starts_with("Updated") {
            self.sync_now(root, cx);
        }
        self.notice = Some(notice.into());
        cx.notify();
    }

    /// Sync Now, or Share on GitHub… for a set that isn't shared yet.
    pub(super) fn sync_now_or_share(&mut self, root: &Path, window: &mut Window, cx: &mut Context<Self>) {
        if card::history::is_shared(root) {
            self.sync_now(root, cx);
        } else {
            self.github_dialog_on(Mode::Share, Some(root), window, cx);
        }
    }
}
