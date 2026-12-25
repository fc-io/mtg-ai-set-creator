//! What differs on Windows, in one place for every crate: starting the
//! command-line tools the app runs (`git`, `curl`, `codex`, …) without a
//! console window, absolute paths without the `\\?\` prefix, the file
//! names Windows keeps for its devices, and what counts as a link.

/// Whether `meta` (from `symlink_metadata`, which doesn't follow links)
/// is a link: a symbolic link, or on Windows also a junction. std's
/// `FileType` takes a reparse point for a link exactly when it names
/// another place (a symbolic link's or a junction's tag); a file or folder
/// that is a reparse point of another kind, such as everything OneDrive
/// keeps (Documents, by default on Windows 11), is a file or a folder.
/// Never test Windows' reparse-point attribute instead: OneDrive sets it.
pub fn is_link(meta: &std::fs::Metadata) -> bool {
    meta.file_type().is_symlink()
}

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

/// The regular file at `path` (links followed), opened to read; never
/// anything else. A named pipe, a device or a socket a set brings (a tar,
/// rsync or a network share keeps them) isn't opened at all, as reading
/// one waits for ever or never ends; the open itself can't wait (it is
/// non-blocking on Unix), and the opened handle is checked to be a
/// regular file too, in case one was swapped in after the first check.
///
/// The handle returned reads as a plain open's does: once it is known to
/// be a regular file, it is made blocking again, so a file a cloud folder
/// (iCloud Drive, Dropbox, Google Drive) keeps online reads as before.
/// And on macOS a non-blocking open of a file such a provider holds a
/// lease on fails at once (`EWOULDBLOCK`) where a plain open waits a
/// moment: a pipe never fails so (it opens at once without a writer), so
/// then the file is looked at again and, still a regular file, opened
/// plainly.
pub fn open_regular(path: &Path) -> std::io::Result<std::fs::File> {
    open_regular_with(path, &open_nonblocking)
}

/// [`open_regular`] with its non-blocking open given (a test's stands in
/// for a lease).
fn open_regular_with(
    path: &Path,
    nonblocking: &dyn Fn(&Path) -> std::io::Result<std::fs::File>,
) -> std::io::Result<std::fs::File> {
    let not_regular = || std::io::Error::new(std::io::ErrorKind::InvalidInput, "not a regular file");
    if !std::fs::metadata(path)?.is_file() {
        return Err(not_regular());
    }
    let file = match nonblocking(path) {
        Ok(file) => file,
        Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
            if !std::fs::metadata(path)?.is_file() {
                return Err(not_regular());
            }
            std::fs::File::open(path).map_err(not_downloaded)?
        }
        Err(err) => return Err(not_downloaded(err)),
    };
    if !file.metadata()?.is_file() {
        return Err(not_regular());
    }
    blocking(&file)?;
    Ok(file)
}

/// Opens `path` to read without waiting (`O_NONBLOCK` on Unix): a named
/// pipe swapped in after the look at it opens at once rather than waiting
/// for a writer.
fn open_nonblocking(path: &Path) -> std::io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.custom_flags(libc::O_NONBLOCK);
    }
    options.open(path)
}

/// Makes `file` blocking (clears `O_NONBLOCK`), so its reads are a plain
/// open's.
fn blocking(file: &std::fs::File) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd as _;
        let fd = file.as_raw_fd();
        // SAFETY: `fcntl` on the descriptor `file` owns and keeps open.
        let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
        if flags < 0 {
            return Err(std::io::Error::last_os_error());
        }
        if flags & libc::O_NONBLOCK != 0 && unsafe { libc::fcntl(fd, libc::F_SETFL, flags & !libc::O_NONBLOCK) } < 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    #[cfg(not(unix))]
    let _ = file;
    Ok(())
}

/// `err`, said so a person can act on it when it is macOS's `EDEADLK` for
/// a file a cloud folder keeps online and this process may not fetch.
fn not_downloaded(err: std::io::Error) -> std::io::Error {
    #[cfg(target_os = "macos")]
    if err.raw_os_error() == Some(libc::EDEADLK) {
        return std::io::Error::new(
            err.kind(),
            "the file isn't downloaded yet: it is in iCloud Drive or another cloud folder that keeps files online. \
             Open it in Finder to download it, then try again",
        );
    }
    err
}

