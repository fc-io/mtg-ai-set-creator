//! Automatic updates with Velopack (`docs/production-builds.md`,
//! "Automatic updates"): an app installed by the installer (the Windows
//! `Setup.exe`, or the macOS app from its Velopack package) looks for a
//! newer release at launch and every 6 hours, downloads it in the
//! background and installs it when the app quits, after every tab is
//! written. It never restarts by itself: the status bar's "Update ready"
//! offers a restart, which reopens the same set.
//!
//! On Linux the AppImage is Velopack's (the `linux` and `linux-arm64`
//! channels); the `.deb` and `.rpm` update with the system instead.
//!
//! Off in a build without the switch ([`feed::enabled_at_build`]) and in an
//! app not installed through Velopack (`cargo run`, the zip, a dev build, a
//! Linux package).

pub mod cli;
pub mod feed;
mod view;

use std::time::Duration;

use gpui_kit::*;
use velopack::{UpdateCheck, UpdateInfo, UpdateManager, UpdateOptions, VelopackAsset, locator, sources::NoneSource};

pub use feed::{DEFAULT_REPO, Off};
pub use view::status_item;

use crate::settings::{self, Key};
use feed::Source;

actions!(updates, [CheckForUpdates]);

/// How often a running app looks again.
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);

/// Velopack's startup hook: the first thing `main` runs. When the
/// installer or the updater starts the app with one of its hooks, it does
/// what that asks and exits. Pending updates are left for the next quit:
/// a launch doesn't restart into one.
pub fn startup_hook() {
    velopack::VelopackApp::build().set_auto_apply_on_startup(false).run();
}

/// The channel the Settings start on: a beta build's is beta.
pub fn default_channel() -> &'static str {
    match crate::build_info::current().channel() {
        crate::build_info::Channel::Beta => "beta",
        _ => "stable",
    }
}

/// The installed app's Velopack channel (`osx-stable`, …), or `None`
/// when the app wasn't installed by the installer.
fn installed_channel() -> Option<String> {
    static CHANNEL: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    CHANNEL
        .get_or_init(|| {
            locator::auto_locate_app_manifest(locator::LocationContext::FromCurrentExe)
                .ok()
                .map(|locator| locator.get_manifest_channel())
        })
        .clone()
}

/// Where updates come from, or why there are none.
pub fn gate() -> Result<Source, Off> {
    if installed_channel().is_none() {
        let packaged =
            cfg!(target_os = "linux") && std::env::current_exe().is_ok_and(|exe| feed::managed_by_package(&exe));
        return Err(if packaged { Off::PackageManager } else { Off::NotInstalled });
    }
    feed::source(
        feed::enabled_at_build(),
        settings::update_feed().as_deref(),
        &settings::get(Key::UpdateRepo),
        settings::update_token(),
    )
}

/// Whether this app updates itself (Help ▸ Check for Updates… shows).
pub fn active() -> bool {
    gate().is_ok()
}

/// What About and `--version` say about updates, without a window.
pub fn describe_gate() -> String {
    match gate() {
        Err(off) => off.describe().to_string(),
        Ok(source) => format!("updates on, {} channel, {}", settings::get(Key::UpdateChannel), source_label(&source)),
    }
}

fn source_label(source: &Source) -> String {
    match source {
        Source::GitHub { repo, .. } => format!("from {repo}"),
        Source::Folder(path) => format!("from the folder {}", path.display()),
        Source::Url(url) => format!("from {url}"),
    }
}

/// Where an update is.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Status {
    #[default]
    Idle,
    Checking,
    UpToDate,
    /// Newer, not downloaded (installing automatically is off).
    Available(String),
    Downloading(String),
    /// Downloaded: installs when the app quits.
    Ready(String),
    Failed(String),
}

/// A newer release, and the channel it was found in.
#[derive(Clone, Debug)]
struct Found {
    channel: String,
    info: UpdateInfo,
}

impl Found {
    fn version(&self) -> &str {
        &self.info.TargetFullRelease.Version
    }
}

#[derive(Default)]
struct Updates {
    status: Status,
    found: Option<Found>,
    /// The downloaded package, applied on quit.
    ready: Option<VelopackAsset>,
    /// Restart into the update, with these arguments (the set to reopen).
    restart: Option<Vec<String>>,
}

impl Global for Updates {}

/// This session's status.
pub fn status(cx: &App) -> Status {
    cx.try_global::<Updates>().map(|updates| updates.status.clone()).unwrap_or_default()
}

