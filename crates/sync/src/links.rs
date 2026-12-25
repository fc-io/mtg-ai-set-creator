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
//! elsewhere, or with a folder of their own.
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

/// Notes the links `to` has that `from` hadn't, or changed (all of `to`'s
/// when `from` is `None`, a clone or a first sync), which git has just
/// written as placeholders; and makes the repository's own config say
/// `core.symlinks=false` when there were any and it names no value. Not
/// one in the app's own folder (`crate::app_dir`, left out anyway). What
/// was noted: each as `path → target`.
pub(crate) fn not_created(repo: &Repo, from: Option<&str>, to: &str) -> anyhow::Result<Vec<String>> {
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
    links.retain(|(path, _)| !crate::app_dir::is_app_path(path));
    if links.is_empty() {
        return Ok(Vec::new());
    }
    let oids: Vec<&str> = links.iter().map(|(_, oid)| oid.as_str()).collect();
    let targets = repo.blobs(&oids)?;
    let noted: Vec<String> = links
        .iter()
        .map(|(path, oid)| {
            let target = targets.get(oid).map(|bytes| String::from_utf8_lossy(bytes).into_owned()).unwrap_or_default();
            // One line each in the note: no line ends or other controls.
            let target: String = target.chars().map(|c| if c.is_control() { '?' } else { c }).collect();
            format!("{path} → {target}")
        })
        .collect();
    crate::app_dir::note(&repo.root, &noted)?;
    // The repository's own value, not the command line's pin.
    if repo.git(&["config", "--local", "--get", "core.symlinks"]).is_err() {
        repo.git(&["config", "--local", "core.symlinks", "false"])?;
    }
    Ok(noted)
}
