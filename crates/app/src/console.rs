//! The subcommands' console on Windows, where the release build is a GUI
//! program with none: a subcommand attaches to the console of the program
//! that started it, `mtg-ai-set-creator-cli.exe` (`crates/cli_launcher`)
//! or a terminal, so what it prints shows there (`docs/production-builds.md`,
//! "Windows").

/// The subcommands `run_subcommand` runs, by their first argument; anything
/// else opens the window.
pub const SUBCOMMANDS: &[&str] = &[
    "init",
    "export-cockatrice",
    "render",
    "print",
    "runs",
    "boosters",
    "generate-art",
    "import-mse",
    "export-mse",
    "agent-eval",
    "mcp",
    "update",
    "-V",
    "--version",
    "-h",
    "--help",
    "help",
];

/// Whether the arguments after the program name run a subcommand.
pub fn is_subcommand(first: Option<&str>) -> bool {
    first.is_some_and(|first| SUBCOMMANDS.contains(&first))
}

/// Attaches to the parent's console, keeping the standard handles the
/// process was given (the stub's console, or a pipe or file when redirected).
/// Does nothing where there is no parent console, or the process has one.
#[cfg(windows)]
pub fn attach() {
    use std::ffi::c_void;
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    // STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE: -10, -11, -12.
    const STD: [u32; 3] = [-10i32 as u32, -11i32 as u32, -12i32 as u32];
    const INVALID: *mut c_void = -1isize as *mut c_void;
    unsafe extern "system" {
        fn GetStdHandle(which: u32) -> *mut c_void;
        fn SetStdHandle(which: u32, handle: *mut c_void) -> i32;
        fn AttachConsole(process: u32) -> i32;
    }
    // SAFETY: plain Win32 calls on this process's standard handles.
    unsafe {
        let given = STD.map(|which| GetStdHandle(which));
        if AttachConsole(ATTACH_PARENT_PROCESS) == 0 {
            return;
        }
        for (which, handle) in STD.into_iter().zip(given) {
            if !handle.is_null() && handle != INVALID {
                SetStdHandle(which, handle);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subcommands_are_told_from_opening_a_set() {
        for name in ["render", "init", "--version", "help", "generate-art"] {
            assert!(is_subcommand(Some(name)), "{name}");
        }
        for args in [None, Some("My Set"), Some("C:\\Sets\\render"), Some("--veloapp-install"), Some("")] {
            assert!(!is_subcommand(args), "{args:?}");
        }
    }

    /// Every arm of `run_subcommand` is in `SUBCOMMANDS`, and nothing else.
    #[test]
    fn subcommands_match_run_subcommand() {
        let main = include_str!("main.rs");
        let body = &main[main.find("fn run_subcommand").unwrap()..];
        let body = &body[..body.find("\n}\n").unwrap()];
        let mut arms = Vec::new();
        for line in body.lines().map(str::trim).filter(|line| line.starts_with("Some(\"")) {
            let pattern = &line["Some(".len()..line.find(")").unwrap()];
            arms.extend(pattern.split('|').map(|name| name.trim().trim_matches('"')));
        }
        let mut expected = SUBCOMMANDS.to_vec();
        arms.sort();
        expected.sort();
        assert_eq!(arms, expected);
    }
}
