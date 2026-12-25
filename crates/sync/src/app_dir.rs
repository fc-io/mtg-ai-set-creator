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
    note_or_log(&repo.root, &paths.iter().map(|path| Noted::AppDir(path.clone())).collect::<Vec<_>>());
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
    let entries: Vec<(&str, &str, &str)> = staged
        .split('\0')
        .filter_map(|entry| entry.split_once('\t'))
        .filter(|(_, path)| is_app_path(path))
        .map(|(meta, path)| {
            let mut parts = meta.split(' ');
            (parts.next().unwrap_or_default(), parts.next().unwrap_or_default(), path)
        })
        .collect();
    let mut paths: Vec<String> = entries.iter().map(|(_, _, path)| path.to_string()).collect();
    for (mode, oid, path) in &entries {
        if *mode == "120000" {
            // The file a link is checked out as where git made none (the
            // app's git since `crate::links`; Windows' by default) holds
            // its target: that one goes too, not a file of the app's own
            // written in its place since.
            let target = repo.blob(oid).ok();
            remove_link(&repo.root, path, target.as_deref())?;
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
    note_or_log(&repo.root, &paths.iter().map(|path| Noted::AppDir(path.clone())).collect::<Vec<_>>());
    paths.sort();
    paths.dedup();
    Ok(paths)
}

/// Removes the link git checked out at `path` in the set: a link (on
/// Windows a file link or a directory link, which `remove_file` and
/// `remove_dir` remove in turn, never what it points to), or a file
/// holding exactly `target`, the link's text, as git writes a link it
/// doesn't make; not a folder, not another file, and nothing behind a link
/// on the way there.
fn remove_link(root: &Path, path: &str, target: Option<&[u8]>) -> std::io::Result<()> {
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
        let placeholder =
            || meta.is_file() && target.is_some_and(|target| std::fs::read(&at).ok().as_deref() == Some(target));
        if last && (meta.is_symlink() || placeholder()) {
            std::fs::remove_file(&at).or_else(|_| std::fs::remove_dir(&at))?;
        }
    }
    Ok(())
}

/// Something a clone or sync noted for the person ([`take_left_out`],
/// [`describe`]), its text from the repository cleaned ([`clean`]).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Noted {
    /// A path under `.mtg/` left out of what came in.
    AppDir(String),
    /// A link written as a small text file (`crate::links`): its path and
    /// where it points.
    Link { path: String, target: String },
    /// A link conflict a merge settled with theirs (`crate::engine`).
    LinkTheirsKept(String),
    /// A link against a file a merge settled with the file.
    LinkFileKept(String),
    /// A folder a person put where the repository has a link, kept on
    /// this computer and not uploaded (`crate::link_folders`).
    FolderKept(String),
    /// Such a folder where GitHub then put a file in the link's place:
    /// kept, their file not written here while it is.
    FolderOverFile(String),
    /// A file of the person's moved aside for GitHub's of the same name
    /// (`crate::link_folders`): where it was, and where it is now.
    MovedAside { from: String, to: String },
    /// A folder held back whose link GitHub removed, nothing in its place:
    /// held back still (`crate::link_folders`), with how to upload it.
    FolderHeldLinkGone(String),
    /// A folder held back where GitHub now has a folder: theirs came in,
    /// the person's own files there held back still.
    FolderHeldBesideTheirs(String),
    /// A folder held back over GitHub's file, which GitHub then removed:
    /// held back still.
    FolderHeldFileGone(String),
    /// A folder the app's block in `info/exclude` holds back with nothing
    /// in the history to say why (a line from elsewhere): held back still.
    FolderHeld(String),
    /// A folder where the repository has a file marked for git to leave
    /// alone, with no link there in the history (a mark from elsewhere):
    /// held back, the file kept.
    FolderOverMarkedFile(String),
    /// A file marked in Git to be left alone (assume-unchanged,
    /// skip-worktree), its mark cleared so its changes are recorded.
    MarkCleared(String),
    /// A file of the person's, changed here, where GitHub now has a folder:
    /// kept beside it at a free name (`crate::engine`).
    MineBesideTheirFolder { path: String, to: String },
    /// A file GitHub changed where the person made a folder: theirs kept
    /// beside it at a free name.
    TheirsBesideMyFolder { path: String, to: String },
}

