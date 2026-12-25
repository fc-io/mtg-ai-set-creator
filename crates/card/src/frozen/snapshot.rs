//! Snapshots: the files drawing a pinned deal's cards reads, as they were
//! at its commit, in `<set>/.mtg/snapshots/<commit>/` at their
//! set-relative paths ([`super`] says when one is written and pruned).
//! The git work: listing a commit's files, what changed since, and
//! writing old versions, through the set's [`History`].

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use anyhow::{Context as _, Result, bail};
use serde::Deserialize;

use crate::history::History;

/// Where a set's snapshots are, relative to the set.
pub const DIR: &str = ".mtg/snapshots";
/// The snapshot's own folder (`.mtg/` is never in a commit, so it can't
/// collide with a set's file): when it was last used, and the files that
/// came from the live folder because their old version couldn't be read.
const META: &str = ".mtg";
const USED: &str = "used";
const FALLBACK: &str = "fallback";
/// The most all of a set's snapshots may take; past it the least recently
/// used go first.
pub const CAP: u64 = 1 << 30;
/// A snapshot unused this long is pruned, whoever refers to it.
pub const UNUSED: Duration = Duration::from_secs(30 * 24 * 60 * 60);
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

fn temp(snap: &Path) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    snap.join(META).join(format!("tmp-{}-{n}", std::process::id()))
}

/// Notes that the snapshot at `snap` is in use, for pruning.
pub(super) fn touch(snap: &Path) {
    let _ = fs::create_dir_all(snap.join(META)).and_then(|()| fs::write(snap.join(META).join(USED), b""));
}

/// What [`materialize`] did.
#[derive(Debug, Default)]
pub(super) struct Written {
    /// How many files it wrote.
    pub files: usize,
    /// Files whose old version couldn't be read (a partial clone offline):
    /// the live file stands in, and is tried again next time.
    pub fallbacks: Vec<String>,
}

/// Writes `entries` (files at a commit) into the snapshot `snap` of the
/// set at `live`, those not there yet. A file unchanged since is copied
/// from the live folder (a clone on APFS) and kept only if it hashes to
/// the commit's version; the rest come from the history. `held` files (a
/// sync conflict's) are copied as they are: they aren't pinned. `dirs`
/// are made even when empty, so the snapshot's art and card folders
/// resolve to the same names as at the commit. With `retry`, files that
/// stood in for an old version before are tried again.
pub(super) fn materialize(
    history: &History,
    live: &Path,
    snap: &Path,
    entries: &[&Entry],
    held: &[String],
    dirs: &[&str],
    retry: bool,
) -> Result<Written> {
    fs::create_dir_all(snap.join(META))?;
    for dir in dirs.iter().filter(|dir| safe(dir)) {
        fs::create_dir_all(snap.join(dir))?;
    }
    let fallback_file = snap.join(META).join(FALLBACK);
    let before = fs::read_to_string(&fallback_file).unwrap_or_default();
    let mut fallbacks: Vec<String> = before.lines().filter(|line| !line.is_empty()).map(String::from).collect();
    if retry {
        for path in fallbacks.drain(..) {
            if safe(&path) {
                let _ = fs::remove_file(snap.join(&path));
            }
        }
    }
    let mut written = Written::default();
    let mut copies = Vec::new();
    let mut blobs = Vec::new();
    for &entry in entries {
        let target = snap.join(&entry.path);
        if !safe(&entry.path) || target.symlink_metadata().is_ok() {
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = temp(snap);
        if live.join(&entry.path).is_file() && fs::copy(live.join(&entry.path), &tmp).is_ok() {
            if held.contains(&entry.path) {
                fs::rename(&tmp, &target)?;
                written.files += 1;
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
            fs::rename(&tmp, snap.join(&entry.path))?;
            written.files += 1;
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
    for entry in absent.into_iter().chain(unread) {
        let target = snap.join(&entry.path);
        let tmp = temp(snap);
        if fs::copy(live.join(&entry.path), &tmp).is_ok() {
            fs::rename(&tmp, &target)?;
            written.files += 1;
        }
        fallbacks.push(entry.path.clone());
    }
    let after = fallbacks.iter().map(|path| format!("{path}\n")).collect::<String>();
    if after != before {
        if after.is_empty() {
            let _ = fs::remove_file(&fallback_file);
        } else {
            fs::write(&fallback_file, after)?;
        }
    }
    written.fallbacks = fallbacks;
    Ok(written)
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
            fs::rename(&tmp, snap.join(&entry.path))?;
            Ok(())
        })();
        match copied {
            Ok(()) => written.files += 1,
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

/// When the snapshot at `snap` was last used.
fn used(snap: &Path) -> SystemTime {
    let stamp = |path: PathBuf| fs::metadata(path).and_then(|meta| meta.modified()).ok();
    stamp(snap.join(META).join(USED)).or_else(|| stamp(snap.to_path_buf())).unwrap_or(SystemTime::UNIX_EPOCH)
}

fn size_of(dir: &Path) -> u64 {
    let mut total = 0;
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(meta) = entry.path().symlink_metadata() else { continue };
        total += if meta.is_dir() { size_of(&entry.path()) } else { meta.len() };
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

/// Prunes the snapshots of the set at `root`, never those of `keep`:
/// those no draft or game of the set names, those unused for [`UNUSED`],
/// then, while all of them take more than [`CAP`], the least recently
/// used. A snapshot is only ever a copy of what the history has, so
/// whatever is pruned is written again when a draft or game needs it.
/// How many were pruned.
pub fn prune(root: &Path, keep: &[&str]) -> usize {
    let Ok(entries) = fs::read_dir(root.join(DIR)) else { return 0 };
    let named = referenced(root);
    let now = SystemTime::now();
    let mut pruned = 0;
    let mut left = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        if super::validate(&name).is_err() || !path.is_dir() {
            continue;
        }
        let when = used(&path);
        let kept = keep.contains(&name.as_str());
        let gone = named.as_ref().is_some_and(|named| !named.contains(&name));
        let old = now.duration_since(when).unwrap_or_default() > UNUSED;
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
