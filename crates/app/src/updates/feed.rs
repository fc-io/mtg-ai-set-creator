//! Where updates come from and whether they are on at all: the pure part
//! of [`super`], without Velopack or a window, so it is tested here.
//!
//! Updates are off in a build unless the release workflow builds it with
//! `MTG_UPDATES_ENABLED` (the repository variable of that name;
//! `docs/production-builds.md`, "Automatic updates"): `1` turns them on in
//! every build, `beta` only in pre-releases (a tag with a `-`), so Stable
//! can stay off while Beta is on. `MTG_UPDATE_FEED` turns them on anyway,
//! with its own feed, for testing.

use std::path::{Path, PathBuf};

use crate::build_info::Channel;

/// The repository whose GitHub releases carry the update feeds.
pub const DEFAULT_REPO: &str = "https://github.com/fc-io/mtg-ai-set-creator";

/// Whether this build was made with updates switched on.
pub fn enabled_at_build() -> bool {
    switched_on(option_env!("MTG_UPDATES_ENABLED"), crate::build_info::current().channel() == Channel::Beta)
}

/// Whether the switch's value (`MTG_UPDATES_ENABLED`) turns updates on in
/// a build of this kind: `1` or `true` in any, `beta` in a beta one.
fn switched_on(value: Option<&str>, beta: bool) -> bool {
    match value.map(str::trim) {
        Some("1" | "true") => true,
        Some("beta") => beta,
        _ => false,
    }
}

/// Where the feed is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// A GitHub repository's releases (`token` for a private one).
    GitHub { repo: String, token: Option<String> },
    /// A folder `vpk pack` wrote into (testing).
    Folder(PathBuf),
    /// Any web server with the `releases.<channel>.json` files.
    Url(String),
}

/// What a copy does about updates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Installed by Velopack's installer: downloads and installs them.
    Install(Source),
    /// Not installed by Velopack (the zip, the `.dmg`'s app, the tarball,
    /// a `.deb` or `.rpm`): only says when a new version is out
    /// ([`super::notice`]).
    Notify(Source, CopyKind),
}

/// A copy Velopack didn't install.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyKind {
    /// The `.zip`, the `.dmg`'s app or the `.tar.gz`, wherever it was put.
    Portable,
    /// A Linux package (the `.deb` or `.rpm`), which the package manager
    /// updates.
    Package,
}

/// What decides a copy's [`Mode`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct This {
    /// Velopack's installer installed it (it has a manifest).
    pub installed: bool,
    /// A Linux package installed it ([`managed_by_package`]).
    pub packaged: bool,
    /// A build without a release tag (`cargo run`, `script/run`).
    pub dev: bool,
}

/// The [`Mode`] of the copy `this`, with [`source`]'s arguments. A copy
/// Velopack installed updates itself as before; any other only looks
/// (a dev build not at all, unless `feed` points it at one).
pub fn mode(this: This, enabled: bool, feed: Option<&str>, repo: &str, token: Option<String>) -> Result<Mode, Off> {
    let has_feed = feed.is_some_and(|feed| !feed.trim().is_empty());
    if !this.installed && (this.dev && !has_feed || !enabled && !has_feed) {
        return Err(if this.packaged { Off::PackageManager } else { Off::NotInstalled });
    }
    let source = source(enabled, feed, repo, token)?;
    Ok(match (this.installed, this.packaged) {
        (true, _) => Mode::Install(source),
        (false, true) => Mode::Notify(source, CopyKind::Package),
        (false, false) => Mode::Notify(source, CopyKind::Portable),
    })
}

/// Why there are no updates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Off {
    /// The build's switch is off (Stable while only Beta is on, or a
    /// build made without it).
    NotYet,
    /// A dev build (`cargo run`), or a copy not installed by the
    /// installer from a build with updates off.
    NotInstalled,
    /// Installed by a Linux package (the `.deb` or `.rpm`), which the
    /// system's package manager updates.
    PackageManager,
}

