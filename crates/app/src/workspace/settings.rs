//! The Settings tab ([`crate::settings_view`]) and following the settings
//! live: when `settings.toml` changes (from the tab, its TOML tab or any
//! editor), the agent and art backends are picked again if what picks
//! them changed, so the agent panel's header and the sidebar's "with …"
//! follow without a restart.

use gpui_kit::*;

use super::*;
use crate::settings::{self, Key, secrets};
use crate::settings_view::{SettingsEvent, SettingsView};

actions!(workspace, [OpenSettings, ToggleCardNames]);

/// What picks a backend: when it changes, the backend is picked again.
pub(super) fn fingerprint(affects: fn(Key) -> bool, with_keys: bool) -> String {
    let mut parts: Vec<String> = Key::ALL.into_iter().filter(|key| affects(*key)).map(settings::get).collect();
    if with_keys {
        parts.extend(secrets::Secret::ALL.map(|secret| secrets::status(secret).is_some().to_string()));
    }
    parts.join("|")
}

impl Workspace {
    /// Says `note` in the status bar.
    pub fn say(&mut self, note: String, cx: &mut Context<Self>) {
        self.notice = Some(note.into());
        cx.notify();
    }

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

    /// View ▸ Show Card Names in English (or in the set's language):
    /// switches the setting ([`crate::card_names::toggle`]).
    pub(super) fn toggle_card_names(&mut self, _: &ToggleCardNames, _: &mut Window, cx: &mut Context<Self>) {
        if let Err(err) = crate::card_names::toggle(cx) {
            self.notice = Some(format!("Couldn't change the card names: {err:#}").into());
            cx.notify();
        }
    }

    /// Card names switched language ([`crate::card_names`]): the set's
    /// views work out their lists again, and lore pages their cards.
    fn card_names_changed(&mut self, cx: &mut Context<Self>) {
        if let Some((set_cards, _)) = &self.set_cards {
            set_cards.update(cx, |_, cx| cx.notify());
        }
        let lore_pages: Vec<Entity<crate::card_tab::CardTab>> = self
            .all_items()
            .filter_map(|tab| match tab {
                TabItem::Card(tab) if tab.read(cx).lore_follows_cards(cx) => Some(tab.clone()),
                _ => None,
            })
            .collect();
        for tab in lore_pages {
            tab.update(cx, |tab, cx| tab.refresh_lore(cx));
        }
        cx.refresh_windows();
    }

    /// Takes in changed settings: backends picked again if what picks them
    /// changed, the overlay's default, card names, the menus, and an open
    /// `settings.toml` tab read again.
    pub(super) fn settings_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = settings::settings_file()
            && let Some(tab) = self.card_tab_for(&path, cx)
        {
            tab.update(cx, |tab, cx| tab.reload_from_disk(window, cx));
        }
        let english = crate::card_names::in_english();
        if self.names_in_english != english {
            self.names_in_english = english;
            self.card_names_changed(cx);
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
                this.update(cx, |this, cx| this.use_agent_backend(backend, Some(choice), cx)).ok();
            })
            .detach();
        }
        // The keys too, off the window's thread: a Keychain read can hang.
        let art = cx.background_spawn(async { fingerprint(Key::affects_art, true) });
        cx.spawn(async move |this, cx| {
            let art = art.await;
            this.update(cx, |this, cx| {
                // Changed, or changed while the first pick read them.
                if this.art_fingerprint.as_ref() != Some(&art) {
                    this.art_fingerprint = Some(art);
                    this.pick_art_backend(cx);
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Makes `backend` the agent's, picked again after a settings change:
    /// named in the app's globals (what [`crate::ai_gate`] reads), told to
    /// the agent panel, and every window drawn again.
    pub(super) fn use_agent_backend(
        &mut self,
        backend: Arc<dyn crate::agent::AgentBackend>,
        choice: Option<crate::agent::models::Choice>,
        cx: &mut Context<Self>,
    ) {
        cx.set_global(crate::agent::AgentBackendName(backend.name().to_string().into()));
        self.agent.update(cx, |agent, cx| agent.set_backend(backend, choice, cx));
        // Every view drawing an AI action reads the name: the set's views
        // in a tab are drawn from their caches until told.
        cx.refresh_windows();
        cx.notify();
    }

    /// Picks the art backend from the settings in the background (it asks
    /// the CLIs: a quarter of a second, which opening a window shouldn't
    /// wait for), then names it in the app's globals and tells the card
    /// tabs. Until then the window draws with a stand-in that waits for the
    /// pick if it's asked to draw ([`crate::art::deferred`]). A backend set
    /// since (a newer pick, a test's) stays.
    pub(super) fn pick_art_backend(&mut self, cx: &mut Context<Self>) {
        let standin = Arc::new(crate::art::deferred::Deferred::new(crate::art::choose_backend));
        self.art_backend = standin.clone();
        // What the pick read (the settings and keys), for settings changes.
        let task = cx.background_spawn({
            let standin = standin.clone();
            async move { (fingerprint(Key::affects_art, true), standin.pick()) }
        });
        cx.spawn(async move |this, cx| {
            let (read, backend) = task.await;
            this.update(cx, |this, cx| {
                this.art_fingerprint.get_or_insert(read);
                if !std::ptr::addr_eq(Arc::as_ptr(&this.art_backend), Arc::as_ptr(&standin)) {
                    return;
                }
                cx.set_global(crate::card_tab::ArtBackendName(backend.name().to_string().into()));
                cx.set_global(crate::card_tab::ArtBackendInfo::of(backend.as_ref()));
                let takes = backend.takes_references();
                this.art_backend = backend.clone();
                // Discover alternatives without delaying this pick or asking
                // for CLI and Keychain access each time a card opens.
                let providers = cx.background_spawn(async { crate::art::symbol_model::Provider::connected() });
                cx.spawn(async move |this, cx| {
                    let providers = providers.await;
                    this.update(cx, |this, cx| {
                        if Arc::ptr_eq(&this.art_backend, &backend) {
                            cx.set_global(crate::card_tab::ArtProviders(providers));
                            cx.refresh_windows();
                        }
                    })
                    .ok();
                })
                .detach();
                for tab in this.all_items() {
                    if let TabItem::Card(tab) = tab {
                        tab.update(cx, |tab, cx| tab.set_takes_references(takes, cx));
                    }
                }
                cx.refresh_windows();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
