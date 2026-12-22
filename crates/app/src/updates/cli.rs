//! `mtg-ai-set-creator update`: the update check without a window
//! (`docs/cli.md`): looks in the feed as the app does, downloads a newer
//! release and hands it to Velopack's updater, which installs it once this
//! process has ended. For scripts, and the update test
//! (`.github/workflows/update-test.yml`). A copy that doesn't update
//! itself only looks, and says where the installer is ([`super::notice`]).

use super::*;

pub const USAGE: &str = "update [--check] [--channel stable|beta]";

/// `--check`, and the channel to look in (`--channel`, else the
/// setting's); `None` for anything else, a channel missing or unknown.
fn parse(args: &[String]) -> Option<(bool, String)> {
    let mut args = crate::cli_args::Args::new(args);
    let check_only = args.switch("--check");
    let channel = args.value("--channel").ok()?.unwrap_or_else(|| settings::get(Key::UpdateChannel));
    let known = matches!(channel.as_str(), "stable" | "beta");
    (known && args.positional().ok()?.is_empty()).then_some((check_only, channel))
}

/// Runs `update` with the arguments after it. Exits 1 when the check or
/// the download fails and 3 when this app doesn't update itself (and
/// without `--check`, when it found a newer release it can't install).
pub fn run(args: &[String]) {
    let Some((check_only, channel)) = parse(args) else {
        eprintln!("usage: mtg-ai-set-creator {USAGE}");
        std::process::exit(2);
    };
    let source = match mode() {
        Ok(Mode::Install(source)) => source,
        Ok(Mode::Notify(source, copy)) => notify(&source, copy, &channel, check_only),
        Err(off) => {
            eprintln!("no updates: {}", off.describe());
            std::process::exit(3);
        }
    };
    let installed = installed_channel().unwrap_or_default();
    let current = manager(&Source::Url(String::new()), None)
        .map(|manager| manager.get_current_version_as_string())
        .unwrap_or_else(|_| "?".to_string());
    println!("installed: v{current} ({installed}); looking in the {channel} channel {}", source_label(&source));
    println!("HTTPS trusts {}", https::describe(&https::trust()));
    let channels = feed::channels(feed::platform(std::env::consts::OS, std::env::consts::ARCH), &channel);
    let found = match find(&source, &channels, &installed) {
        Ok(Some(found)) => found,
        Ok(None) => {
            println!("up to date");
            return;
        }
        Err(err) => fail(&format!("the update check failed: {err}")),
    };
    let version = found.version().to_string();
    println!("found v{version} in {}", found.channel);
    if check_only {
        return;
    }
    let manager = manager(&source, Some((&found.channel, found.channel == installed))).unwrap_or_else(|err| fail(&err));
    if let Err(err) = manager.download_updates(&found.info, None) {
        fail(&format!("downloading v{version} failed: {err}"));
    }
    println!("downloaded v{version}");
    let silent = silent_install();
    if !silent {
        println!("this user can't write the app's folder: installing asks for an administrator's password");
    }
    if let Err(err) =
        manager.wait_exit_then_apply_updates(&found.info.TargetFullRelease, silent, false, Vec::<String>::new())
    {
        fail(&format!("couldn't start installing v{version}: {err}"));
    }
    println!("v{version} installs when this command has ended");
}

/// `update` in a copy that doesn't update itself: says whether a newer
/// release is out and where its installer (or package) is.
fn notify(source: &Source, copy: CopyKind, channel: &str, check_only: bool) -> ! {
    let current = notice::running_version();
    let what = match copy {
        CopyKind::Portable => "not installed by the installer",
        CopyKind::Package => "installed as a package",
    };
    println!(
        "this copy: v{current} ({what}, doesn't update itself); looking in the {channel} channel {}",
        source_label(source)
    );
    println!("HTTPS trusts {}", https::describe(&https::trust()));
    let platform = (std::env::consts::OS, std::env::consts::ARCH);
    let channels = feed::channels(feed::platform(platform.0, platform.1), channel);
    let release = match notice::look(source, &channels, &current, platform, copy) {
        Ok(Some(release)) if release.newer => release,
        Ok(_) => {
            println!("up to date");
            std::process::exit(0);
        }
        Err(err) => fail(&format!("the update check failed: {err}")),
    };
    println!("v{} available: {}", release.version, release.download().unwrap_or("(no download for this platform)"));
    if let Some(package) = &release.package {
        println!("update with your package manager: download it, then run {}", package.command);
    } else if let Some(page) = &release.page {
        println!("release notes: {page}");
    }
    if check_only {
        std::process::exit(0);
    }
    eprintln!("this copy doesn't update itself: install v{} with the download above", release.version);
    std::process::exit(3);
}

fn fail(message: &str) -> ! {
    eprintln!("{message}");
    std::process::exit(1);
}

#[cfg(test)]
mod parse_tests {
    use super::parse;

    fn parsed(args: &[&str]) -> Option<(bool, String)> {
        parse(&args.iter().map(|arg| arg.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn reads_check_and_the_channel() {
        assert_eq!(parsed(&["--check", "--channel", "beta"]), Some((true, "beta".into())));
        assert_eq!(parsed(&["--channel", "stable"]), Some((false, "stable".into())));
        assert_eq!(parsed(&["--channel", "nightly"]), None);
        // A channel missing its name, or anything else, is a usage error.
        assert_eq!(parsed(&["--check", "--channel"]), None);
        assert_eq!(parsed(&["--check", "--force"]), None);
        assert_eq!(parsed(&["now"]), None);
    }
}
