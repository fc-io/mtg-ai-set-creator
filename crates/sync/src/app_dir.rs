//! A shared set never takes the app's own folder, `.mtg/`
//! (`card::app_dir`), from GitHub: nothing whose first part is `.mtg` in
//! any letter case, a link named so included, is created or changed here
//! by a clone or a sync, so nobody can put files there that the app would
//! trust as its own, or links that send its writes out of the set.
//!
//! How: whatever is checked out, fast-forwarded to or merged is first
//! [`without`] the app's folder: a commit on top of theirs whose tree
//! leaves those entries out (git's `mktree`, from the tree's top level;
//! theirs unchanged otherwise). Every way files come in goes through it:
//! the clone (`crate::clone`, before its checkout, so a partial clone
//! never even downloads those files), and [`crate::engine::integrate`]
//! for every sync (a fast-forward, a merge, a set with no commits yet).
//! That commit goes up with the next push, so GitHub's copy loses them
//! too, as a normal commit (nothing rewritten: they stay in the history).
//! Rather than refusing the sync: a set someone committed `.mtg/` into
//! by mistake still opens and syncs, and the person is told what was left
//! out ([`take_left_out`]). Rather than a sparse checkout: git keeps
//! changing how those treat files that are there anyway, and the index
//! would still track them, so `git add -A` would commit the app's own.
//!
//! A clone made before this tracks what GitHub had there; the next sync
//! stops tracking it ([`untrack`]), keeping the files (now ignored) but
//! removing links first, before anything is written there. The app's own
//! commits never add `.mtg/`, tracked or not
//! (`card::app_dir::PATHSPECS`), and a `.mtg` that is a link, or a link
//! in it, is replaced by a folder of the app's own or removed before the
//! set is used (`card::app_dir::unlink`, `clear_links`). What this
//! writes there ([`note`], the merge's index) goes through folders
//! checked to be real, to a new file renamed into place.
//!
//! A computer still on an older version that tracked `.mtg/` files loses
//! them from its folder when it next syncs to a commit without them (git
//! deletes tracked files a commit removes; they stay in the history).
//! Nothing on this side prevents that short of pushing commits that keep
//! `.mtg/` entries (`docs/github.md`).

use std::path::Path;

use anyhow::Context as _;

pub use card::app_dir::is_app_path;

use crate::git::Repo;

/// The paths left out since the person was last told
/// ([`take_left_out`]), one per line.
const LEFT_OUT: &str = ".mtg/sync/left-out";

/// The message of the commit [`without`] makes.
const SUBJECT: &str = "Leave out .mtg/, each computer's own app folder";

/// `rev` without the app's folder: `rev` itself when its tree has none,
/// else a commit on top of it whose tree leaves out every top-level entry
/// [`is_app_path`] matches. Made the same way every time (by the app,
/// dated as `rev`), so two computers make the same commit. Needs no
/// file's contents (a partial clone fetches nothing). The paths left out
/// are noted for the person ([`take_left_out`]).
pub(crate) fn without(repo: &Repo, rev: &str) -> anyhow::Result<String> {
    let top = repo.git(&["ls-tree", "-z", rev])?;
    let (out, kept): (Vec<&str>, Vec<&str>) = top
        .split('\0')
        .filter(|entry| !entry.is_empty())
        .partition(|entry| entry.split_once('\t').is_some_and(|(_, name)| is_app_path(name)));
    if out.is_empty() {
        return Ok(rev.to_string());
    }
    let all = repo.git(&["ls-tree", "-r", "-z", "--name-only", rev])?;
    let mut paths: Vec<String> = all.split('\0').filter(|path| is_app_path(path)).map(String::from).collect();
    paths.sort();
    let input: String = kept.iter().map(|entry| format!("{entry}\0")).collect();
    let tree = repo.git_with_input(&["mktree", "-z", "--missing"], input.as_bytes(), &[])?;
    let date = format!("{} +0000", repo.git(&["log", "-1", "--format=%ct", rev])?.trim());
    let (name, email) = (card::history::DEFAULT_NAME, card::history::DEFAULT_EMAIL);
    let mut command = repo.command(None);
    command
        .args(["commit-tree", tree.trim(), "-p", rev, "-m", &message(&paths)])
        .env("GIT_AUTHOR_NAME", name)
        .env("GIT_AUTHOR_EMAIL", email)
        .env("GIT_AUTHOR_DATE", &date)
        .env("GIT_COMMITTER_NAME", name)
        .env("GIT_COMMITTER_EMAIL", email)
        .env("GIT_COMMITTER_DATE", &date);
    let commit = crate::git::output(command, "commit-tree")?.trim().to_string();
    note(&repo.root, &paths).context("couldn't note what was left out")?;
    Ok(commit)
}

