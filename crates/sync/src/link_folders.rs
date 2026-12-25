//! A real folder a person put where the set's repository has a link, in
//! place of the small text file the app's clone writes for it
//! (`crate::links`). To git that is the link deleted and every file in the
//! folder added: the next sync would remove the link for everyone and
//! upload the folder. So it is held back, as an unchanged placeholder is:
//! the history leaves it out of every commit (`card::history`, one list of
//! what stays as the repository has it), the "↑" count leaves out its
//! files ([`crate::engine::status`]), the sync moves past it when their
//! commits come in ([`move_over`]), and the person is told ([`tell`]). The
//! folder stays as it is on this computer, where the app reads and writes
//! art in it as in any folder; the link stays as it is on GitHub.
//!
//! Their commits that change the link change the repository's link; the
//! folder stays. Their commits that put a file where the link was bring
//! their file into the index only, marked for git to leave the work tree
//! alone there (skip-worktree): the folder stays held back, their file
//! stays in the repository, unwritten here while the folder is in the way
//! ([`card::history::InPlaceOf::File`]); once the folder is gone, the
//! next sync writes their file ([`settle`]). Their commits that remove the
//! link (deleted, or replaced with a folder for everyone, whose files come
//! in: a file of the person's of the same name is moved aside to a name of
//! its own) leave the folder in no link's place: from then on its files
//! are ordinary changes, uploaded by the next sync, which the sync that
//! brought the change in says, naming the folder and how to keep them
//! here, before anything of it goes up ([`Noted::FolderUploadsNext`],
//! [`Noted::FolderJoinsTheirs`]). Holding it back on would take a mark
//! outside the index, which has nothing at that path any more. Something of the person's
//! in the way of theirs that can't be moved aside (a folder where they
//! have a file, or the reverse) stops the sync before anything moves,
//! saying which to rename. A link of the person's own in the folder's
//! place is no folder (git records it as their link), nor is a folder
//! gone: nothing of this stays behind. Whether a folder is held back is
//! decided by the index and the disk alone, never by anything in `.mtg/`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{Context as _, bail};
use card::history::InPlaceOf;
use sha2::{Digest as _, Sha256};

use crate::app_dir::{NOTED_CHARS, Noted, clean};
use crate::engine::TempIndex;
use crate::git::Repo;

/// What [`tell`] last told, per folder: `<folder>\t<file>` per line, each
/// a short hash ([`short_hash`]) bound to where the set is: the folder's
/// of its path and what is in its place, the file's of its path, size and
/// time.
const TOLD: &str = ".mtg/sync/kept-folders";

/// How much of [`TOLD`] is read, and how many files of a folder it keeps:
/// a folder holding more is told again when one past them changes.
const MAX_TOLD_BYTES: u64 = 4 << 20;
const MAX_TOLD_FILES: usize = 20_000;

/// The mode of a folder in a tree.
const TREE: &str = "040000";

/// How many names [`aside_name`] tries.
const MAX_ASIDE_TRIES: usize = 1000;

/// A move past a held folder that failed on this computer ([`move_over`]):
/// told as it is, never taken for GitHub's answer (a path or git's words
/// with "denied" or "403" in them would read as a sign-in problem,
/// `crate::engine::sync_with`).
#[derive(Debug)]
pub struct Here(pub String);

