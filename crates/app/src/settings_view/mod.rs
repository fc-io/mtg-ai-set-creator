//! The Settings tab (⌘, or the app menu's Settings…), after Zed's: the
//! [`crate::settings`] in sections, each change written to `settings.toml`
//! at once and applied live (the workspace observes
//! [`SettingsChanged`](crate::settings::watch::SettingsChanged)), with what
//! is installed checked inline ([`crate::settings::detect`]) and API keys
//! stored in the Keychain ([`crate::settings::secrets`]). [`render`] draws it.

mod render;

use std::path::PathBuf;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;

use crate::settings::detect::{self, Report};
use crate::settings::secrets::{self, KeySource, Secret};
use crate::settings::{self, Key, Kind, watch};

/// The tab's path: no file, a name of its own in `.mtg/`.
pub const TAB_FILE: &str = ".mtg/settings";

pub enum SettingsEvent {
    /// Open `settings.toml` in a text tab.
    OpenToml,
    /// Open the GitHub dialog to sign in.
    GitHubSignIn,
    /// Open the AI Prompts page.
    OpenAiPrompts,
}

pub struct SettingsView {
    path: PathBuf,
    /// The text fields, by key.
    inputs: Vec<(Key, Entity<InputState>)>,
    /// A field to paste each API key into.
    secret_inputs: Vec<(Secret, Entity<InputState>)>,
    /// Where each key is, once looked up.
    key_status: Vec<(Secret, Option<KeySource>)>,
    report: Report,
    /// The agent backends' models, for the model rows' lists.
    models: Option<crate::agent::models::Available>,
    /// Model rows showing their field for any id (after "Custom…").
    custom_models: std::collections::HashSet<Key>,
    checking: bool,
    /// The last write's error.
    error: Option<String>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<SettingsEvent> for SettingsView {}

impl SettingsView {
    pub fn new(root: &std::path::Path, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut subscriptions = Vec::new();
        let inputs: Vec<_> = Key::ALL
            .into_iter()
            .filter(|key| matches!(key.kind(), Kind::Text | Kind::Path | Kind::Model(_)))
            .map(|key| {
                let placeholder = match key.default() {
                    "" if key == Key::GitHubClientId => "Not set: sign in with a pasted token".to_string(),
                    "" if key.kind() == Kind::Path => "Look for it".to_string(),
                    "" => "The CLI's default".to_string(),
                    default => default.to_string(),
                };
                let value = settings::current().get(key).unwrap_or_default().to_string();
                let input = cx.new(|cx| {
                    let mut state = InputState::new(window, cx).placeholder(placeholder);
                    state.set_value(value, window, cx);
                    state
                });
                subscriptions.push(cx.subscribe_in(&input, window, move |this, input, event: &InputEvent, _, cx| {
                    if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                        let value = input.read(cx).value().to_string();
                        this.write(key, &value, cx);
                    }
                }));
                (key, input)
            })
            .collect();
        let secret_inputs = Secret::ALL
            .into_iter()
            .map(|secret| {
                let input = cx.new(|cx| InputState::new(window, cx).placeholder("Paste a key").masked(true));
                subscriptions.push(cx.subscribe_in(&input, window, move |this, _, event: &InputEvent, window, cx| {
                    if let InputEvent::PressEnter { .. } = event {
                        this.save_secret(secret, window, cx);
                    }
                }));
                (secret, input)
            })
            .collect();
        subscriptions.push(
            cx.observe_global_in::<watch::SettingsChanged>(window, |this, window, cx| {
                this.settings_changed(window, cx)
            }),
        );
        let mut view = Self {
            path: root.join(TAB_FILE),
            inputs,
            secret_inputs,
            key_status: Vec::new(),
            report: Report::default(),
            models: crate::agent::models::cached(),
            custom_models: Default::default(),
            checking: false,
            error: None,
            _subscriptions: subscriptions,
        };
        view.check(cx);
        view
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    /// Looks again for the CLIs, mflux and the keys, in the background.
    pub fn check(&mut self, cx: &mut Context<Self>) {
        if self.checking {
            return;
        }
        self.checking = true;
        cx.notify();
        let task = cx.background_spawn(async move {
            let status: Vec<_> = Secret::ALL.into_iter().map(|secret| (secret, secrets::status(secret))).collect();
            (detect::detect(), status, crate::agent::models::detect())
        });
        cx.spawn(async move |this, cx| {
            let (report, status, models) = task.await;
            this.update(cx, |this, cx| {
                this.report = report;
                this.key_status = status;
                this.models = Some(models);
                this.checking = false;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Fields follow the file (edited elsewhere), unless being typed in.
    fn settings_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = settings::current();
        for (key, input) in &self.inputs {
            let value = current.get(*key).unwrap_or_default().to_string();
            if input.read(cx).focus_handle(cx).is_focused(window) || input.read(cx).value() == value.as_str() {
                continue;
            }
            input.update(cx, |input, cx| input.set_value(value, window, cx));
        }
        cx.notify();
    }

    /// Writes `key`: an empty value or the default takes it out of the
    /// file.
    fn write(&mut self, key: Key, value: &str, cx: &mut Context<Self>) {
        self.custom_models.remove(&key);
        let value = value.trim();
        let value = (!value.is_empty() && value != key.default()).then_some(value);
        if settings::current().get(key) == value {
            return;
        }
        self.error = settings::set(key, value).err().map(|err| err.to_string());
        watch::changed(cx);
        cx.notify();
    }

    /// Stores the pasted key, in the background (the Keychain may ask).
    fn save_secret(&mut self, secret: Secret, window: &mut Window, cx: &mut Context<Self>) {
        let Some(input) = self.secret_input(secret) else { return };
        let value = input.read(cx).value().trim().to_string();
        if value.is_empty() {
            self.error = Some(format!("Paste the {} first", secret.label()));
            cx.notify();
            return;
        }
        input.update(cx, |input, cx| input.set_value("", window, cx));
        self.store_secret(secret, Some(value), cx);
    }

    fn store_secret(&mut self, secret: Secret, value: Option<String>, cx: &mut Context<Self>) {
        let task = cx.background_spawn(async move { secrets::set(secret, value.as_deref()) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.error = result.err().map(|err| format!("Couldn't store the {}: {err}", secret.label()));
                this.check(cx);
                watch::changed(cx);
            })
            .ok();
        })
        .detach();
    }

    fn input(&self, key: Key) -> Option<&Entity<InputState>> {
        self.inputs.iter().find(|(k, _)| *k == key).map(|(_, input)| input)
    }

    fn secret_input(&self, secret: Secret) -> Option<Entity<InputState>> {
        self.secret_inputs.iter().find(|(s, _)| *s == secret).map(|(_, input)| input.clone())
    }

    fn status(&self, secret: Secret) -> Option<Option<KeySource>> {
        self.key_status.iter().find(|(s, _)| *s == secret).map(|(_, status)| *status)
    }
}
