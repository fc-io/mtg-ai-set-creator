//! Running the history's git ([`super`]): deadlines a command is ended
//! at ([`until`]), waiting for another writer's `index.lock`
//! ([`wait_for_lock`]), and downloads of old versions that are ended when
//! they stop coming ([`download`]), each in a process group of its own.

use std::cell::Cell;
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context as _, bail};

use super::NOT_DOWNLOADED;

/// How long a download of old versions ([`History::fetch_objects`]) may
/// go without progress (nothing from git on stderr, where it reports
/// each object received and the server's work) before it is ended: a
/// slow download that keeps coming is never stopped.
pub const FETCH_STALL: Duration = if cfg!(test) { Duration::from_secs(5) } else { Duration::from_secs(45) };

/// What a download fails with when GitHub sent some of it, then nothing
/// for [`FETCH_STALL`].
pub const STALLED: &str = "GitHub stopped sending old versions before they were all downloaded.";

/// The longest a download of old versions runs, however steadily they
/// come: past it (or the work's own deadline, [`until`], or when asked
/// to stop, [`cancellable`]) it is ended with [`FETCH_TOO_LONG`], and
/// what it fetched is dropped.
pub const FETCH_MOST: Duration = Duration::from_secs(10 * 60);

/// What a download ended at its deadline or when asked to stop fails with.
pub const FETCH_TOO_LONG: &str = "Downloading old versions from GitHub took too long.";

/// The folders downloads write into before their packs join the
/// repository's objects ([`download`]): `<git dir>/<this>-<pid>-<n>`.
const STAGING: &str = "mtg-download";

/// How long a commit asked to wait ([`wait_for_lock`]) waits while
/// another git process (the editor's commit, a sync, a pin) holds the
/// index's lock, `index.lock`.
pub const LOCK_WAIT: Duration = Duration::from_secs(3);

thread_local! {
    /// Set by [`cancellable`] on this thread.
    static CANCEL: std::cell::RefCell<Option<std::sync::Arc<std::sync::atomic::AtomicBool>>> =
        const { std::cell::RefCell::new(None) };
    /// Set by [`wait_for_lock`] on this thread.
    static WAIT_FOR_LOCK: Cell<bool> = const { Cell::new(false) };
    /// Set by [`until`] on this thread.
    static DEADLINE: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// What a git command stopped at its deadline ([`until`]) fails with.
pub const TOO_LONG: &str = "git took too long";

/// Runs `work` with every git command it runs on this thread stopped at
/// `deadline` (an earlier one already set stays), along with whatever
/// that command started, failing with [`TOO_LONG`]: work that gives up
/// leaves nothing running that could still change the set. Each such
/// command runs in a process group of its own, which it then ends with.
pub fn until<T>(deadline: Instant, work: impl FnOnce() -> T) -> T {
    struct Restore(Option<Instant>);
    impl Drop for Restore {
        fn drop(&mut self) {
            DEADLINE.set(self.0);
        }
    }
    let earlier = DEADLINE.get();
    let _restore = Restore(earlier);
    DEADLINE.set(Some(earlier.map_or(deadline, |earlier| earlier.min(deadline))));
    work()
}

/// Runs `work` with every download it starts on this thread ended as
/// soon as `stop` is set ([`download`]): a draft or game closed while its
/// old versions download.
pub fn cancellable<T>(stop: std::sync::Arc<std::sync::atomic::AtomicBool>, work: impl FnOnce() -> T) -> T {
    struct Restore(Option<std::sync::Arc<std::sync::atomic::AtomicBool>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            CANCEL.set(self.0.take());
        }
    }
    let _restore = Restore(CANCEL.replace(Some(stop)));
    work()
}

/// Whether the work running on this thread was asked to stop
/// ([`cancellable`]).
pub fn cancelled() -> bool {
    CANCEL.with_borrow(|stop| stop.as_ref().is_some_and(|stop| stop.load(std::sync::atomic::Ordering::Relaxed)))
}

/// The deadline of the work running on this thread ([`until`]).
pub fn deadline() -> Option<Instant> {
    DEADLINE.get()
}

/// Runs `work` with this thread's commits waiting, a while ([`LOCK_WAIT`]),
/// for another git process's `index.lock`, rather than failing at once as
/// they otherwise do: for work in the background (a pin), never on the
/// UI thread, which a wait would stall.
pub fn wait_for_lock<T>(work: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            WAIT_FOR_LOCK.set(self.0);
        }
    }
    let _restore = Restore(WAIT_FOR_LOCK.replace(true));
    work()
}

