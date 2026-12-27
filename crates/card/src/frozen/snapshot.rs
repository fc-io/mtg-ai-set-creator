//! Snapshots: the files drawing a pinned deal's cards reads, as they were
//! at its commit, in `<set>/.mtg/snapshots/<commit>/` at their
//! set-relative paths ([`super`] says when one is written and pruned).
//! The git work: listing a commit's files, what changed since, and
//! writing old versions, through the set's [`History`].
//!
//! One snapshot serves every draft and game of its version, in every
//! app, each writing the files its own cards need. Nothing in it is
//! trusted that a process can't check: the first time a process writes
//! in one ([`materialize`]), it removes what no process would have written
//! (anything not a plain file, any file not of the version, any of its
//! files that is neither its version nor a copy of the set's file as it
//! is now), but never another app's files just for not being its own; and
//! every folder is made one level at a time ([`super::dirs`]), so a link
//! planted there never sends a write or a deletion out of it.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context as _, Result, bail};
use serde::Deserialize;

use super::dirs;
use crate::history::History;

/// Where a set's snapshots are, relative to the set.
pub const DIR: &str = ".mtg/snapshots";
/// The snapshot's own folder (`.mtg/` is never in a commit, so it can't
/// collide with a set's file): when it was last used, and the files that
/// came from the live folder because their old version couldn't be read.
const META: &str = ".mtg";
const USED: &str = "used";
const FALLBACK: &str = "fallback";
/// The files copied from the set as they were because a sync conflict
/// held them back: copied again each time, until no longer held.
const HELD: &str = "held";
/// The most all of a set's snapshots may take; past it the least recently
/// used go first.
pub const CAP: u64 = 1 << 30;
/// A snapshot unused this long is pruned, whoever refers to it.
pub const UNUSED: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// A snapshot no draft or game of its set names (a constructed game's,
/// named only in the Play library) is kept this long after it was last
/// used, though nothing draws from it now ([`InUse`]): it may soon again.
pub const RECENT: Duration = Duration::from_secs(60 * 60);
/// The snapshots' lock files, in `.mtg/snapshots`, one per snapshot
/// (`<commit>.lock`): every app drawing from a snapshot holds a shared
/// lock on its file ([`hold`]), and prune removes a snapshot only while
/// it holds the lock alone. They are empty, and never removed, so no app
/// can lock a file another is about to replace.
const LOCKS: &str = ".locks";
/// How long [`hold`] waits while a prune removes the snapshot.
const HOLD_WAIT: Duration = Duration::from_secs(5);
/// Draft and game files larger than this aren't read (as their stores).
const MAX_BYTES: u64 = 16 * 1024 * 1024;

/// A file at a commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Entry {
    pub path: String,
    pub oid: String,
}

/// `git` on `history` that reads only: no optional locks (so the
/// editor's commits never find the index locked) and no downloads.
fn reading(history: &History) -> Command {
    let mut command = history.command();
    command.env("GIT_OPTIONAL_LOCKS", "0").env("GIT_NO_LAZY_FETCH", "1").stdin(Stdio::null());
    command
}

fn read(history: &History, args: &[&str]) -> Result<String> {
    let output = reading(history).args(args).output().with_context(crate::git_check::not_started)?;
    crate::git::check(output, args.first().unwrap_or(&""))
}

/// Whether the set's repository records anything under `.mtg/` (any
/// letter case): a set from GitHub may, and what it brings there is
/// nothing a snapshot may be written beside.
pub(super) fn tracks_app_dir(history: &History) -> Result<bool> {
    Ok(!read(history, &["ls-files", "-z", "--", ":(icase).mtg"])?.is_empty())
}

/// `file` (relative to the set) as `commit` has it, never downloading:
/// `None` when it isn't here (or isn't there).
pub(super) fn file_here(history: &History, commit: &str, file: &str) -> Option<Vec<u8>> {
    let output = reading(history).args(["cat-file", "blob", &format!("{commit}:{file}")]).output().ok()?;
    output.status.success().then_some(output.stdout)
}

/// Whether `commit` is a commit of the history.
pub(super) fn has_commit(history: &History, commit: &str) -> bool {
    let spec = format!("{commit}^{{commit}}");
    reading(history).args(["cat-file", "-e", &spec]).output().is_ok_and(|out| out.status.success())
}

