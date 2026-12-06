//! A set someone cloned from GitHub without the app (`git clone`, GitHub
//! Desktop, a copied folder; `sync::setup::github_copy`): the status bar
//! and a banner on opening offer to turn its syncing on, as does GitHub ▸
//! Turn On Syncing…, which marks it (`sync::setup::turn_on`) and syncs
//! (`docs/github.md`, "A set you cloned yourself").

use anyhow::Context as _;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};

use super::sync_access::ReadOnly;
use super::*;
use crate::github::account;
use crate::github::dialog::Mode;
use crate::theme;

/// The status bar's label and tooltip for a copy of `owner/name`.
pub(super) fn copy_label(owner: &str, name: &str) -> (String, String) {
    (
        "☁ GitHub copy · turn on syncing".into(),
        format!("This folder is a copy of {owner}/{name} from GitHub, and doesn't sync yet: click to turn on syncing"),
    )
}

/// The banner's words for a copy of `owner/name`.
pub(super) fn banner_text(owner: &str, name: &str) -> String {
    format!("This folder is a GitHub copy of {owner}/{name}. Turn on syncing to keep it up to date with the others?")
}

impl Workspace {
    /// The status bar's label and tooltip while the set is a GitHub copy
    /// (not while it's being turned on).
    pub(super) fn copy_status(&self) -> Option<(String, String)> {
        self.sync.copy.as_ref().filter(|_| !self.sync.running).map(|(owner, name)| copy_label(owner, name))
    }

    /// Below the panes when a GitHub copy opens, until it's turned on or
    /// Not Now (kept in the set's session, so it asks once).
    pub(super) fn render_copy_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (owner, name) = self.sync.copy.as_ref().filter(|_| self.sync.copy_banner && !self.sync.running)?;
        let colors = theme::colors(cx);
        Some(
            div()
                .id("copy-banner")
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .flex_none()
                .px_2()
                .py_1()
                .bg(colors.panel_background)
                .border_t_1()
                .border_color(colors.border)
                .text_size(theme::TEXT_UI_SM_SIZE)
                .child(div().flex_1().min_w_0().text_color(colors.text).child(banner_text(owner, name)))
                .child(
                    Button::new("copy-banner-turn-on")
                        .label("Turn On Syncing")
                        .primary()
                        .small()
                        .on_click(cx.listener(|this, _, window, cx| this.turn_on_syncing(window, cx))),
                )
                .child(Button::new("copy-banner-not-now").label("Not Now").ghost().small().on_click(cx.listener(
                    |this, _, _, cx| {
                        this.sync.copy_banner = false;
                        super::session::save_sync_not_now(&this.root(cx), true);
                        cx.notify();
                    },
                )))
                .into_any_element(),
        )
    }

    /// Turn On Syncing: signed in first; then the set is marked, with the
    /// account's name on commits, and synced. Read-only access still turns
    /// it on (the status says so); another branch than `main` stops with
    /// why.
    pub(super) fn turn_on_syncing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(history), Some(_)) = (self.history.clone(), self.sync.copy.as_ref()) else { return };
        if self.sync.running {
            return;
        }
        let Some(token) = account::token() else {
            self.notice = Some("Sign in to GitHub first, then turn on syncing".into());
            self.open_github_dialog(Mode::SignIn, window, cx);
            return;
        };
        self.write_all(cx);
        self.commit_history_now(None);
        let root = self.root(cx);
        let identity = account::get(cx).identity();
        self.sync.running = true;
        cx.notify();
        let task = cx.background_spawn(async move {
            let identity = match identity {
                Some(identity) => identity,
                None => {
                    let user = sync::github::user(&token)?;
                    sync::setup::Identity::github(&user.login, user.id, user.name.as_deref())
                }
            };
            let (owner, name) = sync::setup::github_copy(&root).context("this folder isn't a GitHub copy")?;
            let access = sync::github::get_repo(&token, &owner, &name);
            sync::setup::turn_on(&root, &history, &identity)?;
            Ok::<_, anyhow::Error>((owner, name, access.map(|repo| repo.can_push)))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.sync.running = false;
                match result {
                    Ok((owner, name, can_push)) => {
                        this.sync.copy = None;
                        this.sync.copy_banner = false;
                        this.sync.remote = Some(sync::setup::github_url(&owner, &name));
                        if matches!(can_push, Ok(false)) {
                            this.sync.read_only = Some(ReadOnly { repo: Some((owner.clone(), name.clone())) });
                        }
                        this.notice = Some(format!("Syncing is on: this set syncs with {owner}/{name}").into());
                        this.sync_history(cx);
                        this.load_timeline(cx);
                        this.sync_now(cx);
                    }
                    Err(err) => this.notice = Some(format!("Couldn't turn on syncing: {err:#}").into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

#[cfg(test)]
#[path = "sync_copy_tests.rs"]
mod tests;
