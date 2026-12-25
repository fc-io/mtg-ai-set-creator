//! The app's own folder in a set, `.mtg/` ([`APP_DIR`]): its session,
//! caches, lock, archive, agent chats, snapshots and an unshared set's
//! history. It belongs to this computer and is trusted as the app's own,
//! so nothing else may put anything there:
//!
//! - nothing records it: the history leaves it out of every commit, by
//!   `info/exclude` ([`crate::history::EXCLUDE`]) for what isn't tracked
//!   and by [`PATHSPECS`] for what a repository already tracks;
//! - a shared set never takes it from GitHub (`crates/sync`, `app_dir.rs`:
//!   what comes in is left out by [`is_app_path`], in any letter case);
//! - the app never follows a `.mtg` that is a link ([`unlink`]), which
//!   would send its writes, and its deletions, out of the set, nor a link
//!   anywhere in it ([`clear_links`]: the app makes none, and git or the
//!   app would write through one, `.mtg/history.git/COMMIT_EDITMSG`
//!   included). The two places every opening of a set goes through call
//!   both: the set's lock (`set_lock::SetLock::acquire`, first) and its
//!   history (`history::History::open`). What the app writes there later
//!   goes through folders checked to be real ([`real_dir`]) to a new file
//!   renamed into place ([`write_replacing`]).

use std::path::{Path, PathBuf};

pub use crate::history::APP_DIR;

/// The pathspecs that keep `git add` off `.mtg` (any letter case, and
/// everything in it), even where a repository tracks files there. A
/// wildcard rather than `.mtg` itself: git refuses an `add` whose
/// pathspec names an ignored path, an excluding one too.
pub const PATHSPECS: [&str; 2] = [":(exclude,icase,glob).mt[g]", ":(exclude,icase,glob).mt[g]/**"];

/// Whether `path` (relative to the set, `/` between its parts) is in the
/// app's folder: its first part is `.mtg` in any letter case, since a
/// case-insensitive disk (macOS, Windows) puts `.MTG/x` in `.mtg/`. Also
/// with what such disks leave out of a name (HFS+'s ignored code points,
/// Windows' trailing dots and spaces), with an NTFS stream after a `:`
/// (`.mtg::$INDEX_ALLOCATION` is the folder itself), and as Windows'
/// short names (`MTG~1`, and the hashed `MT1A2B~1` it falls back to),
/// which name the same folder there: as git's `is_ntfs_dotgit` does for
/// `.git`.
pub fn is_app_path(path: &str) -> bool {
    let first = path.split(['/', '\\']).next().unwrap_or_default();
    let first = first.split(':').next().unwrap_or_default();
    let name: String = first.chars().filter(|c| !hfs_ignored(*c)).collect();
    let name = name.trim_end_matches(['.', ' ']);
    name.eq_ignore_ascii_case(APP_DIR) || is_short_name(name)
}

/// The code points HFS+ leaves out when comparing names (as git's
/// `is_hfs_dotgit`).
fn hfs_ignored(c: char) -> bool {
    matches!(c, '\u{200c}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{206a}'..='\u{206f}' | '\u{feff}')
}

/// `MTG~1`, `mtg~12`: the 8.3 name Windows may give `.mtg`; or, past a
/// few names alike, `MT` and four hex digits of a hash (`MT1A2B~1`). That
/// hash isn't documented (git keeps one it measured per name), so any
/// four hex digits count: a set's own folder is never named so.
fn is_short_name(name: &str) -> bool {
    let Some((base, number)) = name.split_once('~') else { return false };
    let bytes = base.as_bytes();
    let hashed =
        bytes.len() == 6 && bytes[..2].eq_ignore_ascii_case(b"mt") && bytes[2..].iter().all(u8::is_ascii_hexdigit);
    (base.eq_ignore_ascii_case("mtg") || hashed) && !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())
}