/// Every file at `commit` (symbolic links and submodules left out).
pub(super) fn tree(history: &History, commit: &str) -> Result<Vec<Entry>> {
    let out = read(history, &["ls-tree", "-r", "-z", "--full-tree", commit])?;
    Ok(out
        .split('\0')
        .filter_map(|record| {
            let (meta, path) = record.split_once('\t')?;
            let mut parts = meta.split(' ');
            let (mode, kind, oid) = (parts.next()?, parts.next()?, parts.next()?);
            (kind == "blob" && mode != "120000").then(|| Entry { path: path.to_string(), oid: oid.to_string() })
        })
        .collect())
}

/// The files that differ in the live folder from `commit`: changed,
/// added (recorded since, or not yet) and deleted.
pub(super) fn changed_since(history: &History, commit: &str) -> Result<Vec<String>> {
    // Comparing with the files refreshes the index, under index.lock.
    let at_work = history.at_work();
    let tracked = read(history, &["diff", "--name-only", "-z", "--no-renames", commit, "--"])?;
    drop(at_work);
    let untracked = read(history, &["ls-files", "--others", "--exclude-standard", "-z"])?;
    Ok(tracked.split('\0').chain(untracked.split('\0')).filter(|p| !p.is_empty()).map(String::from).collect())
}

/// Whether `path` from a commit (another clone's, maybe) is safe to
/// write under the snapshot on every platform: never in the snapshot's own
/// folder, whatever the case of its name (a disk that ignores case, as
/// macOS's and Windows' do, takes `.MTG/x` for `.mtg/x`) or the other
/// spellings a disk takes for it ([`crate::app_dir::is_app_path`]).
fn safe(path: &str) -> bool {
    !path.contains(['\\', ':', '\0'])
        && !crate::app_dir::is_app_path(path)
        && !path.split('/').any(|part| matches!(part, "" | "." | "..") || part.eq_ignore_ascii_case(META))
}

/// A new file's name in the snapshot's own folder, nothing there.
fn temp(snap: &Path) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let path = snap.join(META).join(format!("tmp-{}-{n}", std::process::id()));
    let _ = dirs::remove(&path);
    path
}