/// Runs `commit` again while another git process holds the index's lock,
/// for [`LOCK_WAIT`] at most, when asked to ([`wait_for_lock`]).
pub(super) fn retry_locked<T>(mut commit: impl FnMut() -> anyhow::Result<T>) -> anyhow::Result<T> {
    let start = Instant::now();
    loop {
        match commit() {
            Err(err)
                if WAIT_FOR_LOCK.get()
                    && format!("{err:#}").contains("index.lock")
                    && start.elapsed() < LOCK_WAIT
                    && deadline().is_none_or(|deadline| Instant::now() < deadline) =>
            {
                std::thread::sleep(Duration::from_millis(50));
            }
            result => return result,
        }
    }
}

/// Runs `attempt` again while it fails on a lock another git holds
/// ([`super::lock_in_the_way`]), for [`LOCK_WAIT`] at most and never past
/// the work's deadline: for a caller that takes a lock of its own for each
/// attempt (the editor's history), so that its other users wait for one
/// attempt at most, never for all of them as they would behind
/// [`wait_for_lock`]'s tries inside it. Each attempt fails at once
/// (no [`wait_for_lock`] around this).
pub fn retrying<T>(mut attempt: impl FnMut() -> anyhow::Result<T>) -> anyhow::Result<T> {
    let start = Instant::now();
    loop {
        match attempt() {
            Err(err)
                if super::lock_in_the_way(&err).is_some()
                    && start.elapsed() < LOCK_WAIT
                    && deadline().is_none_or(|deadline| Instant::now() < deadline)
                    && !cancelled() =>
            {
                std::thread::sleep(Duration::from_millis(50));
            }
            result => return result,
        }
    }
}

/// Runs `command`, a fetch into the repository at `git_dir` that reports
/// its progress on stderr, with `input` on its stdin, in a process group
/// of its own. It writes into a staging folder of its own (`git_dir`'s
/// `mtg-download-<pid>-<n>`, as `GIT_OBJECT_DIRECTORY`, reading the
/// repository's objects as alternates), whose packs join the repository
/// when it succeeds; whatever else happens, the folder goes, so a
/// download never leaves a partial pack and never touches another's.
///
/// Ended when nothing came on stderr for `stall` ([`STALLED`] if
/// something had come, else [`NOT_DOWNLOADED`]), and past [`FETCH_MOST`],
/// the work's deadline ([`until`]) or when asked to stop ([`cancellable`])
/// ([`FETCH_TOO_LONG`]). Nothing waits on the fetch's pipes once it has
/// ended or been ended: what writes its stdin and what reads its stderr
/// are left to finish by themselves, since a helper the end didn't reach
/// (on Windows, a transport outside the tree `taskkill /T` walks) may
/// hold either open for as long as it lives.
pub(crate) fn download(mut command: Command, input: String, git_dir: &Path, stall: Duration) -> anyhow::Result<()> {
    clear_stale_staging(git_dir);
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let staging = git_dir.join(format!("{STAGING}-{}-{n}", std::process::id()));
    std::fs::create_dir_all(staging.join("pack")).context("couldn't make a folder to download into")?;
    command.env("GIT_OBJECT_DIRECTORY", &staging).env("GIT_ALTERNATE_OBJECT_DIRECTORIES", git_dir.join("objects"));
    let result = fetch_into(command, input, stall).and_then(|()| join_objects(&staging, &git_dir.join("objects")));
    std::fs::remove_dir_all(&staging).ok();
    result
}