/// Removes every link in `<root>/.mtg` (a symbolic link, or a junction on
/// Windows), never what it points to, and anything there that is neither
/// a file nor a folder: a named pipe the app or git would wait on for good
/// (one at a loose object's name hangs every `git status`), a socket, a
/// device. The app makes none (git's only socket is its file-system
/// monitor's, which the app pins off), and it or git would read or write
/// through them out of the set: a set from elsewhere can hold them (an
/// unzipped folder, a clone made before shared sets left `.mtg/` out; tar,
/// rsync or a network share carry pipes). Each entry is judged by the type
/// its folder's listing gives (`DirEntry::file_type`), with no `stat` of
/// its own on macOS, Linux and Windows, so reading the history's objects
/// and the snapshots costs a folder listing, not a look at every file.
/// Taking the set's lock calls it as a window opens the set; it leaves out
/// the history's own repository, `history.git`, which opening the history
/// reads ([`clear_links_in`]). What was removed, relative to the set.
pub fn clear_links(root: &Path) -> std::io::Result<Vec<String>> {
    Ok(clear(root, "")?.removed)
}

/// [`clear_links`] for `<root>/.mtg/<sub>` alone, the folder itself
/// included: the history opening its own repository (`history.git`),
/// where git reads and writes (objects, `COMMIT_EDITMSG`, logs, refs, the
/// index), without walking the rest of `.mtg` each time.
pub fn clear_links_in(root: &Path, sub: &str) -> std::io::Result<Vec<String>> {
    Ok(clear(root, sub)?.removed)
}

/// What [`clear`] did.
pub(crate) struct Cleared {
    /// What it removed, relative to the set.
    pub removed: Vec<String>,
    /// How many entries it read from folder listings.
    pub read: usize,
    /// How many times it asked the file system about a path on its own
    /// (a `stat`), beyond the listings.
    pub looked_up: usize,
}

/// [`clear_links_in`] (all of `.mtg` but `history.git` when `sub` is
/// empty).
pub(crate) fn clear(root: &Path, sub: &str) -> std::io::Result<Cleared> {
    let mut cleared = Cleared { removed: Vec::new(), read: 0, looked_up: 1 };
    let app = root.join(APP_DIR);
    if !app.symlink_metadata().is_ok_and(|meta| meta.is_dir() && !meta.is_symlink()) {
        return Ok(cleared);
    }
    let remove = |path: &Path| std::fs::remove_file(path).or_else(|_| std::fs::remove_dir(path));
    let start = if sub.is_empty() { app } else { app.join(sub) };
    if !sub.is_empty() {
        cleared.looked_up += 1;
        match start.symlink_metadata() {
            Ok(meta) if meta.is_dir() && !meta.is_symlink() => {}
            Ok(_) => {
                remove(&start)?;
                cleared.removed.push(format!("{APP_DIR}/{sub}"));
                return Ok(cleared);
            }
            Err(_) => return Ok(cleared),
        }
    }
    // Folders are only ever pushed as the listing's folders, never a link.
    let mut stack = vec![(start, sub.to_string())];
    while let Some((dir, rel)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            cleared.read += 1;
            let name = entry.file_name().to_string_lossy().into_owned();
            if rel.is_empty() && sub.is_empty() && name == "history.git" {
                continue;
            }
            let rel = if rel.is_empty() { name } else { format!("{rel}/{name}") };
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                stack.push((entry.path(), rel));
            } else if !kind.is_file() {
                // A link (never followed), a pipe, a socket, a device.
                // Windows removes a link to a folder as a folder.
                remove(&entry.path())?;
                cleared.removed.push(format!("{APP_DIR}/{rel}"));
            }
        }
    }
    if !cleared.removed.is_empty() {
        cleared.removed.sort();
        eprintln!(
            "mtg-ai-set-creator: removed {} link(s) or special file(s) in {} the app didn't make ({}); what links \
             pointed to is left as it was",
            cleared.removed.len(),
            root.join(APP_DIR).display(),
            cleared.removed.join(", ")
        );
    }
    Ok(cleared)
}

/// `<root>/.mtg/<rel>` (`/` between parts), made a folder at each level
/// where it isn't one: a link or a file in the way is removed (never what
/// a link points to), so what the app writes there stays in the set.
pub fn real_dir(root: &Path, rel: &str) -> std::io::Result<PathBuf> {
    let mut path = root.to_path_buf();
    for part in std::iter::once(APP_DIR).chain(rel.split('/').filter(|part| !part.is_empty())) {
        path.push(part);
        match path.symlink_metadata() {
            Ok(meta) if meta.is_dir() && !meta.is_symlink() => continue,
            Ok(_) => std::fs::remove_file(&path).or_else(|_| std::fs::remove_dir(&path))?,
            Err(_) => {}
        }
        match std::fs::create_dir(&path) {
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists && path.is_dir() => {}
            other => other?,
        }
    }
    Ok(path)
}