/// Writes `bytes` to `name` in the snapshot's own folder through a new
/// file renamed over it, which replaces whatever was there (a link
/// itself, never what it points to).
fn write_meta(snap: &Path, name: &str, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = temp(snap);
    let result = fs::File::create_new(&tmp)
        .and_then(|mut file| file.write_all(bytes))
        .and_then(|()| fs::rename(&tmp, snap.join(META).join(name)));
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// Notes that the snapshot `<root>/.mtg/snapshots/<name>` is in use, for
/// pruning: only in a snapshot whose folders are all real.
pub(super) fn touch(root: &Path, name: &str) {
    let snap = root.join(DIR).join(name);
    if dirs::snapshot_is_real(root, name) && dirs::make_parents(&snap, &format!("{META}/{USED}")).is_ok() {
        let _ = write_meta(&snap, USED, b"");
    }
}

/// A snapshot in use while this lives: a shared lock on its lock file
/// ([`LOCKS`]), which prune in any app respects. Released when dropped,
/// or when the app ends, however it ends.
#[derive(Debug)]
pub(super) struct InUse {
    _lock: fs::File,
}

/// The lock file of the snapshot `name` of the set at `root`, opened
/// (made if missing): never through a link.
fn lock_file(root: &Path, name: &str) -> std::io::Result<fs::File> {
    let snapshots = root.join(DIR);
    let rel = format!("{LOCKS}/{name}.lock");
    dirs::make_parents(&snapshots, &rel)?;
    let path = snapshots.join(&rel);
    if path.symlink_metadata().is_ok_and(|meta| !meta.is_file()) {
        dirs::remove(&path)?;
    }
    fs::File::options().create(true).truncate(false).read(true).write(true).open(path)
}

/// Marks the snapshot `<root>/.mtg/snapshots/<name>` in use while the
/// result lives ([`InUse`]); waits, a while, for a prune removing it to
/// finish (it is then written anew). `.mtg/snapshots` must be a real
/// folder ([`dirs::snapshot_dir`]).
pub(super) fn hold(root: &Path, name: &str) -> Result<InUse> {
    let lock = lock_file(root, name)?;
    let start = Instant::now();
    loop {
        match lock.try_lock_shared() {
            Ok(()) => return Ok(InUse { _lock: lock }),
            Err(fs::TryLockError::WouldBlock) if start.elapsed() < HOLD_WAIT => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(fs::TryLockError::WouldBlock) => bail!("the snapshot is being removed"),
            Err(fs::TryLockError::Error(err)) => return Err(err.into()),
        }
    }
}

/// Writing in the snapshot `<root>/.mtg/snapshots/<name>`, one app at a
/// time ([`materialize`] and its check of what is there): an exclusive
/// lock on `<name>.write.lock` beside its in-use lock, held while the result
/// lives. Waits for another app writing there, past the work's deadline
/// or when asked to stop failing as a download does.
pub(super) fn writing(root: &Path, name: &str) -> Result<fs::File> {
    let lock = lock_file(root, &format!("{name}.write"))?;
    let start = Instant::now();
    loop {
        match lock.try_lock() {
            Ok(()) => return Ok(lock),
            Err(fs::TryLockError::WouldBlock) => {
                let late = crate::history::deadline().is_some_and(|deadline| Instant::now() >= deadline)
                    || start.elapsed() >= crate::history::FETCH_MOST
                    || crate::history::cancelled();
                if late {
                    bail!(crate::history::FETCH_TOO_LONG);
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(fs::TryLockError::Error(err)) => return Err(err.into()),
        }
    }
}

/// The snapshot `name`'s lock, held alone: `None` while any app draws
/// from it (or its lock can't be had), when it must not be removed.
fn alone(root: &Path, name: &str) -> Option<fs::File> {
    let lock = lock_file(root, name).ok()?;
    lock.try_lock().ok()?;
    Some(lock)
}

/// The snapshots this process has checked ([`verify`]), by folder.
static VERIFIED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// The set's file `rel` in the live folder `live`, when it is a plain
/// file reached through real folders: never through a link, which could
/// point anywhere.
fn live_file(live: &Path, rel: &str) -> Option<PathBuf> {
    let path = live.join(rel);
    let plain = path.symlink_metadata().is_ok_and(|meta| meta.is_file());
    (plain && dirs::parents_real(live, rel)).then_some(path)
}

/// Removes from the snapshot `snap` what no process would have written
/// there: anything that isn't a plain file, any file that isn't one of
/// the version's (`all`, each file's path and object id), and any of its
/// files that is neither its version nor a copy of the set's file as it
/// is now in `live`, nor one the snapshot's lists name as a held or
/// stand-in copy (another app's, as the set was when it wrote it, until
/// that app looks again). Files of the version that this process doesn't
/// draw stay: another app's draft or game may. Once per snapshot and
/// process, before it first writes there, while no other app writes there
/// ([`writing`]).
fn verify(history: &History, snap: &Path, live: &Path, all: &HashMap<String, String>) -> Result<()> {
    if VERIFIED.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|done| done == snap) {
        return Ok(());
    }
    let mut present = Vec::new();
    for rel in dirs::files_under(snap, &[META]) {
        let path = snap.join(&rel);
        let plain = path.symlink_metadata().is_ok_and(|meta| meta.is_file());
        if plain && all.contains_key(rel.as_str()) {
            present.push(rel);
        } else {
            dirs::remove(&path)?;
        }
    }
    let paths: Vec<PathBuf> = present.iter().map(|rel| snap.join(rel)).collect();
    let hashes = hash_files(history, paths.iter().map(PathBuf::as_path))?;
    let differ: Vec<(&String, &str)> = present
        .iter()
        .zip(hashes.iter().map(String::as_str).chain(std::iter::repeat("")))
        .filter(|(rel, hash)| all.get(rel.as_str()).map(String::as_str) != Some(*hash))
        .collect();
    let lives: Vec<Option<PathBuf>> = differ.iter().map(|(rel, _)| live_file(live, rel)).collect();
    let mut live_hashes = hash_files(history, lives.iter().flatten().map(PathBuf::as_path))?.into_iter();
    let listed: HashSet<String> = read_list(snap, FALLBACK).into_iter().chain(read_list(snap, HELD)).collect();
    for ((rel, hash), path) in differ.iter().zip(&lives) {
        let copy = path.is_some() && live_hashes.next().as_deref() == Some(*hash);
        if !copy && !listed.contains(rel.as_str()) {
            dirs::remove(&snap.join(rel))?;
        }
    }
    VERIFIED.lock().unwrap_or_else(|e| e.into_inner()).push(snap.to_path_buf());
    Ok(())
}

/// Tests only: forgets that this process checked the snapshot `snap`, as
/// another process that never did.
#[cfg(test)]
pub(super) fn forget_verified(snap: &Path) {
    VERIFIED.lock().unwrap_or_else(|e| e.into_inner()).retain(|done| done != snap);
}

/// What [`materialize`] did.
#[derive(Debug, Default)]
pub(super) struct Written {
    /// How many files it wrote.
    pub files: usize,
    /// Files whose old version couldn't be read (a partial clone offline):
    /// the live file stands in, and is tried again next time.
    pub fallbacks: Vec<String>,
    /// Files the disk can't hold (a name too long, or one Windows
    /// reserves): left out, and tried again next time.
    pub unstorable: Vec<String>,
    /// The old versions' download stopped partway (GitHub sent some, then
    /// nothing for a while) rather than not reaching GitHub at all.
    pub stalled: bool,
}

/// Writes `entries` (files at a commit) into the snapshot `snap` of the
/// set at `live` (made by [`dirs::snapshot_dir`]), those not there yet. A
/// file unchanged since is copied from the live folder (a clone on APFS)
/// and kept only if it hashes to the commit's version; the rest come from
/// the history. `held` files (a sync conflict's) are copied as they are,
/// each time: they aren't pinned; once no longer held, their version is
/// written in their place. `folders` are made even when empty, so the
/// snapshot's art and card folders resolve to the same names as at the
/// commit. With `retry`, files that stood in for an old version before
/// are tried again. `all` is every file of the version, each with its
/// object id. The lists of held and stand-in files keep other apps'
/// entries: only `entries`' are this process's to change.
#[allow(clippy::too_many_arguments)]
pub(super) fn materialize(
    history: &History,
    live: &Path,
    snap: &Path,
    entries: &[&Entry],
    all: &HashMap<String, String>,
    held: &[String],
    folders: &[&str],
    retry: bool,
) -> Result<Written> {
    dirs::make_parents(snap, &format!("{META}/{FALLBACK}"))?;
    clear_stale(snap);
    verify(history, snap, live, all)?;
    for folder in folders.iter().filter(|folder| safe(folder)) {
        dirs::make_parents(snap, &format!("{folder}/x"))?;
    }
    let wanted: HashSet<&str> = entries.iter().map(|entry| entry.path.as_str()).collect();
    let fallback_file = snap.join(META).join(FALLBACK);
    let before = match fallback_file.symlink_metadata() {
        Ok(meta) if meta.is_file() => fs::read_to_string(&fallback_file).unwrap_or_default(),
        _ => String::new(),
    };
    // Only the snapshot's own files, as they are written below; another
    // app's stay listed as they are.
    let (mut fallbacks, other_fallbacks): (Vec<String>, Vec<String>) = before
        .lines()
        .filter(|path| safe(path) && dirs::parents_real(snap, path))
        .map(String::from)
        .partition(|path| wanted.contains(path.as_str()));
    if retry {
        for path in fallbacks.drain(..) {
            dirs::remove(&snap.join(&path))?;
        }
    }
    // Held files, now or the last time, are written again below.
    let (held_before, other_held): (Vec<String>, Vec<String>) =
        read_list(snap, HELD).into_iter().filter(|path| safe(path)).partition(|path| wanted.contains(path.as_str()));
    let held_now: Vec<String> = held.iter().filter(|path| wanted.contains(path.as_str())).cloned().collect();
    for path in held_before.iter().chain(&held_now) {
        if safe(path) && wanted.contains(path.as_str()) && dirs::parents_real(snap, path) {
            dirs::remove(&snap.join(path))?;
        }
    }
    let listed: Vec<String> = other_held.into_iter().chain(held_now.iter().cloned()).collect();
    write_list(snap, HELD, &listed)?;
    let mut written = Written::default();
    let mut copies = Vec::new();
    let mut blobs = Vec::new();
    for &entry in entries {
        if !safe(&entry.path) {
            continue;
        }
        let target = snap.join(&entry.path);
        let plain = target.symlink_metadata().is_ok_and(|meta| meta.is_file());
        if plain && dirs::parents_real(snap, &entry.path) {
            continue;
        }
        // One file the disk can't hold is left out, not the snapshot.
        if !storable(&entry.path) || dirs::make_parents(snap, &entry.path).is_err() {
            written.unstorable.push(entry.path.clone());
            continue;
        }
        dirs::remove(&target)?;
        let tmp = temp(snap);
        // Never through a link: a held or followed file named in a
        // collaborator's draft may be one now, to anything.
        if live_file(live, &entry.path).is_some_and(|source| fs::copy(source, &tmp).is_ok()) {
            if held.contains(&entry.path) {
                place(&tmp, &target, &entry.path, &mut written);
            } else {
                copies.push((entry, tmp));
            }
        } else {
            blobs.push(entry);
        }
    }
    // A copy is kept only if it is the commit's version.
    let hashes = hash_files(history, copies.iter().map(|(_, tmp)| tmp.as_path()))?;
    for ((entry, tmp), hash) in copies.into_iter().zip(hashes.into_iter().chain(std::iter::repeat(String::new()))) {
        if hash == entry.oid {
            place(&tmp, &snap.join(&entry.path), &entry.path, &mut written);
        } else {
            let _ = fs::remove_file(&tmp);
            blobs.push(entry);
        }
    }
    // A partial clone downloads the old versions it lacks; those it
    // can't, the live files stand in for.
    let mut missing = HashSet::new();
    if history.is_partial() && !blobs.is_empty() {
        let check: String = blobs.iter().map(|entry| format!("{}\n", entry.oid)).collect();
        let lacking = |history: &History| -> Result<Vec<String>> {
            Ok(history
                .batch_check(&check)?
                .lines()
                .filter_map(|line| line.strip_suffix(" missing"))
                .map(String::from)
                .collect())
        };
        if let Err(err) = history.fetch_objects(&lacking(history)?) {
            // Ended partway (stopped coming, or too long): not "offline".
            let err = format!("{err:#}");
            written.stalled = err.contains(crate::history::STALLED) || err.contains(crate::history::FETCH_TOO_LONG);
            // What did come is kept.
            missing.extend(lacking(history)?);
        }
    }
    let (absent, present): (Vec<&Entry>, Vec<&Entry>) = blobs.into_iter().partition(|e| missing.contains(&e.oid));
    let unread = write_blobs(history, snap, &present, &mut written)?;
    let stand_ins: Vec<&Entry> = absent.into_iter().chain(unread).collect();
    fallbacks.extend(stand_ins.iter().map(|entry| entry.path.clone()));
    // Listed before the live files stand in, so one copied in by a write
    // that stopped is still known as a stand-in, and tried again.
    let after = other_fallbacks.iter().chain(&fallbacks).map(|path| format!("{path}\n")).collect::<String>();
    if after != before {
        if after.is_empty() {
            dirs::remove(&fallback_file)?;
        } else {
            write_meta(snap, FALLBACK, after.as_bytes())?;
        }
    }
    for entry in stand_ins {
        let tmp = temp(snap);
        if live_file(live, &entry.path).is_some_and(|source| fs::copy(source, &tmp).is_ok()) {
            place(&tmp, &snap.join(&entry.path), &entry.path, &mut written);
        }
    }
    written.fallbacks = fallbacks;
    Ok(written)
}

/// Moves the written `tmp` to `target` (`path` in the snapshot); a file
/// the disk can't hold there is left out ([`Written::unstorable`]).
fn place(tmp: &Path, target: &Path, path: &str, written: &mut Written) {
    match fs::rename(tmp, target) {
        Ok(()) => written.files += 1,
        Err(_) => {
            let _ = fs::remove_file(tmp);
            written.unstorable.push(path.to_string());
        }
    }
}

/// Whether every part of `path` is a name the disk can hold: not too
/// long anywhere, and on Windows none it reserves (`CON`, `aux.png`),
/// none with characters it refuses, none ending in a dot or a space.
fn storable(path: &str) -> bool {
    storable_on(path, cfg!(windows))
}

/// [`storable`] on Windows (`windows`) or elsewhere, so both are tested on
/// either.
pub(super) fn storable_on(path: &str, windows: bool) -> bool {
    path.split('/').all(|part| {
        if part.len() > 255 {
            return false;
        }
        if !windows {
            return true;
        }
        let stem = part.split('.').next().unwrap_or_default().to_ascii_uppercase();
        let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || (stem.len() == 4 && matches!(&stem[..3], "COM" | "LPT") && stem.as_bytes()[3].is_ascii_digit());
        !device
            && !part.ends_with(['.', ' '])
            && !part.chars().any(|c| c < ' ' || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
    })
}

/// How old a temporary file of another process may be before it is taken
/// for one a stopped write left behind.
const STALE: Duration = Duration::from_secs(60);

/// Removes from the snapshot's own folder the temporary files writes that
/// stopped left there: another process's, older than [`STALE`].
fn clear_stale(snap: &Path) {
    let own = format!("tmp-{}-", std::process::id());
    let now = SystemTime::now();
    for entry in fs::read_dir(snap.join(META)).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let old = entry
            .path()
            .symlink_metadata()
            .and_then(|meta| meta.modified())
            .is_ok_and(|at| now.duration_since(at).unwrap_or_default() > STALE);
        if name.starts_with("tmp-") && !name.starts_with(&own) && old {
            let _ = dirs::remove(&entry.path());
        }
    }
}

/// The lines of the list `name` in the snapshot's own folder: none when
/// it isn't a plain file.
fn read_list(snap: &Path, name: &str) -> Vec<String> {
    let path = snap.join(META).join(name);
    match path.symlink_metadata() {
        Ok(meta) if meta.is_file() => fs::read_to_string(&path)
            .unwrap_or_default()
            .lines()
            .filter(|line| !line.is_empty())
            .map(String::from)
            .collect(),
        _ => Vec::new(),
    }
}

/// Writes the list `name` in the snapshot's own folder, or removes it
/// when `lines` is empty.
fn write_list(snap: &Path, name: &str, lines: &[String]) -> std::io::Result<()> {
    if lines.is_empty() {
        return dirs::remove(&snap.join(META).join(name));
    }
    write_meta(snap, name, lines.iter().map(|line| format!("{line}\n")).collect::<String>().as_bytes())
}

/// The object ids of `files` as git would record them (`hash-object
/// --stdin-paths`, nothing written).
fn hash_files<'a>(history: &History, files: impl Iterator<Item = &'a Path>) -> Result<Vec<String>> {
    let input: String = files.map(|path| format!("{}\n", path.display())).collect(); // slash-ok: a real path for git
    if input.is_empty() {
        return Ok(Vec::new());
    }
    let out = piped(reading(history).args(["hash-object", "--no-filters", "--stdin-paths"]), input)?;
    Ok(String::from_utf8_lossy(&out).lines().map(String::from).collect())
}

/// Runs `command` with `input` on its stdin; its stdout.
fn piped(command: &mut Command, input: String) -> Result<Vec<u8>> {
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let mut stdin = child.stdin.take().context("no stdin")?;
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let output = child.wait_with_output()?;
    writer.join().ok();
    if !output.status.success() {
        bail!("git failed: {}", String::from_utf8_lossy(&output.stderr).trim());
    }
    Ok(output.stdout)
}

/// Writes `entries` from the history (`cat-file --batch`, streamed); the
/// entries it doesn't have.
fn write_blobs<'a>(
    history: &History,
    snap: &Path,
    entries: &[&'a Entry],
    written: &mut Written,
) -> Result<Vec<&'a Entry>> {
    if entries.is_empty() {
        return Ok(Vec::new());
    }
    let mut child = reading(history)
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .with_context(crate::git_check::not_started)?;
    let mut stdin = child.stdin.take().context("no stdin")?;
    let input: String = entries.iter().map(|entry| format!("{}\n", entry.oid)).collect();
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let mut out = BufReader::new(child.stdout.take().context("no stdout")?);
    let mut unread = Vec::new();
    let mut result = Ok(());
    for &entry in entries {
        let mut header = String::new();
        if out.read_line(&mut header)? == 0 {
            unread.push(entry);
            continue;
        }
        let mut parts = header.trim_end().split(' ');
        let size = match (parts.next(), parts.next(), parts.next()) {
            (Some(_), Some("blob"), Some(size)) => size.parse::<u64>().context("bad cat-file output")?,
            _ => {
                unread.push(entry);
                continue;
            }
        };
        let tmp = temp(snap);
        let copied = (|| -> Result<()> {
            let mut file = fs::File::create_new(&tmp)?;
            let n = std::io::copy(&mut (&mut out).take(size), &mut file)?;
            if n != size {
                bail!("git stopped in the middle of {}", entry.path);
            }
            let mut newline = [0u8; 1];
            out.read_exact(&mut newline)?;
            drop(file);
            Ok(())
        })();
        match copied {
            Ok(()) => place(&tmp, &snap.join(&entry.path), &entry.path, written),
            Err(err) => {
                let _ = fs::remove_file(&tmp);
                result = Err(err);
                break;
            }
        }
    }
    drop(out);
    let _ = child.kill();
    let _ = child.wait();
    writer.join().ok();
    result.map(|()| unread)
}