/// [`download`]'s fetch, into the staging folder its `command` names.
fn fetch_into(mut command: Command, input: String, stall: Duration) -> anyhow::Result<()> {
    use std::io::{Read as _, Write as _};
    command.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());
    // Its own process group, so ending it ends its helpers too (the
    // transport, index-pack).
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let start = Instant::now();
    let most = deadline().map_or(start + FETCH_MOST, |deadline| deadline.min(start + FETCH_MOST));
    let mut child = command.spawn().with_context(crate::git_check::not_started)?;
    let mut stdin = child.stdin.take().context("no stdin")?;
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let mut stderr = child.stderr.take().context("no stderr")?;
    let (send, chunks) = std::sync::mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut buffer = [0u8; 4096];
        while let Ok(read) = stderr.read(&mut buffer) {
            if read == 0 || send.send(buffer[..read].to_vec()).is_err() {
                break;
            }
        }
    });
    let mut said: Vec<u8> = Vec::new();
    let (mut heard, mut last, mut too_long) = (false, Instant::now(), false);
    let status = loop {
        match chunks.recv_timeout(Duration::from_millis(20)) {
            Ok(chunk) => {
                (heard, last) = (true, Instant::now());
                said.extend(chunk);
                let keep = said.len().saturating_sub(2048);
                said.drain(..keep);
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => std::thread::sleep(Duration::from_millis(20)),
        }
        if let Some(status) = child.try_wait()? {
            break Some(status);
        }
        too_long = Instant::now() >= most || cancelled();
        if too_long || last.elapsed() >= stall {
            stop(&mut child);
            break None;
        }
    };
    // Never joined: a helper that outlives the fetch may hold its stdin
    // unread, and the writer waits on it.
    drop(writer);
    said.extend(chunks.try_iter().flatten());
    if status.is_some_and(|status| status.success()) {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&said);
    let last_words: Vec<&str> = said.split(['\n', '\r']).filter(|line| !line.trim().is_empty()).collect();
    let last_words = last_words[last_words.len().saturating_sub(2)..].join(" ");
    match status {
        None if too_long => bail!(FETCH_TOO_LONG),
        None if heard => bail!(STALLED),
        None => bail!("{NOT_DOWNLOADED} (GitHub didn't answer for {} s)", stall.as_secs()),
        Some(_) => bail!("{NOT_DOWNLOADED} ({})", last_words.trim()),
    }
}

/// Moves what a download wrote into `staging` to the repository's
/// `objects`: each pack's other files before its index (which makes git
/// use it), loose objects as they are. What is there already stays.
fn join_objects(staging: &Path, objects: &Path) -> anyhow::Result<()> {
    let packs = objects.join("pack");
    std::fs::create_dir_all(&packs)?;
    let mut names: Vec<String> = std::fs::read_dir(staging.join("pack"))?
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("pack-") && !name.ends_with(".keep"))
        .collect();
    names.sort_by_key(|name| name.ends_with(".idx"));
    for name in names {
        let to = packs.join(&name);
        if to.symlink_metadata().is_err() {
            std::fs::rename(staging.join("pack").join(&name), &to).context("couldn't keep what was downloaded")?;
        }
    }
    for dir in std::fs::read_dir(staging)?.flatten() {
        let name = dir.file_name().to_string_lossy().into_owned();
        if name.len() != 2 || !name.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        std::fs::create_dir_all(objects.join(&name))?;
        for object in std::fs::read_dir(dir.path())?.flatten() {
            let to = objects.join(&name).join(object.file_name());
            if to.symlink_metadata().is_err() {
                std::fs::rename(object.path(), &to).context("couldn't keep what was downloaded")?;
            }
        }
    }
    Ok(())
}

/// The repositories a download of this process is at work in
/// ([`download_turn`]).
static DOWNLOADING: (std::sync::Mutex<Vec<std::path::PathBuf>>, std::sync::Condvar) =
    (std::sync::Mutex::new(Vec::new()), std::sync::Condvar::new());

/// A repository's turn to download ([`download_turn`]), given back when
/// dropped.
pub(super) struct Turn(std::path::PathBuf);

impl Drop for Turn {
    fn drop(&mut self) {
        let (busy, freed) = &DOWNLOADING;
        busy.lock().unwrap_or_else(|e| e.into_inner()).retain(|dir| *dir != self.0);
        freed.notify_all();
    }
}

/// Waits for the repository at `git_dir` to have no download of this
/// process at work, and takes its turn: one download per repository at a
/// time, so a second asker of the same old versions waits for the first
/// and then finds them there. Gives up past the work's deadline, when
/// asked to stop, or after [`FETCH_MOST`] ([`FETCH_TOO_LONG`]).
pub(super) fn download_turn(git_dir: &Path) -> anyhow::Result<Turn> {
    let (busy, freed) = &DOWNLOADING;
    let start = Instant::now();
    let most = deadline().map_or(start + FETCH_MOST, |deadline| deadline.min(start + FETCH_MOST));
    let mut list = busy.lock().unwrap_or_else(|e| e.into_inner());
    while list.iter().any(|dir| dir == git_dir) {
        if Instant::now() >= most || cancelled() {
            bail!(FETCH_TOO_LONG);
        }
        list = freed.wait_timeout(list, Duration::from_millis(50)).unwrap_or_else(|e| e.into_inner()).0;
    }
    list.push(git_dir.to_path_buf());
    Ok(Turn(git_dir.to_path_buf()))
}

