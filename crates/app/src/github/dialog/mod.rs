//! The GitHub dialog over the window, one at a time: **Sign in** (the
//! device flow: a code to type at github.com/login/device, or a pasted
//! token), **Share on GitHub…** (a new private repository named after the
//! set, or one the account has), **Open from GitHub…** (the account's
//! repositories that hold a set, and invitations to accept; cloned into a
//! folder chosen; one the account can't push to opens read-only, after
//! a warning; a deck collection goes into the Play library instead),
//! **Invite people…** (collaborators by GitHub name), **Stop sharing** and
//! **Read-only** (why a set's changes don't upload, from the status bar)
//! and **Unfinished** (a git merge or rebase left half-done by hand in the
//! set's folder: abort it, or say it's finished).
//! The network runs in the background; the workspace carries out what it
//! emits ([`DialogEvent`]): sharing the set, opening a clone. [`render`]
//! draws it; [`clone`] downloads a set, with its progress.

mod clone;
mod render;

use std::path::PathBuf;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;
use sync::github::{self, DeviceCode, Invitation, Listing, Poll, RepoInfo};
use sync::kind::Kind;
use sync::setup;

use self::clone::To;
#[cfg(test)]
pub(crate) use self::clone::{Opened, fetch_collection};
use super::account;

/// What the dialog shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    SignIn,
    Share,
    Open,
    Invite,
    /// Stop sharing the open collection, from this computer.
    StopSharing,
    /// The open set's repository is read-only to the account.
    ReadOnly,
    /// A git merge or rebase started by hand in the set's folder isn't
    /// finished.
    Unfinished(sync::unfinished::HandOp),
}

pub enum DialogEvent {
    Dismiss,
    /// Share the open set with this repository (`url`).
    ShareTo {
        url: String,
    },
    /// The set is inside another repository: ask where its copy goes
    /// ([`GithubDialog::copy_to`]); `ShareTo` then shares the copy.
    ShareCopy,
    /// A set was cloned here: open it.
    Open(PathBuf),
    /// A collection is in this folder of the Play library: show it.
    OpenCollection(String),
    /// Stop sharing the collection (confirmed).
    StopSharing,
    /// Ask GitHub again whether the open set may push, and sync.
    CheckAccess,
    /// Abort the unfinished merge or rebase (confirmed).
    AbortUnfinished,
    /// It's finished by hand: look again, and sync.
    RecheckUnfinished,
}

/// What the open set is to GitHub.
#[derive(Clone, Debug, Default)]
pub struct SetInfo {
    pub name: String,
    /// The repository it syncs with, if shared.
    pub remote: Option<String>,
    /// The repository it sits inside (not its own), if any.
    pub enclosing: Option<PathBuf>,
    /// A set, or a collection of Constructed.
    pub kind: Kind,
    /// The Magic sets a collection uses, by name: they aren't uploaded.
    pub magic_sets: Vec<String>,
    /// The Play library's folder, where a collection from GitHub goes.
    pub library: Option<PathBuf>,
}

/// A repository chosen to open.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Chosen {
    owner: String,
    name: String,
    /// What it holds, when known: asked of GitHub for one typed.
    kind: Option<Kind>,
}

