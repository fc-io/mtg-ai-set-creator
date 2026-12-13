//! Copies Velopack didn't install (the zip, the `.dmg`'s app, the tarball,
//! a `.deb` or `.rpm`) can't update themselves, but still say when a new
//! version is out (`docs/auto-updates.md`, "Copies that don't update
//! themselves"): they read the same feed as an installed copy, through the
//! same sources ([`super::source`]), and find the release's installer for
//! this platform (or its package) and its page. They never download or
//! install anything themselves.

use velopack::VelopackAssetFeed;
use velopack::bundle::Manifest;
use velopack::sources::{FileSource, UpdateSource};

use super::feed::{self, CopyKind, Source};
use super::source;

/// Velopack's id for the app (`vpk pack --packId`; `script/pack-velopack`).
const PACKAGE_ID: &str = "MtgAiSetCreator";

/// The newest release in a copy's channels, and where to get it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    /// The channel it's in (`win-stable`, `linux-arm64-beta`, …).
    pub channel: String,
    /// Newer than this copy.
    pub newer: bool,
    /// Its page on GitHub, with the release notes.
    pub page: Option<String>,
    /// The installer for this platform: `Setup.exe`, `Setup.pkg` or the AppImage.
    pub installer: Option<String>,
    /// For a `.deb` or `.rpm`: the new package and how to install it.
    pub package: Option<PackageUpdate>,
}

impl Release {
    /// Where to get it: the package for a package's copy, else the
    /// installer, else the release's page.
    pub fn download(&self) -> Option<&str> {
        self.package.as_ref().map(|package| package.url.as_str()).or(self.installer.as_deref()).or(self.page.as_deref())
    }
}

/// A Linux package's update: download `url`, then run `command`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageUpdate {
    pub kind: Package,
    pub url: String,
    pub command: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Package {
    Deb,
    Rpm,
}

impl Package {
    /// This system's: dpkg lists the app when the `.deb` installed it.
    pub fn this() -> Package {
        if std::path::Path::new("/var/lib/dpkg/info/mtg-ai-set-creator.list").exists() {
            Package::Deb
        } else {
            Package::Rpm
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Package::Deb => "deb",
            Package::Rpm => "rpm",
        }
    }

    /// How to install the downloaded `file`, in its folder
    /// (`docs/install-linux.md`).
    pub fn command(self, file: &str) -> String {
        match self {
            Package::Deb => format!("sudo apt install ./{file}"),
            Package::Rpm => format!("sudo dnf install ./{file}"),
        }
    }
}

/// This copy's version: its release tag's, as a beta's Cargo version is
/// the plain one (`v0.1.5-beta.12` builds as `0.1.5`); else Cargo's.
pub fn running_version() -> semver::Version {
    let info = crate::build_info::current();
    let tagged = info.tag.strip_prefix('v').and_then(|tag| semver::Version::parse(tag).ok());
    tagged.unwrap_or_else(|| semver::Version::parse(info.version).unwrap_or(semver::Version::new(0, 0, 0)))
}

/// The newest release in `channels` (the chosen one first, which has to
/// be there, as [`super::find`]), whether or not it is newer than
/// `current`, with its links for this platform (`os`, `arch`) and `copy`.
pub fn look(
    source: &Source,
    channels: &[String],
    current: &semver::Version,
    (os, arch): (&str, &str),
    copy: CopyKind,
) -> Result<Option<Release>, String> {
    let app = Manifest { id: PACKAGE_ID.into(), version: current.clone(), ..Default::default() };
    let mut best: Option<(semver::Version, String)> = None;
    for (i, channel) in channels.iter().enumerate() {
        let newest = match read_feed(source, channel, &app) {
            Ok(feed) => newest(&feed),
            Err(err) if i == 0 => return Err(err),
            Err(_) => continue,
        };
        let Some(version) = newest else { continue };
        if best.as_ref().is_none_or(|(found, _)| version > *found) {
            best = Some((version, channel.clone()));
        }
    }
    let Some((version, channel)) = best else { return Ok(None) };
    let mut release = Release {
        version: version.to_string(),
        newer: version > *current,
        channel,
        page: None,
        installer: None,
        package: None,
    };
    if let Source::GitHub { repo, token } = source {
        let listed = source::GitHub::new(repo, token.clone(), release.channel.ends_with("-beta"))
            .release(&format!("v{version}"))
            .ok()
            .flatten();
        let files = listed.as_ref().map(|listed| listed.files.as_slice()).unwrap_or_default();
        release.page = Some(listed.as_ref().map_or_else(
            || format!("{}/releases/tag/v{version}", repo.trim_end_matches('/')),
            |listed| listed.page.clone(),
        ));
        release.installer = installer(files, os, arch, &release.channel).map(|(_, url)| url.to_string());
        if copy == CopyKind::Package {
            let kind = Package::this();
            release.package = package(files, arch, kind).map(|(name, url)| PackageUpdate {
                kind,
                url: url.to_string(),
                command: kind.command(name),
            });
        }
    }
    Ok(Some(release))
}

