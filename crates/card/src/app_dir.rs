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
//!   would send its writes, and its deletions, out of the set. The two
//!   places every opening of a set goes through call it: the set's lock
//!   (`set_lock::SetLock::acquire`, first) and its history
//!   (`history::History::open`).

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
/// Windows' trailing dots and spaces) and as Windows' short name
/// (`MTG~1`), which name the same folder there.
pub fn is_app_path(path: &str) -> bool {
    let first = path.split(['/', '\\']).next().unwrap_or_default();
    let name: String = first.chars().filter(|c| !hfs_ignored(*c)).collect();
    let name = name.trim_end_matches(['.', ' ']);
    name.eq_ignore_ascii_case(APP_DIR) || is_short_name(name)
}

/// The code points HFS+ leaves out when comparing names (as git's
/// `is_hfs_dotgit`).
fn hfs_ignored(c: char) -> bool {
    matches!(c, '\u{200c}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{206a}'..='\u{206f}' | '\u{feff}')
}

/// `MTG~1`, `mtg~12`: the 8.3 name Windows may give `.mtg`.
fn is_short_name(name: &str) -> bool {
    let Some((base, number)) = name.split_once('~') else { return false };
    base.eq_ignore_ascii_case("mtg") && !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())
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
mod tests {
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
        ] {
            assert!(is_app_path(path), "{path:?}");
        }
        for path in ["mtg/x", "card/.mtg", "card/x.toml", ".mtgx/y", ".mt/g", "MTG~/x", "MTG~1a", "", ".git/x"] {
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
}