/// What [`read_files`] found of one file.
pub(super) enum Got {
    Bytes(Vec<u8>),
    /// Not here: a partial clone's, which couldn't be downloaded.
    Missing,
    /// Larger than asked for: not read.
    TooLarge,
}

/// The contents of `entries` (files at a commit), in order, those no
/// larger than `max` bytes, read in one go (`cat-file --batch`, after
/// their sizes from `--batch-check`); a partial clone downloads those it
/// lacks first.
pub(super) fn read_files(history: &History, entries: &[&Entry], max: u64) -> Result<Vec<Got>> {
    if entries.is_empty() {
        return Ok(Vec::new());
    }
    let ids: String = entries.iter().map(|entry| format!("{}\n", entry.oid)).collect();
    if history.is_partial() {
        let lacking: Vec<String> = history
            .batch_check(&ids)?
            .lines()
            .filter_map(|line| line.strip_suffix(" missing"))
            .map(String::from)
            .collect();
        // Offline, those stay missing below.
        let _ = history.fetch_objects(&lacking);
    }
    let sizes = piped(reading(history).args(["cat-file", "--batch-check=%(objectsize)"]), ids)?;
    let sizes: Vec<Option<u64>> = String::from_utf8_lossy(&sizes).lines().map(|line| line.parse().ok()).collect();
    let mut got: Vec<Option<Got>> = entries
        .iter()
        .enumerate()
        .map(|(i, _)| match sizes.get(i).copied().flatten() {
            Some(size) if size > max => Some(Got::TooLarge),
            Some(_) => None,
            None => Some(Got::Missing),
        })
        .collect();
    let wanted: String = entries
        .iter()
        .zip(&got)
        .filter(|(_, got)| got.is_none())
        .map(|(entry, _)| format!("{}\n", entry.oid))
        .collect();
    let out =
        if wanted.is_empty() { Vec::new() } else { piped(reading(history).args(["cat-file", "--batch"]), wanted)? };
    let mut rest = out.as_slice();
    for slot in got.iter_mut().filter(|got| got.is_none()) {
        let Some(end) = rest.iter().position(|&b| b == b'\n') else { bail!("git stopped early") };
        let header = String::from_utf8_lossy(&rest[..end]).into_owned();
        rest = &rest[end + 1..];
        let mut parts = header.split(' ');
        *slot = Some(match (parts.next(), parts.next(), parts.next()) {
            (Some(_), Some("blob"), Some(size)) => {
                let size: usize = size.parse().context("bad cat-file output")?;
                if rest.len() < size + 1 {
                    bail!("git stopped early");
                }
                let bytes = rest[..size].to_vec();
                rest = &rest[size + 1..];
                Got::Bytes(bytes)
            }
            _ => Got::Missing,
        });
    }
    Ok(got.into_iter().map(|got| got.unwrap_or(Got::Missing)).collect())
}

