//! Snapshots: the files drawing a pinned deal's cards reads, as they were
//! at its commit, in `<set>/.mtg/snapshots/<commit>/` at their
//! set-relative paths ([`super`] says when one is written and pruned).
//! The git work: listing a commit's files, what changed since, and
//! writing old versions, through the set's [`History`].
//!
//! Nothing in a snapshot is trusted that this process didn't write: the
//! first time a process writes in one ([`materialize`]), every file that
//! isn't one of the snapshot's, or doesn't hash to its version, is
//! removed, and every folder is made one level at a time ([`super::dirs`]),
//! so a link planted there never sends a write or a deletion out of it.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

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
/// used: another app may be drawing from it.
pub const RECENT: Duration = Duration::from_secs(60 * 60);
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
    let output = reading(history).args(args).output().context("couldn't run git")?;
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
    let tracked = read(history, &["diff", "--name-only", "-z", "--no-renames", commit, "--"])?;
    let untracked = read(history, &["ls-files", "--others", "--exclude-standard", "-z"])?;
    Ok(tracked.split('\0').chain(untracked.split('\0')).filter(|p| !p.is_empty()).map(String::from).collect())
}

/// Whether `path` from a commit (another clone's, maybe) is safe to
/// write under the snapshot on every platform.
fn safe(path: &str) -> bool {
    !path.contains(['\\', ':', '\0']) && !path.split('/').any(|part| matches!(part, "" | "." | ".." | META))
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

/// The snapshots a [`super::Frozen`] of this process draws from, one
/// entry per user: never pruned.
static IN_USE: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// A snapshot in use while this lives ([`IN_USE`]).
#[derive(Debug)]
pub(super) struct InUse(pub(super) PathBuf);

impl InUse {
    pub(super) fn new(snap: &Path) -> InUse {
        IN_USE.lock().unwrap_or_else(|e| e.into_inner()).push(snap.to_path_buf());
        InUse(snap.to_path_buf())
    }
}

impl Drop for InUse {
    fn drop(&mut self) {
        let mut in_use = IN_USE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(at) = in_use.iter().position(|snap| *snap == self.0) {
            in_use.swap_remove(at);
        }
    }
}

fn in_use(snap: &Path) -> bool {
    IN_USE.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|used| used == snap)
}