impl std::fmt::Display for Here {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Here {}

/// The index's listing (`card::history::LISTING`).
pub(crate) fn listing(repo: &Repo) -> anyhow::Result<String> {
    repo.git(&card::history::LISTING)
}

/// The folders held back in the set at `repo` and what the repository has
/// in their place (`card::history::held_folders`), from the index's
/// listing `out` when given.
pub(crate) fn held(repo: &Repo, out: Option<&str>) -> anyhow::Result<Vec<(String, InPlaceOf)>> {
    let out = match out {
        Some(out) => out.to_string(),
        None => listing(repo)?,
    };
    Ok(card::history::held_folders(&repo.root, &out))
}

/// Moves `HEAD` and the files from `head` to `to` (`git read-tree -m -u`),
/// leaving each of `folders` (held back, as the index's listing `out` has
/// them) as it is. The index takes `to`'s entry at a folder's path when
/// that is a link (the link changed) or a file (marked for git to leave
/// the work tree alone, [`InPlaceOf::File`]), and drops it when `to` has a
/// folder there or nothing (the link removed), and so does the tree the
/// move starts from: git then neither writes the path nor takes the
/// folder's files for ones it would lose. Where `to` has a folder: first,
/// something of the person's that theirs can't come in over (a folder
/// where they have a file, or the reverse) stops the move, named
/// ([`in_the_way`]), before anything changes; then a file or link of the
/// person's at the name of one of theirs is moved aside to a name of its
/// own ([`aside_name`]), removed again only when it is a file with their
/// file's very bytes, else told ([`Noted::MovedAside`]). A move that fails
/// puts the index entries and those files back.
pub(crate) fn move_over(
    repo: &Repo,
    head: &str,
    to: &str,
    out: &str,
    folders: &[(String, InPlaceOf)],
) -> anyhow::Result<()> {
    let mut theirs = Vec::new();
    for (folder, _) in folders {
        theirs.push((folder.as_str(), entry_at(repo, to, folder)?));
    }
    for (folder, entry) in &theirs {
        if let Some((mode, tree)) = entry
            && mode == TREE
            && let Some(told) = in_the_way(repo, folder, tree)?
        {
            return Err(Here(told).into());
        }
    }
    // A folder whose link GitHub removes stays held back: the app's line
    // for it in `info/exclude` (`card::history::write_holds`), written
    // before anything moves, so no commit takes its files (the app's at
    // its next edit or opening, a push retry's), and none ever does until
    // nothing of the person's is in it at a sync ([`release_holds`]).
    let holds_before = card::history::holds_written(repo.git_dir());
    let mut holds = holds_before.clone();
    for (folder, entry) in &theirs {
        if entry.as_ref().is_some_and(|(mode, _)| mode != TREE) {
            continue;
        }
        for name in names_of(&repo.root, folder) {
            if card::history::hold_line(&name).is_none() {
                return Err(Here(format!(
                    "GitHub no longer has the link “{}”, and the folder you put in its place can't be kept on this \
                     computer, its name being one git can't be told to leave alone: move it out of the set's \
                     folder, then sync again",
                    clean(folder, NOTED_CHARS)
                ))
                .into());
            }
            if !holds.contains(&name) {
                holds.push(name);
            }
        }
    }
    if holds != holds_before {
        card::history::write_holds(repo.git_dir(), &holds)
            .map_err(|err| Here(format!("couldn't keep your folder on this computer: {err:#}")))?;
    }
    let mut aside = Vec::new();
    let mut entries = Vec::new();
    let mut from = None;
    let mut moved = (|| {
        let start = TempIndex::new(repo, head)?;
        for (folder, entry) in &theirs {
            if let Some((mode, tree)) = entry
                && mode == TREE
            {
                move_aside(repo, folder, tree, &mut aside)?;
            }
            let entry = entry.clone().filter(|(mode, _)| mode != TREE);
            match &entry {
                Some((mode, oid)) => start.put(folder, mode, oid)?,
                None => start.remove(folder)?,
            }
            entries.push((*folder, entry));
        }
        let tree = start.write()?;
        drop(start);
        for (path, entry) in &entries {
            set_index(repo, path, entry.as_ref())?;
            // Their file where the folder is: never written here, and git
            // told to leave the path alone, so neither its commits nor
            // this app's record the folder over it.
            if entry.as_ref().is_some_and(|(mode, _)| is_file_mode(mode)) {
                skip_worktree(repo, path, true)?;
            }
        }
        repo.git(&["read-tree", "-m", "-u", &tree, to])?;
        from = Some(tree);
        // `HEAD` with the files at once: a failure past here would leave
        // their changes in the index and the files with `HEAD` behind,
        // for the next commit to record as the person's own.
        repo.git(&["update-ref", "-m", "sync: past a folder in a link's place", "HEAD", to, head]).map(drop)
    })();
    if moved.is_err() {
        // Nothing moved, or `HEAD` didn't: as it was, as far as it goes.
        if let Some(tree) = &from
            && let Err(err) = repo.git(&["read-tree", "-m", "-u", to, tree])
        {
            moved = moved.context(format!("and the files couldn't be put back: {err:#}"));
        }
        for (path, _) in &entries {
            let was = card::history::listed(out).find(|entry| entry.path == *path);
            let entry = was.map(|was| (was.mode.to_string(), was.oid.to_string()));
            let put_back = set_index(repo, path, entry.as_ref()).and_then(|_| match was {
                Some(was) if was.skip_worktree => skip_worktree(repo, path, true),
                _ => Ok(()),
            });
            if let Err(err) = put_back {
                moved = moved.context(format!("and {path} couldn't be put back in the index: {err:#}"));
            }
        }
        for (path, moved_to) in aside.iter().rev() {
            if let Err(err) = std::fs::rename(repo.root.join(moved_to), repo.root.join(path)) {
                moved = moved.context(format!("and {moved_to} couldn't be moved back to {path}: {err}"));
            }
        }
        // The link back in the index holds the folder; the lines added
        // for it go, but not before.
        if holds != holds_before
            && let Err(err) = card::history::write_holds(repo.git_dir(), &holds_before)
        {
            eprintln!("mtg-ai-set-creator: couldn't take back a folder's hold after a failed move: {err:#}");
        }
        let first = clean(folders.first().map_or("", |(folder, _)| folder.as_str()), NOTED_CHARS);
        let moved = moved.context(format!("couldn't bring in GitHub's changes past your folder “{first}”"));
        return moved.map_err(|err| Here(format!("{err:#}")).into());
    }
    // A folder whose link GitHub removed stays held back: said in this
    // sync, with how to upload it.
    let mut renamed: Vec<Noted> = theirs
        .iter()
        .filter_map(|(folder, entry)| match entry {
            None => Some(Noted::FolderHeldLinkGone(folder.to_string())),
            Some((mode, _)) if mode == TREE => Some(Noted::FolderHeldBesideTheirs(folder.to_string())),
            Some(_) => None,
        })
        .collect();
    for (path, moved_to) in aside {
        let file = |path: &str| {
            let at = repo.root.join(path);
            at.symlink_metadata().is_ok_and(|meta| meta.is_file()).then(|| std::fs::read(at).ok()).flatten()
        };
        // Theirs, byte for byte: the copy goes, nothing of the person's
        // is lost; a copy that can't go stays, told as renamed.
        let same = file(&path).is_some_and(|theirs| file(&moved_to).as_ref() == Some(&theirs));
        match same.then(|| std::fs::remove_file(repo.root.join(&moved_to))) {
            Some(Ok(())) => {}
            Some(Err(err)) => {
                eprintln!("mtg-ai-set-creator: couldn't remove {moved_to}, the same as GitHub's {path}: {err}");
                renamed.push(Noted::MovedAside { from: path, to: moved_to });
            }
            None => renamed.push(Noted::MovedAside { from: path, to: moved_to }),
        }
    }
    crate::app_dir::note_or_log(&repo.root, &renamed);
    Ok(())
}

/// A file's mode in a tree or the index (`100644`, `100755`).
fn is_file_mode(mode: &str) -> bool {
    matches!(mode, "100644" | "100755")
}

/// The entry `rev` has at `path` (relative to the set): its mode and
/// object, read from the folder it is in, never matched as a pattern.
fn entry_at(repo: &Repo, rev: &str, path: &str) -> anyhow::Result<Option<(String, String)>> {
    let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
    let tree = if parent.is_empty() { format!("{rev}^{{tree}}") } else { format!("{rev}:{parent}") };
    // No such folder in `rev`: nothing there.
    let kind = repo.run(&["cat-file", "-t", &tree])?;
    if kind.status.success() && kind.stdout.trim_ascii() == b"tree" {
        let out = repo.git(&["ls-tree", "-z", &tree])?;
        // `<mode> <type> <oid>\t<name>` each.
        return Ok(out.split('\0').find_map(|entry| {
            let (meta, entry_name) = entry.split_once('\t')?;
            let mut parts = meta.split(' ');
            let (mode, _, oid) = (parts.next()?, parts.next()?, parts.next()?);
            (entry_name == name).then(|| (mode.to_string(), oid.to_string()))
        }));
    }
    Ok(None)
}

/// Sets the index's entry at `path` to `entry` (mode and object), or
/// removes it.
fn set_index(repo: &Repo, path: &str, entry: Option<&(String, String)>) -> anyhow::Result<()> {
    match entry {
        Some((mode, oid)) => repo.git(&["update-index", "--add", "--cacheinfo", &format!("{mode},{oid},{path}")]),
        None => repo.git(&["update-index", "--force-remove", "--", path]),
    }
    .map(drop)
}

/// Marks the index's entry at `path` for git to leave the work tree alone
/// there, or not.
fn skip_worktree(repo: &Repo, path: &str, on: bool) -> anyhow::Result<()> {
    let flag = if on { "--skip-worktree" } else { "--no-skip-worktree" };
    repo.git(&["update-index", flag, "--", path]).map(drop)
}

/// The paths of the tree `tree` (what comes in at `folder`), relative to
/// the set: files, links and repositories.
fn paths_in(repo: &Repo, folder: &str, tree: &str) -> anyhow::Result<Vec<String>> {
    let out = repo.git(&["ls-tree", "-r", "-z", "--name-only", tree])?;
    Ok(out.split('\0').filter(|name| !name.is_empty()).map(|name| format!("{folder}/{name}")).collect())
}

/// What a thing at `path` in the set's folder is, as told: a folder, a
/// link or a file; `None` when nothing is there.
fn what_is(root: &Path, path: &str) -> Option<&'static str> {
    let meta = root.join(path).symlink_metadata().ok()?;
    Some(if meta.is_symlink() {
        "link"
    } else if meta.is_dir() {
        "folder"
    } else {
        "file"
    })
}