/// The bytes of the regular file at `path` ([`open_regular`]).
pub fn read_regular(path: &Path) -> std::io::Result<Vec<u8>> {
    read_regular_with(path, &open_regular, &mut |file, bytes| std::io::Read::read_to_end(file, bytes).map(drop))
}

/// The first `n` bytes (or fewer) of the regular file at `path`
/// ([`read_regular`]).
pub fn read_regular_head(path: &Path, n: u64) -> std::io::Result<Vec<u8>> {
    read_regular_with(path, &open_regular, &mut |file, bytes| {
        std::io::Read::read_to_end(&mut std::io::Read::take(file, n), bytes).map(drop)
    })
}

/// [`read_regular`] with its open and read given (a test's stand in). A
/// read that would wait (`EAGAIN`) is read again, whole, from a plain,
/// blocking open; one that fails is said ([`not_downloaded`]), never
/// taken for an empty file.
fn read_regular_with(
    path: &Path,
    open: &dyn Fn(&Path) -> std::io::Result<std::fs::File>,
    read: &mut dyn FnMut(&mut std::fs::File, &mut Vec<u8>) -> std::io::Result<()>,
) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    match read(&mut open(path)?, &mut bytes) {
        Ok(()) => return Ok(bytes),
        Err(err) if err.kind() != std::io::ErrorKind::WouldBlock => return Err(not_downloaded(err)),
        Err(_) => bytes.clear(),
    }
    let not_regular = || std::io::Error::new(std::io::ErrorKind::InvalidInput, "not a regular file");
    if !std::fs::metadata(path)?.is_file() {
        return Err(not_regular());
    }
    let mut file = std::fs::File::open(path).map_err(not_downloaded)?;
    if !file.metadata()?.is_file() {
        return Err(not_regular());
    }
    read(&mut file, &mut bytes).map_err(not_downloaded)?;
    Ok(bytes)
}

