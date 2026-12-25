//! Following `settings.toml`: edits from the Settings tab, its TOML tab or
//! any editor are read again and announced through the [`SettingsChanged`]
//! global, which the windows observe to switch backends live.

use std::time::Duration;

use futures::StreamExt as _;
use gpui_kit::*;
use notify::Watcher as _;

/// Bumped each time the settings change; observe it with
/// `cx.observe_global::<SettingsChanged>`.
#[derive(Default)]
pub struct SettingsChanged {
    pub generation: u64,
}

impl Global for SettingsChanged {}

/// Keeps the watcher alive.
struct SettingsWatcher(#[allow(dead_code)] Option<notify::RecommendedWatcher>);

impl Global for SettingsWatcher {}

/// Watches the settings file's folder (the file itself is replaced on
/// each atomic write) and moves any keys from the old keys file into the
/// Keychain.
pub fn init(cx: &mut App) {
    cx.set_global(SettingsChanged::default());
    super::links::apply();
    cx.background_spawn(async {
        let moved = super::secrets::migrate();
        if !moved.is_empty() {
            eprintln!("mtg-ai-set-creator: moved {} from keys.env into the Keychain", moved.join(", "));
        }
    })
    .detach();
    let Some(file) = super::settings_file() else { return };
    let Some(dir) = file.parent().map(|dir| dir.to_path_buf()) else { return };
    let _ = std::fs::create_dir_all(&dir);
    let (tx, mut rx) = futures::channel::mpsc::unbounded::<()>();
    let name = file.file_name().map(|name| name.to_os_string());
    let watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let Ok(event) = event else { return };
        if matches!(event.kind, notify::EventKind::Access(_)) {
            return;
        }
        if event.paths.iter().any(|path| path.file_name().map(|n| n.to_os_string()) == name) {
            tx.unbounded_send(()).ok();
        }
    })
    .and_then(|mut watcher| watcher.watch(&dir, notify::RecursiveMode::NonRecursive).map(|_| watcher));
    let watcher = match watcher {
        Ok(watcher) => Some(watcher),
        Err(err) => {
            eprintln!("mtg-ai-set-creator: can't watch {}: {err}", dir.display());
            None
        }
    };
    cx.set_global(SettingsWatcher(watcher));
    cx.spawn(async move |cx| {
        while rx.next().await.is_some() {
            cx.background_executor().timer(Duration::from_millis(100)).await;
            while rx.try_recv().is_ok() {}
            super::links::apply();
            if super::reload() {
                cx.update(changed);
            }
        }
    })
    .detach();
}

/// Tells the windows the settings changed (after [`super::set`]).
pub fn changed(cx: &mut App) {
    if cx.has_global::<SettingsChanged>() {
        cx.update_global::<SettingsChanged, _>(|changed, _| changed.generation += 1);
    }
}
