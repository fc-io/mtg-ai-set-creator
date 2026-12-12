//! `mtg-ai-set-creator update`: the update check without a window
//! (`docs/cli.md`): looks in the feed as the app does, downloads a newer
//! release and hands it to Velopack's updater, which installs it once this
//! process has ended. For scripts, and the update test
//! (`.github/workflows/update-test.yml`).

use super::*;

pub const USAGE: &str = "update [--check] [--channel stable|beta]";

/// Runs `update` with the arguments after it. Exits 1 when the check or
/// the download fails and 3 when this app doesn't update itself.
pub fn run(args: &[String]) {
    let flag = |name: &str| args.iter().position(|arg| arg == name).and_then(|i| args.get(i + 1)).cloned();
    let check_only = args.iter().any(|arg| arg == "--check");
    let channel = flag("--channel").unwrap_or_else(|| settings::get(Key::UpdateChannel));
    if !matches!(channel.as_str(), "stable" | "beta") {
        eprintln!("usage: mtg-ai-set-creator {USAGE}");
        std::process::exit(2);
    }
    let source = match gate() {
        Ok(source) => source,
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

fn fail(message: &str) -> ! {
    eprintln!("{message}");
    std::process::exit(1);
}