impl Off {
    pub fn describe(self) -> &'static str {
        match self {
            Off::NotYet => "off in this build",
            Off::NotInstalled => "not installed by the installer: updates off",
            Off::PackageManager => "installed as a package: updates via your package manager",
        }
    }
}

/// The feed to use: `feed` (`MTG_UPDATE_FEED`) wins and turns updates on
/// in any build; else `repo`, if the build has updates on.
pub fn source(enabled: bool, feed: Option<&str>, repo: &str, token: Option<String>) -> Result<Source, Off> {
    if let Some(feed) = feed.map(str::trim).filter(|feed| !feed.is_empty()) {
        return Ok(parse(feed, token));
    }
    if !enabled {
        return Err(Off::NotYet);
    }
    let repo = repo.trim();
    Ok(Source::GitHub { repo: if repo.is_empty() { DEFAULT_REPO } else { repo }.to_string(), token })
}

/// `https://github.com/<owner>/<repo>`, another URL, or a folder.
fn parse(feed: &str, token: Option<String>) -> Source {
    if is_github_repo(feed) {
        Source::GitHub { repo: feed.trim_end_matches('/').to_string(), token }
    } else if feed.starts_with("http://") || feed.starts_with("https://") {
        Source::Url(feed.to_string())
    } else {
        Source::Folder(PathBuf::from(feed))
    }
}

/// A repository's address, as Velopack's GitHub source needs it (it
/// panics on anything that isn't a URL).
pub fn is_github_repo(url: &str) -> bool {
    url.strip_prefix("https://github.com/")
        .map(|path| path.trim_end_matches('/').split('/').filter(|part| !part.is_empty()).count() == 2)
        .unwrap_or(false)
}

/// Whether the app at `exe` was installed by a Linux package (the `.deb`
/// and `.rpm` put it in `/usr/bin`), not the AppImage, the tarball (in
/// `~/.local/bin`) or a build.
pub fn managed_by_package(exe: &Path) -> bool {
    exe.starts_with("/usr/")
}

/// The platform a feed is for: the OS (`std::env::consts::OS`), and on
/// Linux the architecture too, as both are released (`linux`, `linux-arm64`).
pub fn platform<'a>(os: &'a str, arch: &str) -> &'a str {
    match (os, arch) {
        ("linux", "aarch64") => "linux-arm64",
        _ => os,
    }
}

/// The name a platform's packages go by in a channel: one release holds
/// every platform's feed side by side, so each channel has the platform in
/// it (`osx-stable`, `win-beta`, `linux-arm64-beta`), as the release
/// workflow packs them.
pub fn channel_name(os: &str, channel: &str) -> String {
    let os = match os {
        "macos" => "osx",
        "windows" => "win",
        other => other,
    };
    format!("{os}-{channel}")
}