/// The snapshots this process has checked ([`verify`]), by folder.
static VERIFIED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Removes from the snapshot `snap` every file that isn't one of
/// `entries`, and every one of them that isn't its version (or isn't a
/// plain file): once per snapshot and process, before it first writes
/// there, so nothing it didn't write is drawn.
fn verify(history: &History, snap: &Path, entries: &[&Entry]) -> Result<()> {
    if VERIFIED.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|done| done == snap) {
        return Ok(());
    }
    let wanted: HashSet<&str> = entries.iter().map(|entry| entry.path.as_str()).collect();
    let mut present = Vec::new();
    for rel in dirs::files_under(snap, &[META]) {
        let path = snap.join(&rel);
        let plain = path.symlink_metadata().is_ok_and(|meta| meta.is_file());
        if wanted.contains(rel.as_str()) && plain {
            present.push(rel);
        } else {
            dirs::remove(&path)?;
        }
    }
    let hashes =
        hash_files(history, present.iter().map(|rel| snap.join(rel)).collect::<Vec<_>>().iter().map(PathBuf::as_path))?;
    let oids: HashMap<&str, &str> = entries.iter().map(|entry| (entry.path.as_str(), entry.oid.as_str())).collect();
    for (rel, hash) in present.iter().zip(hashes.iter().map(String::as_str).chain(std::iter::repeat(""))) {
        if oids.get(rel.as_str()) != Some(&hash) {
            dirs::remove(&snap.join(rel))?;
        }
    }
    let _ = fs::remove_file(snap.join(META).join(FALLBACK));
    VERIFIED.lock().unwrap_or_else(|e| e.into_inner()).push(snap.to_path_buf());
    Ok(())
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
/// are tried again.
pub(super) fn materialize(
    history: &History,
    live: &Path,
    snap: &Path,
    entries: &[&Entry],
    held: &[String],
    folders: &[&str],
    retry: bool,
) -> Result<Written> {
    dirs::make_parents(snap, &format!("{META}/{FALLBACK}"))?;
    clear_stale(snap);
    verify(history, snap, entries)?;
    for folder in folders.iter().filter(|folder| safe(folder)) {
        dirs::make_parents(snap, &format!("{folder}/x"))?;
    }
    let wanted: HashSet<&str> = entries.iter().map(|entry| entry.path.as_str()).collect();
    let fallback_file = snap.join(META).join(FALLBACK);
    let before = match fallback_file.symlink_metadata() {
        Ok(meta) if meta.is_file() => fs::read_to_string(&fallback_file).unwrap_or_default(),
        _ => String::new(),
    };
    // Only the snapshot's own files, as they are written below.
    let mut fallbacks: Vec<String> = before
        .lines()
        .filter(|path| safe(path) && wanted.contains(path) && dirs::parents_real(snap, path))
        .map(String::from)
        .collect();
    if retry {
        for path in fallbacks.drain(..) {
            dirs::remove(&snap.join(&path))?;
        }
    }
    // Held files, now or the last time, are written again below.
    let held_before = read_list(snap, HELD);
    let held_now: Vec<String> = held.iter().filter(|path| wanted.contains(path.as_str())).cloned().collect();
    for path in held_before.iter().chain(&held_now) {
        if safe(path) && wanted.contains(path.as_str()) && dirs::parents_real(snap, path) {
            dirs::remove(&snap.join(path))?;
        }
    }
    write_list(snap, HELD, &held_now)?;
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
        if live.join(&entry.path).is_file() && fs::copy(live.join(&entry.path), &tmp).is_ok() {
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
    // A partial clone downloads the old versions it lacks in one go; if
    // it can't, the live files stand in for them.
    let mut missing = HashSet::new();
    if history.is_partial() && !blobs.is_empty() {
        let check: String = blobs.iter().map(|entry| format!("{}\n", entry.oid)).collect();
        let lacking: Vec<String> = history
            .batch_check(&check)?
            .lines()
            .filter_map(|line| line.strip_suffix(" missing"))
            .map(String::from)
            .collect();
        if history.fetch_objects(&lacking).is_err() {
            missing.extend(lacking);
        }
    }
    let (absent, present): (Vec<&Entry>, Vec<&Entry>) = blobs.into_iter().partition(|e| missing.contains(&e.oid));
    let unread = write_blobs(history, snap, &present, &mut written)?;
    let stand_ins: Vec<&Entry> = absent.into_iter().chain(unread).collect();
    fallbacks.extend(stand_ins.iter().map(|entry| entry.path.clone()));
    // Listed before the live files stand in, so one copied in by a write
    // that stopped is still known as a stand-in, and tried again.
    let after = fallbacks.iter().map(|path| format!("{path}\n")).collect::<String>();
    if after != before {
        if after.is_empty() {
            dirs::remove(&fallback_file)?;
        } else {
            write_meta(snap, FALLBACK, after.as_bytes())?;
        }
    }
    for entry in stand_ins {
        let tmp = temp(snap);
        if fs::copy(live.join(&entry.path), &tmp).is_ok() {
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
    path.split('/').all(|part| {
        if part.len() > 255 {
            return false;
        }
        if !cfg!(windows) {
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
        .context("couldn't run git")?;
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
/// those a [`super::Frozen`] of this process draws from: those no draft
/// or game of the set names and unused for [`RECENT`], those unused for
/// [`UNUSED`],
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
    let named = referenced(root);
    let now = SystemTime::now();
    let mut pruned = 0;
    let mut left = Vec::new();
    for entry in entries.flatten() {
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
        let kept = keep.contains(&name.as_str()) || in_use(&path);
        let unused = now.duration_since(when).unwrap_or_default();
        let gone = named.as_ref().is_some_and(|named| !named.contains(&name)) && unused > RECENT;
        let old = unused > UNUSED;
        if !kept && (gone || old) {
            if fs::remove_dir_all(&path).is_ok() {
                pruned += 1;
            }
            continue;
        }
        left.push((kept, when, size_of(&path), path));
    }
    let mut total: u64 = left.iter().map(|(_, _, size, _)| size).sum();
    left.sort_by_key(|(_, when, _, _)| *when);
    for (kept, _, size, path) in left {
        if total <= CAP {
            break;
        }
        if !kept && fs::remove_dir_all(&path).is_ok() {
            total -= size;
            pruned += 1;
        }
    }
    pruned
}