/// When the snapshot at `snap` was last used: its `used` file's time,
/// else the folder's, neither followed if a link.
fn used(snap: &Path) -> SystemTime {
    let stamp = |path: PathBuf| fs::symlink_metadata(path).and_then(|meta| meta.modified()).ok();
    stamp(snap.join(META).join(USED)).or_else(|| stamp(snap.to_path_buf())).unwrap_or(SystemTime::UNIX_EPOCH)
}

/// What the files in `dir` take, a link counted as itself, never
/// followed.
fn size_of(dir: &Path) -> u64 {
    let mut total = 0;
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if dirs::real_dir(&path) {
            total += size_of(&path);
        } else if let Ok(meta) = path.symlink_metadata() {
            total += meta.len();
        }
    }
    total
}

#[derive(Deserialize)]
struct DraftFile {
    draft: DraftPart,
}
#[derive(Deserialize)]
struct DraftPart {
    deal: DealPart,
}
#[derive(Deserialize)]
struct DealPart {
    #[serde(default)]
    commit: Option<String>,
}
#[derive(Deserialize)]
struct GameFile {
    game: GamePart,
}
#[derive(Deserialize)]
struct GamePart {
    #[serde(default)]
    commit: Option<String>,
    #[serde(default)]
    set_commits: BTreeMap<String, String>,
}