/// What of the person's in `folder` theirs (the tree `tree`) can't come
/// in over, told by name: a folder where they have a file (or link), or a
/// file (or link) where they have a folder. Git would refuse it, and the
/// sync would fail with git's words at each try; this says which path to
/// rename or move. `None` when nothing is in the way.
fn in_the_way(repo: &Repo, folder: &str, tree: &str) -> anyhow::Result<Option<String>> {
    let mut found: Vec<(String, &str, &str)> = Vec::new();
    let mut seen = BTreeSet::new();
    for path in paths_in(repo, folder, tree)? {
        if what_is(&repo.root, &path) == Some("folder") {
            found.push((path, "folder", "file"));
            continue;
        }
        // Each folder of theirs on the way to it, inside `folder`.
        let inner = &path[folder.len() + 1..];
        let mut at = folder.to_string();
        for part in inner.split('/').collect::<Vec<_>>().split_last().map_or(&[][..], |(_, parents)| parents) {
            at = format!("{at}/{part}");
            match what_is(&repo.root, &at) {
                Some("folder") | None => continue,
                Some(mine) => {
                    if seen.insert(at.clone()) {
                        found.push((at.clone(), mine, "folder"));
                    }
                    break;
                }
            }
        }
    }
    let Some((path, mine, theirs)) = found.first() else { return Ok(None) };
    let path = clean(path, NOTED_CHARS);
    let more = match found.len() - 1 {
        0 => String::new(),
        1 => " (and one more path like it)".to_string(),
        n => format!(" (and {n} more paths like it)"),
    };
    Ok(Some(format!(
        "“{path}” is a {mine} of yours here, and a {theirs} on GitHub, which can't come in over it{more}: rename or \
         move your {mine} “{path}”, then sync again"
    )))
}