/// The message of [`without`]'s commit: what it left out (the first 20).
fn message(paths: &[String]) -> String {
    let mut listed: Vec<&str> = paths.iter().take(20).map(String::as_str).collect();
    let more = format!("and {} more", paths.len().saturating_sub(20));
    if paths.len() > 20 {
        listed.push(&more);
    }
    format!(
        "{SUBJECT}\n\nA shared set never takes .mtg/ from GitHub (docs/github.md). Left out:\n{}\n",
        listed.join("\n")
    )
}

/// A clone made before the app left `.mtg/` out tracks what GitHub had
/// there: this stops tracking it. Links go first, before anything is
/// written in `.mtg/` (the note of what was left out included): those
/// git checked out there, and any other ([`card::app_dir::clear_links`],
/// as opening the set does), never what they point to, since they could
/// send the app's writes out of the set. Then `HEAD` moves to a commit
/// [`without`] it, and the index forgets those paths; the files stay here
/// as they are (ignored from now on, the app's own again). Call it
/// holding the history's lock. The paths no longer tracked, noted for the
/// person ([`take_left_out`]).
pub fn untrack(repo: &Repo) -> anyhow::Result<Vec<String>> {
    let staged = repo.git(&["ls-files", "-s", "-z"])?;
    // `<mode> <oid> <stage>\t<path>`.
    let entries: Vec<(&str, &str)> = staged
        .split('\0')
        .filter_map(|entry| entry.split_once('\t'))
        .filter(|(_, path)| is_app_path(path))
        .map(|(meta, path)| (meta.split(' ').next().unwrap_or_default(), path))
        .collect();
    let mut paths: Vec<String> = entries.iter().map(|(_, path)| path.to_string()).collect();
    // Where git checks links out as files holding their target (Windows).
    let as_files = repo.config("core.symlinks").is_some_and(|value| value.eq_ignore_ascii_case("false"));
    for (mode, path) in &entries {
        if *mode == "120000" {
            remove_link(&repo.root, path, as_files)?;
        }
    }
    card::app_dir::clear_links(&repo.root)?;
    if let Some(head) = repo.rev("HEAD") {
        let clean = without(repo, &head)?;
        if clean != head {
            repo.git(&["update-ref", "-m", SUBJECT, "HEAD", &clean, &head])?;
        }
    }
    if entries.is_empty() {
        return Ok(paths);
    }
    let input: String = paths.iter().map(|path| format!("{path}\0")).collect();
    repo.git_with_input(&["update-index", "-z", "--force-remove", "--stdin"], input.as_bytes(), &[])?;
    note(&repo.root, &paths)?;
    paths.sort();
    paths.dedup();
    Ok(paths)
}

/// Removes the link git checked out at `path` in the set: a link, or the
/// file holding its target where links are checked out `as_files`; not a
/// folder, and nothing behind a link on the way there.
fn remove_link(root: &Path, path: &str, as_files: bool) -> std::io::Result<()> {
    let mut at = root.to_path_buf();
    let parts: Vec<&str> = path.split('/').collect();
    for (i, part) in parts.iter().enumerate() {
        at.push(part);
        let Ok(meta) = at.symlink_metadata() else { return Ok(()) };
        let last = i + 1 == parts.len();
        if meta.is_symlink() && !last {
            // Its folder is itself a link: nothing of the set's there.
            return Ok(());
        }
        if last && (meta.is_symlink() || as_files && meta.is_file()) {
            std::fs::remove_file(&at).or_else(|_| std::fs::remove_dir(&at))?;
        }
    }
    Ok(())
}

/// Adds `paths` to what the person is told was left out: in folders of
/// the app's own, through a new file renamed into place, never through a
/// link.
pub(crate) fn note(root: &Path, paths: &[String]) -> std::io::Result<()> {
    let mut all = read_left_out(root);
    all.extend(paths.iter().cloned());
    all.sort();
    all.dedup();
    let file = card::app_dir::real_dir(root, "sync")?.join("left-out");
    card::app_dir::write_replacing(&file, all.iter().map(|path| format!("{path}\n")).collect::<String>().as_bytes())
}