pub struct GithubDialog {
    mode: Mode,
    /// The mode to go on to once signed in.
    then: Option<Mode>,
    set: SetInfo,
    /// What is under way ("Creating the repository…").
    busy: Option<String>,
    error: Option<String>,
    /// A passing success line ("Invited anna").
    info: Option<String>,
    // Signing in.
    device: Option<DeviceCode>,
    polling: Option<Task<()>>,
    token_input: Entity<InputState>,
    // Sharing.
    /// A set inside another repository: where the copy that is shared
    /// goes, once chosen.
    copy_to: Option<PathBuf>,
    name_input: Entity<InputState>,
    private: bool,
    link_input: Entity<InputState>,
    // Opening.
    /// A download under way ([`clone`]).
    cloning: Option<clone::Cloning>,
    repos: Option<Vec<Listing>>,
    show_all: bool,
    invitations: Vec<Invitation>,
    open_input: Entity<InputState>,
    /// The repository chosen to open, which the account can't push to:
    /// waiting for "Open Read-Only…".
    read_only_open: Option<Chosen>,
    // Inviting.
    invite_input: Entity<InputState>,
    collaborators: Vec<String>,
    pending: Vec<Invitation>,
    // An unfinished merge: Abort clicked once, waiting for the confirmation.
    confirm_abort: bool,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<DialogEvent> for GithubDialog {}

impl GithubDialog {
    /// The dialog in `mode`; signing in first if `mode` needs an account
    /// and there's none.
    pub fn new(mode: Mode, set: SetInfo, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = |placeholder: &str, masked: bool, window: &mut Window, cx: &mut Context<Self>| {
            let placeholder = placeholder.to_string();
            cx.new(|cx| InputState::new(window, cx).placeholder(placeholder).masked(masked))
        };
        let token_input = input("Paste a token (ghp_… or github_pat_…)", true, window, cx);
        let name_input = input("Repository name", false, window, cx);
        let link_input = input("owner/name or https://github.com/owner/name", false, window, cx);
        let open_input = input("owner/name or https://github.com/owner/name", false, window, cx);
        let invite_input = input("GitHub username", false, window, cx);
        let repo_name = github::repo_name(&set.name);
        name_input.update(cx, |input, cx| input.set_value(repo_name, window, cx));
        let mut subscriptions = Vec::new();
        for (input, action) in [
            (&token_input, Mode::SignIn),
            (&link_input, Mode::Share),
            (&open_input, Mode::Open),
            (&invite_input, Mode::Invite),
        ] {
            subscriptions.push(cx.subscribe_in(input, window, move |this, _, event: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    match action {
                        Mode::SignIn => this.save_token(cx),
                        Mode::Share => this.link(cx),
                        Mode::Open => this.open_typed(window, cx),
                        Mode::Invite => this.invite(cx),
                        Mode::StopSharing | Mode::ReadOnly | Mode::Unfinished(_) => {}
                    }
                }
            }));
        }
        let mut dialog = Self {
            mode,
            then: None,
            set,
            busy: None,
            error: None,
            info: None,
            device: None,
            polling: None,
            token_input,
            copy_to: None,
            name_input,
            private: true,
            link_input,
            cloning: None,
            repos: None,
            show_all: false,
            invitations: Vec::new(),
            open_input,
            read_only_open: None,
            invite_input,
            collaborators: Vec::new(),
            pending: Vec::new(),
            confirm_abort: false,
            focus: cx.focus_handle(),
            _subscriptions: subscriptions,
        };
        dialog.enter(mode, window, cx);
        dialog
    }

    /// Shows `mode`, loading what it lists.
    pub fn enter(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
        self.info = None;
        let needs_account = match mode {
            Mode::SignIn | Mode::StopSharing | Mode::ReadOnly | Mode::Unfinished(_) => false,
            // A set inside another repository needs none until its copy
            // is to be shared.
            Mode::Share => self.set.remote.is_none() && (self.set.enclosing.is_none() || self.copy_to.is_some()),
            Mode::Open | Mode::Invite => true,
        };
        if needs_account && account::token().is_none() {
            self.then = Some(mode);
            self.mode = Mode::SignIn;
            self.token_input.update(cx, |input, cx| input.focus(window, cx));
            cx.notify();
            return;
        }
        self.mode = mode;
        match mode {
            Mode::SignIn => self.token_input.update(cx, |input, cx| input.focus(window, cx)),
            Mode::Share => self.name_input.update(cx, |input, cx| input.focus(window, cx)),
            Mode::Open => {
                self.open_input.update(cx, |input, cx| input.focus(window, cx));
                self.load_repos(cx);
            }
            Mode::Invite => {
                self.invite_input.update(cx, |input, cx| input.focus(window, cx));
                self.load_people(cx);
            }
            Mode::StopSharing | Mode::ReadOnly | Mode::Unfinished(_) => {}
        }
        cx.notify();
    }

    /// Aborting or rechecking an unfinished merge didn't go: why.
    pub fn unfinished_failed(&mut self, error: String, cx: &mut Context<Self>) {
        self.confirm_abort = false;
        self.error = Some(error);
        cx.notify();
    }

    /// The copy of a set inside another repository goes to `to`: what is
    /// shared next (Create and Share, Link) is that copy.
    pub fn copy_to(&mut self, to: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.copy_to = Some(to);
        self.enter(Mode::Share, window, cx);
    }

    /// Whether the dialog shares or opens (or signs in for it): git must
    /// be able to.
    fn needs_git(&self) -> bool {
        let needs = |mode| matches!(mode, Mode::Share | Mode::Open);
        needs(self.mode) || self.then.is_some_and(needs)
    }

    /// Where the copy to share goes, once chosen.
    pub fn copy_target(&self) -> Option<PathBuf> {
        self.copy_to.clone()
    }

    pub fn failed(&mut self, error: String, cx: &mut Context<Self>) {
        self.busy = None;
        self.error = Some(error);
        cx.notify();
    }

    /// The set was shared (or failed to be): show it.
    pub fn shared(&mut self, result: Result<String, String>, cx: &mut Context<Self>) {
        self.busy = None;
        match result {
            Ok(url) => {
                self.info = Some("Shared. Others can open it with GitHub ▸ Open from GitHub… once invited.".into());
                self.set.remote = Some(url);
            }
            Err(err) => self.error = Some(err),
        }
        cx.notify();
    }

    /// Runs `work` in the background with the token, then `done` here.
    fn run<T: Send + 'static>(
        &mut self,
        busy: &str,
        work: impl FnOnce(&str) -> anyhow::Result<T> + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(token) = account::token() else {
            self.enter(Mode::SignIn, window, cx);
            return;
        };
        self.busy = Some(busy.to_string());
        self.error = None;
        self.info = None;
        cx.notify();
        let task = cx.background_spawn(async move { work(&token) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |this, window, cx| {
                this.busy = None;
                match result {
                    Ok(value) => done(this, value, window, cx),
                    Err(err) => this.error = Some(format!("{err:#}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    // Signing in.

    /// Starts the device flow: a code to type at GitHub, then polling.
    fn start_device_flow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(client_id) = account::client_id() else {
            self.error = Some("No OAuth App client ID is set (Settings ▸ GitHub): paste a token instead.".into());
            cx.notify();
            return;
        };
        self.busy = Some("Asking GitHub for a code…".into());
        self.error = None;
        cx.notify();
        let id = client_id.clone();
        let task = cx.background_spawn(async move { github::device_code(&id) });
        self.polling = Some(cx.spawn_in(window, async move |this, cx| {
            let code = match task.await {
                Ok(code) => code,
                Err(err) => {
                    this.update(cx, |this, cx| {
                        this.busy = None;
                        this.error = Some(format!("{err:#}"));
                        cx.notify();
                    })
                    .ok();
                    return;
                }
            };
            let (device_code, mut interval) = (code.device_code.clone(), code.interval.max(1));
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(code.expires_in);
            this.update(cx, |this, cx| {
                this.busy = None;
                this.device = Some(code);
                cx.notify();
            })
            .ok();
            loop {
                cx.background_executor().timer(std::time::Duration::from_secs(interval)).await;
                if std::time::Instant::now() > deadline {
                    this.update(cx, |this, cx| this.device_failed("The code expired: start again.", cx)).ok();
                    return;
                }
                let (id, device) = (client_id.clone(), device_code.clone());
                let poll = cx.background_spawn(async move { github::poll_token(&id, &device) }).await;
                match poll {
                    Ok(Poll::Pending) => {}
                    Ok(Poll::SlowDown) => interval += 5,
                    Ok(Poll::Expired) => {
                        this.update(cx, |this, cx| this.device_failed("The code expired: start again.", cx)).ok();
                        return;
                    }
                    Ok(Poll::Denied) => {
                        this.update(cx, |this, cx| this.device_failed("Sign-in was canceled on GitHub.", cx)).ok();
                        return;
                    }
                    Ok(Poll::Token(token)) => {
                        let stored = cx.background_spawn(async move { account::store_token(&token) }).await;
                        this.update_in(cx, |this, window, cx| this.finish_sign_in(stored, window, cx)).ok();
                        return;
                    }
                    // A network hiccup: keep trying until the code expires.
                    Err(_) => {}
                }
            }
        }));
    }

    fn device_failed(&mut self, message: &str, cx: &mut Context<Self>) {
        self.device = None;
        self.polling = None;
        self.error = Some(message.into());
        cx.notify();
    }

    /// Copies the code and opens github.com/login/device.
    fn open_device_page(&mut self, cx: &mut Context<Self>) {
        if let Some(code) = &self.device {
            cx.write_to_clipboard(ClipboardItem::new_string(code.user_code.clone()));
            cx.open_url(&code.verification_uri);
        }
    }

    fn save_token(&mut self, cx: &mut Context<Self>) {
        let token = self.token_input.read(cx).value().trim().to_string();
        if token.is_empty() {
            self.error = Some("Paste a token first".into());
            cx.notify();
            return;
        }
        self.busy = Some("Checking the token…".into());
        self.error = None;
        cx.notify();
        let task = cx.background_spawn(async move { account::store_token(&token) });
        cx.spawn(async move |this, cx| {
            let stored = task.await;
            this.update(cx, |this, cx| {
                this.busy = None;
                match stored {
                    Ok(user) => {
                        account::signed_in(user, cx);
                        this.after_sign_in(cx);
                    }
                    Err(err) => this.error = Some(format!("That token didn't work: {err:#}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn finish_sign_in(&mut self, stored: anyhow::Result<github::User>, window: &mut Window, cx: &mut Context<Self>) {
        self.device = None;
        self.polling = None;
        match stored {
            Ok(user) => {
                account::signed_in(user, cx);
                match self.then.take() {
                    Some(mode) => self.enter(mode, window, cx),
                    None => self.info = Some(format!("Signed in as {}", account::get(cx).label())),
                }
            }
            Err(err) => self.error = Some(format!("{err:#}")),
        }
        cx.notify();
    }

    /// After a pasted token: on to what sign-in was for (inputs focus on
    /// the next frame's `enter`).
    fn after_sign_in(&mut self, cx: &mut Context<Self>) {
        self.token_input.update(cx, |_, cx| cx.notify());
        match self.then.take() {
            Some(mode) => {
                self.mode = mode;
                if mode == Mode::Open {
                    self.load_repos(cx);
                } else if mode == Mode::Invite {
                    self.load_people(cx);
                }
            }
            None => self.info = Some(format!("Signed in as {}", account::get(cx).label())),
        }
    }

    // Sharing.

    fn create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.name_input.read(cx).value().trim().to_string();
        if name.is_empty() {
            self.error = Some("Give the repository a name".into());
            cx.notify();
            return;
        }
        let (private, description) = (self.private, github::description(self.set.kind, &self.set.name));
        self.run(
            "Creating the repository…",
            move |token| {
                // Before a repository is made for it.
                sync::git::ready()?;
                github::create_repo(token, &name, private, &description)
            },
            |this, repo, _, cx| this.share_to(repo, cx),
            window,
            cx,
        );
    }

    fn link(&mut self, cx: &mut Context<Self>) {
        let typed = self.link_input.read(cx).value().trim().to_string();
        let Some((owner, name)) = parse_repo(&typed) else {
            self.error = Some("Type the repository as owner/name, or paste its GitHub address".into());
            cx.notify();
            return;
        };
        let Some(token) = account::token() else { return };
        self.busy = Some("Looking up the repository…".into());
        self.error = None;
        cx.notify();
        let task = cx.background_spawn(async move {
            sync::git::ready()?;
            github::get_repo(&token, &owner, &name)
        });
        cx.spawn(async move |this, cx| {
            let repo = task.await;
            this.update(cx, |this, cx| {
                this.busy = None;
                match repo {
                    Ok(repo) if !repo.can_push => {
                        this.error =
                            Some(format!("You can't push to {}: ask its owner to invite you", repo.full_name()))
                    }
                    Ok(repo) => this.share_to(repo, cx),
                    Err(err) => this.error = Some(format!("{err:#}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn share_to(&mut self, repo: RepoInfo, cx: &mut Context<Self>) {
        self.busy = Some(format!("Sharing to {}…", repo.full_name()));
        cx.emit(DialogEvent::ShareTo { url: setup::github_url(&repo.owner, &repo.name) });
    }

    // Opening.

    fn load_repos(&mut self, cx: &mut Context<Self>) {
        let Some(token) = account::token() else { return };
        self.busy = Some("Listing your repositories…".into());
        cx.notify();
        let task = cx.background_spawn(async move {
            let repos = github::list_repos(&token);
            let invitations = github::my_invitations(&token).unwrap_or_default();
            (repos, invitations)
        });
        cx.spawn(async move |this, cx| {
            let (repos, invitations) = task.await;
            this.update(cx, |this, cx| {
                this.busy = None;
                this.invitations = invitations;
                match repos {
                    Ok(repos) => this.repos = Some(repos),
                    Err(err) => this.error = Some(format!("{err:#}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn accept(&mut self, invitation: Invitation, window: &mut Window, cx: &mut Context<Self>) {
        self.run(
            &format!("Accepting {}…", invitation.repo),
            move |token| github::accept_invitation(token, invitation.id),
            |this, _, _, cx| this.load_repos(cx),
            window,
            cx,
        );
    }

    fn open_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.open_input.read(cx).value().trim().to_string();
        match parse_repo(&typed) {
            Some((owner, name)) => self.check_then_open(Chosen { owner, name, kind: None }, window, cx),
            None => {
                self.error = Some("Type the repository as owner/name, or paste its GitHub address".into());
                cx.notify();
            }
        }
    }

    /// Opens `owner/name` once GitHub says the account may push to it;
    /// else warns first ([`read_only_warning`]), and "Open Read-Only…"
    /// goes on.
    fn check_then_open(&mut self, chosen: Chosen, window: &mut Window, cx: &mut Context<Self>) {
        self.read_only_open = None;
        let Chosen { owner, name, kind } = chosen;
        let (o, n) = (owner.clone(), name.clone());
        self.run(
            &format!("Checking your access to {owner}/{name}…"),
            move |token| {
                sync::git::ready()?;
                let repo = github::get_repo(token, &o, &n)?;
                // Of one typed: a set or a collection. Not known (GitHub doesn't
                // say), it is opened as a set, as ever.
                let kind = kind.or_else(|| github::repo_kind(token, &o, &n).ok().flatten());
                Ok((repo, kind))
            },
            move |this, (repo, kind), window, cx| {
                let chosen = Chosen { owner, name, kind };
                if read_only_warning(&repo).is_some() {
                    this.read_only_open = Some(chosen);
                } else {
                    this.download(chosen, window, cx);
                }
            },
            window,
            cx,
        );
    }

    /// "Open Read-Only…": the warned-about repository, opened anyway.
    fn open_read_only(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(chosen) = self.read_only_open.take() {
            self.download(chosen, window, cx);
        }
    }

    /// Downloads what was chosen and opens it: a collection into the Play
    /// library, a set into a folder it asks for.
    fn download(&mut self, chosen: Chosen, window: &mut Window, cx: &mut Context<Self>) {
        let Chosen { owner, name, kind } = chosen;
        match (kind, self.set.library.clone()) {
            (Some(Kind::Collection), Some(library)) => self.clone_into(owner, name, To::Library(library), window, cx),
            (Some(Kind::Collection), None) => {
                self.error = Some(format!("{owner}/{name} is a deck collection, and there is no Play library for it"));
                cx.notify();
            }
            _ => self.pick_folder(owner, name, window, cx),
        }
    }

    /// Asks where to put `owner/name`, then clones it there.
    fn pick_folder(&mut self, owner: String, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(format!("Put {name} Here").into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Some(folder) =
                picked.await.ok().and_then(Result::ok).flatten().and_then(|paths| paths.into_iter().next())
            else {
                return;
            };
            let dest = folder.join(&name);
            this.update_in(cx, |this, window, cx| this.clone_into(owner, name, To::Folder(dest), window, cx)).ok();
        })
        .detach();
    }

    // Inviting.

    /// The open set's GitHub repository.
    fn slug(&self) -> Option<(String, String)> {
        setup::github_slug(self.set.remote.as_deref()?)
    }

    fn load_people(&mut self, cx: &mut Context<Self>) {
        let (Some((owner, name)), Some(token)) = (self.slug(), account::token()) else { return };
        let task = cx.background_spawn(async move { github::people(&token, &owner, &name) });
        cx.spawn(async move |this, cx| {
            let (collaborators, pending) = task.await;
            this.update(cx, |this, cx| {
                match (collaborators, pending) {
                    (Ok(collaborators), Ok(pending)) => {
                        this.collaborators = collaborators;
                        this.pending = pending;
                    }
                    (Err(err), _) | (_, Err(err)) => {
                        this.error = Some(format!("Couldn't list who has access (only the owner can): {err:#}"))
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn invite(&mut self, cx: &mut Context<Self>) {
        let username = github::typed_login(&self.invite_input.read(cx).value());
        let (Some((owner, name)), Some(token)) = (self.slug(), account::token()) else { return };
        if username.is_empty() {
            self.error = Some("Type their GitHub username".into());
            cx.notify();
            return;
        }
        self.busy = Some(format!("Inviting {username}…"));
        self.error = None;
        cx.notify();
        let who = username.clone();
        let task = cx.background_spawn(async move { github::invite(&token, &owner, &name, &who) });
        cx.spawn(async move |this, cx| {
            let invited = task.await;
            this.update(cx, |this, cx| {
                this.busy = None;
                let noun = this.set.kind.noun();
                match invited {
                    Ok(github::Invited::Sent) => {
                        this.info = Some(format!(
                            "Invited {username}. GitHub emails them; they accept, then use GitHub ▸ Open from GitHub…"
                        ))
                    }
                    Ok(github::Invited::AlreadyCollaborator) => {
                        this.info = Some(format!("{username} can already edit this {noun}"))
                    }
                    Err(err) => this.error = Some(format!("{err:#}")),
                }
                this.load_people(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn cancel_invite(&mut self, invitation: Invitation, window: &mut Window, cx: &mut Context<Self>) {
        let Some((owner, name)) = self.slug() else { return };
        self.run(
            &format!("Canceling {}'s invitation…", invitation.login),
            move |token| github::cancel_invitation(token, &owner, &name, invitation.id),
            |this, _, _, cx| this.load_people(cx),
            window,
            cx,
        );
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key == "escape" {
            cx.emit(DialogEvent::Dismiss);
            cx.stop_propagation();
        }
    }
}

/// What Open from GitHub says before downloading a repository the account
/// can't push to; `None` if it can.
pub fn read_only_warning(repo: &RepoInfo) -> Option<String> {
    (!repo.can_push).then(|| {
        format!(
            "{} is read-only to you. You can open it read-only: your changes won't upload until the owner ({}) \
             invites you.",
            repo.full_name(),
            repo.owner
        )
    })
}

/// `owner/name`, or a GitHub address, as `(owner, name)`.
pub fn parse_repo(typed: &str) -> Option<(String, String)> {
    let typed = typed.trim();
    if let Some(slug) = setup::github_slug(typed) {
        return Some(slug);
    }
    let typed = typed.strip_prefix("github.com/").unwrap_or(typed);
    let (owner, name) = typed.trim_end_matches(".git").split_once('/')?;
    let ok = |part: &str| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    (ok(owner) && ok(name)).then(|| (owner.to_string(), name.to_string()))
}

impl Focusable for GithubDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::{RepoInfo, parse_repo, read_only_warning};

    #[test]
    fn warns_before_opening_a_repository_it_cant_push_to() {
        let mut repo = RepoInfo {
            owner: "fc-io".into(),
            name: "draft-night".into(),
            private: false,
            html_url: "https://github.com/fc-io/draft-night".into(),
            can_push: true,
            can_admin: false,
        };
        assert_eq!(read_only_warning(&repo), None);
        repo.can_push = false;
        let warning = read_only_warning(&repo).unwrap();
        assert!(warning.contains("fc-io/draft-night"), "{warning}");
        assert!(warning.contains("You can open it read-only: your changes won't upload until the owner"), "{warning}");
    }

    #[test]
    fn reads_typed_repositories() {
        let parsed = |typed| parse_repo(typed).map(|(o, n)| format!("{o}/{n}"));
        assert_eq!(parsed("fc-io/draft-night").as_deref(), Some("fc-io/draft-night"));
        assert_eq!(parsed("https://github.com/fc-io/draft-night").as_deref(), Some("fc-io/draft-night"));
        assert_eq!(parsed("github.com/fc-io/draft-night.git").as_deref(), Some("fc-io/draft-night"));
        assert_eq!(parsed("draft night"), None);
        assert_eq!(parsed("a/b/c"), None);
    }
}