/// Moves each file or link of the person's in `folder` at the name of one
/// in the tree `tree` (what comes in at that path) aside, to a name of its
/// own beside it ([`aside_name`]); each path moved and where to, into
/// `moved` as it goes.
fn move_aside(repo: &Repo, folder: &str, tree: &str, moved: &mut Vec<(String, String)>) -> anyhow::Result<()> {
    let theirs = paths_in(repo, folder, tree)?;
    let taken: BTreeSet<String> = theirs.iter().map(|path| path.to_lowercase()).collect();
    for path in &theirs {
        if !matches!(what_is(&repo.root, path), Some("file" | "link")) {
            continue;
        }
        let to = aside_name(&repo.root, path, &theirs, &taken)?;
        std::fs::rename(repo.root.join(path), repo.root.join(&to))?;
        moved.push((path.clone(), to));
    }
    Ok(())
}

/// A name beside `path` that nothing in the set's folder has, nor any of
/// `theirs` (what comes in: `taken`, in lower case, since a disk may not
/// tell letter cases apart): an image or other file with an extension
/// numbered as art versions are (`card art/Wolf.png` to `Wolf-2.png`,
/// past every number either side has, `conflict::keep_both_path`), a name
/// without one with `-2`, `-3`, … after it.
fn aside_name(root: &Path, path: &str, theirs: &[String], taken: &BTreeSet<String>) -> anyhow::Result<String> {
    let parent = path.rsplit_once('/').map_or("", |(parent, _)| parent);
    let mut existing = theirs.to_vec();
    if let Ok(names) = std::fs::read_dir(root.join(parent)) {
        existing.extend(names.flatten().map(|entry| format!("{parent}/{}", entry.file_name().to_string_lossy())));
    }
    let numbered = Path::new(path).extension().is_some();
    for number in 2..MAX_ASIDE_TRIES + 2 {
        let name = if numbered { crate::conflict::keep_both_path(path, &existing) } else { format!("{path}-{number}") };
        if root.join(&name).symlink_metadata().is_err() && !taken.contains(&name.to_lowercase()) {
            return Ok(name);
        }
        existing.push(name);
    }
    bail!("no free name beside {path}")
}

