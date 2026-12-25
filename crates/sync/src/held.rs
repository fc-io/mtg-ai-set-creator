//! The files held back while their conflict waits ([`MergeState`]): the
//! sync merges everything else and goes ahead with their version of these
//! in `HEAD` (so GitHub keeps theirs, never a half-merged file), while the
//! files here keep mine, out of commits (`card::history::HELD`), until a
//! person settles them ([`crate::engine::finish`]).

use std::collections::BTreeMap;
use std::path::Path;

use crate::conflict::{Classified, MergeState, classify};
use crate::git::Repo;

/// Each held file's bytes here (`None`: no such file).
pub(crate) type Saved = BTreeMap<String, Option<Vec<u8>>>;

/// `path` (a held file's, from a merge state) in the set's folder at
/// `root`, when it is a file of the set ([`crate::conflict::is_set_path`])
/// reached through no link: each checks again, whoever gave the path.
fn in_set(root: &Path, path: &str) -> Option<std::path::PathBuf> {
    if !crate::conflict::is_set_path(path) {
        return None;
    }
    let mut at = root.to_path_buf();
    let parts: Vec<&str> = path.split('/').collect();
    for part in &parts[..parts.len() - 1] {
        at.push(part);
        if at.symlink_metadata().is_ok_and(|meta| meta.is_symlink()) {
            return None;
        }
    }
    Some(root.join(path))
}

/// Whether a real folder (not a link to one) is at `path` (a held file's)
/// in the set's folder, reached through no link.
pub(crate) fn folder_at(root: &Path, path: &str) -> bool {
    in_set(root, path).is_some_and(|at| at.symlink_metadata().is_ok_and(|meta| meta.is_dir()))
}

/// The bytes of `paths` in the set's folder: of those that are files of
/// the set, reached through no link ([`in_set`]); a link itself isn't
/// read through.
pub(crate) fn read(root: &Path, paths: &[String]) -> Saved {
    paths
        .iter()
        .filter_map(|path| {
            let file = in_set(root, path)?;
            let bytes = file.symlink_metadata().is_ok_and(|meta| meta.is_file()).then(|| std::fs::read(&file).ok());
            Some((path.clone(), bytes.flatten()))
        })
        .collect()
}

/// Writes `bytes` to `path` in the set's folder (`None`: removes it);
/// refused for anything but a file of the set reached through no link
/// ([`in_set`]).
pub(crate) fn write(root: &Path, path: &str, bytes: Option<&[u8]>) -> anyhow::Result<()> {
    let Some(file) = in_set(root, path) else {
        anyhow::bail!("{} isn't a file of this set", crate::app_dir::clean(path, crate::app_dir::NOTED_CHARS));
    };
    match bytes {
        Some(bytes) => {
            // Atomically: the app's watcher may read it any moment.
            if std::fs::read(&file).ok().as_deref() != Some(bytes) {
                card::project::atomic_write_bytes(&file, bytes)?;
            }
        }
        // Nothing there, a file where its folder would be, or a folder the
        // person put in its place: the file is gone already.
        None if folder_at(root, path) => {}
        None => match std::fs::remove_file(&file) {
            Err(err) if !matches!(err.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory) => {
                return Err(err.into());
            }
            _ => {}
        },
    }
    Ok(())
}

