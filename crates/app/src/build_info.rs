//! What this build is, for App ▸ About, `--version` and bug reports: the
//! version from Cargo, the release tag it was built from, the commit,
//! the build date, the channel and the platform. `build.rs` records them
//! at build time; a local `cargo build` has no tag, so it is "dev".

/// The facts, kept apart from `env!` so tests can make their own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildInfo {
    pub version: &'static str,
    /// The release tag (`v0.1.4-beta.2`), or "" for a dev build.
    pub tag: &'static str,
    /// The commit's short sha, or "" outside a git checkout.
    pub commit: &'static str,
    /// `YYYY-MM-DD`, UTC.
    pub date: &'static str,
    pub os: &'static str,
    pub arch: &'static str,
}

/// The release channel a build belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Stable,
    Beta,
    Dev,
}

impl Channel {
    pub fn name(self) -> &'static str {
        match self {
            Channel::Stable => "stable",
            Channel::Beta => "beta",
            Channel::Dev => "dev",
        }
    }
}

/// This build.
pub fn current() -> BuildInfo {
    BuildInfo {
        version: env!("CARGO_PKG_VERSION"),
        tag: env!("MTG_BUILD_TAG"),
        commit: env!("MTG_BUILD_COMMIT"),
        date: env!("MTG_BUILD_DATE"),
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
    }
}

impl BuildInfo {
    /// The tag, or "dev".
    pub fn tag_or_dev(&self) -> &'static str {
        if self.tag.is_empty() { "dev" } else { self.tag }
    }

    /// Stable for a tag like `v0.2.0`, beta for one with a "-"
    /// (`v0.2.0-rc.1`, a pre-release), dev without one.
    pub fn channel(&self) -> Channel {
        match self.tag {
            "" => Channel::Dev,
            tag if tag.contains('-') => Channel::Beta,
            _ => Channel::Stable,
        }
    }

    pub fn commit_or_unknown(&self) -> &'static str {
        if self.commit.is_empty() { "unknown" } else { self.commit }
    }

    /// One line for bug reports (About's Copy and `--version`), with
    /// `updates` (what [`crate::updates::describe`] says) at the end.
    pub fn line(&self, updates: &str) -> String {
        format!(
            "{} {} ({}, commit {}, built {}, {} channel, {} {}; {updates})",
            crate::APP_NAME,
            self.version,
            self.tag_or_dev(),
            self.commit_or_unknown(),
            self.date,
            self.channel().name(),
            self.os,
            self.arch,
        )
    }

    /// About's rows under the version: a label and its value each.
    pub fn rows(&self, updates: &str) -> Vec<(&'static str, String)> {
        vec![
            ("Release", self.tag_or_dev().to_string()),
            ("Commit", self.commit_or_unknown().to_string()),
            ("Built", self.date.to_string()),
            ("Channel", self.channel().name().to_string()),
            ("Platform", format!("{} {}", self.os, self.arch)),
            ("Updates", updates.to_string()),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(tag: &'static str, commit: &'static str) -> BuildInfo {
        BuildInfo { version: "0.1.4", tag, commit, date: "2026-12-04", os: "macos", arch: "aarch64" }
    }

    #[test]
    fn the_channel_follows_the_tag() {
        assert_eq!(info("", "").channel(), Channel::Dev);
        assert_eq!(info("v0.1.4", "").channel(), Channel::Stable);
        assert_eq!(info("v0.1.4-beta.2", "").channel(), Channel::Beta);
    }

    #[test]
    fn a_dev_build_says_dev_and_its_commit() {
        assert_eq!(
            info("", "4fc31b1a").line("updates off"),
            "Card Set Creator (with AI integration) 0.1.4 (dev, commit 4fc31b1a, built 2026-12-04, dev channel, macos aarch64; updates off)"
        );
        assert_eq!(info("", "").tag_or_dev(), "dev");
        assert!(info("", "").rows("x").contains(&("Commit", "unknown".into())));
    }

    #[test]
    fn a_release_shows_its_tag() {
        let rows = info("v0.1.4-beta.2", "abcdef12").rows("on");
        assert!(rows.contains(&("Release", "v0.1.4-beta.2".into())), "{rows:?}");
        assert!(rows.contains(&("Channel", "beta".into())), "{rows:?}");
        assert!(rows.contains(&("Platform", "macos aarch64".into())), "{rows:?}");
        assert!(rows.contains(&("Updates", "on".into())), "{rows:?}");
    }

    #[test]
    fn this_build_has_cargos_version_and_a_date() {
        let info = current();
        assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(info.date.len(), 10, "{}", info.date);
    }
}