/// The channels to look in, the chosen one first: beta looks in stable
/// too, so a beta user also gets a stable release that is newer.
pub fn channels(os: &str, chosen: &str) -> Vec<String> {
    match chosen {
        "beta" => vec![channel_name(os, "beta"), channel_name(os, "stable")],
        _ => vec![channel_name(os, "stable")],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_until_the_build_switches_it_on() {
        assert_eq!(source(false, None, DEFAULT_REPO, None), Err(Off::NotYet));
        assert_eq!(source(true, None, "", None), Ok(Source::GitHub { repo: DEFAULT_REPO.into(), token: None }));
    }

    #[test]
    fn the_switch_can_turn_on_beta_builds_only() {
        assert!(switched_on(Some("1"), false));
        assert!(switched_on(Some("true"), true));
        assert!(switched_on(Some("beta"), true));
        assert!(!switched_on(Some("beta"), false));
        assert!(!switched_on(Some(""), true));
        assert!(!switched_on(Some("0"), true));
        assert!(!switched_on(None, true));
    }

    /// Velopack and `super::find` compare versions as semver: a
    /// pre-release's numbers numerically (beta.10 after beta.9, not
    /// between beta.1 and beta.2), and the plain release after its betas,
    /// so a beta user is offered the stable one when it comes out.
    #[test]
    fn versions_order_as_semver() {
        let v = |s: &str| semver::Version::parse(s).unwrap();
        assert!(v("0.1.5-beta.9") < v("0.1.5-beta.10"));
        assert!(v("0.1.5-beta.2") < v("0.1.5-beta.10"));
        assert!(v("0.1.5-beta.10") < v("0.1.5"));
        assert!(v("0.1.5") < v("0.1.6-beta.1"));
    }

    #[test]
    fn a_test_feed_turns_them_on_in_any_build() {
        assert_eq!(source(false, Some("/tmp/feed"), DEFAULT_REPO, None), Ok(Source::Folder("/tmp/feed".into())));
        assert_eq!(
            source(false, Some("http://localhost:8000/feed"), DEFAULT_REPO, None),
            Ok(Source::Url("http://localhost:8000/feed".into()))
        );
        assert_eq!(
            source(false, Some("https://github.com/me/fork/"), DEFAULT_REPO, Some("t".into())),
            Ok(Source::GitHub { repo: "https://github.com/me/fork".into(), token: Some("t".into()) })
        );
        assert_eq!(source(false, Some("  "), DEFAULT_REPO, None), Err(Off::NotYet));
    }

    #[test]
    fn only_a_repository_url_is_a_github_source() {
        assert!(is_github_repo(DEFAULT_REPO));
        assert!(is_github_repo("https://github.com/a/b/"));
        assert!(!is_github_repo("https://github.com/a"));
        assert!(!is_github_repo("https://github.com/a/b/releases"));
        assert!(!is_github_repo("fc-io/mtg-ai-set-creator"));
    }

    #[test]
    fn channels_carry_the_os_and_beta_looks_in_stable_too() {
        assert_eq!(channels("macos", "stable"), ["osx-stable"]);
        assert_eq!(channels("windows", "beta"), ["win-beta", "win-stable"]);
        assert_eq!(channel_name("linux", "stable"), "linux-stable");
        assert_eq!(channels(platform("linux", "aarch64"), "beta"), ["linux-arm64-beta", "linux-arm64-stable"]);
        assert_eq!(platform("linux", "x86_64"), "linux");
        assert_eq!(platform("macos", "aarch64"), "macos");
    }

    #[test]
    fn only_an_installed_copy_installs_others_notify() {
        let this = |installed, packaged, dev| This { installed, packaged, dev };
        let github = Source::GitHub { repo: DEFAULT_REPO.into(), token: None };
        let mode = |this, enabled| mode(this, enabled, None, "", None);
        // Installed: as before.
        assert_eq!(mode(this(true, false, false), true), Ok(Mode::Install(github.clone())));
        assert_eq!(mode(this(true, false, false), false), Err(Off::NotYet));
        // The zip, .dmg and tarball: notify only.
        assert_eq!(mode(this(false, false, false), true), Ok(Mode::Notify(github.clone(), CopyKind::Portable)));
        // A .deb or .rpm: notify, with the package manager's way.
        assert_eq!(mode(this(false, true, false), true), Ok(Mode::Notify(github.clone(), CopyKind::Package)));
        // A build with updates off says what it always said.
        assert_eq!(mode(this(false, false, false), false), Err(Off::NotInstalled));
        assert_eq!(mode(this(false, true, false), false), Err(Off::PackageManager));
        // A dev build: nothing, unless a test feed asks.
        assert_eq!(mode(this(false, false, true), true), Err(Off::NotInstalled));
        assert_eq!(
            super::mode(this(false, false, true), false, Some("/tmp/feed"), "", None),
            Ok(Mode::Notify(Source::Folder("/tmp/feed".into()), CopyKind::Portable))
        );
    }

    #[test]
    fn a_linux_package_is_in_usr() {
        assert!(managed_by_package(Path::new("/usr/bin/mtg-ai-set-creator")));
        assert!(!managed_by_package(Path::new("/home/me/.local/bin/mtg-ai-set-creator")));
        assert!(!managed_by_package(Path::new("/tmp/.mount_MtgAi/usr/bin/mtg-ai-set-creator")));
    }
}