/// What About says: the gate, and how far this session got.
pub fn describe(cx: &App) -> String {
    let gate = describe_gate();
    let now = match status(cx) {
        Status::Idle | Status::Checking => return gate,
        Status::UpToDate => "up to date".to_string(),
        Status::Available(version) => format!("v{version} is out"),
        Status::Downloading(version) => format!("downloading v{version}"),
        Status::Ready(version) => format!("v{version} ready, installs on restart"),
        Status::Failed(err) => format!("the last check failed: {err}"),
    };
    format!("{gate}; {now}")
}

/// Starts looking for updates (at launch, then every 6 hours), and
/// installs a downloaded one when the app quits.
pub fn init(cx: &mut App) {
    cx.set_global(Updates::default());
    cx.on_action(|_: &CheckForUpdates, cx| view::check_by_hand(cx));
    // The workspaces write their tabs as the app quits; the updater
    // waits for the process to end before it replaces the app.
    cx.on_app_quit(|cx| {
        apply_on_quit(cx);
        async {}
    })
    .detach();
    if gate().is_err() {
        return;
    }
    if let Some(asset) = manager(&Source::Url(String::new()), None).ok().and_then(|m| m.get_update_pending_restart()) {
        let version = asset.Version.clone();
        cx.update_global::<Updates, _>(|updates, _| {
            updates.ready = Some(asset);
            updates.status = Status::Ready(version);
        });
    }
    cx.spawn(async move |cx| {
        loop {
            check(cx).await;
            cx.background_executor().timer(EVERY).await;
        }
    })
    .detach();
}

fn set_status(status: Status, cx: &mut App) {
    cx.update_global::<Updates, _>(|updates, _| updates.status = status);
    cx.refresh_windows();
}

/// Looks for a newer release and, when installing automatically is on,
/// downloads it. Returns what it found out.
async fn check(cx: &mut AsyncApp) -> Status {
    let busy = cx.update(|cx| matches!(status(cx), Status::Checking | Status::Downloading(_) | Status::Ready(_)));
    let Ok(source) = gate() else { return status_of(cx) };
    if busy {
        return status_of(cx);
    }
    cx.update(|cx| set_status(Status::Checking, cx));
    let platform = feed::platform(std::env::consts::OS, std::env::consts::ARCH);
    let channels = feed::channels(platform, &settings::get(Key::UpdateChannel));
    let installed = installed_channel().unwrap_or_default();
    let found = {
        let source = source.clone();
        cx.background_spawn(async move { find(&source, &channels, &installed) }).await
    };
    let found = match found {
        Ok(Some(found)) => found,
        Ok(None) => return finish(Status::UpToDate, cx),
        Err(err) => return finish(Status::Failed(err), cx),
    };
    let version = found.version().to_string();
    cx.update(|cx| cx.update_global::<Updates, _>(|updates, _| updates.found = Some(found.clone())));
    if !settings::get_bool(Key::AutoUpdate) {
        return finish(Status::Available(version), cx);
    }
    download(source, found, cx).await
}

fn status_of(cx: &mut AsyncApp) -> Status {
    cx.update(|cx| status(cx))
}

fn finish(status: Status, cx: &mut AsyncApp) -> Status {
    cx.update(|cx| set_status(status.clone(), cx));
    status
}

/// Downloads `found` in the background; then it is ready.
async fn download(source: Source, found: Found, cx: &mut AsyncApp) -> Status {
    let version = found.version().to_string();
    cx.update(|cx| set_status(Status::Downloading(version.clone()), cx));
    let installed = installed_channel().unwrap_or_default();
    let done = cx
        .background_spawn(async move {
            let manager = manager(&source, Some((&found.channel, found.channel == installed)))?;
            manager.download_updates(&found.info, None).map_err(|err| err.to_string())?;
            Ok::<_, String>(found.info.TargetFullRelease)
        })
        .await;
    match done {
        Ok(asset) => {
            cx.update(|cx| cx.update_global::<Updates, _>(|updates, _| updates.ready = Some(asset)));
            finish(Status::Ready(version), cx)
        }
        Err(err) => finish(Status::Failed(err), cx),
    }
}

