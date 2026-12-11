//! `mtg-ai-set-creator-cli`: runs the app beside it with the same arguments,
//! standard input and output and exit code, for the subcommands
//! (`docs/cli.md`).
//!
//! On Windows the app, `MTG AI Set Creator.exe`, is a GUI program
//! (`windows_subsystem`), so a terminal doesn't wait for it and it has no
//! console to print to. This stub is a console program of a few hundred KB:
//! the terminal waits for it, it starts the app with its own console's
//! handles and waits for it, and the app attaches to that console
//! (`crates/app/src/console.rs`). So the Windows zip holds the app once
//! (`script/bundle-windows`, `docs/production-builds.md`).

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

/// The app's file name beside the stub.
#[cfg(windows)]
const APP: &str = "MTG AI Set Creator.exe";
#[cfg(not(windows))]
const APP: &str = "mtg-ai-set-creator";

/// The app beside the stub at `launcher`.
fn app_exe(launcher: &Path) -> PathBuf {
    launcher.parent().unwrap_or(Path::new(".")).join(APP)
}

/// The stub's exit code for the app's: as it is, else (killed by a signal,
/// or a code out of range) 1.
#[cfg_attr(windows, allow(dead_code))]
fn exit_code(code: Option<i32>) -> ExitCode {
    code.and_then(|code| u8::try_from(code).ok()).map_or(ExitCode::FAILURE, ExitCode::from)
}

fn main() -> ExitCode {
    let launcher = std::env::current_exe().unwrap_or_else(|_| PathBuf::from(APP));
    let app = app_exe(&launcher);
    // Ctrl+C reaches every program on the console: the app stops on it, and
    // the stub waits for it to, to pass on its exit code.
    #[cfg(windows)]
    ignore_ctrl_c();
    match Command::new(&app).args(std::env::args_os().skip(1)).status() {
        // Windows exit codes are 32-bit (an NTSTATUS on a crash): passed on
        // whole, as the console copy of the app had them.
        #[cfg(windows)]
        Ok(status) => std::process::exit(status.code().unwrap_or(1)),
        #[cfg(not(windows))]
        Ok(status) => exit_code(status.code()),
        Err(err) => {
            // slash-ok: a real file path, shown as is.
            eprintln!("mtg-ai-set-creator-cli: couldn't run {}: {err}", app.display());
            ExitCode::from(127)
        }
    }
}

#[cfg(windows)]
fn ignore_ctrl_c() {
    unsafe extern "system" {
        fn SetConsoleCtrlHandler(handler: Option<unsafe extern "system" fn(u32) -> i32>, add: i32) -> i32;
    }
    // SAFETY: a null handler with add = TRUE makes this process ignore Ctrl+C.
    unsafe {
        SetConsoleCtrlHandler(None, 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_is_beside_the_stub() {
        let dir = Path::new("some dir").join("MTG AI Set Creator");
        assert_eq!(app_exe(&dir.join("mtg-ai-set-creator-cli.exe")), dir.join(APP));
        assert_eq!(app_exe(Path::new("mtg-ai-set-creator-cli")), Path::new("").join(APP));
    }

    #[test]
    fn exit_codes_pass_through() {
        assert_eq!(exit_code(Some(0)), ExitCode::SUCCESS);
        assert_eq!(exit_code(Some(2)), ExitCode::from(2));
        assert_eq!(exit_code(None), ExitCode::FAILURE);
        assert_eq!(exit_code(Some(-1)), ExitCode::FAILURE);
    }
}
