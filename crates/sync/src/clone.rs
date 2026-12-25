//! Cloning a set from GitHub as a partial clone, with progress and
//! cancel. Old versions' images can be most of a repository (fc-io/swe:
//! 465 MB of files, 2.0 GB with every version), so only the newest
//! version's files are downloaded; old ones come from GitHub when read
//! (`card::history`, a partial clone's lazy fetch). In three steps, since
//! git says nothing while a plain `--filter=blob:none` clone downloads
//! the files at checkout:
//!
//! 1. the history: `git clone --filter=blob:none --no-checkout` (commits
//!    and folders, no files' contents);
//! 2. the newest version's files, in one `git fetch` of their ids, which
//!    reports objects, megabytes and speed;
//! 3. the checkout.
//!
//! What is checked out is the newest commit without the app's own
//! folder, `.mtg/` ([`crate::app_dir`]): those files are neither
//! downloaded nor written.
//!
//! Each step's stderr is read as it comes ([`crate::progress`]). Cancel
//! kills git and removes what was downloaded. A remote that can't filter
//! sends everything in step 1, and step 2 finds nothing missing.

use std::io::Read as _;
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use anyhow::{Context as _, bail};

use crate::git::{self, Auth, Repo};
use crate::progress::{Lines, Phase, Progress, Step};

/// A clone stopped by its cancel flag.
#[derive(Debug)]
pub struct Cancelled;

impl std::fmt::Display for Cancelled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Canceled")
    }
}

impl std::error::Error for Cancelled {}

/// Progress reaches the dialog at most this often (a change of step
/// always does).
const EVERY: Duration = Duration::from_millis(100);

/// Clones `url` into `dest` (missing or empty) as a partial clone, with
/// `on_progress` as it goes; stops, removing what it downloaded, when
/// `cancel` is set (the error is then [`Cancelled`]). The repository,
/// not yet marked as a shared set (`crate::setup::clone` does that).
pub fn partial(
    url: &str,
    dest: &Path,
    auth: Option<&Auth>,
    on_progress: &mut dyn FnMut(Progress),
    cancel: &AtomicBool,
) -> anyhow::Result<Repo> {
    let existed = dest.exists();
    let result = steps(url, dest, auth, on_progress, cancel);
    if result.is_err() {
        // Canceled or failed: nothing half-downloaded stays behind.
        remove(dest, existed);
    }
    result
}

fn steps(
    url: &str,
    dest: &Path,
    auth: Option<&Auth>,
    on_progress: &mut dyn FnMut(Progress),
    cancel: &AtomicBool,
) -> anyhow::Result<Repo> {
    on_progress(Progress::CONNECTING);
    // The token only where the clone's address is https on github.com
    // (`card::git::token_env`); `origin` is that address from here on.
    let token = auth.map(|auth| auth.for_urls(&[url]));
    let mut command = git::command(token.as_ref());
    command.args(["clone", "--progress", "--filter=blob:none", "--no-checkout", "--origin", "origin", url]).arg(dest);
    run(command, Step::History, None, on_progress, cancel, "clone")?;
    let repo = Repo::new(dest);
    let Some(head) = repo.rev("HEAD") else {
        // An empty repository: nothing to download or write.
        return Ok(repo);
    };
    let clean = crate::app_dir::without(&repo, &head)?;
    if clean != head {
        repo.git(&["update-ref", "HEAD", &clean, &head])?;
    }
    let missing = missing_blobs(&repo)?;
    if !missing.is_empty() {
        on_progress(Progress { phase: Phase::Preparing, ..Progress::CONNECTING });
        let mut command = repo.command(token.as_ref());
        command.args([
            "-c",
            "fetch.negotiationAlgorithm=noop",
            "fetch",
            "--progress",
            "--no-tags",
            "--no-write-fetch-head",
            "--recurse-submodules=no",
            "--filter=blob:none",
            "--stdin",
            "origin",
        ]);
        let ids = missing.join("\n") + "\n";
        run(command, Step::Files, Some(ids), on_progress, cancel, "fetch")?;
    }
    on_progress(Progress { phase: Phase::Writing, ..Progress::CONNECTING });
    let mut command = repo.command(token.as_ref());
    command.args(["checkout", "--quiet", "--progress", "--force", "HEAD"]);
    run(command, Step::Checkout, None, on_progress, cancel, "checkout")?;
    // Links came as placeholders (`crate::links`): the person is told.
    crate::links::not_created(&repo, None, "HEAD")?;
    Ok(repo)
}