/// Removes staging folders downloads that never finished left in
/// `git_dir` (the app quit or crashed meanwhile): those older than any
/// download may run.
fn clear_stale_staging(git_dir: &Path) {
    for entry in std::fs::read_dir(git_dir).into_iter().flatten().flatten() {
        let old = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .is_ok_and(|at| at.elapsed().unwrap_or_default() > 2 * FETCH_MOST);
        if old && entry.file_name().to_string_lossy().starts_with(STAGING) {
            std::fs::remove_dir_all(entry.path()).ok();
        }
    }
}

/// How long a git that writes (`add`, `commit`, `config <key> <value>`,
/// …) runs past its deadline before it is asked to end ([`run_until`]).
const WRITE_GRACE: Duration = if cfg!(test) { Duration::from_secs(1) } else { Duration::from_secs(10) };

/// How long a git asked to end (SIGTERM) is then waited for before it is
/// left to end by itself ([`run_until`]).
const TERM_WAIT: Duration = if cfg!(test) { Duration::from_secs(1) } else { Duration::from_secs(2) };

/// Whether `git <args>` only reads: what it looks at in the repository
/// and the set is the same after it, and, with optional locks off (as the
/// history runs every git, `History::command`), it takes no lock. Anything
/// else is taken for a write.
pub(super) fn reads(args: &[&str]) -> bool {
    let mut rest = args;
    while let ["-c", _, more @ ..] = rest {
        rest = more;
    }
    let Some((name, after)) = rest.split_first() else { return true };
    match *name {
        "status" | "ls-files" | "ls-tree" | "log" | "rev-parse" | "rev-list" | "show" | "cat-file" | "for-each-ref"
        | "merge-base" | "check-ignore" | "check-attr" | "var" | "version" => true,
        // One comparing with the files refreshes the index and writes it
        // back, under index.lock, GIT_OPTIONAL_LOCKS or not (tried, git
        // 2.54): a read only against the index (`--cached`) or between
        // commits named before a `--`.
        "diff" => {
            let named = after.split(|arg| *arg == "--").next().unwrap_or_default();
            let commits: Vec<&&str> = named.iter().filter(|arg| !arg.starts_with('-')).collect();
            named.iter().any(|arg| matches!(*arg, "--cached" | "--staged"))
                || after.contains(&"--") && (commits.len() >= 2 || commits.iter().any(|commit| commit.contains("..")))
        }
        "hash-object" => !after.contains(&"-w"),
        // `config <key>`, `--get…` and `--list` read; with a value, or
        // `--unset`, `--add` and the like, it writes.
        "config" => {
            let named: Vec<&&str> = after.iter().filter(|arg| !arg.starts_with('-')).collect();
            let read = after.iter().any(|arg| arg.starts_with("--get") || matches!(*arg, "--list" | "-l"));
            read || (named.len() <= 1
                && after.iter().all(|arg| !arg.starts_with('-') || *arg == "--null" || *arg == "-z"))
        }
        _ => false,
    }
}

