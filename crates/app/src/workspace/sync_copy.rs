//! A set someone cloned from GitHub without the app (`git clone`, GitHub
//! Desktop, a copied folder; `sync::setup::github_copy`): the status bar
//! and a banner on opening offer to turn its syncing on, as does GitHub ▸
//! Turn On Syncing…, which marks it (`sync::setup::turn_on`) and syncs
//! (`docs/github.md`, "A set you cloned yourself").

use std::path::{Path, PathBuf};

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
    pub(super) fn copy_status(&self, root: &Path) -> Option<(String, String)> {
        let state = self.sync_of(root);
        state.copy.as_ref().filter(|_| !state.running).map(|(owner, name)| copy_label(owner, name))
    }

    /// Below the panes when a GitHub copy opens, until it's turned on or
    /// Not Now (kept in the set's session, so it asks once).
    pub(super) fn render_copy_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let offers = |root: &PathBuf| {
            let state = self.sync_of(root);
            state.copy.is_some() && state.copy_banner && !state.running
        };
        let root = self.sync_roots(cx).into_iter().find(offers)?;
        let (owner, name) = self.sync_of(&root).copy.as_ref()?;
        let not_now = root.clone();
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
                        .on_click(cx.listener(move |this, _, window, cx| this.turn_on_syncing(&root, window, cx))),
                )
                .child(Button::new("copy-banner-not-now").label("Not Now").ghost().small().on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.sync_of_mut(&not_now).copy_banner = false;
                        super::session::save_sync_not_now(&not_now, true);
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
    pub(super) fn turn_on_syncing(&mut self, root: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.sync_of(root);
        if state.copy.is_none() || state.running {
            return;
        }
        let Some(history) = self.history_of(root) else { return };
        let Some(token) = account::token() else {
            self.notice = Some("Sign in to GitHub first, then turn on syncing".into());
            self.github_dialog_on(Mode::SignIn, Some(root), window, cx);
            return;
        };
        self.write_all(cx);
        match self.is_constructed() {
            true => self.record_before_sync(root)(),
            false => self.commit_history_now(None),
        }
        let (root, at) = (root.to_path_buf(), root.to_path_buf());
        let called = self.sync_called(&root);
        let identity = account::get(cx).identity();
        self.sync_of_mut(&root).running = true;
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
                this.sync_of_mut(&at).running = false;
                match result {
                    Ok((owner, name, can_push)) => {
                        let state = this.sync_of_mut(&at);
                        state.copy = None;
                        state.copy_banner = false;
                        state.remote = Some(sync::setup::github_url(&owner, &name));
                        if matches!(can_push, Ok(false)) {
                            state.read_only = Some(ReadOnly { repo: Some((owner.clone(), name.clone())) });
                        }
                        this.notice = Some(format!("Syncing is on: {called} syncs with {owner}/{name}").into());
                        this.sync_history(cx);
                        this.load_timeline(cx);
                        this.sync_now(&at, cx);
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