/// What [`note`] noted; nothing when anything on the way there isn't a
/// folder or file of its own (a link GitHub put there in a clone from
/// before isn't read).
fn read_left_out(root: &Path) -> Vec<String> {
    let real = |path: &Path, dir: bool| {
        path.symlink_metadata().is_ok_and(|meta| !meta.is_symlink() && if dir { meta.is_dir() } else { meta.is_file() })
    };
    let (app, sync, file) = (root.join(".mtg"), root.join(".mtg/sync"), root.join(LEFT_OUT));
    if !(real(&app, true) && real(&sync, true) && real(&file, false)) {
        return Vec::new();
    }
    std::fs::read_to_string(file)
        .map(|text| text.lines().filter(|line| !line.is_empty()).map(String::from).collect())
        .unwrap_or_default()
}

/// The paths under `.mtg/` a clone or sync left out since this was last
/// asked, and the links it wrote as placeholders (`crate::links`), to
/// tell the person ([`describe`]); asking forgets them.
pub fn take_left_out(root: &Path) -> Vec<String> {
    let paths = read_left_out(root);
    if !paths.is_empty() {
        std::fs::remove_file(root.join(LEFT_OUT)).ok();
    }
    paths
}

/// What to tell the person about what a clone or sync left out, if any:
/// paths under `.mtg/`, and links written as placeholders
/// (`crate::links`, noted as `path → target`).
pub fn describe(paths: &[String]) -> Option<String> {
    // A link conflict a merge settled (`crate::engine`): `<what>\t<path>`.
    let (merged, paths): (Vec<&String>, Vec<&String>) = paths.iter().partition(|path| path.contains('\t'));
    let (app, links): (Vec<&String>, Vec<&String>) = paths.into_iter().partition(|path| is_app_path(path));
    let mut told = Vec::new();
    match app.as_slice() {
        [] => {}
        [path] => told.push(format!("Left out {path} from GitHub")),
        [first, ..] => told.push(format!("Left out {} files in .mtg/ ({first}, …) from GitHub", app.len())),
    }
    if !app.is_empty() {
        let last = told.len() - 1;
        told[last].push_str(": .mtg/ is the app's own folder on each computer and never comes from a shared set");
    }
    match links.as_slice() {
        [] => {}
        [link] => told.push(format!("A link in this set's repository was not created: {link}")),
        [first, ..] => {
            told.push(format!("{} links in this set's repository were not created ({first}, …)", links.len()))
        }
    }
    if !links.is_empty() {
        let last = told.len() - 1;
        told[last].push_str(
            "; each is a small text file holding where it points, as the app never makes a link from GitHub. To \
                 use one here, put a link of your own in its place, not a folder: the next sync would upload a \
                 folder there and remove the link for everyone",
        );
    }
    for (what, says) in [
        (crate::engine::LINK_THEIRS_KEPT, "the version from GitHub was kept"),
        (crate::engine::LINK_FILE_KEPT, "the file was kept, the other side's link left out"),
    ] {
        let paths: Vec<&str> = merged.iter().filter_map(|line| line.strip_prefix(what)?.strip_prefix('\t')).collect();
        if let [first, ..] = paths.as_slice() {
            let what =
                if paths.len() == 1 { first.to_string() } else { format!("{} paths ({first}, …)", paths.len()) };
            told.push(format!(
                "A link at {what} changed both here and on GitHub, which the app can't show you to settle: {says}; \
                 the other version is in the set's history"
            ));
        }
    }
    (!told.is_empty()).then(|| told.join(". "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_was_left_out() {
        assert_eq!(describe(&[]), None);
        assert_eq!(
            describe(&[".mtg/x".into()]).unwrap(),
            "Left out .mtg/x from GitHub: .mtg/ is the app's own folder on each computer and never comes from a \
             shared set"
        );
        let two = describe(&[".MTG/y".into(), ".mtg/x".into()]).unwrap();
        assert!(two.starts_with("Left out 2 files in .mtg/ (.MTG/y, …) from GitHub"), "{two}");
    }

    #[test]
    fn notes_until_taken() {
        let dir = tempfile::tempdir().unwrap();
        note(dir.path(), &[".mtg/x".into()]).unwrap();
        note(dir.path(), &[".mtg/x".into(), ".MTG/y".into()]).unwrap();
        assert_eq!(take_left_out(dir.path()), [".MTG/y", ".mtg/x"]);
        assert_eq!(take_left_out(dir.path()), Vec::<String>::new());
    }

    #[test]
    fn lists_at_most_twenty_paths_in_the_commit() {
        let paths: Vec<String> = (0..25).map(|i| format!(".mtg/{i}")).collect();
        let text = message(&paths);
        assert!(text.starts_with(SUBJECT));
        assert!(text.contains(".mtg/19\nand 5 more\n") && !text.contains(".mtg/20"), "{text}");
    }
}