/// Puts their file where a held folder was ([`InPlaceOf::File`]) once the
/// folder is gone: the index's entry, which git was told to leave alone,
/// written to the set's folder, git told to look at it again. Where the
/// person put a file or link of their own instead, git is told to look at
/// it again too, and it is their change. Not in a sparse checkout, whose
/// own entries git leaves alone the same way. Run by the sync before it
/// commits; never fails it: what goes wrong is logged, the entry left
/// alone still, so no commit records their file deleted.
pub(crate) fn settle(repo: &Repo) {
    if let Err(err) = settle_files(repo) {
        eprintln!(
            "mtg-ai-set-creator: couldn't put back the files {} kept under a folder: {err:#}",
            repo.root.display()
        );
    }
}

/// The names the folder at `folder` goes by here: the index's, and the
/// disk's when that spells it otherwise (another letter case, another
/// Unicode form), each of which git may match a line of its own to.
fn names_of(root: &Path, folder: &str) -> Vec<String> {
    let mut names = vec![folder.to_string()];
    let (parent, _) = folder.rsplit_once('/').unwrap_or(("", folder));
    if let Ok(entries) = std::fs::read_dir(root.join(parent)) {
        for entry in entries.flatten() {
            let Some(name) = entry.file_name().to_str().map(String::from) else { continue };
            let name = if parent.is_empty() { name } else { format!("{parent}/{name}") };
            if !names.contains(&name) && card::history::same_folder(root, &name, folder) {
                names.push(name);
            }
        }
    }
    names
}

/// What of the person's the held folder `path` holds, by every name of it
/// among `written` (the app's lines): the files git doesn't track there,
/// `.DS_Store` and `*.partial` aside; none when it isn't a folder here.
fn held_files(repo: &Repo, path: &str, written: &[String]) -> anyhow::Result<Vec<String>> {
    let names: Vec<&String> =
        written.iter().filter(|name| *name == path || card::history::same_folder(&repo.root, name, path)).collect();
    if !repo.root.join(path).symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for name in names {
        let out = repo.git(&["ls-files", "--others", "-z", "--", &format!(":(literal){name}")])?;
        files.extend(out.split('\0').filter(|file| !file.is_empty()).map(String::from));
    }
    files.retain(|file| {
        let base = file.rsplit('/').next().unwrap_or(file);
        base != ".DS_Store" && !base.ends_with(".partial")
    });
    files.sort();
    files.dedup();
    Ok(files)
}

/// Ends the hold on each folder held back with no link in its place that
/// holds nothing of the person's any more (moved out, or its files moved
/// out): its lines in `info/exclude` go, and what is put there after is
/// ordinary, uploaded by the next sync. In doubt (git can't say), held.
fn release_holds(repo: &Repo) -> anyhow::Result<()> {
    let written = card::history::holds_written(repo.git_dir());
    if written.is_empty() {
        return Ok(());
    }
    let keep: Vec<String> = written
        .iter()
        .filter(|path| held_files(repo, path, &written).map_or(true, |files| !files.is_empty()))
        .cloned()
        .collect();
    if keep != written {
        card::history::write_holds(repo.git_dir(), &keep)?;
    }
    Ok(())
}