/// Writes `bytes` to `path` through a new file beside it renamed over it,
/// so a link at `path` is replaced rather than written through.
pub fn write_replacing(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let temp = path.with_file_name(crate::git_safety::unique(&format!(".{name}.new")));
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .and_then(|mut file| std::io::Write::write_all(&mut file, bytes));
    let renamed = written.and_then(|()| std::fs::rename(&temp, path));
    if renamed.is_err() {
        std::fs::remove_file(&temp).ok();
    }
    renamed
}

/// Removes `<root>/.mtg` when it is a link (a symbolic link, or a
/// junction on Windows), never what it points to, so the app makes a real
/// folder there rather than writing, and deleting, wherever it points.
/// Where it pointed, when there was one.
pub fn unlink(root: &Path) -> std::io::Result<Option<PathBuf>> {
    let path = root.join(APP_DIR);
    match path.symlink_metadata() {
        Ok(meta) if meta.is_symlink() => {
            let target = std::fs::read_link(&path).unwrap_or_default();
            // Windows removes a link to a folder as a folder.
            std::fs::remove_file(&path).or_else(|_| std::fs::remove_dir(&path))?;
            eprintln!(
                "mtg-ai-set-creator: {} was a link to {}; the app keeps its own folder there instead (what it \
                 pointed to is left as it was)",
                path.display(),
                target.display()
            );
            Ok(Some(target))
        }
        _ => Ok(None),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn the_app_folder_in_any_spelling_a_disk_takes_for_it() {
        for path in [
            ".mtg",
            ".mtg/x",
            ".MTG/x",
            ".Mtg/snapshots/abc/card art",
            ".mtg\\x",
            ".mtg./x",
            ".mtg . /x",
            ".m\u{200c}tg/x",
            "\u{feff}.mtg",
            "MTG~1/x",
            "mtg~12",
            ".mtg:stream/x",
            ".mtg::$INDEX_ALLOCATION/x",
            ".MTG . :x",
            "MT1A2B~1/x",
            "mtf00d~3",
        ] {
            assert!(is_app_path(path), "{path:?}");
        }
        for path in [
            "mtg/x",
            "card/.mtg",
            "card/x.toml",
            ".mtgx/y",
            ".mt/g",
            "MTG~/x",
            "MTG~1a",
            "",
            ".git/x",
            ".mtgx:y",
            "MTXYZW~1",
            "MT1A2B",
            "MT1A2B3~1",
            "XT1A2B~1",
        ] {
            assert!(!is_app_path(path), "{path:?}");
        }
    }

    #[cfg(unix)]
    fn linked_mtg() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let (root, outside) = (dir.path().join("set"), dir.path().join("outside"));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("precious.txt"), "mine").unwrap();
        std::os::unix::fs::symlink(&outside, root.join(APP_DIR)).unwrap();
        (dir, root, outside)
    }

    #[cfg(unix)]
    fn untouched(outside: &Path) {
        let names: Vec<_> = std::fs::read_dir(outside).unwrap().map(|entry| entry.unwrap().file_name()).collect();
        assert_eq!(names, ["precious.txt"], "nothing written outside the set");
    }

    #[cfg(unix)]
    #[test]
    fn history_open_keeps_its_own_folder_rather_than_a_linked_mtg() {
        let (_dir, root, outside) = linked_mtg();
        let history = crate::history::History::open(&root).unwrap();
        std::fs::write(root.join("set.toml"), "name = \"A\"\n").unwrap();
        history.commit("Snapshot on opening").unwrap();
        let meta = root.join(APP_DIR).symlink_metadata().unwrap();
        assert!(meta.is_dir() && !meta.is_symlink());
        assert!(root.join(".mtg/history.git/HEAD").is_file());
        untouched(&outside);
    }

    #[cfg(unix)]
    #[test]
    fn set_lock_acquire_keeps_its_own_folder_rather_than_a_linked_mtg() {
        let (_dir, root, outside) = linked_mtg();
        let lock = crate::set_lock::SetLock::acquire(&root, &crate::set_lock::Holder::default()).unwrap();
        assert!(root.join(".mtg/open.lock").is_file());
        drop(lock);
        untouched(&outside);
        // A dangling link goes too.
        std::fs::remove_dir_all(root.join(APP_DIR)).unwrap();
        std::os::unix::fs::symlink(root.join("nowhere"), root.join(APP_DIR)).unwrap();
        assert_eq!(unlink(&root).unwrap(), Some(root.join("nowhere")));
        assert!(root.join(APP_DIR).symlink_metadata().is_err());
        assert_eq!(unlink(&root).unwrap(), None, "nothing to do");
    }

    /// The files `HEAD` records.
    fn tracked(history: &crate::history::History) -> Vec<String> {
        history.git(&["ls-tree", "-r", "--name-only", "HEAD"]).unwrap().lines().map(String::from).collect()
    }

    /// [`PATHSPECS`] must leave `git add` working on every set: git fails
    /// an `add` whose pathspec names an ignored path, an excluding one
    /// too, and `.mtg/` is there and ignored in every set the app opened
    /// (`:(exclude).mtg` made every commit fail so).
    #[test]
    fn an_ordinary_set_commits_as_ever_shared_or_not() {
        for shared in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            std::fs::create_dir_all(root.join("card art")).unwrap();
            std::fs::create_dir_all(root.join("card")).unwrap();
            std::fs::write(root.join("set.toml"), "name = \"A\"\n").unwrap();
            std::fs::write(root.join("card/bear.toml"), "name = \"Bear\"\n").unwrap();
            std::fs::write(root.join("card art/Bear.png"), "bear").unwrap();
            if shared {
                for args in [&["init", "-q", "--initial-branch=main"][..], &["config", "mtg.sync", "true"]] {
                    let output = crate::git::command().current_dir(root).args(args).output().unwrap();
                    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
                }
            }
            let history = crate::history::History::open(root).unwrap();
            assert_eq!(history.is_shared(), shared);
            // The app's folder is there, as in every set the app opened.
            std::fs::create_dir_all(root.join(APP_DIR)).unwrap();
            std::fs::write(root.join(".mtg/session.toml"), "view = 1\n").unwrap();
            assert!(history.commit("Snapshot").unwrap().is_some(), "shared: {shared}");
            assert_eq!(tracked(&history), ["card art/Bear.png", "card/bear.toml", "set.toml"], "shared: {shared}");
            assert_eq!(history.commit("Nothing").unwrap(), None, "shared: {shared}");
            std::fs::write(root.join("card/bear.toml"), "name = \"Big Bear\"\n").unwrap();
            std::fs::write(root.join("card/wolf.toml"), "name = \"Wolf\"\n").unwrap();
            assert!(history.commit_files("Edit", &["card/bear.toml".into()]).unwrap().is_some());
            assert_eq!(history.git(&["show", "HEAD:card/bear.toml"]).unwrap(), "name = \"Big Bear\"\n");
            assert!(history.commit("Wolf").unwrap().is_some());
            let all = tracked(&history);
            assert_eq!(all, ["card art/Bear.png", "card/bear.toml", "card/wolf.toml", "set.toml"], "shared: {shared}");
        }
    }

    #[test]
    fn history_never_commits_the_app_folder_even_where_it_is_tracked() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let history = crate::history::History::open(root).unwrap();
        std::fs::write(root.join("set.toml"), "name = \"A\"\n").unwrap();
        // Ignored as a shared set's `.gitignore` has it.
        std::fs::write(root.join(".gitignore"), ".mtg/\n").unwrap();
        std::fs::create_dir_all(root.join(".MTG")).unwrap();
        std::fs::write(root.join(".MTG/state"), "from elsewhere").unwrap();
        // Tracked as a repository from elsewhere could have it.
        history.git(&["add", "-f", "--", ".MTG/state"]).unwrap();
        history.commit("First").unwrap();
        std::fs::write(root.join(".MTG/state"), "this computer's").unwrap();
        std::fs::write(root.join("set.toml"), "name = \"B\"\n").unwrap();
        history.commit("Edit set.toml").unwrap();
        assert_eq!(history.git(&["show", "HEAD:.MTG/state"]).unwrap(), "from elsewhere");
        history.commit_files("Edit", &[".MTG/state".into()]).unwrap();
        assert_eq!(history.git(&["show", "HEAD:.MTG/state"]).unwrap(), "from elsewhere");
        // Other files are committed as ever, `.mtg`-like names too.
        std::fs::write(root.join(".mtgx"), "kept").unwrap();
        history.commit("Edit .mtgx").unwrap();
        assert_eq!(history.git(&["show", "HEAD:.mtgx"]).unwrap(), "kept");
        assert_eq!(history.git(&["show", "HEAD:set.toml"]).unwrap(), "name = \"B\"\n");
    }

    /// A named pipe at `path`, made by `mkfifo` (which ends at once).
    #[cfg(unix)]
    pub(crate) fn fifo(path: &Path) {
        let made = std::process::Command::new("mkfifo").arg(path).status().unwrap();
        assert!(made.success());
    }

    /// Opening a set reads the history's objects and the snapshots again,
    /// for pipes and links among them, but by their folders' listings
    /// alone: counted, not timed, a `stat` for `.mtg` and the folder it
    /// starts from and none per file, however many there are. Each is read
    /// once per opening: the lock's walk leaves `history.git` to the
    /// history's. Nothing here reads from a pipe, so a regression fails
    /// rather than hangs.
    #[cfg(unix)]
    #[test]
    fn opening_a_set_reads_its_stores_by_listing_alone() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let (root, outside) = (dir.path().join("set"), dir.path().join("outside"));
        std::fs::create_dir_all(&outside).unwrap();
        let app = root.join(APP_DIR);
        let objects = app.join("history.git/objects");
        let snapshot = app.join("snapshots/0123456789abcdef0123456789abcdef01234567/card art");
        for store in [objects.join("ab"), objects.join("pack"), snapshot.clone()] {
            std::fs::create_dir_all(&store).unwrap();
            for i in 0..1500 {
                std::fs::write(store.join(format!("f{i}")), "x").unwrap();
            }
        }
        std::fs::create_dir_all(app.join("agent/chats")).unwrap();
        std::fs::write(app.join("session.toml"), "view = 1\n").unwrap();
        symlink(outside.join("chat"), app.join("agent/chats/one.json")).unwrap();
        symlink(&outside, app.join("snapshots/fedcba9876543210fedcba9876543210fedcba98")).unwrap();
        symlink(outside.join("art"), snapshot.join("planted.png")).unwrap();
        fifo(&snapshot.join("pipe.png"));
        // At a loose object's name: git would wait on it for good.
        fifo(&objects.join("ab/cdef0123456789abcdef0123456789abcdef01"));
        symlink(&outside, objects.join("cd")).unwrap();
        symlink(outside.join("pack"), objects.join("pack/pack-1.pack")).unwrap();
        let lock = clear(&root, "").unwrap();
        assert_eq!(
            lock.removed,
            [
                ".mtg/agent/chats/one.json",
                ".mtg/snapshots/0123456789abcdef0123456789abcdef01234567/card art/pipe.png",
                ".mtg/snapshots/0123456789abcdef0123456789abcdef01234567/card art/planted.png",
                ".mtg/snapshots/fedcba9876543210fedcba9876543210fedcba98",
            ]
        );
        assert!(lock.looked_up <= 2, "looked up {} paths", lock.looked_up);
        assert!((1500..1600).contains(&lock.read), "read {} entries, the history's left to it", lock.read);
        // The history opening its own repository: that folder alone.
        symlink(&outside, app.join("session.json")).unwrap();
        let history = clear(&root, "history.git").unwrap();
        assert_eq!(
            history.removed,
            [
                ".mtg/history.git/objects/ab/cdef0123456789abcdef0123456789abcdef01",
                ".mtg/history.git/objects/cd",
                ".mtg/history.git/objects/pack/pack-1.pack",
            ]
        );
        assert!(history.looked_up <= 2, "looked up {} paths", history.looked_up);
        assert!((3000..3100).contains(&history.read), "read {} entries", history.read);
        // And `history.git` itself a link.
        std::fs::remove_dir_all(app.join("history.git")).unwrap();
        symlink(&outside, app.join("history.git")).unwrap();
        assert_eq!(clear_links_in(&root, "history.git").unwrap(), [".mtg/history.git"]);
    }
}
