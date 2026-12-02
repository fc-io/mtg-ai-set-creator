//! The Settings tab ([`crate::settings_view`]) and following the settings
//! live: when `settings.toml` changes (from the tab, its TOML tab or any
//! editor), the agent and art backends are picked again if what picks
//! them changed, so the agent panel's header and the sidebar's "with …"
//! follow without a restart.

use gpui_kit::*;

use super::*;
use crate::settings::{self, Key, secrets};
use crate::settings_view::{SettingsEvent, SettingsView};

actions!(workspace, [OpenSettings]);

/// What picks a backend: when it changes, the backend is picked again.
pub(super) fn fingerprint(affects: fn(Key) -> bool, with_keys: bool) -> String {
    let mut parts: Vec<String> = Key::ALL.into_iter().filter(|key| affects(*key)).map(settings::get).collect();
    if with_keys {
        parts.extend(secrets::Secret::ALL.map(|secret| secrets::status(secret).is_some().to_string()));
    }
    parts.join("|")
}

impl Workspace {
    /// Shows the Settings tab, opening it if it isn't open.
    pub(super) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.show_existing(|tab, _| matches!(tab, TabItem::Settings(_)), window, cx) {
            return;
        }
        let item = self.new_settings(window, cx);
        self.add_tab(item, window, cx);
    }

    pub(super) fn new_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) -> TabItem {
        let root = self.root(cx);
        let view = cx.new(|cx| SettingsView::new(&root, window, cx));
        self._subscriptions.push(cx.subscribe_in(
            &view,
            window,
            |this, _, event: &SettingsEvent, window, cx| match event {
                SettingsEvent::OpenAiPrompts => this.open_ai_prompts(window, cx),
                SettingsEvent::GitHubSignIn => this.open_github_dialog(crate::github::dialog::Mode::SignIn, window, cx),
                SettingsEvent::OpenToml => match settings::ensure_file() {
                    Ok(path) => this.open_path(path, window, cx),
                    Err(err) => {
                        this.notice = Some(format!("Can't make settings.toml: {err}").into());
                        cx.notify();
                    }
                },
            },
        ));
        TabItem::Settings(view)
    }

    /// Takes in changed settings: backends picked again if what picks them
    /// changed, the overlay's default, the menus, and an open
    /// `settings.toml` tab read again.
    pub(super) fn settings_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = settings::settings_file()
            && let Some(tab) = self.card_tab_for(&path, cx)
        {
            tab.update(cx, |tab, cx| tab.reload_from_disk(window, cx));
        }
        let overlay = settings::get_bool(Key::LayoutOverlay);
        if self.overlay_default != overlay {
            self.overlay_default = overlay;
            if let Some(current) = cx.try_global::<crate::card_tab::overlay::LayoutOverlay>()
                && current.on != overlay
            {
                crate::card_tab::overlay::toggle(cx);
            }
        }
        crate::menus::refresh(cx);
        let agent = fingerprint(Key::affects_agent, false);
        if agent != self.agent_fingerprint {
            self.agent_fingerprint = agent;
            let task =
                cx.background_spawn(async { (crate::agent::choose_backend(), crate::agent::models::default_choice()) });
            cx.spawn(async move |this, cx| {
                let (backend, choice) = task.await;
                this.update(cx, |this, cx| {
                    cx.set_global(crate::agent::AgentBackendName(backend.name().to_string().into()));
                    this.agent.update(cx, |agent, cx| agent.set_backend(backend, Some(choice), cx));
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
        let art = fingerprint(Key::affects_art, true);
        if art != self.art_fingerprint {
            self.art_fingerprint = art;
            let task = cx.background_spawn(async { crate::art::choose_backend() });
            cx.spawn(async move |this, cx| {
                let backend = task.await;
                this.update(cx, |this, cx| {
                    cx.set_global(crate::card_tab::ArtBackendName(backend.name().to_string().into()));
                    cx.set_global(crate::card_tab::ArtBackendInfo::of(backend.as_ref()));
                    let takes = backend.takes_references();
                    this.art_backend = backend;
                    for tab in this.all_items() {
                        match tab {
                            TabItem::ArtStyles(view) => view.update(cx, |view, _| view.set_takes_references(takes)),
                            TabItem::Card(tab) => tab.update(cx, |tab, cx| tab.set_takes_references(takes, cx)),
                            _ => {}
                        }
                    }
                    cx.refresh_windows();
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
        cx.notify();
    }
}
