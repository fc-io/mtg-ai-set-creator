//! What differs on Windows, in one place for every crate: starting the
//! command-line tools the app runs (`git`, `curl`, `codex`, …) without a
//! console window, absolute paths without the `\\?\` prefix, and the file
//! names Windows keeps for its devices.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

/// `Command::new(program)`, which on Windows opens no console window: the
/// app is a GUI program there, and each console tool it started would
/// otherwise flash a window of its own. Use it for every tool the app runs
/// in the background.
pub fn command(program: impl AsRef<OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// The absolute, resolved path of `path` ([`Path::canonicalize`]), but on
/// Windows as `C:\…` rather than `\\?\C:\…`: a verbatim path doesn't take
/// `/` as a separator (so `root.join("card/x.toml")` would name nothing),
/// and git, `cmd` and people don't expect it.
pub fn canonical(path: &Path) -> std::io::Result<PathBuf> {
    dunce::canonicalize(path)
}

/// [`canonical`], or `path` as it is if it can't be resolved.
pub fn canonical_or_same(path: &Path) -> PathBuf {
    canonical(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Whether a file named `name` (with whatever extension) would be one of
/// Windows' devices, `CON`, `PRN`, `AUX`, `NUL`, `COM0`…`COM9` or
/// `LPT0`…`LPT9`, in any case: there, `nul.toml` and `Con.json` name the
/// device, not a file. The part before the first `.` counts, trailing
/// spaces dropped. Checked on every platform, so a name made on a Mac
/// still works on Windows.
pub fn is_device_name(name: &str) -> bool {
    let base = name.split('.').next().unwrap_or_default().trim_end_matches(' ').to_ascii_uppercase();
    matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (base.len() == 4 && base.as_bytes()[3].is_ascii_digit() && matches!(&base[..3], "COM" | "LPT"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_device_names_are_known_in_any_case_and_with_any_extension() {
        for device in ["CON", "con", "Nul", "aux.json", "prn.tar.gz", "COM1", "lpt9.toml", "com0", "nul "] {
            assert!(is_device_name(device), "{device}");
        }
        for file in ["console", "com10", "com", "lpt", "nul_2", "xcon", "", ".con", "comx"] {
            assert!(!is_device_name(file), "{file}");
        }
    }

    #[test]
    fn canonical_paths_join_with_slashes() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("card")).unwrap();
        std::fs::write(dir.path().join("card").join("bolt.toml"), "").unwrap();
        let root = canonical(dir.path()).unwrap();
        assert!(!root.to_string_lossy().starts_with(r"\\?\"), "{}", root.display());
        assert!(root.join("card/bolt.toml").is_file());
    }
}