/// The files of HEAD whose contents aren't here (all of them, after a
/// partial clone's first step).
fn missing_blobs(repo: &Repo) -> anyhow::Result<Vec<String>> {
    let tree = repo.git(&["ls-tree", "-r", "-z", "HEAD"])?;
    let blobs: String = tree
        .split('\0')
        .filter_map(|entry| {
            let (meta, _) = entry.split_once('\t')?;
            let mut parts = meta.split(' ');
            let (_, kind, oid) = (parts.next()?, parts.next()?, parts.next()?);
            (kind == "blob").then(|| format!("{oid}\n"))
        })
        .collect();
    if blobs.is_empty() {
        return Ok(Vec::new());
    }
    let mut command = repo.command(None);
    command.env("GIT_NO_LAZY_FETCH", "1").args(["cat-file", "--batch-check=%(objectname)"]);
    let checked = input_output(command, blobs.into_bytes())?;
    let mut missing: Vec<String> =
        checked.lines().filter_map(|line| line.strip_suffix(" missing")).map(String::from).collect();
    missing.sort();
    missing.dedup();
    Ok(missing)
}

fn input_output(mut command: Command, input: Vec<u8>) -> anyhow::Result<String> {
    use std::io::Write as _;
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = command.spawn().with_context(|| git::NO_GIT.to_string())?;
    let mut stdin = child.stdin.take().context("no stdin")?;
    let writer = std::thread::spawn(move || stdin.write_all(&input));
    let output = child.wait_with_output()?;
    writer.join().ok();
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Runs one step: `command` (with `input` on stdin), its progress to
/// `on_progress` at most every [`EVERY`], killed when `cancel` is set.
fn run(
    mut command: Command,
    step: Step,
    input: Option<String>,
    on_progress: &mut dyn FnMut(Progress),
    cancel: &AtomicBool,
    what: &str,
) -> anyhow::Result<()> {
    use std::io::Write as _;
    command.stdout(Stdio::null()).stderr(Stdio::piped());
    if input.is_some() {
        command.stdin(Stdio::piped());
    }
    // Its own process group, so cancel stops git's helpers too
    // (git-remote-https, index-pack).
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command.spawn().with_context(|| git::NO_GIT.to_string())?;
    if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
        std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    }
    let mut stderr = child.stderr.take().context("no stderr")?;
    let (sender, chunks) = mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut buffer = [0u8; 4096];
        while let Ok(read) = stderr.read(&mut buffer) {
            if read == 0 || sender.send(buffer[..read].to_vec()).is_err() {
                break;
            }
        }
    });
    let mut lines = Lines::default();
    let mut last: Option<(Progress, Instant)> = None;
    let mut pending = None;
    let status: ExitStatus = loop {
        if cancel.load(Ordering::Relaxed) {
            kill(&mut child);
            bail!(Cancelled);
        }
        match chunks.recv_timeout(Duration::from_millis(50)) {
            Ok(chunk) => pending = lines.push(&chunk).last().map(|line| Progress::of(step, *line)).or(pending),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break child.wait()?,
        }
        if let Some(progress) = pending {
            let due = last
                .is_none_or(|(shown, at): (Progress, Instant)| shown.phase != progress.phase || at.elapsed() >= EVERY);
            if due {
                on_progress(progress);
                last = Some((progress, Instant::now()));
                pending = None;
            }
        }
    };
    if let Some(progress) = pending {
        on_progress(progress);
    }
    if !status.success() {
        let tail = lines.other.iter().rev().take(6).rev().cloned().collect::<Vec<_>>().join("\n");
        bail!("git {what} failed: {}", tail.trim());
    }
    Ok(())
}

fn kill(child: &mut std::process::Child) {
    #[cfg(unix)]
    {
        card::platform::command("kill").args(["-KILL", &format!("-{}", child.id())]).output().ok();
    }
    #[cfg(windows)]
    {
        card::platform::command("taskkill").args(["/T", "/F", "/PID", &child.id().to_string()]).output().ok();
    }
    child.kill().ok();
    child.wait().ok();
}

/// Removes what a stopped clone left in `dest`: the folder, or only what
/// is in it when it was there (empty) before.
fn remove(dest: &Path, existed: bool) {
    if !existed {
        std::fs::remove_dir_all(dest).ok();
        return;
    }
    if let Ok(entries) = std::fs::read_dir(dest) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) }.ok();
        }
    }
}
