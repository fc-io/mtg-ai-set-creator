//! What this build is, for App ▸ About, `--version` and bug reports: the
//! version from Cargo, the release tag it was built from, the commit,
//! the build date, the channel and the platform. `build.rs` records them
//! at build time; a local `cargo build` has no tag, so it is "dev".
//!
//! Also the app's name as this build shows it ([`BuildInfo::display_name`],
//! [`BuildInfo::full_name`]): "Card Set Creator (Dev)" and "Card Set
//! Creator (Beta)" tell a dev build and a beta apart from each other and
//! from a release, which share the settings and recent sets on one
//! computer. `script/app-name` says the same for the bundle scripts
//! (docs/production-builds.md, "The app's name").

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

    /// The app's short name in this channel (the menu bar, the Dock, the
    /// `.app`): "Card Set Creator", with "(Beta)" or "(Dev)".
    pub fn display_name(self) -> &'static str {
        match self {
            Channel::Stable => crate::SHORT_APP_NAME,
            Channel::Beta => "Card Set Creator (Beta)",
            Channel::Dev => "Card Set Creator (Dev)",
        }
    }

    /// The app's full name in this channel ([`crate::APP_NAME`], with
    /// "Beta" or "Dev" first in its brackets).
    pub fn full_name(self) -> &'static str {
        match self {
            Channel::Stable => crate::APP_NAME,
            Channel::Beta => "Card Set Creator (Beta, with AI integration)",
            Channel::Dev => "Card Set Creator (Dev, with AI integration)",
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

/// Whether this build shows the dev-only pages (Cards overview 2;
/// docs/development.md, "Dev-only pages"): a dev build, never a beta or a
/// release. Tests pick the channel with [`TestChannel`].
pub fn dev_pages() -> bool {
    #[cfg(test)]
    if let Some(channel) = TEST_CHANNEL.get() {
        return channel == Channel::Dev;
    }
    current().channel() == Channel::Dev
}

#[cfg(test)]
thread_local! {
    static TEST_CHANNEL: std::cell::Cell<Option<Channel>> = const { std::cell::Cell::new(None) };
}

/// While it lives, [`dev_pages`] answers as a build of this channel would
/// on this thread (each test has its own).
#[cfg(test)]
pub struct TestChannel(Option<Channel>);

#[cfg(test)]
impl TestChannel {
    pub fn new(channel: Channel) -> TestChannel {
        TestChannel(TEST_CHANNEL.replace(Some(channel)))
    }
}

#[cfg(test)]
impl Drop for TestChannel {
    fn drop(&mut self) {
        TEST_CHANNEL.set(self.0);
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

    /// The app's name, short, as this build shows it: "Card Set Creator
    /// (Dev)", "Card Set Creator (Beta)" or, for a release, "Card Set
    /// Creator". For naming the build that did something (a set open in
    /// another window or app) and where the full name doesn't fit.
    pub fn display_name(&self) -> &'static str {
        self.channel().display_name()
    }

    /// The app's full name as this build shows it, in the window title,
    /// the menus, About and `--version`: "Card Set Creator (Dev, with AI
    /// integration)", "… (Beta, with AI integration)" or, for a release,
    /// [`crate::APP_NAME`].
    pub fn full_name(&self) -> &'static str {
        self.channel().full_name()
    }

    pub fn commit_or_unknown(&self) -> &'static str {
        if self.commit.is_empty() { "unknown" } else { self.commit }
    }

    /// One line for bug reports (About's Copy and `--version`), with
    /// `updates` (what [`crate::updates::describe`] says) at the end.
    pub fn line(&self, updates: &str) -> String {
        format!(
            "{} {} ({}, commit {}, built {}, {} channel, {} {}; {updates})",
            self.full_name(),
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
            "Card Set Creator (Dev, with AI integration) 0.1.4 (dev, commit 4fc31b1a, built 2026-12-04, dev channel, macos aarch64; updates off)"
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
    fn the_name_says_dev_or_beta() {
        assert_eq!(info("", "").display_name(), "Card Set Creator (Dev)");
        assert_eq!(info("v0.1.4-beta.2", "").display_name(), "Card Set Creator (Beta)");
        assert_eq!(info("v0.1.4", "").display_name(), "Card Set Creator");
        assert_eq!(info("", "").full_name(), "Card Set Creator (Dev, with AI integration)");
        assert_eq!(info("v0.1.4-beta.2", "").full_name(), "Card Set Creator (Beta, with AI integration)");
        assert_eq!(info("v0.1.4", "").full_name(), "Card Set Creator (with AI integration)");
        assert_eq!(info("v0.1.4", "").full_name(), crate::APP_NAME);
        assert!(
            info("v0.1.4-rc.1", "abc")
                .line("on")
                .starts_with("Card Set Creator (Beta, with AI integration) 0.1.4 (v0.1.4-rc.1, ")
        );
        assert!(info("v0.1.4", "abc").line("on").starts_with("Card Set Creator (with AI integration) 0.1.4 (v0.1.4, "));
    }

    /// `script/app-name`, which names the `.app` and the Linux menu
    /// entry, agrees with the app for every kind of tag, read as
    /// `build.rs` reads it.
    #[cfg(unix)]
    #[test]
    fn the_bundle_scripts_name_the_app_as_it_names_itself() {
        let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../script/app-name");
        let run = |env: &[(&str, &str)], arg: &str| {
            let mut command = std::process::Command::new("bash");
            command.arg(&script).env_remove("MTG_BUILD_TAG").env_remove("TAG");
            if !arg.is_empty() {
                command.arg(arg);
            }
            let out = command.envs(env.iter().copied()).output().unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            String::from_utf8(out.stdout).unwrap().trim_end().to_string()
        };
        for (env, tag) in [
            (vec![], ""),
            (vec![("MTG_BUILD_TAG", "")], ""),
            (vec![("TAG", "not-a-version")], ""),
            (vec![("MTG_BUILD_TAG", "v0.1.5-beta.99")], "v0.1.5-beta.99"),
            (vec![("TAG", "v0.1.5-rc.1")], "v0.1.5-rc.1"),
            (vec![("MTG_BUILD_TAG", "latest"), ("TAG", "v0.2.0")], "v0.2.0"),
            (vec![("MTG_BUILD_TAG", "v0.2.0")], "v0.2.0"),
        ] {
            let info = info(tag, "");
            assert_eq!(run(&env, ""), info.display_name(), "{env:?}");
            assert_eq!(run(&env, "--full"), info.full_name(), "{env:?}");
            assert_eq!(run(&env, "--channel"), info.channel().name(), "{env:?}");
        }
    }

    #[test]
    fn this_build_has_cargos_version_and_a_date() {
        let info = current();
        assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(info.date.len(), 10, "{}", info.date);
    }
}