/// `channel`'s feed from `source`.
fn read_feed(source: &Source, channel: &str, app: &Manifest) -> Result<VelopackAssetFeed, String> {
    let read = match source {
        Source::GitHub { repo, token } if feed::is_github_repo(repo) => {
            source::GitHub::new(repo, token.clone(), channel.ends_with("-beta")).get_release_feed(channel, app, "")
        }
        Source::GitHub { repo, .. } => return Err(format!("{repo} isn't a GitHub repository's address")),
        Source::Folder(path) => FileSource::new(path).get_release_feed(channel, app, ""),
        Source::Url(url) => source::Web::new(url).get_release_feed(channel, app, ""),
    };
    read.map_err(|err| err.to_string())
}

/// The newest full release in `feed` (as Velopack's `check_for_updates`).
fn newest(feed: &VelopackAssetFeed) -> Option<semver::Version> {
    feed.Assets
        .iter()
        .filter(|asset| asset.Type.eq_ignore_ascii_case("Full"))
        .filter_map(|asset| semver::Version::parse(&asset.Version).ok())
        .max()
}

/// The release's installer for `os` and `arch` in `channel` (each
/// release has one per channel's platform: `MtgAiSetCreator-win-stable-Setup.exe`,
/// `MtgAiSetCreator-osx-beta-Setup.pkg` (Apple silicon only), the
/// AppImage per architecture), as its name and address.
pub fn installer<'a>(files: &'a [(String, String)], os: &str, arch: &str, channel: &str) -> Option<(&'a str, &'a str)> {
    let suffix = match (os, arch) {
        ("windows", _) => format!("-{channel}-Setup.exe"),
        ("macos", "aarch64") => format!("-{channel}-Setup.pkg"),
        ("linux", "x86_64" | "aarch64") => return linux_file(files, arch, "AppImage"),
        _ => return None,
    };
    files.iter().find(|(name, _)| name.ends_with(&suffix)).map(|(name, url)| (name.as_str(), url.as_str()))
}

/// The release's `.deb` or `.rpm` for `arch`.
pub fn package<'a>(files: &'a [(String, String)], arch: &str, kind: Package) -> Option<(&'a str, &'a str)> {
    linux_file(files, arch, kind.extension())
}