/// How long a path or a link's target may be in a note.
pub const NOTED_CHARS: usize = 200;

impl Noted {
    /// One line of [`LEFT_OUT`]: a kind of the app's own, a tab, and
    /// cleaned fields with no tab or line end in them, so nothing the
    /// repository holds can make a line, or a kind, of its own.
    fn line(&self) -> String {
        let field = |text: &str| clean(text, NOTED_CHARS);
        match self {
            Noted::AppDir(path) => format!("mtg\t{}", field(path)),
            Noted::Link { path, target } => format!("link\t{}\t{}", field(path), field(target)),
            Noted::LinkTheirsKept(path) => format!("theirs\t{}", field(path)),
            Noted::LinkFileKept(path) => format!("file\t{}", field(path)),
            Noted::FolderKept(path) => format!("folder\t{}", field(path)),
            Noted::FolderOverFile(path) => format!("overfile\t{}", field(path)),
            Noted::MovedAside { from, to } => format!("aside\t{}\t{}", field(from), field(to)),
            Noted::FolderHeldLinkGone(path) => format!("gone\t{}", field(path)),
            Noted::FolderHeldBesideTheirs(path) => format!("beside\t{}", field(path)),
            Noted::FolderHeldFileGone(path) => format!("filegone\t{}", field(path)),
            Noted::FolderHeld(path) => format!("held\t{}", field(path)),
            Noted::FolderOverMarkedFile(path) => format!("marked\t{}", field(path)),
            Noted::MarkCleared(path) => format!("unmarked\t{}", field(path)),
            Noted::MineBesideTheirFolder { path, to } => format!("mine-beside\t{}\t{}", field(path), field(to)),
            Noted::TheirsBesideMyFolder { path, to } => format!("theirs-beside\t{}\t{}", field(path), field(to)),
        }
    }

    /// A line of [`LEFT_OUT`] read back, every field cleaned and cut
    /// ([`clean`]) whatever its kind: the file is in the set's folder, and
    /// one planted there (a ZIP of a set folder) is shown as it is read.
    fn parse(line: &str) -> Option<Noted> {
        let field = |text: &str| clean(text, NOTED_CHARS);
        let mut fields = line.split('\t');
        let (kind, first) = (fields.next()?, fields.next());
        Some(match (kind, first) {
            ("mtg", Some(path)) => Noted::AppDir(field(path)),
            ("link", Some(path)) => Noted::Link { path: field(path), target: field(fields.next()?) },
            ("theirs", Some(path)) => Noted::LinkTheirsKept(field(path)),
            ("file", Some(path)) => Noted::LinkFileKept(field(path)),
            ("folder", Some(path)) => Noted::FolderKept(field(path)),
            ("overfile", Some(path)) => Noted::FolderOverFile(field(path)),
            ("aside", Some(from)) => Noted::MovedAside { from: field(from), to: field(fields.next()?) },
            ("gone" | "uploads", Some(path)) => Noted::FolderHeldLinkGone(field(path)),
            ("beside" | "joins", Some(path)) => Noted::FolderHeldBesideTheirs(field(path)),
            ("filegone", Some(path)) => Noted::FolderHeldFileGone(field(path)),
            ("held", Some(path)) => Noted::FolderHeld(field(path)),
            ("marked", Some(path)) => Noted::FolderOverMarkedFile(field(path)),
            ("unmarked", Some(path)) => Noted::MarkCleared(field(path)),
            ("mine-beside", Some(path)) => {
                Noted::MineBesideTheirFolder { path: field(path), to: field(fields.next()?) }
            }
            ("theirs-beside", Some(path)) => {
                Noted::TheirsBesideMyFolder { path: field(path), to: field(fields.next()?) }
            }
            // A line from before kinds: a `.mtg/` path, or `path → target`.
            (old, None) => match old.split_once(" → ") {
                Some((path, target)) if !is_app_path(old) => Noted::Link { path: field(path), target: field(target) },
                _ => Noted::AppDir(field(old)),
            },
            _ => return None,
        })
    }
}

