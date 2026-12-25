//! A shared set's clone and syncs never make a symbolic link: git writes a
//! link in the repository as a small plain file holding the link's text,
//! as Git for Windows does by default (`core.symlinks=false`, pinned on
//! every command on a shared set's repository, `card::git::SHARED_PINS`,
//! over whatever its own config says). A linked folder in a set would send
//! the app's saves, renames and moves wherever it points, and a set from
//! GitHub could name any folder there.
//!
//! The pin is on every command, not only those that write the work tree
//! (the clone's checkout, a fast-forward, `read-tree -m -u`, `reset
//! --hard`): with a placeholder in the work tree, `git status`, `add -A`
//! and `commit` without it take the plain file for a type change and would
//! commit the link away for everyone (tried). With it, a person's own
//! links stay as they are, on disk and in the repository: a link git
//! doesn't track yet is added as a link, one checked out as a link before
//! stays one (git rewrites no file that didn't change), and only what the
//! person changes is committed: a placeholder they replace with a link
//! elsewhere, or rewrite as a file. A real folder they put in its place is
//! held back, the link kept (`crate::link_folders`).
//!
//! What a clone or sync wrote as a placeholder is noted for the person, as
//! what it left out of `.mtg/` is ([`crate::app_dir::describe`]): "a link
//! in this set's repository was not created: card art → /Volumes/Art". And
//! the repository's own config then says `core.symlinks=false`, unless it
//! names a value of its own, so the person's own Git agrees with the
//! placeholders and doesn't commit them as type changes.

use crate::git::Repo;

/// The mode of a symbolic link in a tree.
const LINK: &str = "120000";

/// The most of a link's target the app reads to show: a real one is far
/// shorter (a path), and a link's blob can be any size.
const MAX_TARGET_BYTES: u64 = 4096;

/// Notes the links `to` has that `from` hadn't, or changed (all of `to`'s
/// when `from` is `None`, a clone or a first sync), which git has just
/// written as placeholders; and makes the repository's own config say
/// `core.symlinks=false` when there were any and it names no value. Not
/// one in the app's own folder (`crate::app_dir`, left out anyway). Never
/// fails: a note can't stop a clone or a sync once git has written the
/// set's files (`crate::engine::integrate`); what goes wrong is logged.
pub(crate) fn not_created(repo: &Repo, from: Option<&str>, to: &str) {
    if let Err(err) = note_links(repo, from, to) {
        eprintln!(
            "mtg-ai-set-creator: couldn't note the links a sync of {} didn't create: {err:#}",
            repo.root.display()
        );
    }
}

fn note_links(repo: &Repo, from: Option<&str>, to: &str) -> anyhow::Result<()> {
    let mut links: Vec<(String, String)> = Vec::new();
    match from {
        None => {
            // `<mode> <type> <oid>\t<path>` each.
            let out = repo.git(&["ls-tree", "-r", "-z", to])?;
            for entry in out.split('\0') {
                let Some((meta, path)) = entry.split_once('\t') else { continue };
                let mut parts = meta.split(' ');
                if let (Some(LINK), Some(_), Some(oid)) = (parts.next(), parts.next(), parts.next()) {
                    links.push((path.to_string(), oid.to_string()));
                }
            }
        }
        Some(from) => {
            // `:<old mode> <new mode> <old oid> <new oid> <status>\0<path>\0` each.
            let out = repo.git(&["diff", "--raw", "-z", "--no-renames", "--no-abbrev", from, to])?;
            let mut fields = out.split('\0').filter(|field| !field.is_empty());
            while let (Some(meta), Some(path)) = (fields.next(), fields.next()) {
                let parts: Vec<&str> = meta.trim_start_matches(':').split(' ').collect();
                if let [_, LINK, _, oid, status] = parts.as_slice()
                    && !status.starts_with('D')
                {
                    links.push((path.to_string(), oid.to_string()));
                }
            }
        }
    }
    note(repo, links)?;
    // The repository's own value, not the command line's pin.
    if repo.git(&["config", "--local", "--get", "core.symlinks"]).is_err() {
        repo.git(&["config", "--local", "core.symlinks", "false"])?;
    }
    Ok(())
}

/// Notes `links` (path and blob) for the person, each as where it points,
/// read only up to [`MAX_TARGET_BYTES`] (a larger one says how large), and
/// cleaned and cut ([`crate::app_dir::clean`]). Not one in the app's own
/// folder, nor one with a folder in its place.
fn note(repo: &Repo, mut links: Vec<(String, String)>) -> anyhow::Result<()> {
    // Nor one a folder of the person's stands in for: no text file was
    // written there, and that is told of its own (`crate::link_folders`).
    let folder = |path: &str| repo.root.join(path).symlink_metadata().is_ok_and(|meta| meta.is_dir());
    links.retain(|(path, _)| !crate::app_dir::is_app_path(path) && !folder(path));
    if links.is_empty() {
        return Ok(());
    }
    // Sizes first, then only the small ones' bytes.
    let ids: String = links.iter().map(|(_, oid)| format!("{oid}\n")).collect();
    let sizes = repo.git_with_input(&["cat-file", "--batch-check=%(objectname) %(objectsize)"], ids.as_bytes(), &[])?;
    let sizes: std::collections::HashMap<&str, u64> = sizes
        .lines()
        .filter_map(|line| {
            let (oid, size) = line.split_once(' ')?;
            Some((oid, size.parse().ok()?))
        })
        .collect();
    let small: Vec<&str> = links
        .iter()
        .map(|(_, oid)| oid.as_str())
        .filter(|oid| sizes.get(oid).is_some_and(|size| *size <= MAX_TARGET_BYTES))
        .collect();
    let targets = repo.blobs(&small)?;
    let noted: Vec<crate::app_dir::Noted> = links
        .iter()
        .map(|(path, oid)| {
            let target = match targets.get(oid) {
                Some(bytes) => String::from_utf8_lossy(bytes).into_owned(),
                None => format!("({} bytes, not shown)", sizes.get(oid.as_str()).copied().unwrap_or(0)),
            };
            crate::app_dir::Noted::Link { path: path.clone(), target }
        })
        .collect();
    crate::app_dir::note_or_log(&repo.root, &noted);
    Ok(())
}

/// The links of the index whose path in the set's folder is a regular
/// file: placeholders, written by git under the pin (or edited since).
pub(crate) fn placeholders(repo: &Repo) -> Vec<(String, String)> {
    let Ok(listed) = repo.git(&["ls-files", "-s", "-z"]) else { return Vec::new() };
    // `<mode> <oid> <stage>\t<path>` each.
    let links = listed.split('\0').filter_map(|entry| {
        let (meta, path) = entry.split_once('\t')?;
        let mut parts = meta.split(' ');
        if parts.next()? != LINK {
            return None;
        }
        Some((path.to_string(), parts.next()?.to_string()))
    });
    links.filter(|(path, _)| repo.root.join(path).symlink_metadata().is_ok_and(|meta| meta.is_file())).collect()
}

/// Notes the placeholders a command wrote that `before` (its
/// [`placeholders`] before it ran) hadn't: `git merge --abort` puts back
/// the files as they were, links as placeholders under the pin. Never
/// fails, as [`not_created`].
pub(crate) fn not_created_since(repo: &Repo, before: &[(String, String)]) {
    let new: Vec<(String, String)> =
        placeholders(repo).into_iter().filter(|(path, _)| !before.iter().any(|(was, _)| was == path)).collect();
    if let Err(err) = note(repo, new) {
        eprintln!("mtg-ai-set-creator: couldn't note the links {} didn't create: {err:#}", repo.root.display());
    }
}