/// Moves `HEAD` and the files from `head` to its descendant `to`, keeping
/// the held files as they are here (`saved`); the files that changed.
pub(crate) fn move_to(repo: &Repo, head: &str, to: &str, saved: &Saved) -> anyhow::Result<Vec<String>> {
    let out = repo.git(&["diff", "--name-only", "-z", "--no-renames", head, to])?;
    let changed: Vec<String> = out.split('\0').filter(|name| !name.is_empty()).map(String::from).collect();
    let touched: Vec<&String> = changed.iter().filter(|path| saved.contains_key(*path)).collect();
    // A folder a person put in a link's place stays as it is
    // (`crate::link_folders`).
    let listed = crate::link_folders::listing(repo)?;
    let folders = crate::link_folders::held(repo, Some(&listed))?;
    // A folder in a link's place whose name isn't text (Linux): kept out
    // of every commit by its raw name, but nothing here can move past it.
    let raw = repo.run(&card::history::LISTING)?.stdout;
    let unnamed = card::history::unnamed_folders_in_links_place(&repo.root, &raw);
    let touched_raw = if unnamed.is_empty() {
        Vec::new()
    } else {
        repo.run(&["diff", "--name-only", "-z", "--no-renames", head, to])?.stdout
    };
    let in_the_way = unnamed.iter().find(|name| {
        touched_raw.split(|&byte| byte == 0).any(|path| {
            path.strip_prefix(name.as_slice()).is_some_and(|rest| rest.is_empty() || rest.starts_with(b"/"))
        })
    });
    if let Some(name) = in_the_way {
        return Err(crate::link_folders::Here(format!(
            "A folder whose name isn't text the app can read (“{}”) is where this set's repository has a link: it \
             stays on this computer and isn't uploaded, but nothing can come in from GitHub past it. Move it out \
             of the set's folder (or give it a name of letters), then sync again",
            crate::app_dir::clean(&String::from_utf8_lossy(name), crate::app_dir::NOTED_CHARS)
        ))
        .into());
    }
    // A held file `to` changes: its committed version first, so the
    // fast-forward doesn't see a local change in the way.
    for path in &touched {
        let committed = repo.blob_at(head, path).map(|oid| repo.blob(&oid)).transpose()?;
        write(&repo.root, path, committed.as_deref())?;
    }
    // Not a descendant only where all `head` had of its own was `.mtg/`
    // left out (`engine::only_app_dir_here`): checked out over it.
    let moved = if !folders.is_empty() {
        crate::link_folders::move_over(repo, head, to, &listed, &folders).map(|_| String::new())
    } else if repo.is_ancestor(head, to) {
        repo.git(&["merge", "--ff-only", "--quiet", to])
    } else {
        repo.git(&["read-tree", "-m", "-u", head, to])
            .and_then(|_| repo.git(&["update-ref", "-m", "sync: leave out .mtg/", "HEAD", to, head]))
    };
    for path in &touched {
        write(&repo.root, path, saved.get(*path).and_then(Option::as_deref))?;
    }
    moved?;
    Ok(changed)
}

/// Brings each held file's versions up to date: theirs is what `HEAD`
/// holds (newer changes of theirs came in), mine what the folder holds
/// (edited meanwhile). A file whose versions changed is classified again,
/// its choices cleared; one that now merges by itself is written here and
/// no longer held. The files settled so.
pub(crate) fn refresh(repo: &Repo, state: &mut MergeState, saved: &Saved) -> anyhow::Result<Vec<String>> {
    // Only files of the set, whoever made the state.
    state.files.retain(|file| in_set(&repo.root, &file.path).is_some());
    let mut settled = Vec::new();
    for file in &mut state.files {
        let theirs = repo.blob_at("HEAD", &file.path);
        let mine = match saved.get(&file.path) {
            Some(Some(bytes)) => Some(repo.write_blob(bytes)?),
            _ => None,
        };
        if theirs == file.theirs && mine == file.mine {
            continue;
        }
        if theirs != file.theirs {
            let literal = format!(":(literal){}", file.path);
            let who = repo.git(&["log", "-1", "--no-merges", "--format=%an", "HEAD", "--", &literal]);
            if let Some(who) = who.ok().map(|who| who.trim().to_string()).filter(|who| !who.is_empty()) {
                file.who = who;
            }
        }
        (file.theirs, file.mine) = (theirs, mine);
        file.fields.clear();
        file.resolution = None;
        let bytes = |oid: &Option<String>| oid.as_ref().map(|oid| repo.blob(oid)).transpose();
        let (base, mine, theirs) = (bytes(&file.base)?, bytes(&file.mine)?, bytes(&file.theirs)?);
        match classify(&file.path, base.as_deref(), mine.as_deref(), theirs.as_deref()) {
            Classified::Auto(merged) => {
                write(&repo.root, &file.path, merged.as_deref())?;
                settled.push(file.path.clone());
            }
            Classified::Ask(kind) => file.kind = kind,
        }
    }
    state.files.retain(|file| !settled.contains(&file.path));
    Ok(settled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_and_removes_files_leaving_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(root, "card/åsa.toml", Some(b"name = \"\xc3\x85sa\"\n")).unwrap();
        assert_eq!(std::fs::read_to_string(root.join("card/åsa.toml")).unwrap(), "name = \"Åsa\"\n");
        write(root, "card/åsa.toml", Some(b"name = \"B\"\n")).unwrap();
        assert_eq!(std::fs::read_to_string(root.join("card/åsa.toml")).unwrap(), "name = \"B\"\n");
        let names: Vec<_> = std::fs::read_dir(root.join("card")).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, ["åsa.toml"], "no temporary file left");
        write(root, "card/åsa.toml", None).unwrap();
        write(root, "card/none.toml", None).unwrap();
        assert!(std::fs::read_dir(root.join("card")).unwrap().next().is_none());
    }
}