/// What to add to a note about a file kept at `to` beside another (a copy
/// of the person's, or of GitHub's): for a card file, that the set now has
/// that card twice and what to do; nothing for any other file.
fn card_copy(to: &str) -> String {
    if !to.to_lowercase().ends_with(".toml") {
        return String::new();
    }
    format!(
        ". “{to}” is a card file too, so the set now has that card twice (in its card list and in exports): take what \
         you want from it into the other, then delete it"
    )
}

/// What to tell the person about files whose marks in Git (to be left
/// alone: `--assume-unchanged`, `--skip-worktree`) the app cleared, if
/// any, saying what then happens to them (`then`): their changes were
/// kept out of every commit, and the app records every file of a set.
/// Cleaned and cut.
pub fn marks_cleared(paths: &[&str], then: &str) -> Option<String> {
    let first = clean(paths.first()?, NOTED_CHARS);
    Some(match paths.len() {
        1 => format!(
            "“{first}” was marked in Git to be left alone, which kept its changes out of the set's history; the app \
             records every file of a set, so it is recorded now, and {then}"
        ),
        n => format!(
            "{n} files (“{first}”, …) were marked in Git to be left alone, which kept their changes out of the set's \
             history; the app records every file of a set, so they are recorded now, and each {then}"
        ),
    })
}

/// `path` quoted for a shell command the person types (single quotes,
/// each `'` in it closed, escaped and opened again).
fn shell_quoted(path: &str) -> String {
    format!("'{}'", path.replace('\'', "'\\''"))
}

/// The command that replaces their file at `path` (a note's field) with
/// the person's folder there for everyone: their file taken out of the
/// index (`--sparse`: the sync marks it for git to leave alone), the
/// folder added, the path after `--`, literal where git would read it as
/// a pattern or magic, quoted for the shell. `None` where the field may
/// not be the path itself (cleaned: a `?` stands for what was taken out;
/// cut: it ends in `…`), or isn't a path of the set.
fn replace_command(path: &str) -> Option<String> {
    let exact = !path.contains('?') && !path.ends_with('…') && path.chars().count() < NOTED_CHARS;
    if !exact || !crate::conflict::is_set_path(path) {
        return None;
    }
    let pattern = path.starts_with(':') || path.contains(['*', '[', ']', '\\']);
    let spec = shell_quoted(&if pattern { format!(":(literal){path}") } else { path.to_string() });
    Some(format!("git rm -q --cached --sparse -- {spec} && git add -- {spec}"))
}

/// `text` from a repository, to show the person: at most `max`
/// characters (then `…`), and every character that could split it into
/// lines, reorder what is shown around it or hide in it replaced with
/// `?`: control characters (a line end, a tab), format characters (the
/// direction overrides U+202A–U+202E and U+2066–U+2069, zero-width ones)
/// and the line and paragraph separators U+2028 and U+2029.
pub fn clean(text: &str, max: usize) -> String {
    let mut out: String =
        text.chars().take(max).map(|c| if c.is_control() || is_format(c) { '?' } else { c }).collect();
    if text.chars().nth(max).is_some() {
        out.push('…');
    }
    out
}

/// Unicode's format characters (general category Cf) and the line and
/// paragraph separators.
fn is_format(c: char) -> bool {
    matches!(
        c,
        '\u{ad}'
            | '\u{600}'..='\u{605}'
            | '\u{61c}'
            | '\u{6dd}'
            | '\u{70f}'
            | '\u{890}'..='\u{891}'
            | '\u{8e2}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206f}'
            | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}'
            | '\u{110bd}'
            | '\u{110cd}'
            | '\u{13430}'..='\u{1343f}'
            | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}'
            | '\u{e0001}'
            | '\u{e0020}'..='\u{e007f}'
    )
}

/// How many notes [`LEFT_OUT`] keeps, and how much of it is read.
const MAX_NOTED: usize = 1000;
const MAX_LEFT_OUT_BYTES: u64 = 1 << 20;