fn settle_files(repo: &Repo) -> anyhow::Result<()> {
    release_holds(repo)?;
    if repo.config("core.sparseCheckout").is_some_and(|value| value.trim().eq_ignore_ascii_case("true")) {
        return Ok(());
    }
    let out = listing(repo)?;
    let left: Vec<&str> = card::history::listed(&out)
        .filter(|entry| entry.skip_worktree && is_file_mode(entry.mode))
        .map(|entry| entry.path)
        .collect();
    for path in left {
        match what_is(&repo.root, path) {
            Some("folder") => continue,
            Some(_) => skip_worktree(repo, path, false)?,
            None => {
                skip_worktree(repo, path, false)?;
                if let Err(err) = repo.git(&["checkout-index", "-f", "--", path]) {
                    skip_worktree(repo, path, true)?;
                    return Err(err);
                }
            }
        }
    }
    Ok(())
}

/// Tells the person about each folder held back ([`Noted::FolderKept`],
/// [`Noted::FolderOverFile`]): when it first appears (or what is in its
/// place changes), and when it holds a file it didn't when last told (new,
/// or changed since): what a sync would otherwise have uploaded. Not at
/// every sync, where it would hide what else a sync has to say; the status
/// says it all along ([`crate::engine::Status::kept_folders`]). What was
/// told is kept in [`TOLD`], bound to where the set is, so a copy from
/// elsewhere (a ZIP of a set folder) can't silence a note; a folder gone,
/// or a link again, is forgotten. [`TOLD`] only decides whether to tell:
/// what is held back is the index's and the disk's to say. Never fails a
/// sync: what goes wrong is logged.
pub(crate) fn tell(repo: &Repo) {
    if let Err(err) = tell_folders(repo) {
        eprintln!(
            "mtg-ai-set-creator: couldn't note the folders {} keeps in a link's place: {err:#}",
            repo.root.display()
        );
    }
}

fn tell_folders(repo: &Repo) -> anyhow::Result<()> {
    let out = listing(repo)?;
    let held = card::history::Held::new(&repo.root, &out);
    let holds = card::history::holds(&repo.root);
    let told = read_told(&repo.root);
    if held.is_empty() && holds.is_empty() {
        if told_exists(&repo.root) {
            write_told(&repo.root, &BTreeMap::new())?;
        }
        return Ok(());
    }
    // What a sync would otherwise upload: what git doesn't track and
    // doesn't ignore in them, by whatever name git gives them
    // (`card::history::Held`).
    let status = repo.git(&["status", "--porcelain", "-z", "--untracked-files=all", "--ignore-submodules=all"])?;
    let entries = card::git_status::parse(&status);
    let place = repo.root.to_string_lossy();
    let mut files: Vec<BTreeSet<String>> = vec![BTreeSet::new(); held.folders().len()];
    for entry in &entries {
        let path = entry.path.trim_end_matches('/');
        if let Some(at) = held.folder_of(path)
            && path.split('/').count() > held.folders()[at].0.split('/').count()
            && files[at].len() < MAX_TOLD_FILES
        {
            files[at].insert(file_hash(&repo.root, &place, path));
        }
    }
    let mut now = BTreeMap::new();
    let mut noted = Vec::new();
    for ((folder, kind), files) in held.folders().iter().zip(files) {
        let what = match kind {
            InPlaceOf::Link => "link",
            InPlaceOf::File => "file",
        };
        let key = short_hash(format!("{place}\0{what}\0{folder}").as_bytes());
        if !told.get(&key).is_some_and(|was| files.is_subset(was)) {
            noted.push(match kind {
                InPlaceOf::Link => Noted::FolderKept(folder.clone()),
                InPlaceOf::File => Noted::FolderOverFile(folder.clone()),
            });
        }
        now.insert(key, files);
    }
    // Held back with no link in its place: told the same way, by what of
    // the person's is in it.
    let written = card::history::holds_written(repo.git_dir());
    for folder in &holds {
        let files: BTreeSet<String> = held_files(repo, folder, &written)?
            .iter()
            .take(MAX_TOLD_FILES)
            .map(|path| file_hash(&repo.root, &place, path))
            .collect();
        let key = short_hash(format!("{place}\0hold\0{folder}").as_bytes());
        if !told.get(&key).is_some_and(|was| files.is_subset(was)) {
            let theirs_in_it = card::history::listed(&out).any(|entry| entry.path.starts_with(&format!("{folder}/")));
            noted.push(if theirs_in_it {
                Noted::FolderHeldBesideTheirs(folder.clone())
            } else {
                Noted::FolderHeldLinkGone(folder.clone())
            });
        }
        now.insert(key, files);
    }
    crate::app_dir::note_or_log(&repo.root, &noted);
    if now != told || !told_exists(&repo.root) {
        write_told(&repo.root, &now)?;
    }
    Ok(())
}