/// The text of the regular file at `path` ([`open_regular`]).
pub fn read_text(path: &Path) -> std::io::Result<String> {
    String::from_utf8(read_regular(path)?).map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))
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

    #[cfg(unix)]
    #[test]
    fn a_link_is_a_link_wherever_it_points_and_nothing_else_is() {
        let dir = tempfile::tempdir().unwrap();
        let (file, folder) = (dir.path().join("file"), dir.path().join("folder"));
        std::fs::write(&file, "x").unwrap();
        std::fs::create_dir(&folder).unwrap();
        for (name, target) in
            [("to-file", file.clone()), ("to-folder", folder.clone()), ("dangling", dir.path().join("none"))]
        {
            std::os::unix::fs::symlink(target, dir.path().join(name)).unwrap();
        }
        let link = |name: &str| is_link(&dir.path().join(name).symlink_metadata().unwrap());
        assert!(link("to-file") && link("to-folder") && link("dangling"));
        assert!(!link("file") && !link("folder"));
    }

    #[test]
    fn windows_device_names_are_known_in_any_case_and_with_any_extension() {
        for device in ["CON", "con", "Nul", "aux.json", "prn.tar.gz", "COM1", "lpt9.toml", "com0", "nul "] {
            assert!(is_device_name(device), "{device}");
        }
        for file in ["console", "com10", "com", "lpt", "nul_2", "xcon", "", ".con", "comx"] {
            assert!(!is_device_name(file), "{file}");
        }
    }

    /// Only a regular file is read: a named pipe (whose open would wait
    /// for a writer for ever), a folder or a device is refused without
    /// waiting; a link to a regular file is followed.
    #[cfg(unix)]
    #[test]
    fn only_a_regular_file_is_opened_to_read() {
        let dir = tempfile::tempdir().unwrap();
        let [file, fifo, link] = ["set.toml", "pipe.toml", "link.toml"].map(|name| dir.path().join(name));
        std::fs::write(&file, "name = \"A\"\n").unwrap();
        assert!(std::process::Command::new("mkfifo").arg(&fifo).status().unwrap().success());
        std::os::unix::fs::symlink(&file, &link).unwrap();
        assert_eq!(read_text(&file).unwrap(), "name = \"A\"\n");
        assert_eq!(read_text(&link).unwrap(), "name = \"A\"\n");
        for refused in [fifo.as_path(), dir.path(), Path::new("/dev/zero")] {
            let err = open_regular(refused).expect_err("not a regular file");
            assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput, "{}", refused.display());
        }
        assert_eq!(read_text(&dir.path().join("gone")).unwrap_err().kind(), std::io::ErrorKind::NotFound);
    }

    /// The handle returned reads as a plain open's: `O_NONBLOCK`, there
    /// only so the open can't wait on a pipe, is cleared once it is known
    /// to be a regular file.
    #[cfg(unix)]
    #[test]
    fn the_file_returned_reads_as_a_plain_opens() {
        use std::os::fd::AsRawFd as _;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.md");
        std::fs::write(&path, "# Notes\n").unwrap();
        let file = open_regular(&path).unwrap();
        let flags = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETFL) };
        assert!(flags >= 0 && flags & libc::O_NONBLOCK == 0, "non-blocking: {flags:#x}");
    }

    /// A non-blocking open that fails as one of a file a cloud provider
    /// holds a lease on does (`EWOULDBLOCK`) is tried again plainly, for a
    /// regular file only: a pipe put there meanwhile isn't opened (the
    /// test's writer would see it). A read that would wait is read again
    /// from a plain open, and a file not downloaded says so.
    #[cfg(unix)]
    #[test]
    fn a_file_a_cloud_folder_holds_is_read_as_a_plain_open_would() {
        use std::cell::Cell;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.md");
        std::fs::write(&path, "# Notes\n").unwrap();
        let would_block = || std::io::Error::from(std::io::ErrorKind::WouldBlock);
        let tries = Cell::new(0);
        let leased = |_: &Path| {
            tries.set(tries.get() + 1);
            Err(would_block())
        };
        let mut text = String::new();
        std::io::Read::read_to_string(&mut open_regular_with(&path, &leased).unwrap(), &mut text).unwrap();
        assert_eq!((text.as_str(), tries.get()), ("# Notes\n", 1));

        // A pipe swapped in before the plain open: refused, never opened.
        // A writer shows whether a reader opened it (and lets one go that
        // did, rather than the test waiting for ever).
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};
        let pipe = dir.path().join("pipe.md");
        std::fs::write(&pipe, "x").unwrap();
        let (checked, opened) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let writer = std::cell::RefCell::new(None);
        let swapped = |path: &Path| {
            std::fs::remove_file(path).unwrap();
            assert!(std::process::Command::new("mkfifo").arg(path).status().unwrap().success());
            let (path, checked, opened) = (path.to_path_buf(), checked.clone(), opened.clone());
            writer.borrow_mut().replace(std::thread::spawn(move || {
                let open = std::fs::OpenOptions::new().write(true).open(&path);
                if open.is_ok() && !checked.load(Ordering::SeqCst) {
                    opened.store(true, Ordering::SeqCst);
                }
            }));
            Err(would_block())
        };
        let err = open_regular_with(&pipe, &swapped).map(drop).unwrap_err();
        checked.store(true, Ordering::SeqCst);
        use std::os::unix::fs::OpenOptionsExt as _;
        let reader = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(&pipe).unwrap();
        writer.borrow_mut().take().unwrap().join().unwrap();
        drop(reader);
        assert!(!opened.load(Ordering::SeqCst), "the pipe was opened");
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput, "{err}");

        // A read that would wait: read again, whole, from a plain open.
        let reads = Cell::new(0);
        let mut read = |file: &mut std::fs::File, bytes: &mut Vec<u8>| {
            reads.set(reads.get() + 1);
            match reads.get() {
                1 => {
                    bytes.extend_from_slice(b"# No");
                    Err(would_block())
                }
                _ => std::io::Read::read_to_end(file, bytes).map(drop),
            }
        };
        assert_eq!(read_regular_with(&path, &open_regular, &mut read).unwrap(), b"# Notes\n");

        // Not downloaded, and this process may not fetch it: said so.
        #[cfg(target_os = "macos")]
        {
            let mut deadlock =
                |_: &mut std::fs::File, _: &mut Vec<u8>| Err(std::io::Error::from_raw_os_error(libc::EDEADLK));
            let err = read_regular_with(&path, &open_regular, &mut deadlock).unwrap_err();
            assert!(err.to_string().contains("isn't downloaded yet"), "{err}");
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