/// Adds `noted` to what the person is told: in folders of the app's own,
/// through a new file renamed into place, never through a link.
pub(crate) fn note(root: &Path, noted: &[Noted]) -> std::io::Result<()> {
    // What is noted now first, then what was: kept whatever the file
    // already holds (one planted with [`MAX_NOTED`] notes included).
    let mut all: Vec<Noted> = noted.iter().filter_map(|noted| Noted::parse(&noted.line())).collect();
    all.extend(read_left_out(root));
    let mut seen = std::collections::BTreeSet::new();
    all.retain(|noted| seen.insert(noted.clone()));
    all.truncate(MAX_NOTED);
    all.sort();
    let file = card::app_dir::real_dir(root, "sync")?.join("left-out");
    card::app_dir::write_replacing(
        &file,
        all.iter().map(|noted| format!("{}\n", noted.line())).collect::<String>().as_bytes(),
    )
}

/// Takes back `noted` from what the person is told (a step it was said
/// before didn't happen); logged, never failing.
pub(crate) fn unnote(root: &Path, noted: &[Noted]) {
    if noted.is_empty() {
        return;
    }
    let gone: Vec<Noted> = noted.iter().filter_map(|noted| Noted::parse(&noted.line())).collect();
    let mut all = read_left_out(root);
    let before = all.len();
    all.retain(|noted| !gone.contains(noted));
    if all.len() == before {
        return;
    }
    let written = card::app_dir::real_dir(root, "sync").and_then(|dir| {
        let file = dir.join("left-out");
        if all.is_empty() {
            std::fs::remove_file(file)
        } else {
            card::app_dir::write_replacing(
                &file,
                all.iter().map(|noted| format!("{}\n", noted.line())).collect::<String>().as_bytes(),
            )
        }
    });
    if let Err(err) = written {
        eprintln!("mtg-ai-set-creator: couldn't take back a note in {}: {err}", root.display());
    }
}

/// [`note`], logging rather than failing: a note never stops a clone or a
/// sync.
pub(crate) fn note_or_log(root: &Path, noted: &[Noted]) {
    if noted.is_empty() {
        return;
    }
    if let Err(err) = note(root, noted) {
        eprintln!("mtg-ai-set-creator: couldn't note what a sync of {} left out: {err}", root.display());
    }
}

/// What [`note`] noted; nothing when anything on the way there isn't a
/// folder or file of its own (a link GitHub put there in a clone from
/// before isn't read).
fn read_left_out(root: &Path) -> Vec<Noted> {
    use std::io::Read as _;
    let real = |path: &Path, dir: bool| {
        path.symlink_metadata().is_ok_and(|meta| !meta.is_symlink() && if dir { meta.is_dir() } else { meta.is_file() })
    };
    let (app, sync, file) = (root.join(".mtg"), root.join(".mtg/sync"), root.join(LEFT_OUT));
    if !(real(&app, true) && real(&sync, true) && real(&file, false)) {
        return Vec::new();
    }
    let mut bytes = Vec::new();
    let read = std::fs::File::open(file).and_then(|file| file.take(MAX_LEFT_OUT_BYTES).read_to_end(&mut bytes));
    if read.is_err() {
        return Vec::new();
    }
    String::from_utf8_lossy(&bytes)
        .lines()
        .filter(|line| !line.is_empty())
        .filter_map(Noted::parse)
        .take(MAX_NOTED)
        .collect()
}

/// What a clone or sync noted since this was last asked (paths under
/// `.mtg/` left out, links written as placeholders, link conflicts a
/// merge settled, folders kept in a link's place), to tell the person ([`describe`]); asking forgets
/// them.
pub fn take_left_out(root: &Path) -> Vec<Noted> {
    let noted = read_left_out(root);
    if !noted.is_empty() {
        std::fs::remove_file(root.join(LEFT_OUT)).ok();
    }
    noted
}