/// The commits the set's drafts and games are pinned to; `None` when a
/// file can't be read, so nothing is pruned for not being named.
fn referenced(root: &Path) -> Option<HashSet<String>> {
    let mut commits = HashSet::new();
    for dir in ["drafts", crate::game::store::DIR] {
        let Ok(entries) = fs::read_dir(root.join(dir)) else { continue };
        for entry in entries {
            let path = entry.ok()?.path();
            if path.extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            let meta = path.symlink_metadata().ok()?;
            if !meta.is_file() || meta.len() > MAX_BYTES {
                return None;
            }
            let bytes = fs::read(&path).ok()?;
            if dir == "drafts" {
                commits.extend(serde_json::from_slice::<DraftFile>(&bytes).ok()?.draft.deal.commit);
            } else {
                let game = serde_json::from_slice::<GameFile>(&bytes).ok()?.game;
                commits.extend(game.commit.into_iter().chain(game.set_commits.into_values()));
            }
        }
    }
    Some(commits)
}

/// Prunes the snapshots of the set at `root`, never those of `keep` or
/// those any app draws from ([`InUse`]): those no draft or game of the
/// set names and unused for [`RECENT`], those unused for [`UNUSED`],
/// then, while all of them take more than [`CAP`], the least recently
/// used. A snapshot is only ever a copy of what the history has, so
/// whatever is pruned is written again when a draft or game needs it.
/// Nothing is followed: with `.mtg` or `.mtg/snapshots` a link, nothing
/// is pruned; a snapshot's name that is a link or a file is removed
/// itself. How many were pruned.
pub fn prune(root: &Path, keep: &[&str]) -> usize {
    let snapshots = root.join(DIR);
    if !dirs::real_dir(&root.join(crate::history::APP_DIR)) || !dirs::real_dir(&snapshots) {
        return 0;
    }
    let Ok(entries) = fs::read_dir(&snapshots) else { return 0 };
    let entries: Vec<fs::DirEntry> = entries.flatten().collect();
    // What earlier removals couldn't finish.
    for entry in &entries {
        if entry.file_name().to_string_lossy().starts_with(REMOVING) {
            dirs::remove(&entry.path()).ok();
        }
    }
    let named = referenced(root);
    let now = SystemTime::now();
    let mut pruned = 0;
    let mut left = Vec::new();
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        if super::validate(&name).is_err() {
            continue;
        }
        if !dirs::real_dir(&path) {
            if dirs::remove(&path).is_ok() {
                pruned += 1;
            }
            continue;
        }
        let when = used(&path);
        let kept = keep.contains(&name.as_str());
        let unused = now.duration_since(when).unwrap_or_default();
        let gone = named.as_ref().is_some_and(|named| !named.contains(&name)) && unused > RECENT;
        let old = unused > UNUSED;
        if !kept && (gone || old) && remove_unused(root, &name, &path) {
            pruned += 1;
            continue;
        }
        left.push((kept, when, size_of(&path), name, path));
    }
    let mut total: u64 = left.iter().map(|(_, _, size, _, _)| size).sum();
    left.sort_by_key(|(_, when, _, _, _)| *when);
    for (kept, _, size, name, path) in left {
        if total <= CAP {
            break;
        }
        if !kept && remove_unused(root, &name, &path) {
            total -= size;
            pruned += 1;
        }
    }
    pruned
}

/// Removes the snapshot `name` at `path` unless an app draws from it,
/// holding its lock meanwhile; whether it did.
fn remove_unused(root: &Path, name: &str, path: &Path) -> bool {
    let Some(_alone) = alone(root, name) else { return false };
    remove_whole(path)
}

/// How a snapshot being removed is named meanwhile ([`remove_whole`]):
/// never a snapshot's name, so nothing reads it.
const REMOVING: &str = ".removing-";

/// Removes the snapshot at `path` all at once, as far as anything that
/// reads it can tell: moved out of the way first (to a [`REMOVING`] name),
/// then removed. What can't be removed then (a file Windows' indexer,
/// antivirus or OneDrive has open) waits there for a later prune; a
/// snapshot that can't even be moved stays whole. Whether it went from
/// its name.
fn remove_whole(path: &Path) -> bool {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let aside = path.with_file_name(format!("{REMOVING}{name}-{}-{n}", std::process::id()));
    if fs::rename(path, &aside).is_err() {
        return false;
    }
    fs::remove_dir_all(&aside).ok();
    true
}
