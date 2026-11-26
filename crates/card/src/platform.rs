//! What differs on Windows, in one place for every crate: starting the
//! command-line tools the app runs (`git`, `curl`, `codex`, …) without a
//! console window, and absolute paths without the `\\?\` prefix.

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

#[cfg(test)]
mod tests {
    use super::*;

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