/// Runs `command` (git with `args`) in a process group of
/// its own and waits for it until `deadline`, failing with [`TOO_LONG`]
/// past it, and never starting once it has passed. What happens to a git
/// still running then depends on what it does, so that the app can
/// neither leave a lock of its own behind nor remove another git's (it
/// never removes a lock file at all):
///
/// - A read takes no lock ([`reads`]) and is ended at once, with all it
///   started (SIGKILL to its group).
/// - A write holds `index.lock`, a ref's `.lock` or `config.lock`, which
///   git removes as it ends, but not when killed outright. It is never
///   killed: it runs on for [`WRITE_GRACE`], is then asked to end
///   (SIGTERM, on which git removes its locks and stops; on Windows,
///   which has no such signal, it is left to finish), waited for
///   [`TERM_WAIT`] more, and if it hasn't ended (it can't run: a stalled
///   disk), it is left to end by itself, on a thread that reaps it. Its
///   lock is then a running git's, which removes it as it ends.
pub(super) fn run_until(
    mut command: Command,
    args: &[&str],
    deadline: Instant,
    at_work: AtWork,
    input: Option<Vec<u8>>,
) -> anyhow::Result<Output> {
    if Instant::now() >= deadline {
        bail!(TOO_LONG);
    }
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command.spawn().with_context(crate::git_check::not_started)?;
    if let Some(input) = input {
        feed(&mut child, input);
    }
    let stdout = read_all(child.stdout.take());
    let stderr = read_all(child.stderr.take());
    let write = !reads(args);
    let mut asked = None;
    loop {
        if let Some(status) = child.try_wait()? {
            if asked.is_some() || Instant::now() >= deadline {
                // Done, but past the deadline: what it printed may be
                // held by something it started; not waited for.
                bail!(TOO_LONG);
            }
            let (stdout, stderr) = (stdout.join().unwrap_or_default(), stderr.join().unwrap_or_default());
            return Ok(Output { status, stdout, stderr });
        }
        let now = Instant::now();
        if now >= deadline && !write {
            stop(&mut child);
            bail!(TOO_LONG);
        }
        if write && asked.is_none() && now >= deadline + WRITE_GRACE {
            signal_group(&child, Signal::Term);
            asked = Some(now);
        }
        if asked.is_some_and(|asked| now >= asked + TERM_WAIT) {
            // Left to end by itself; reaped whenever it does, at work
            // until then.
            std::thread::spawn(move || {
                child.wait().ok();
                drop(at_work);
            });
            bail!(TOO_LONG);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The repositories (their git dirs) a git of this app is writing in now,
/// once for each such git ([`AtWork`]).
static AT_WORK: std::sync::Mutex<Vec<std::path::PathBuf>> = std::sync::Mutex::new(Vec::new());

/// A git of this app writing in a repository, until dropped: its locks
/// there are a running git's, which removes them as it ends.
pub struct AtWork(Option<std::path::PathBuf>);

impl AtWork {
    pub(super) fn new(git_dir: &std::path::Path) -> AtWork {
        AT_WORK.lock().unwrap_or_else(|e| e.into_inner()).push(git_dir.to_path_buf());
        AtWork(Some(git_dir.to_path_buf()))
    }

    /// For a git that writes nothing.
    pub(super) fn none() -> AtWork {
        AtWork(None)
    }
}

impl Drop for AtWork {
    fn drop(&mut self) {
        if let Some(git_dir) = self.0.take() {
            let mut at_work = AT_WORK.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(at) = at_work.iter().position(|dir| *dir == git_dir) {
                at_work.swap_remove(at);
            }
        }
    }
}

/// Whether a git of this app is writing in the repository `git_dir` now.
pub(super) fn at_work(git_dir: &std::path::Path) -> bool {
    AT_WORK.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|dir| dir == git_dir)
}

/// Writes `input` to `child`'s stdin on a thread of its own, then closes
/// it. Never waited for: if git ends without reading it all (it failed,
/// or was ended), the write fails and the thread ends.
pub(super) fn feed(child: &mut Child, input: Vec<u8>) {
    use std::io::Write as _;
    if let Some(mut stdin) = child.stdin.take() {
        std::thread::spawn(move || stdin.write_all(&input));
    }
}

/// Reads all of `pipe` on a thread of its own.
fn read_all(pipe: Option<impl std::io::Read + Send + 'static>) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            pipe.read_to_end(&mut bytes).ok();
        }
        bytes
    })
}

#[derive(Clone, Copy)]
enum Signal {
    /// Asks the processes to end (git removes its locks first).
    Term,
    /// Ends them outright.
    Kill,
}

/// Sends `signal` to `child`'s process group, which is its own (it was
/// started as the leader of a new group, and is not reaped yet, so its id
/// can't name another group meanwhile): never group 0, 1 or the app's.
/// Through the system call, never a `kill` program that might not start.
/// On Windows, [`Signal::Kill`] ends its process tree; [`Signal::Term`]
/// does nothing (there is no such signal).
fn signal_group(child: &Child, signal: Signal) {
    let pid = child.id();
    if pid <= 1 || pid == std::process::id() {
        return;
    }
    #[cfg(unix)]
    {
        let signal = match signal {
            Signal::Term => libc::SIGTERM,
            Signal::Kill => libc::SIGKILL,
        };
        // SAFETY: kill(2) with a negative pid signals that process group
        // and touches no memory of ours.
        unsafe {
            libc::kill(-(pid as libc::pid_t), signal);
        }
    }
    #[cfg(windows)]
    if let Signal::Kill = signal {
        crate::platform::command("taskkill").args(["/T", "/F", "/PID", &pid.to_string()]).output().ok();
    }
}

/// Ends `child`, which runs in a process group of its own (its pid), and
/// everything in that group, outright, then reaps it: for what holds no
/// lock (a read, a download).
fn stop(child: &mut Child) {
    signal_group(child, Signal::Kill);
    child.kill().ok();
    child.wait().ok();
}

#[cfg(test)]
#[path = "history_run_tests.rs"]
mod tests;
