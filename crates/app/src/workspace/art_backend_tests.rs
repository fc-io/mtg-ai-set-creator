//! The art backend a window draws with: picked from the settings when the
//! window opens, named in the app's globals (what the card sidebar, Settings
//! and the AI gate read), told to every card tab, and not replaced once
//! something else has set it.

use std::sync::Arc;

use gpui_kit::{AppContext as _, TestAppContext};

use super::TabItem;
use super::tests::{NoArt, card, workspace};

/// A backend that takes a style's reference images, unlike the
/// placeholder the tests pick.
struct ReferenceArt;

impl crate::art::ArtBackend for ReferenceArt {
    fn name(&self) -> &str {
        "Reference art"
    }

    fn generate(
        &self,
        _: crate::art::ArtRequest,
    ) -> futures::future::BoxFuture<'static, anyhow::Result<crate::art::Generated>> {
        Box::pin(futures::future::pending())
    }

    fn takes_references(&self) -> bool {
        true
    }
}

#[gpui_kit::test]
fn the_window_picks_its_art_backend_and_names_it(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    let placeholder = crate::art::placeholder::NAME;
    workspace.read_with(cx, |this, cx| {
        assert_eq!(this.art_backend.name(), placeholder);
        assert_eq!(
            cx.try_global::<crate::card_tab::ArtBackendName>().map(|n| n.0.to_string()).as_deref(),
            Some(placeholder)
        );
        assert!(cx.try_global::<crate::card_tab::ArtBackendInfo>().is_some());
    });
    // A card tab is told whether the backend takes references (the
    // placeholder doesn't).
    let path = card(&workspace, "alpha", cx);
    workspace.update_in(cx, |this, window, cx| this.open_path(path, window, cx));
    cx.run_until_parked();
    let takes = workspace.read_with(cx, |this, cx| {
        this.all_items()
            .find_map(|item| match item {
                TabItem::Card(tab) => Some(tab.read(cx).takes_references()),
                _ => None,
            })
            .unwrap()
    });
    assert!(!takes);
}

#[gpui_kit::test]
fn a_backend_set_after_the_window_opens_stays(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    workspace.update(cx, |this, _| this.art_backend = Arc::new(NoArt));
    cx.run_until_parked();
    cx.executor().advance_clock(std::time::Duration::from_secs(5));
    cx.run_until_parked();
    workspace.read_with(cx, |this, _| assert_eq!(this.art_backend.name(), "No art"));
    // A tab opened now asks this one.
    workspace.update(cx, |this, _| this.art_backend = Arc::new(ReferenceArt));
    let path = card(&workspace, "alpha", cx);
    workspace.update_in(cx, |this, window, cx| this.open_path(path, window, cx));
    cx.run_until_parked();
    let takes = workspace.read_with(cx, |this, cx| {
        this.all_items().find_map(|item| match item {
            TabItem::Card(tab) => Some(tab.read(cx).takes_references()),
            _ => None,
        })
    });
    assert_eq!(takes, Some(true));
    workspace.read_with(cx, |this, _| assert_eq!(this.art_backend.name(), "Reference art"));
}

/// Set when [`picked_by_hand`] runs.
static PICKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn picked_by_hand() -> Arc<dyn crate::art::ArtBackend> {
    PICKED.store(true, std::sync::atomic::Ordering::SeqCst);
    Arc::new(NoArt)
}

/// Opening a set and its cards' tabs never needs the art backend: a pick
/// still on its way (the Codex CLI asked, a quarter of a second) holds up
/// nothing. Asking it anything that waits for the pick (its name, how long
/// an image takes) on the way would run the chooser here.
#[gpui_kit::test]
fn opening_a_set_and_its_tabs_waits_for_no_art_backend(cx: &mut TestAppContext) {
    let (workspace, cx, dir) = workspace(&["alpha", "beta"], cx);
    workspace.update(cx, |this, _| this.art_backend = Arc::new(crate::art::deferred::Deferred::new(picked_by_hand)));
    let root = dir.path().to_path_buf();
    workspace.update_in(cx, |this, window, cx| {
        this.open_project(root, window, cx);
        // No file watcher: its thread would wake the test's scheduler.
        this._watcher = None;
        this._watch_task = None;
    });
    cx.run_until_parked();
    for name in ["alpha", "beta"] {
        let path = card(&workspace, name, cx);
        workspace.update_in(cx, |this, window, cx| this.open_path(path, window, cx));
        cx.run_until_parked();
    }
    assert!(!PICKED.load(std::sync::atomic::Ordering::SeqCst), "something waited for the art backend's pick");
    // Something that draws does wait for it.
    workspace.read_with(cx, |this, _| assert_eq!(this.art_backend.name(), "No art"));
    assert!(PICKED.load(std::sync::atomic::Ordering::SeqCst));
}

/// Opening the window reads no key on its thread: a Keychain that hangs
/// (it did on a test machine) would freeze the window before its first
/// frame. The keys are read with the art backend's pick, in the
/// background, and what they were is kept for settings changes.
#[gpui_kit::test]
fn opening_the_window_reads_no_key_on_its_thread(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
    });
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("set.toml"), "name = \"Test\"\n").unwrap();
    std::fs::create_dir(dir.path().join("card")).unwrap();
    let root = dir.path().to_path_buf();
    let lookups = || crate::settings::secrets::LOOKUPS.with(std::cell::Cell::get);
    let mut read = None;
    let mut workspace = None;
    let window = cx.add_window(|window, cx| {
        let backend: Arc<dyn crate::agent::AgentBackend> = Arc::new(crate::agent::stub::StubBackend);
        let before = lookups();
        let view = cx.new(|cx| {
            let mut this = super::Workspace::new(root, backend, window, cx);
            this._watcher = None;
            this._watch_task = None;
            this
        });
        read = Some(lookups() - before);
        workspace = Some(view.clone());
        gpui_kit::base::Root::new(view, window, cx)
    });
    assert_eq!(read, Some(0), "keys read while the window opened");
    let cx = gpui_kit::VisualTestContext::from_window(window.into(), cx).into_mut();
    cx.run_until_parked();
    let kept = workspace.unwrap().read_with(cx, |this, _| this.art_fingerprint.clone());
    assert_eq!(kept, Some(super::settings::fingerprint(crate::settings::Key::affects_art, true)));
}
