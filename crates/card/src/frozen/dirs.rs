//! Folders a snapshot is written in, made and checked one level at a
//! time so that nothing planted in the set (a set from GitHub may carry
//! files under `.mtg/`: git protects only `.git`) can send a write, or a
//! deletion, out of the set: `<set>/.mtg` must be a real folder, never a
//! link, and is never changed here; inside it, a link or file where one
//! of the snapshot's folders belongs is removed (a link itself, never
//! what it points to) and a real folder made in its place.

use std::fs;
use std::io::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};

/// Whether `path` is a folder itself: not a link to one, nor (on Windows)
/// a junction or other reparse point.
pub(super) fn real_dir(path: &Path) -> bool {
    let Ok(meta) = path.symlink_metadata() else { return false };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt as _;
        if meta.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    meta.is_dir()
}

/// Removes what is at `path`, whatever it is, without following it: a
/// link itself, a file, or a folder and what is in it (which
/// `remove_dir_all` never follows out of it). Nothing there is fine.
pub(super) fn remove(path: &Path) -> Result<()> {
    let Ok(meta) = path.symlink_metadata() else { return Ok(()) };
    if meta.is_dir() && !meta.is_symlink() {
        return fs::remove_dir_all(path);
    }
    // Windows removes a link to a folder as a folder.
    fs::remove_file(path).or_else(|_| fs::remove_dir(path))
}

/// `dir` as a real folder: made when missing, what else is there removed
/// first when `repair` (else an error). Its parent must be real already.
fn ensure(dir: &Path, repair: bool) -> Result<()> {
    if real_dir(dir) {
        return Ok(());
    }
    if dir.symlink_metadata().is_ok() {
        if !repair {
            return Err(Error::other(format!("{} isn't a folder of its own", dir.display()))); // slash-ok: an error
        }
        remove(dir)?;
    }
    match fs::create_dir(dir) {
        Err(err) if err.kind() == ErrorKind::AlreadyExists && real_dir(dir) => Ok(()),
        result => result,
    }
}

/// The snapshot folder `<root>/.mtg/snapshots/<name>`, each level a real
/// folder: `.mtg` must be one already (it is never repaired here);
/// `snapshots` and `<name>` are made, or repaired, as needed.
pub(super) fn snapshot_dir(root: &Path, name: &str) -> Result<PathBuf> {
    let app = root.join(crate::history::APP_DIR);
    if app.symlink_metadata().is_err() {
        fs::create_dir(&app).or_else(|err| if real_dir(&app) { Ok(()) } else { Err(err) })?;
    }
    if !real_dir(&app) {
        return Err(Error::other("the set's .mtg isn't a folder of its own"));
    }
    let snapshots = app.join("snapshots");
    ensure(&snapshots, true)?;
    let snap = snapshots.join(name);
    ensure(&snap, true)?;
    Ok(snap)
}

/// Whether the snapshot folder `<root>/.mtg/snapshots/<name>` is there,
/// each level a real folder; nothing is made.
pub(super) fn snapshot_is_real(root: &Path, name: &str) -> bool {
    let snapshots = root.join(crate::history::APP_DIR).join("snapshots");
    real_dir(&root.join(crate::history::APP_DIR)) && real_dir(&snapshots) && real_dir(&snapshots.join(name))
}

/// Makes the folders of `rel` (`/` between its parts, the last part a
/// file's name, not made) inside `base`, a real folder: each one a real
/// folder, made or repaired as needed.
pub(super) fn make_parents(base: &Path, rel: &str) -> Result<()> {
    let mut dir = base.to_path_buf();
    let parts: Vec<&str> = rel.split('/').collect();
    for part in &parts[..parts.len().saturating_sub(1)] {
        dir.push(part);
        ensure(&dir, true)?;
    }
    Ok(())
}

/// Whether every folder of `rel` inside `base` is a real folder: a file
/// there can be read, replaced or removed without leaving `base`.
pub(super) fn parents_real(base: &Path, rel: &str) -> bool {
    let mut dir = base.to_path_buf();
    let parts: Vec<&str> = rel.split('/').collect();
    parts[..parts.len().saturating_sub(1)].iter().all(|part| {
        dir.push(part);
        real_dir(&dir)
    })
}

/// Every file (or link, or anything else that isn't a real folder) under
/// `dir`, relative to it with `/`, never following a link; `skip` folders
/// (relative names of `dir`'s own entries) are left out.
pub(super) fn files_under(dir: &Path, skip: &[&str]) -> Vec<String> {
    fn walk(dir: &Path, prefix: &str, depth: usize, out: &mut Vec<String>) {
        if depth > 32 {
            return;
        }
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let rel = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
            if real_dir(&entry.path()) {
                walk(&entry.path(), &rel, depth + 1, out);
            } else {
                out.push(rel);
            }
        }
    }
    let mut out = Vec::new();
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if skip.contains(&name.as_str()) {
            continue;
        }
        if real_dir(&entry.path()) {
            walk(&entry.path(), &name, 1, &mut out);
        } else {
            out.push(name);
        }
    }
    out
}
