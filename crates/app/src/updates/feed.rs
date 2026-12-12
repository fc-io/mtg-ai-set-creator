//! Where updates come from and whether they are on at all: the pure part
//! of [`super`], without Velopack or a window, so it is tested here.
//!
//! Updates are off in every build until the release workflow builds with
//! `MTG_UPDATES_ENABLED=1` (the repository variable of that name;
//! `docs/production-builds.md`, "Automatic updates"), which waits for the
//! first public, signed release. `MTG_UPDATE_FEED` turns them on anyway,
//! with its own feed, for testing.

use std::path::{Path, PathBuf};

/// The repository whose GitHub releases carry the update feeds.
pub const DEFAULT_REPO: &str = "https://github.com/fc-io/mtg-ai-set-creator";

/// Whether this build was made with updates switched on.
pub fn enabled_at_build() -> bool {
    matches!(option_env!("MTG_UPDATES_ENABLED"), Some("1" | "true"))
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

/// Why there are no updates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Off {
    /// The build's switch is off (before the first public release).
    NotYet,
    /// Run from `cargo run`, the zip or a dev build, not the installer.
    NotInstalled,
    /// Installed by a Linux package (the `.deb` or `.rpm`), which the
    /// system's package manager updates.
    PackageManager,
}

impl Off {
    pub fn describe(self) -> &'static str {
        match self {
            Off::NotYet => "off until the first public release",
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
    fn a_linux_package_is_in_usr() {
        assert!(managed_by_package(Path::new("/usr/bin/mtg-ai-set-creator")));
        assert!(!managed_by_package(Path::new("/home/me/.local/bin/mtg-ai-set-creator")));
        assert!(!managed_by_package(Path::new("/tmp/.mount_MtgAi/usr/bin/mtg-ai-set-creator")));
    }
}