/// A file's [`short_hash`]: of where the set is (`place`), its path, size
/// and time.
fn file_hash(root: &Path, place: &str, path: &str) -> String {
    let mut bytes = format!("{place}\0{path}").into_bytes();
    if let Ok(meta) = root.join(path).symlink_metadata() {
        let time = meta.modified().ok().and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok());
        bytes.extend(format!("\0{}\0{}", meta.len(), time.map_or(0, |time| time.as_nanos())).bytes());
    }
    short_hash(&bytes)
}

/// The first 64 bits of `bytes`' SHA-256, in hex: no path of the set in
/// [`TOLD`], and nothing in it that could split a line.
fn short_hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().take(8).map(|byte| format!("{byte:02x}")).collect()
}

/// Whether [`TOLD`] is there at all, as anything.
fn told_exists(root: &Path) -> bool {
    root.join(TOLD).symlink_metadata().is_ok()
}

/// What [`TOLD`] holds: lines of two short hashes; nothing when anything
/// on the way there isn't a folder or file of its own, and no line of
/// anything else.
fn read_told(root: &Path) -> BTreeMap<String, BTreeSet<String>> {
    use std::io::Read as _;
    let real = |path: &Path, dir: bool| {
        path.symlink_metadata().is_ok_and(|meta| !meta.is_symlink() && if dir { meta.is_dir() } else { meta.is_file() })
    };
    let mut told: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let (app, sync, file) = (root.join(".mtg"), root.join(".mtg/sync"), root.join(TOLD));
    if !(real(&app, true) && real(&sync, true) && real(&file, false)) {
        return told;
    }
    let mut bytes = Vec::new();
    if std::fs::File::open(file).and_then(|file| file.take(MAX_TOLD_BYTES).read_to_end(&mut bytes)).is_err() {
        return told;
    }
    let is_hash = |text: &str| text.len() == 16 && text.bytes().all(|byte| byte.is_ascii_hexdigit());
    for line in String::from_utf8_lossy(&bytes).lines() {
        let Some((folder, file)) = line.split_once('\t') else { continue };
        if !is_hash(folder) || !(file.is_empty() || is_hash(file)) {
            continue;
        }
        let files = told.entry(folder.to_string()).or_default();
        if !file.is_empty() {
            files.insert(file.to_string());
        }
    }
    told
}

/// Writes `told` to [`TOLD`], in folders of the app's own, through a new
/// file renamed into place, never through a link; removes it when empty.
fn write_told(root: &Path, told: &BTreeMap<String, BTreeSet<String>>) -> anyhow::Result<()> {
    let file = card::app_dir::real_dir(root, "sync")?.join("kept-folders");
    if told.is_empty() {
        match std::fs::remove_file(&file).or_else(|_| std::fs::remove_dir_all(&file)) {
            Err(err) if err.kind() != std::io::ErrorKind::NotFound => return Err(err.into()),
            _ => return Ok(()),
        }
    }
    let mut text = String::new();
    for (folder, files) in told {
        // A folder with no file to upload yet is told all the same.
        text.push_str(&format!("{folder}\t\n"));
        for file in files {
            text.push_str(&format!("{folder}\t{file}\n"));
        }
    }
    card::app_dir::write_replacing(&file, text.as_bytes())?;
    Ok(())
}

/// What the status says, all along, about the folders held back (`kept`,
/// [`crate::engine::Status::kept_folders`]), if any: cleaned and cut
/// ([`clean`]).
pub fn kept_tip(kept: &[String]) -> Option<String> {
    let first = clean(kept.first()?, NOTED_CHARS);
    Some(if kept.len() == 1 {
        format!(
            "“{first}” is a folder here where this set's repository has a link or a file: it stays on this computer \
             and isn't uploaded"
        )
    } else {
        format!(
            "{} folders here (“{first}”, …) are where this set's repository has links or files: they stay on this \
             computer and aren't uploaded",
            kept.len()
        )
    })
}
