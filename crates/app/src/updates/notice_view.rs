//! What a copy that doesn't update itself shows ([`super::notice`]): the
//! check behind the status bar's "vX.Y.Z is available", its dialog (the
//! installer, or the package manager's way, and the release notes), and
//! the one offer to install the copy that keeps itself up to date.

use gpui_kit::*;

use super::feed::{CopyKind, Source};
use super::notice::{self, Release};
use super::{Status, Updates};
use crate::settings::{self, Key};

/// Looks for the newest release in this copy's channels; never downloads.
pub(super) async fn check(source: Source, copy: CopyKind, cx: &mut AsyncApp) -> Status {
    if cx.update(|cx| super::status(cx) == Status::Checking) {
        return super::status_of(cx);
    }
    cx.update(|cx| super::set_status(Status::Checking, cx));
    let platform = (std::env::consts::OS, std::env::consts::ARCH);
    let channels =
        super::feed::channels(super::feed::platform(platform.0, platform.1), &settings::get(Key::UpdateChannel));
    let current = notice::running_version();
    let found = cx.background_spawn(async move { notice::look(&source, &channels, &current, platform, copy) }).await;
    let status = match found {
        Ok(Some(release)) => {
            let status = if release.newer { Status::Out(release.version.clone()) } else { Status::UpToDate };
            cx.update(|cx| cx.update_global::<Updates, _>(|updates, _| updates.release = Some(release)));
            status
        }
        Ok(None) => Status::UpToDate,
        Err(err) => Status::Failed(err),
    };
    super::finish(status, cx)
}

fn release(cx: &App) -> Option<Release> {
    cx.try_global::<Updates>().and_then(|updates| updates.release.clone())
}

/// The status bar's tooltip for "vX.Y.Z is available".
pub(super) fn tip() -> &'static str {
    match super::mode() {
        Ok(super::Mode::Notify(_, CopyKind::Package)) => {
            "A new version is out. Click to download its package or read the release notes"
        }
        _ => "A new version is out. Click to download its installer or read the release notes",
    }
}

/// "vX.Y.Z is available": the installer (or the package and the
/// command that installs it), the release notes, or later.
pub(super) fn show(window: &mut Window, cx: &mut App) {
    let Some(release) = release(cx) else { return };
    let current = notice::running_version();
    let (detail, download) = match &release.package {
        Some(package) => (
            format!(
                "You have v{current}. Update with your package manager: download the new .{ext}, then, in the folder \
                 it downloaded to, run:\n\n{}",
                package.command,
                ext = package.kind.extension()
            ),
            Some((format!("Download .{}", package.kind.extension()), package.url.clone())),
        ),
        None => (
            format!(
                "You have v{current}. This copy doesn't update itself: download the installer to get the new version."
            ),
            release.installer.clone().map(|url| ("Download Installer".to_string(), url)),
        ),
    };
    let mut answers: Vec<(String, Option<String>)> = Vec::new();
    answers.extend(download.map(|(label, url)| (label, Some(url))));
    answers.extend(release.page.clone().map(|url| ("Release Notes".to_string(), Some(url))));
    answers.push(("Later".into(), None));
    let labels: Vec<&str> = answers.iter().map(|(label, _)| label.as_str()).collect();
    let answer = window.prompt(
        PromptLevel::Info,
        &format!("{} v{} is available", crate::SHORT_APP_NAME, release.version),
        Some(&detail),
        &labels,
        cx,
    );
    cx.spawn(async move |cx| {
        let Ok(i) = answer.await else { return };
        if let Some((_, Some(url))) = answers.get(i) {
            let url = url.clone();
            cx.update(|cx| cx.open_url(&url));
        }
    })
    .detach();
}

/// Help ▸ Check for Updates… in a copy that doesn't update itself.
pub(super) fn check_by_hand(source: Source, copy: CopyKind, cx: &mut App) {
    cx.spawn(async move |cx| {
        // A failed or finished check may look again.
        cx.update(|cx| super::set_status(Status::Idle, cx));
        let status = check(source, copy, cx).await;
        cx.update(|cx| {
            let current = notice::running_version();
            match status {
                Status::Out(_) => {
                    with_window(cx, show);
                }
                Status::Failed(err) => super::view::tell("Couldn't check for updates", err, cx),
                Status::Checking => super::view::tell("Still checking", "Try again in a moment.".into(), cx),
                _ => super::view::tell(
                    "You have the newest version",
                    format!("Version {current} is the newest in the {} channel.", settings::get(Key::UpdateChannel)),
                    cx,
                ),
            }
        });
    })
    .detach();
}

/// Once a session, in a zip, `.dmg` or tarball copy (never a package's or
/// a dev build's), after the first check: offers the installer, unless
/// the user said "Don't Ask Again" (Settings ▸ Updates ▸ Offer the installer).
pub(super) fn offer_installer(cx: &mut App) {
    if !settings::get_bool(Key::OfferInstaller)
        || crate::build_info::current().channel() == crate::build_info::Channel::Dev
        || cx.try_global::<Updates>().is_none_or(|updates| updates.offered)
    {
        return;
    }
    let Some(installer) = release(cx).and_then(|release| release.installer) else { return };
    cx.update_global::<Updates, _>(|updates, _| updates.offered = true);
    with_window(cx, move |window, cx| {
        let answer = window.prompt(
            PromptLevel::Info,
            OFFER_TITLE,
            Some(OFFER_DETAIL),
            &["Install", "Not Now", "Don't Ask Again"],
            cx,
        );
        cx.spawn(async move |cx| match answer.await {
            Ok(0) => cx.update(|cx| cx.open_url(&installer)),
            Ok(2) => {
                if let Err(err) = settings::set(Key::OfferInstaller, Some("false")) {
                    eprintln!("mtg-ai-set-creator: couldn't save \"Don't Ask Again\": {err}");
                }
            }
            _ => {}
        })
        .detach();
    });
}

pub const OFFER_TITLE: &str = "This copy doesn't update itself";
pub const OFFER_DETAIL: &str = "Install Card Set Creator so it keeps itself up to date? Install downloads the installer \
     in your browser; open it to install. This copy stays where it is.";

/// Runs `f` in the active window (or the first), if there is one.
fn with_window(cx: &mut App, f: impl FnOnce(&mut Window, &mut App)) {
    let Some(window) = cx.active_window().or_else(|| cx.windows().first().copied()) else { return };
    window.update(cx, |_, window, cx| f(window, cx)).ok();
}