/// The newest release in `channels` newer than this app, if any. Only the
/// first (chosen) channel has to be there: a feed without the others (a
/// folder with only beta's) is fine.
fn find(source: &Source, channels: &[String], installed: &str) -> Result<Option<Found>, String> {
    let mut best: Option<(semver::Version, Found)> = None;
    for (i, channel) in channels.iter().enumerate() {
        let checked = manager(source, Some((channel, channel == installed)))
            .and_then(|manager| manager.check_for_updates().map_err(|err| err.to_string()));
        let info = match checked {
            Ok(UpdateCheck::UpdateAvailable(info)) => info,
            Ok(_) => continue,
            Err(err) if i == 0 => return Err(err),
            Err(_) => continue,
        };
        let Ok(version) = semver::Version::parse(&info.TargetFullRelease.Version) else { continue };
        if best.as_ref().is_none_or(|(newest, _)| version > *newest) {
            best = Some((version, Found { channel: channel.clone(), info: *info }));
        }
    }
    Ok(best.map(|(_, found)| found))
}

/// An update manager for `source`, looking in `channel`; deltas only
/// within the installed channel (`same`), whose packages they patch.
fn manager(source: &Source, channel: Option<(&str, bool)>) -> Result<UpdateManager, String> {
    let options = channel.map(|(channel, same)| UpdateOptions {
        ExplicitChannel: Some(channel.to_string()),
        MaximumDeltasBeforeFallback: if same { 0 } else { -1 },
        AllowVersionDowngrade: false,
    });
    let beta = channel.is_some_and(|(channel, _)| channel.ends_with("-beta"));
    let made = match source {
        Source::GitHub { repo, token } if feed::is_github_repo(repo) => {
            UpdateManager::new(velopack::sources::GithubSource::new(repo, token.clone(), beta), options, None)
        }
        Source::GitHub { repo, .. } => return Err(format!("{repo} isn't a GitHub repository's address")),
        Source::Folder(path) => UpdateManager::new(velopack::sources::FileSource::new(path), options, None),
        Source::Url(url) if url.is_empty() => UpdateManager::new(NoneSource {}, options, None),
        Source::Url(url) => UpdateManager::new(velopack::sources::HttpSource::new(url), options, None),
    };
    made.map_err(|err| err.to_string())
}

/// Whether Velopack's updater can install without asking anyone: this
/// user can write the app (the `.app` bundle on macOS, the install folder
/// on Windows) and the folder it is in (the AppImage's on Linux). A macOS
/// install "for all users" is root's: silent, the updater would give up
/// ("Not allowed to ask for elevated permissions") at every quit; not
/// silent, it asks for an administrator's password once per update.
fn silent_install() -> bool {
    let Ok(locator) = locator::auto_locate_app_manifest(locator::LocationContext::FromCurrentExe) else {
        return true;
    };
    #[cfg(target_os = "linux")]
    let root = locator.get_appimage_path();
    #[cfg(not(target_os = "linux"))]
    let root = locator.get_root_dir();
    let dirs = [root.parent().map(std::path::Path::to_path_buf), root.is_dir().then(|| root.clone())];
    dirs.into_iter().flatten().all(|dir| writable(&dir))
}

/// Whether this user can make a file in `dir` (permissions alone don't
/// say: an admin may write `/Applications` but not a root-owned bundle in it).
fn writable(dir: &std::path::Path) -> bool {
    let probe = dir.join(format!(".mtg-update-probe-{}", std::process::id()));
    let made = std::fs::File::create(&probe).is_ok();
    if made {
        std::fs::remove_file(&probe).ok();
    }
    made
}

/// Restarts into the downloaded update, reopening the set at `root`
/// (the tabs are written as the app quits).
pub fn restart_now(root: &std::path::Path, cx: &mut App) {
    cx.update_global::<Updates, _>(|updates, _| updates.restart = Some(vec![root.display().to_string()]));
    cx.quit();
}

/// Hands a downloaded update to Velopack's updater, which installs it
/// once this process has ended (and starts the app again, if asked).
fn apply_on_quit(cx: &mut App) {
    let Some(updates) = cx.try_global::<Updates>() else { return };
    let Some(asset) = updates.ready.clone() else { return };
    let restart = updates.restart.clone();
    let applied = manager(&Source::Url(String::new()), None).and_then(|manager| {
        let args = restart.clone().unwrap_or_default();
        manager
            .wait_exit_then_apply_updates(&asset, silent_install(), restart.is_some(), args)
            .map_err(|err| err.to_string())
    });
    if let Err(err) = applied {
        eprintln!("mtg-ai-set-creator: couldn't install the update {}: {err}", asset.Version);
    }
}