/// What to tell the person about what a clone or sync noted, if any.
pub fn describe(noted: &[Noted]) -> Option<String> {
    let app: Vec<&str> =
        noted.iter().filter_map(|n| if let Noted::AppDir(p) = n { Some(p.as_str()) } else { None }).collect();
    let links: Vec<String> = noted
        .iter()
        .filter_map(|n| if let Noted::Link { path, target } = n { Some(format!("{path} → {target}")) } else { None })
        .collect();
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
                 use one here, put a folder of your own in its place: it stays on this computer and isn't uploaded \
                 (a link of your own there goes up to GitHub for everyone, replacing this one, unless it points \
                 where this one does)",
        );
    }
    let folders: Vec<&str> =
        noted.iter().filter_map(|n| if let Noted::FolderKept(p) = n { Some(p.as_str()) } else { None }).collect();
    match folders.as_slice() {
        [] => {}
        [folder] => told.push(format!(
            "“{folder}” is a link in this set's repository, and the folder you put in its place stays on this \
             computer: it isn't uploaded, and the link stays as it is on GitHub (a link of your own there instead \
             would go up for everyone, replacing this one, unless it points where this one does)"
        )),
        [first, ..] => told.push(format!(
            "{} paths (“{first}”, …) are links in this set's repository, and the folders you put in their place \
             stay on this computer: they aren't uploaded, and the links stay as they are on GitHub (a link of your \
             own there instead would go up for everyone, replacing the one there, unless it points where that one \
             does)",
            folders.len()
        )),
    }
    let over: Vec<&str> =
        noted.iter().filter_map(|n| if let Noted::FolderOverFile(p) = n { Some(p.as_str()) } else { None }).collect();
    match over.as_slice() {
        [] => {}
        [path] => {
            let how = match replace_command(path) {
                Some(command) => format!("run in Terminal, in the set's folder: {command}"),
                None => "take their file out of the repository's index with your own Git and add your folder (git \
                         rm --cached --sparse, then git add): its name can't be shown as a command here"
                    .to_string(),
            };
            told.push(format!(
                "GitHub now has a file “{path}” where the link was, and the folder you put there stays on this \
                 computer: it isn't uploaded, and their file stays as it is on GitHub, but it can't be here while \
                 your folder is (what uses it here doesn't find it). To use their file, move your folder out of the \
                 set's folder: the next sync puts their file in its place. To replace their file with your folder \
                 for everyone instead, {how}"
            ))
        }
        [first, ..] => told.push(format!(
            "GitHub now has files where {} links were (“{first}”, …), and the folders you put there stay on this \
             computer: they aren't uploaded, and their files stay as they are on GitHub, but can't be here while \
             your folders are. To use their files, move your folders out of the set's folder: the next sync puts \
             their files in their place",
            over.len()
        )),
    }
    let link_gone: Vec<&str> = noted
        .iter()
        .filter_map(|n| if let Noted::FolderHeldLinkGone(p) = n { Some(p.as_str()) } else { None })
        .collect();
    let file_gone: Vec<&str> = noted
        .iter()
        .filter_map(|n| if let Noted::FolderHeldFileGone(p) = n { Some(p.as_str()) } else { None })
        .collect();
    for (what, gone) in [("link", link_gone), ("file", file_gone)] {
        match gone.as_slice() {
            [] => {}
            [path] => told.push(format!(
                "GitHub no longer has the {what} “{path}”, and the folder you put in its place still stays on this \
                 computer: it isn't uploaded. To upload it for everyone, move it out of the set's folder, sync, and \
                 put it back"
            )),
            [first, ..] => told.push(format!(
                "GitHub no longer has {} {what}s (“{first}”, …), and the folders you put in their place still stay \
                 on this computer: they aren't uploaded. To upload one for everyone, move it out of the set's \
                 folder, sync, and put it back",
                gone.len()
            )),
        }
    }
    for n in noted {
        if let Noted::FolderOverMarkedFile(path) = n {
            told.push(format!(
                "“{path}” is a file in this set's repository, marked in Git to be left alone, and the folder you \
                 have there stays on this computer: it isn't uploaded, and the file stays as it is in the \
                 repository. To have the file here, move your folder out of the set's folder: the next sync puts the \
                 file in its place"
            ));
        }
    }
    let unmarked: Vec<&str> =
        noted.iter().filter_map(|n| if let Noted::MarkCleared(p) = n { Some(p.as_str()) } else { None }).collect();
    if let Some(text) = marks_cleared(&unmarked, "goes up to GitHub with the next sync") {
        told.push(text);
    }
    let kept: Vec<&str> =
        noted.iter().filter_map(|n| if let Noted::FolderHeld(p) = n { Some(p.as_str()) } else { None }).collect();
    match kept.as_slice() {
        [] => {}
        [path] => told.push(format!(
            "The folder “{path}” is kept on this computer and isn't uploaded: the app holds it back. To upload it \
             for everyone, move it out of the set's folder, sync, and put it back"
        )),
        [first, ..] => told.push(format!(
            "{} folders (“{first}”, …) are kept on this computer and aren't uploaded: the app holds them back. To \
             upload one for everyone, move it out of the set's folder, sync, and put it back",
            kept.len()
        )),
    }
    let beside: Vec<&str> = noted
        .iter()
        .filter_map(|n| if let Noted::FolderHeldBesideTheirs(p) = n { Some(p.as_str()) } else { None })
        .collect();
    match beside.as_slice() {
        [] => {}
        [path] => told.push(format!(
            "GitHub now has a folder “{path}”, and its files came into the folder you put there; your own files in it still stay on this computer: they aren't uploaded. To upload them for \
             everyone, move them out of the set's folder, sync, and put them back (GitHub's stay)"
        )),
        [first, ..] => told.push(format!(
            "GitHub now has folders at {} paths (“{first}”, …), and their files came into the folders you put \
             there; your own files in them still stay on this computer: they aren't uploaded. To upload them \
             for everyone, move them out of the set's folder, sync, and put them back (GitHub's stay)",
            beside.len()
        )),
    }
    for n in noted {
        match n {
            Noted::MineBesideTheirFolder { path, to } => told.push(format!(
                "GitHub now has a folder “{path}” where your file “{path}” was, which you had changed: your version \
                 is kept beside it as “{to}”, and goes up to GitHub with it{}",
                card_copy(to)
            )),
            Noted::TheirsBesideMyFolder { path, to } => told.push(format!(
                "Your folder “{path}” is where GitHub had a file “{path}”, which was changed there: GitHub's \
                 version is kept beside your folder as “{to}”{}",
                card_copy(to)
            )),
            _ => {}
        }
    }
    let aside: Vec<(&str, &str)> = noted
        .iter()
        .filter_map(|n| if let Noted::MovedAside { from, to } = n { Some((from.as_str(), to.as_str())) } else { None })
        .collect();
    match aside.as_slice() {
        [] => {}
        [(from, to)] => told.push(format!(
            "Your “{from}” was renamed “{to}”: GitHub's file of that name came in where it was, so a card naming \
             “{from}” shows GitHub's now{}",
            card_copy(to)
        )),
        [(from, to), ..] => told.push(format!(
            "{} of your files were renamed (“{from}” to “{to}”, …): GitHub's files of those names came in where they \
             were, so cards naming them show GitHub's now",
            aside.len()
        )),
    }
    let theirs: Vec<&str> =
        noted.iter().filter_map(|n| if let Noted::LinkTheirsKept(p) = n { Some(p.as_str()) } else { None }).collect();
    let file: Vec<&str> =
        noted.iter().filter_map(|n| if let Noted::LinkFileKept(p) = n { Some(p.as_str()) } else { None }).collect();
    for (paths, says) in
        [(theirs, "the version from GitHub was kept"), (file, "the file was kept, the other side's link left out")]
    {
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
            describe(&[Noted::AppDir(".mtg/x".into())]).unwrap(),
            "Left out .mtg/x from GitHub: .mtg/ is the app's own folder on each computer and never comes from a \
             shared set"
        );
        let two = describe(&[Noted::AppDir(".MTG/y".into()), Noted::AppDir(".mtg/x".into())]).unwrap();
        assert!(two.starts_with("Left out 2 files in .mtg/ (.MTG/y, …) from GitHub"), "{two}");
    }

    #[test]
    fn notes_until_taken() {
        let dir = tempfile::tempdir().unwrap();
        note(dir.path(), &[Noted::AppDir(".mtg/x".into())]).unwrap();
        note(dir.path(), &[Noted::AppDir(".mtg/x".into()), Noted::AppDir(".MTG/y".into())]).unwrap();
        assert_eq!(take_left_out(dir.path()), [Noted::AppDir(".MTG/y".into()), Noted::AppDir(".mtg/x".into())]);
        assert_eq!(take_left_out(dir.path()), Vec::<Noted>::new());
    }

    /// A card file kept beside another is said to be a second copy of the
    /// card, with what to do; any other file isn't.
    #[test]
    fn a_card_kept_beside_another_is_said_to_be_a_second_copy() {
        let card =
            describe(&[Noted::MineBesideTheirFolder { path: "card/bear.toml".into(), to: "card/bear-2.toml".into() }])
                .unwrap();
        assert!(card.ends_with("so the set now has that card twice (in its card list and in exports): take what you want from it into the other, then delete it"), "{card}");
        let art = describe(&[Noted::MovedAside { from: "art/a.png".into(), to: "art/a-2.png".into() }]).unwrap();
        assert!(!art.contains("twice"), "{art}");
    }

    /// The command in the note about their file is built from the path
    /// itself: quoted, literal where git would read a pattern, never from
    /// a field that may not be the path (cleaned, cut): words then.
    #[test]
    fn the_replace_command_is_given_only_for_an_exact_path() {
        assert_eq!(
            replace_command("card art").unwrap(),
            "git rm -q --cached --sparse -- 'card art' && git add -- 'card art'"
        );
        assert_eq!(
            replace_command("-it's [a]*").unwrap(),
            "git rm -q --cached --sparse -- ':(literal)-it'\\''s [a]*' && git add -- ':(literal)-it'\\''s [a]*'"
        );
        for field in ["odd?name", &format!("{}…", "p".repeat(NOTED_CHARS)), "../x", "/abs"] {
            assert_eq!(replace_command(field), None, "{field}");
        }
        let told = describe(&[Noted::FolderOverFile("odd?name".into())]).unwrap();
        assert!(!told.contains("git rm -q") && told.contains("can't be shown as a command here"), "{told}");
    }

    /// What the notes advise about a link of the person's own is true: it
    /// goes up for everyone unless it points where the repository's does.
    #[test]
    fn no_note_advises_a_link_that_would_replace_the_shared_one() {
        let link = Noted::Link { path: "card art".into(), target: "/Volumes/Art".into() };
        for noted in [link, Noted::FolderKept("card art".into())] {
            let told = describe(&[noted]).unwrap();
            assert!(!told.contains("put a link of your own"), "{told}");
            assert!(told.contains("unless it points where this one does"), "{told}");
        }
    }

    /// A `left-out` full of notes (planted) never pushes out what a sync
    /// notes now.
    #[test]
    fn a_full_left_out_keeps_what_is_noted_now() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".mtg/sync")).unwrap();
        let planted: String = (0..MAX_NOTED).map(|at| format!("mtg\t.mtg/x{at}\n")).collect();
        std::fs::write(dir.path().join(LEFT_OUT), planted).unwrap();
        note(dir.path(), &[Noted::FolderHeldLinkGone("card art".into())]).unwrap();
        let noted = take_left_out(dir.path());
        assert_eq!(noted.len(), MAX_NOTED);
        assert!(noted.contains(&Noted::FolderHeldLinkGone("card art".into())), "pushed out");
    }

    /// A `left-out` planted in the set's folder (a ZIP of one), any kind,
    /// is read back cleaned and cut, every field: no direction override,
    /// no line end, nothing longer than [`NOTED_CHARS`].
    #[test]
    fn a_planted_note_of_any_kind_is_read_back_cleaned_and_cut() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".mtg/sync")).unwrap();
        let long = "p".repeat(5000);
        let planted = [
            format!("uploads\ta\u{202e}gpj.exe{long}"),
            "aside\tfrom\u{2066}x\tto\u{2028}y".to_string(),
            "link\tpath\u{200b}\ttarget\u{1b}[31m".to_string(),
            format!("overfile\t{long}"),
        ];
        std::fs::write(dir.path().join(LEFT_OUT), planted.join("\n")).unwrap();
        let noted = take_left_out(dir.path());
        assert_eq!(noted.len(), 4, "{noted:?}");
        let cut = format!("{}…", "p".repeat(NOTED_CHARS));
        assert!(noted.contains(&Noted::FolderOverFile(cut)), "{noted:?}");
        assert!(noted.contains(&Noted::MovedAside { from: "from?x".into(), to: "to?y".into() }), "{noted:?}");
        let told = describe(&noted).unwrap();
        assert!(!told.chars().any(|c| c.is_control() || is_format(c)), "{told:?}");
        assert!(told.chars().count() < 3000, "{} characters", told.chars().count());
    }

    /// Nothing a repository holds can make a note of its own, reorder
    /// what is shown or run on: a line end in a path (which once made a
    /// second line, "Left out .mtg/x from GitHub"), a tab, a direction
    /// override, a long path or target, all cleaned and cut.
    #[test]
    fn a_note_from_a_repository_is_cleaned_and_cut() {
        let dir = tempfile::tempdir().unwrap();
        let spoof = Noted::Link { path: "card art\n.mtg/x".into(), target: "/Volumes/\u{202e}gpj.exe\tx".into() };
        let long = Noted::Link { path: "p".repeat(5000), target: "t".repeat(5000) };
        let folder = Noted::FolderKept(format!("art\n.mtg/y\u{202e}{}", "f".repeat(5000)));
        note(dir.path(), &[spoof, long, Noted::LinkTheirsKept("a\u{2028}b".into()), folder]).unwrap();
        let noted = take_left_out(dir.path());
        assert_eq!(noted.len(), 4, "{noted:?}");
        assert!(noted.iter().all(|n| !matches!(n, Noted::AppDir(_))), "{noted:?}");
        let told = describe(&noted).unwrap();
        assert!(!told.contains("Left out"), "{told}");
        assert!(told.contains("card art?.mtg/x → /Volumes/?gpj.exe?x"), "{told}");
        assert!(told.contains("“art?.mtg/y?fff") && told.contains("f…” is a link"), "{told}");
        assert!(!told.chars().any(|c| c.is_control() || is_format(c)), "{told:?}");
        assert!(told.chars().count() < 1500, "{} characters", told.chars().count());
        let cut = format!("{}…", "p".repeat(NOTED_CHARS));
        let target = format!("{}…", "t".repeat(NOTED_CHARS));
        assert!(noted.contains(&Noted::Link { path: cut, target }), "cut at {NOTED_CHARS}: {noted:?}");
        // A line from before kinds still reads.
        std::fs::create_dir_all(dir.path().join(".mtg/sync")).unwrap();
        std::fs::write(dir.path().join(LEFT_OUT), ".mtg/x\ncard art → /Volumes/Art\n").unwrap();
        let old = take_left_out(dir.path());
        assert_eq!(
            old,
            [Noted::AppDir(".mtg/x".into()), Noted::Link { path: "card art".into(), target: "/Volumes/Art".into() }]
        );
    }

    /// What `remove_link` removes at a tracked link's path: a link, to a
    /// folder or a file, never what it points to; a file holding exactly
    /// the link's target; not a file of the app's own written there since,
    /// nor anything behind a link on the way.
    #[cfg(unix)]
    #[test]
    fn removes_a_link_or_its_placeholder_and_nothing_else() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let (root, outside) = (dir.path().join("set"), dir.path().join("outside"));
        std::fs::create_dir_all(root.join(".mtg/sync")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("precious"), "mine").unwrap();
        let target = outside.to_string_lossy().into_owned();
        symlink(&outside, root.join(".mtg/to-folder")).unwrap();
        symlink(outside.join("precious"), root.join(".mtg/to-file")).unwrap();
        std::fs::write(root.join(".mtg/placeholder"), &target).unwrap();
        std::fs::write(root.join(".mtg/session.toml"), "view = 1\n").unwrap();
        symlink(&outside, root.join(".mtg/linked")).unwrap();
        for path in [".mtg/to-folder", ".mtg/to-file", ".mtg/placeholder", ".mtg/session.toml", ".mtg/linked/precious"]
        {
            remove_link(&root, path, Some(target.as_bytes())).unwrap();
        }
        let left: Vec<String> = std::fs::read_dir(root.join(".mtg"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        assert_eq!(left, ["linked", "session.toml", "sync"]);
        assert_eq!(std::fs::read_to_string(outside.join("precious")).unwrap(), "mine");
    }

    #[test]
    fn lists_at_most_twenty_paths_in_the_commit() {
        let paths: Vec<String> = (0..25).map(|i| format!(".mtg/{i}")).collect();
        let text = message(&paths);
        assert!(text.starts_with(SUBJECT));
        assert!(text.contains(".mtg/19\nand 5 more\n") && !text.contains(".mtg/20"), "{text}");
    }
}