/// `mtg-ai-set-creator-linux-<arch>.<extension>`, the name the download
/// links use; else the versioned one (`mtg-ai-set-creator-0.1.6-linux-<arch>.<extension>`).
fn linux_file<'a>(files: &'a [(String, String)], arch: &str, extension: &str) -> Option<(&'a str, &'a str)> {
    let plain = format!("mtg-ai-set-creator-linux-{arch}.{extension}");
    let suffix = format!("-linux-{arch}.{extension}");
    files
        .iter()
        .find(|(name, _)| *name == plain)
        .or_else(|| files.iter().find(|(name, _)| name.ends_with(&suffix)))
        .map(|(name, url)| (name.as_str(), url.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// v0.1.6's files, as GitHub lists them.
    fn files() -> Vec<(String, String)> {
        [
            "MtgAiSetCreator-osx-stable-Setup.pkg",
            "MtgAiSetCreator-win-stable-Setup.exe",
            "MtgAiSetCreator-0.1.6-win-stable-full.nupkg",
            "mtg-ai-set-creator-0.1.6-linux-aarch64.AppImage",
            "mtg-ai-set-creator-0.1.6-linux-x86_64.deb",
            "mtg-ai-set-creator-linux-aarch64.AppImage",
            "mtg-ai-set-creator-linux-aarch64.deb",
            "mtg-ai-set-creator-linux-aarch64.rpm",
            "mtg-ai-set-creator-linux-x86_64.AppImage",
            "mtg-ai-set-creator-linux-x86_64.rpm",
            "mtg-ai-set-creator-macos-arm64.dmg",
            "mtg-ai-set-creator-windows-x86_64.zip",
        ]
        .map(|name| (name.to_string(), format!("https://example.com/{name}")))
        .to_vec()
    }

    #[test]
    fn the_installer_for_each_platform_and_architecture() {
        let files = files();
        let name = |os, arch, channel| installer(&files, os, arch, channel).map(|(name, _)| name);
        assert_eq!(name("windows", "x86_64", "win-stable"), Some("MtgAiSetCreator-win-stable-Setup.exe"));
        assert_eq!(name("windows", "x86_64", "win-beta"), None);
        assert_eq!(name("macos", "aarch64", "osx-stable"), Some("MtgAiSetCreator-osx-stable-Setup.pkg"));
        assert_eq!(name("macos", "x86_64", "osx-stable"), None);
        assert_eq!(name("linux", "x86_64", "linux-stable"), Some("mtg-ai-set-creator-linux-x86_64.AppImage"));
        assert_eq!(name("linux", "aarch64", "linux-arm64-stable"), Some("mtg-ai-set-creator-linux-aarch64.AppImage"));
        assert_eq!(name("freebsd", "x86_64", "freebsd-stable"), None);
        assert_eq!(
            installer(&files, "windows", "x86_64", "win-stable").unwrap().1,
            "https://example.com/MtgAiSetCreator-win-stable-Setup.exe"
        );
    }

    #[test]
    fn the_package_for_each_architecture() {
        let files = files();
        let name = |arch, kind| package(&files, arch, kind).map(|(name, _)| name);
        assert_eq!(name("aarch64", Package::Deb), Some("mtg-ai-set-creator-linux-aarch64.deb"));
        assert_eq!(name("x86_64", Package::Rpm), Some("mtg-ai-set-creator-linux-x86_64.rpm"));
        // Only the versioned name: that one.
        assert_eq!(name("x86_64", Package::Deb), Some("mtg-ai-set-creator-0.1.6-linux-x86_64.deb"));
        assert_eq!(Package::Deb.command("a.deb"), "sudo apt install ./a.deb");
        assert_eq!(Package::Rpm.command("a.rpm"), "sudo dnf install ./a.rpm");
    }

    /// A feed folder with `releases.<channel>.json` for each of `feeds`.
    fn feed_folder(feeds: &[(&str, &[&str])]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (channel, versions) in feeds {
            let assets: Vec<String> = versions
                .iter()
                .map(|v| {
                    format!(
                        r#"{{"PackageId":"MtgAiSetCreator","Version":"{v}","Type":"Full","FileName":"MtgAiSetCreator-{v}-{channel}-full.nupkg","Size":1}}"#
                    )
                })
                .collect();
            std::fs::write(
                dir.path().join(format!("releases.{channel}.json")),
                format!(r#"{{"Assets":[{}]}}"#, assets.join(",")),
            )
            .unwrap();
        }
        dir
    }

    fn look_in(dir: &tempfile::TempDir, chosen: &str, current: &str) -> Result<Option<Release>, String> {
        let source = Source::Folder(dir.path().to_path_buf());
        let current = semver::Version::parse(current).unwrap();
        look(&source, &feed::channels("windows", chosen), &current, ("windows", "x86_64"), CopyKind::Portable)
    }

    #[test]
    fn the_newest_release_in_the_chosen_channel_and_stable() {
        let dir =
            feed_folder(&[("win-beta", &["0.1.5-beta.11", "0.1.5-beta.12"]), ("win-stable", &["0.1.5", "0.1.6"])]);
        // A beta copy on Beta: the stable release, which is newer.
        let found = look_in(&dir, "beta", "0.1.5-beta.12").unwrap().unwrap();
        assert_eq!((found.version.as_str(), found.channel.as_str(), found.newer), ("0.1.6", "win-stable", true));
        // On Stable: the same.
        let found = look_in(&dir, "stable", "0.1.5").unwrap().unwrap();
        assert_eq!((found.version.as_str(), found.newer), ("0.1.6", true));
        // The newest itself: found, not newer.
        assert!(!look_in(&dir, "stable", "0.1.6").unwrap().unwrap().newer);
        // A newer beta, with no newer stable.
        let dir = feed_folder(&[("win-beta", &["0.1.7-beta.1"]), ("win-stable", &["0.1.6"])]);
        let found = look_in(&dir, "beta", "0.1.6").unwrap().unwrap();
        assert_eq!((found.version.as_str(), found.channel.as_str(), found.newer), ("0.1.7-beta.1", "win-beta", true));
        // Stable doesn't look at betas.
        assert!(!look_in(&dir, "stable", "0.1.6").unwrap().unwrap().newer);
        // No links outside GitHub.
        assert_eq!(found.download(), None);
    }

    #[test]
    fn the_chosen_channel_has_to_be_there() {
        let dir = feed_folder(&[("win-stable", &["0.1.6"])]);
        assert!(look_in(&dir, "beta", "0.1.5-beta.12").is_err());
        // Beta's other channel (stable) may be missing.
        let dir = feed_folder(&[("win-beta", &["0.1.6-beta.1"])]);
        assert_eq!(look_in(&dir, "beta", "0.1.6-beta.1").unwrap().unwrap().version, "0.1.6-beta.1");
    }
}
