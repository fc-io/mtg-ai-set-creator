//! Running the CLIs the agent, the bots and the art backends use
//! (`claude`, `codex`, `curl`, `mflux-generate`) as child processes, each
//! with whatever it starts in turn ([`Process`]): guarded from the instant
//! it exists until it has exited, so all of it is killed when its answer
//! is dropped (canceled), at its time limit or when the app quits
//! ([`KillOnDrop`], [`kill_all`]), and the agent's streamed line by line
//! ([`stream_lines`]).

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::path::Path;
use std::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail};
use futures::channel::oneshot;

/// A CLI the app started, with every process it starts in turn: on Unix
/// in a process group of its own, on Windows in a job object. Killing only
/// the child isn't enough: npm's `codex` is `node codex.js` running the
/// real `codex` (and [`crate::find_bin::command`] runs it so on Windows),
/// which would go on with the request, on the person's plan, and hold the
/// output pipe open. Private: only [`KillOnDrop::spawn`] starts one, so
/// none runs unguarded.
struct Process {
    child: Child,
    /// Its process group (its own id) is in [`group`]'s list.
    #[cfg(unix)]
    listed: bool,
    #[cfg(windows)]
    job: Option<job::Job>,
}

impl Process {
    /// Starts `command` with stdin, stdout and stderr piped.
    fn spawn(command: &mut Command) -> std::io::Result<Self> {
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        // Its own group also keeps the terminal's Ctrl-C from reaching it
        // when the app runs in one: [`group`] passes that on.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(command, 0);
        let child = command.spawn()?;
        Ok(Self {
            #[cfg(unix)]
            listed: group::list(child.id()),
            #[cfg(windows)]
            job: job::Job::holding(&child),
            child,
        })
    }

    /// Its stdin, stdout and stderr (once).
    fn pipes(&mut self) -> Pipes {
        let child = &mut self.child;
        Pipes {
            stdin: child.stdin.take().expect("piped stdin"),
            stdout: child.stdout.take().expect("piped stdout"),
            stderr: child.stderr.take().expect("piped stderr"),
        }
    }

    /// Kills it and everything it started (as `Child::kill`, at once and
    /// for good); [`Self::wait`] then reaps it.
    fn kill(&mut self) {
        // Not reaped yet (`wait` takes the process), so the group's id
        // can't belong to anyone else.
        #[cfg(unix)]
        group::kill(self.child.id());
        #[cfg(windows)]
        if let Some(job) = &mut self.job {
            job.kill();
        }
        self.child.kill().ok();
    }

    /// Whether it has exited, by itself or killed. On Unix this doesn't
    /// reap it, so its id, and its group's, stay its own until
    /// [`Self::wait`].
    fn exited(&mut self) -> bool {
        #[cfg(unix)]
        return group::exited(self.child.id());
        #[cfg(not(unix))]
        return !matches!(self.child.try_wait(), Ok(None));
    }

    /// Waits for it to exit. What it left running when it exited by itself
    /// goes on.
    fn wait(mut self) -> std::io::Result<ExitStatus> {
        #[cfg(unix)]
        self.unlist();
        let status = self.child.wait();
        #[cfg(windows)]
        if let Some(job) = &self.job {
            job.release();
        }
        status
    }

    /// Off [`group`]'s list, before it is reaped and its id is free again.
    #[cfg(unix)]
    fn unlist(&mut self) {
        if std::mem::take(&mut self.listed) {
            group::unlist(self.child.id());
        }
    }
}

#[cfg(unix)]
impl Drop for Process {
    fn drop(&mut self) {
        self.unlist();
    }
}

/// A CLI's stdin, stdout and stderr.
pub(crate) struct Pipes {
    pub(crate) stdin: ChildStdin,
    pub(crate) stdout: ChildStdout,
    pub(crate) stderr: ChildStderr,
}

/// How a CLI ended ([`Running::wait`]).
pub(crate) enum Ended {
    /// By itself.
    Exited(ExitStatus),
    /// Killed at its time limit.
    TimedOut,
    /// Killed as its answer was dropped (canceled) or the app quit.
    Stopped,
}

/// What the threads running a CLI share.
struct Shared {
    slot: Mutex<Slot>,
    /// It was killed at its time limit.
    timed_out: AtomicBool,
}

/// A CLI's place in its guard, from before it starts until it is reaped.
#[derive(Default)]
struct Slot {
    /// The CLI once it has started: taken by [`Running::wait`] once it
    /// has exited, or by [`Shared::stop`] to kill and reap it.
    process: Option<Process>,
    /// Its answer was dropped or the app quit, maybe as it started: if
    /// it comes up after that, its starter kills it at once.
    stopped: bool,
}

impl Shared {
    fn slot(&self) -> MutexGuard<'_, Slot> {
        self.slot.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Kills it with what it started and reaps it, unless that is done;
    /// one still starting is killed as it comes up ([`Self::started`]).
    fn stop(&self) {
        let process = {
            let mut slot = self.slot();
            slot.stopped = true;
            slot.process.take()
        };
        if let Some(mut process) = process {
            process.kill();
            process.wait().ok();
        }
    }

    /// Holds `process`, which has just started, or kills it at once if it
    /// was stopped meanwhile. Under the slot's lock with [`Self::stop`],
    /// so either sees what the other did.
    fn started(&self, process: Process) {
        let late = {
            let mut slot = self.slot();
            if slot.stopped {
                Some(process)
            } else {
                slot.process = Some(process);
                None
            }
        };
        if let Some(mut process) = late {
            process.kill();
            process.wait().ok();
        }
    }
}

/// A CLI started by [`KillOnDrop::spawn`], for the threads that read it
/// and wait for it.
#[derive(Clone)]
pub(crate) struct Running(Arc<Shared>);

impl Running {
    /// Waits for it to exit, guarded all along: its output closing doesn't
    /// mean it has exited, nor has what it started, and a drop of its
    /// [`KillOnDrop`], [`kill_all`] or its time limit kills it meanwhile.
    pub(crate) fn wait(&self) -> std::io::Result<Ended> {
        let mut pause = Duration::from_millis(1);
        loop {
            let exited = {
                let mut slot = self.0.slot();
                let exited = match slot.process.as_mut() {
                    None => return Ok(Ended::Stopped),
                    Some(running) => running.exited(),
                };
                if exited { slot.process.take() } else { None }
            };
            if let Some(process) = exited {
                let status = process.wait()?;
                return Ok(if self.0.timed_out.load(SeqCst) { Ended::TimedOut } else { Ended::Exited(status) });
            }
            std::thread::sleep(pause);
            pause = (pause * 2).min(Duration::from_millis(50));
        }
    }
}

/// Kills the CLI, with what it started, when the answer is dropped
/// (canceled) before it has exited.
pub(crate) struct KillOnDrop(Running);

/// The CLIs [`KillOnDrop`] guards, so quitting can kill them all
/// ([`kill_all`]): the app exits without dropping its tasks.
struct Guarded {
    listed: Vec<Weak<Shared>>,
    /// The app is quitting ([`quit`]): no CLI starts any more.
    quitting: bool,
}

static GUARDED: Mutex<Guarded> = Mutex::new(Guarded { listed: Vec::new(), quitting: false });

fn guarded() -> MutexGuard<'static, Guarded> {
    GUARDED.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Guarded {
    /// Whether the app is quitting, as [`KillOnDrop::spawn`] and
    /// [`quitting`] see it. In tests only on the thread of the test that
    /// quits ([`tests::QuitGuard`]): the tests running meanwhile, which
    /// may start an art batch or a CLI, aren't quitting.
    fn quitting(&self) -> bool {
        #[cfg(test)]
        return self.quitting && tests::QUIT_HERE.get();
        #[cfg(not(test))]
        return self.quitting;
    }
}

/// Why [`KillOnDrop::spawn`] started nothing: the app is quitting
/// ([`quit`]).
#[derive(Debug)]
pub(crate) struct Quitting;

impl std::fmt::Display for Quitting {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the app is quitting")
    }
}

impl std::error::Error for Quitting {}

impl Quitting {
    /// Whether `err`, from [`KillOnDrop::spawn`], is this.
    pub(crate) fn is(err: &std::io::Error) -> bool {
        err.get_ref().is_some_and(|inner| inner.is::<Quitting>())
    }
}

impl KillOnDrop {
    /// Starts `command` with stdin, stdout and stderr piped, guarded from
    /// the instant it exists: it is listed in [`GUARDED`] before it starts,
    /// so a quit as it starts marks it stopped, and it is killed as it comes
    /// up ([`Shared::started`]). No lock is held while it starts, so a start
    /// that hangs (a program on a network mount that doesn't answer, say)
    /// holds up neither a quit nor another CLI. With `limit` it is killed
    /// when it runs longer, its exit included ([`Ended::TimedOut`]). Once
    /// the app is quitting it starts nothing ([`Quitting`]): it is listed,
    /// or refused, under the lock [`quit`] marks the app quitting under.
    pub(crate) fn spawn(command: &mut Command, limit: Option<Duration>) -> std::io::Result<(Self, Pipes)> {
        let shared = Arc::new(Shared { slot: Mutex::default(), timed_out: AtomicBool::new(false) });
        {
            let mut guarded = guarded();
            if guarded.quitting() {
                return Err(std::io::Error::other(Quitting));
            }
            guarded.listed.retain(|shared| shared.strong_count() > 0);
            guarded.listed.push(Arc::downgrade(&shared));
        }
        // From here on, `guard` kills what has started if this fails.
        let guard = Self(Running(shared));
        let mut process = Process::spawn(command)?;
        #[cfg(test)]
        std::thread::sleep(tests::SPAWN_PAUSE.get());
        let pipes = process.pipes();
        guard.0.0.started(process);
        if let Some(limit) = limit {
            // Failing, `guard` kills it as it goes.
            guard.kill_after(limit)?;
        }
        Ok((guard, pipes))
    }

    /// [`Self::spawn`], its errors said: "couldn't start `name`", or, the
    /// app quitting, "`name` was stopped", as if it had started and been
    /// killed at once.
    pub(crate) fn start(command: &mut Command, limit: Option<Duration>, name: &str) -> anyhow::Result<(Self, Pipes)> {
        match Self::spawn(command, limit) {
            Ok(started) => Ok(started),
            Err(err) if Quitting::is(&err) => bail!("{name} was stopped"),
            Err(err) => Err(anyhow::Error::new(err).context(format!("couldn't start {name}"))),
        }
    }

    pub(crate) fn running(&self) -> Running {
        self.0.clone()
    }

    /// Kills it `limit` from now, unless it has been reaped by then.
    fn kill_after(&self, limit: Duration) -> std::io::Result<()> {
        let shared = Arc::downgrade(&self.0.0);
        let deadline = Instant::now() + limit;
        std::thread::Builder::new().name("cli-time-limit".into()).spawn(move || {
            while let Some(shared) = shared.upgrade() {
                let now = Instant::now();
                {
                    let mut slot = shared.slot();
                    let Some(running) = slot.process.as_mut() else { return };
                    if now >= deadline {
                        // Killed, not taken: [`Running::wait`] reaps it.
                        shared.timed_out.store(true, SeqCst);
                        running.kill();
                        return;
                    }
                }
                drop(shared);
                std::thread::sleep((deadline - now).min(Duration::from_millis(200)));
            }
        })?;
        Ok(())
    }
}

/// Kills every CLI still running (the agent's, the bots', the art's) and
/// what it started. Safe to call more than once. One started afterwards
/// runs: as the app quits, [`quit`] kills them and starts no more.
pub fn kill_all() {
    let listed = std::mem::take(&mut guarded().listed);
    for shared in listed.iter().filter_map(Weak::upgrade) {
        shared.stop();
    }
}

/// The app is quitting: kills every CLI still running, with what it
/// started ([`kill_all`]), and starts none any more. What would start one
/// (an art batch's next card, a card's next image, a bot's next
/// pick) gets "was stopped" ([`KillOnDrop::start`]) and what can, an art
/// batch, starts nothing ([`quitting`]): quitting doesn't drop the app's
/// tasks, which go on until it exits, and a CLI started then would
/// outlive it. For the app's quit hook (`kill_clis_on_quit`); a test that
/// calls it holds [`tests::QuitGuard`], so that later tests start CLIs.
pub fn quit() {
    #[cfg(test)]
    assert!(tests::QUIT_HELD.load(SeqCst), "a test quitting the app for real holds cli_process::tests::QuitGuard");
    let listed = {
        let mut guarded = guarded();
        guarded.quitting = true;
        std::mem::take(&mut guarded.listed)
    };
    for shared in listed.iter().filter_map(Weak::upgrade) {
        shared.stop();
    }
}

/// Whether the app is quitting ([`quit`]): start no new work that runs a
/// CLI.
pub(crate) fn quitting() -> bool {
    guarded().quitting()
}

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        self.0.0.stop();
    }
}

/// The CLIs' process groups (Unix). A group's id is its first process's,
/// the CLI's own. The ones running are listed, so that a signal ending the
/// app (Ctrl-C in the terminal it runs in, `kill`, the terminal closing)
/// ends them too: in groups of their own they no longer get the terminal's
/// Ctrl-C, and the app dies without dropping its tasks.
#[cfg(unix)]
mod group {
    use std::sync::atomic::{AtomicI32, AtomicUsize, Ordering::SeqCst};

    /// The groups running, for [`on_signal`] (which may take no lock); 0
    /// is a free place. More than this many at once go unlisted: they are
    /// still killed when canceled, timed out or on quit, not on a signal.
    static LISTED: [AtomicI32; 64] = [const { AtomicI32::new(0) }; 64];

    /// How many [`on_signal`]s are killing the listed groups. A CLI is
    /// reaped, which frees its id for another process, only once it is
    /// unlisted and none is ([`unlist`]): one that read its id before it
    /// was unlisted kills it before it is reaped, never a stranger's group.
    static KILLING: AtomicUsize = AtomicUsize::new(0);

    /// The signals that end the app and so end the listed groups first.
    const SIGNALS: [libc::c_int; 4] = [libc::SIGINT, libc::SIGTERM, libc::SIGHUP, libc::SIGQUIT];

    /// What `kill` takes to signal group `id` (a CLI's id, not reaped):
    /// `-id`, for an id above 1 only. `kill(0)` would signal the app's own
    /// group and `kill(-1)` every process it may signal.
    pub(super) fn target(id: i32) -> Option<i32> {
        (id > 1).then(|| -id)
    }

    /// Kills group `id`, the id of a CLI not reaped yet.
    pub(super) fn kill(id: u32) {
        if let Some(group) = i32::try_from(id).ok().and_then(target) {
            // SAFETY: a plain system call.
            unsafe { libc::kill(group, libc::SIGKILL) };
        }
    }

    /// Lists group `id`; whether it was.
    pub(super) fn list(id: u32) -> bool {
        catch_signals();
        let Some(id) = i32::try_from(id).ok().filter(|&id| target(id).is_some()) else { return false };
        LISTED.iter().any(|place| place.compare_exchange(0, id, SeqCst, SeqCst).is_ok())
    }

    /// Unlists group `id`; then it may be reaped.
    pub(super) fn unlist(id: u32) {
        let Ok(id) = i32::try_from(id) else { return };
        let _ = LISTED.iter().any(|place| place.compare_exchange(id, 0, SeqCst, SeqCst).is_ok());
        // A handler that read `id` before it was unlisted has signaled it
        // once this is 0; it runs no longer than 64 loads and kills.
        while KILLING.load(SeqCst) > 0 {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    /// Whether process `id`, a child of the app not reaped yet, has exited
    /// (by itself or killed). It stays unreaped (`WNOWAIT`), so its id,
    /// and its group's, can't go to another process before
    /// [`super::Process::wait`] reaps it. Only stopped (by `kill -STOP`, or
    /// `SIGTTIN` for reading the terminal) it hasn't: macOS reports that
    /// too, though `WSTOPPED` isn't asked for, and taken as exited it would
    /// be off its guard, out of reach of a limit, Stop or a quit, while
    /// `wait` waited for good.
    pub(super) fn exited(id: u32) -> bool {
        loop {
            // SAFETY: plain data, zeroed: `si_signo` stays 0 unless an exit
            // is reported (`WNOHANG` returns at once otherwise).
            let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
            // SAFETY: a plain system call, writing `info`.
            let done = unsafe {
                libc::waitid(libc::P_PID, id as libc::id_t, &mut info, libc::WEXITED | libc::WNOHANG | libc::WNOWAIT)
            };
            if done == 0 {
                return info.si_signo != 0
                    && matches!(info.si_code, libc::CLD_EXITED | libc::CLD_KILLED | libc::CLD_DUMPED);
            }
            // Any other error (no such child: reaped elsewhere) counts as
            // exited, for `wait` to report.
            if std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted {
                return true;
            }
        }
    }

    /// Whether group `id` is listed.
    #[cfg(test)]
    pub(super) fn listed(id: u32) -> bool {
        i32::try_from(id).is_ok_and(|id| LISTED.iter().any(|place| place.load(SeqCst) == id))
    }

    /// Handles [`SIGNALS`] the app leaves at their default (ending it),
    /// from the first CLI on; one ignored (`nohup`) or handled elsewhere
    /// stays so.
    fn catch_signals() {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            for signal in SIGNALS {
                // SAFETY: `sigaction` reads and writes these structs, zeroed
                // (no handler, no flags, an empty mask) before use.
                unsafe {
                    let mut old: libc::sigaction = std::mem::zeroed();
                    if libc::sigaction(signal, std::ptr::null(), &mut old) != 0 || old.sa_sigaction != libc::SIG_DFL {
                        continue;
                    }
                    let mut new: libc::sigaction = std::mem::zeroed();
                    new.sa_sigaction = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
                    // Back to the default as it runs, so raising it again
                    // ends the app as it would have.
                    new.sa_flags = libc::SA_RESETHAND;
                    libc::sigemptyset(&mut new.sa_mask);
                    libc::sigaction(signal, &new, std::ptr::null_mut());
                }
            }
        });
    }

    /// Kills the listed groups, then ends the app with `signal`. Only
    /// async-signal-safe calls: atomics, `kill` and `raise`.
    extern "C" fn on_signal(signal: libc::c_int) {
        KILLING.fetch_add(1, SeqCst);
        for place in &LISTED {
            if let Some(group) = target(place.load(SeqCst)) {
                // SAFETY: a plain system call.
                unsafe { libc::kill(group, libc::SIGKILL) };
            }
        }
        KILLING.fetch_sub(1, SeqCst);
        // SAFETY: as above; the handler is the default again.
        unsafe { libc::raise(signal) };
    }
}

/// A job object (Windows) holding a CLI and what it starts. Untested on
/// Windows itself: built by the platform check only.
#[cfg(windows)]
mod job {
    use std::os::windows::io::AsRawHandle as _;
    use std::process::Child;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
        TerminateJobObject,
    };

    pub(super) struct Job {
        handle: HANDLE,
        killed: bool,
    }

    // SAFETY: a kernel handle, which any thread may use; the one that
    // kills or reaps the process does.
    unsafe impl Send for Job {}

    impl Job {
        /// A job holding `child` that kills what is in it when its last
        /// handle closes: ours when the job is dropped, or when the app
        /// exits however it does. `None` if Windows won't make one (then
        /// only the child is killed). A process the child started before it
        /// was put in (right after it started; `node` takes far longer to
        /// start the real `codex`) stays out.
        pub(super) fn holding(child: &Child) -> Option<Self> {
            // SAFETY: no security attributes and no name; the handle is
            // closed on drop.
            let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if handle.is_null() {
                return None;
            }
            let job = Self { handle, killed: false };
            // SAFETY: both handles are open (`child` isn't reaped yet).
            let held = job.limit(JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE)
                && unsafe { AssignProcessToJobObject(job.handle, child.as_raw_handle()) } != 0;
            held.then_some(job)
        }

        fn limit(&self, flags: JOB_OBJECT_LIMIT) -> bool {
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = flags;
            // SAFETY: the struct this information class takes, and its size.
            unsafe {
                SetInformationJobObject(
                    self.handle,
                    JobObjectExtendedLimitInformation,
                    (&raw const limits).cast(),
                    std::mem::size_of_val(&limits) as u32,
                ) != 0
            }
        }

        /// Kills every process in it.
        pub(super) fn kill(&mut self) {
            self.killed = true;
            // SAFETY: the handle is open.
            unsafe { TerminateJobObject(self.handle, 1) };
        }

        /// After the child exited by itself, what it left running goes on
        /// when the job closes, as on Unix.
        pub(super) fn release(&self) {
            if !self.killed {
                self.limit(0);
            }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: ours, closed once.
            unsafe { CloseHandle(self.handle) };
        }
    }
}

/// The CLIs run in the set's folder; when it isn't there, spawning fails
/// with "No such file or directory", which reads as if the CLI were
/// missing. Says what is.
pub(crate) fn set_folder_there(cwd: &Path) -> anyhow::Result<()> {
    if !cwd.is_dir() {
        bail!("the set's folder {} isn't there; open a set with File ▸ Open Set Folder…", cwd.display());
    }
    Ok(())
}

pub(crate) fn last_lines(text: &str, count: usize) -> String {
    let lines: Vec<_> = text.lines().collect();
    lines[lines.len().saturating_sub(count)..].join("\n")
}

/// Runs `command` (which starts `bin`) with `input` on stdin, on a thread
/// of its own; the future only waits for it. Each line it writes to stdout
/// goes to `on_line` with `state`; when stdout closes and the process has
/// exited, `finish` makes the answer from `state` and its stderr. Stdin is
/// written and stderr read on threads of their own, so a CLI that writes a
/// lot to one while the other is full can't block it. The process is
/// killed if the future is dropped before it has exited (its output
/// closing isn't enough), or the app quits. `label` names it in errors
/// ("the Claude CLI thread stopped") and its thread.
pub(crate) async fn stream_lines<S, T>(
    mut command: Command,
    bin: &Path,
    label: &'static str,
    input: String,
    mut state: S,
    mut on_line: impl FnMut(&mut S, &str) + Send + 'static,
    finish: impl FnOnce(S, &str) -> anyhow::Result<T> + Send + 'static,
) -> anyhow::Result<T>
where
    S: Send + 'static,
    T: Send + 'static,
{
    let (guard, Pipes { mut stdin, stdout, mut stderr }) =
        KillOnDrop::start(&mut command, None, &bin.display().to_string())?;
    let running = guard.running();

    let (done_tx, done_rx) = oneshot::channel();
    std::thread::Builder::new().name(label.to_lowercase().replace(' ', "-")).spawn(move || {
        let result = (|| {
            let writer = std::thread::spawn(move || {
                // A CLI that stops reading has failed; its stderr says why.
                stdin.write_all(input.as_bytes()).ok();
            });
            let errors = std::thread::spawn(move || {
                let mut text = String::new();
                stderr.read_to_string(&mut text).ok();
                text
            });
            for line in BufReader::new(stdout).lines() {
                on_line(&mut state, &line?);
            }
            writer.join().ok();
            let errors = errors.join().unwrap_or_default();
            running.wait().ok();
            finish(state, &errors)
        })();
        done_tx.send(result).ok();
    })?;
    let answer = done_rx.await.map_err(|_| anyhow!("the {label} thread stopped"))?;
    drop(guard);
    answer
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// [`kill_all`] kills every guarded child in the process: the test of
    /// it takes this for writing, tests that run guarded children for
    /// reading, so it never kills theirs. Most run `sh`, so are Unix only;
    /// those that run `curl` are on Windows too.
    pub(crate) static GUARDED_CHILDREN: std::sync::RwLock<()> = std::sync::RwLock::new(());

    /// A [`QuitGuard`] is held: [`quit`] may mark the app quitting.
    pub(crate) static QUIT_HELD: AtomicBool = AtomicBool::new(false);

    thread_local! {
        /// This thread's test holds the [`QuitGuard`]: only it sees the app
        /// quitting ([`Guarded::quitting`]).
        pub(super) static QUIT_HERE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// Held by a test that quits the app for real ([`quit`], or the app's
    /// quit hook calling it). It holds [`GUARDED_CHILDREN`] for writing, so
    /// that the quit kills no other test's CLI; only its own thread sees
    /// the app quitting ([`QUIT_HERE`]), so the tests running meanwhile
    /// start art batches and CLIs as ever; and as it goes (the test passing
    /// or failing) the app isn't quitting any more. [`quit`] without it
    /// fails the test that called it, rather than tests after it.
    #[cfg(unix)]
    pub(crate) struct QuitGuard {
        _alone: std::sync::RwLockWriteGuard<'static, ()>,
    }

    #[cfg(unix)]
    impl QuitGuard {
        pub(crate) fn new() -> Self {
            let alone = GUARDED_CHILDREN.write().unwrap_or_else(|e| e.into_inner());
            QUIT_HELD.store(true, SeqCst);
            QUIT_HERE.set(true);
            Self { _alone: alone }
        }
    }

    #[cfg(unix)]
    impl Drop for QuitGuard {
        fn drop(&mut self) {
            QUIT_HERE.set(false);
            QUIT_HELD.store(false, SeqCst);
            guarded().quitting = false;
        }
    }

    thread_local! {
        /// How long [`KillOnDrop::spawn`] pauses, on this thread, between
        /// the CLI starting and its starter holding it, as a slow start
        /// would: where a quit once missed it, and later waited for it.
        pub(super) static SPAWN_PAUSE: std::cell::Cell<Duration> = const { std::cell::Cell::new(Duration::ZERO) };
    }

    /// The id of the CLI `guard` guards, not reaped yet.
    #[cfg(unix)]
    fn pid_of(guard: &KillOnDrop) -> u32 {
        guard.0.0.slot().process.as_ref().expect("not reaped").child.id()
    }

    /// A fake CLI at `dir/name`: a shell script running `body`.
    ///
    /// A child writes it, never this process: a file this process has open
    /// for writing is inherited by whatever another test's thread starts at
    /// that moment, and running the script fails with "Text file busy" on
    /// Linux for as long as that child hasn't become its own program.
    #[cfg(unix)]
    pub(crate) fn fake_cli(dir: &Path, name: &str, body: &str) -> std::path::PathBuf {
        use std::io::Write as _;
        let bin = dir.join(name);
        let mut writer = std::process::Command::new("/bin/sh")
            .args(["-c", r#"cat > "$0" && chmod 755 "$0""#])
            .arg(&bin)
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        writer.stdin.take().unwrap().write_all(format!("#!/bin/sh\n{body}\n").as_bytes()).unwrap();
        assert!(writer.wait().unwrap().success(), "couldn't write {}", bin.display());
        bin
    }

    /// A fake CLI whose output says it is done while it isn't: it says its
    /// id in `dir/pid`, writes `started`, closes its stdout and stderr, then
    /// writes `dir/waiting` a second later and `dir/late` 5 s after that,
    /// unless it is killed.
    #[cfg(unix)]
    pub(crate) fn cli_closing_its_output(dir: &Path) -> std::path::PathBuf {
        let [pid, waiting, late] = ["pid", "waiting", "late"].map(|name| dir.join(name).display().to_string());
        let body = format!(
            "echo $$ > '{pid}'\necho started\nexec >&- 2>&-\nsleep 1\n: > '{waiting}'\nsleep 5\necho late > '{late}'"
        );
        fake_cli(dir, "closing", &body)
    }

    /// Waits for `path` to be there.
    #[cfg(unix)]
    pub(crate) fn wait_for(path: &Path) {
        let started = std::time::Instant::now();
        while !path.exists() {
            assert!(started.elapsed() < std::time::Duration::from_secs(20), "no {}", path.display());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    /// The id in `path`, once the CLI's own process has written it.
    #[cfg(unix)]
    pub(crate) fn pid_in(path: &Path) -> i32 {
        let started = std::time::Instant::now();
        loop {
            if let Some(pid) = std::fs::read_to_string(path).ok().and_then(|text| text.trim().parse().ok()) {
                return pid;
            }
            assert!(started.elapsed() < std::time::Duration::from_secs(20), "the CLI's own process didn't start");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    /// Process `pid` was killed with its CLI: it never writes `dir/late`.
    /// Checked once it is gone, or (killed, but not yet reaped by the
    /// system) once it would have written.
    #[cfg(unix)]
    pub(crate) fn assert_killed_with_the_cli(pid: i32, dir: &Path) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(7);
        // SAFETY: signal 0 only asks whether the process is there.
        while std::time::Instant::now() < deadline && unsafe { libc::kill(pid, 0) } == 0 {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(!dir.join("late").exists(), "what the CLI started went on after it was killed");
    }

    /// A fake CLI that says its id in `dir/pid`, closes its output and stops
    /// itself, as one stopped by `SIGTTIN` for reading the terminal does.
    #[cfg(unix)]
    fn cli_stopping_itself(dir: &Path) -> std::path::PathBuf {
        let pid = dir.join("pid").display().to_string();
        fake_cli(dir, "stopping", &format!("echo $$ > '{pid}'\nexec >&- 2>&-\nkill -STOP $$"))
    }

    /// Waits for process `pid` to be stopped.
    #[cfg(unix)]
    fn wait_until_stopped(pid: i32) {
        let started = std::time::Instant::now();
        loop {
            let ps = Command::new("ps").args(["-o", "stat=", "-p", &pid.to_string()]).output().unwrap();
            if String::from_utf8_lossy(&ps.stdout).trim_start().starts_with('T') {
                return;
            }
            assert!(started.elapsed() < Duration::from_secs(10), "the CLI didn't stop");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Kills process `pid`, by its id, as the test ends, while it is still
    /// a child of this test binary not yet reaped: a test failing halfway
    /// (a wait that never comes back) leaves nothing running or stopped
    /// (`SIGKILL` ends a stopped process too). Once reaped, its id may go
    /// to another process, so it isn't signaled.
    #[cfg(unix)]
    struct Leftover(i32);

    #[cfg(unix)]
    impl Drop for Leftover {
        fn drop(&mut self) {
            // SAFETY: plain data, written by `waitid`, which reaps nothing
            // (`WNOWAIT`) and doesn't block (`WNOHANG`): it fails only if
            // `pid` is no unreaped child of ours.
            let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
            let flags = libc::WEXITED | libc::WSTOPPED | libc::WCONTINUED | libc::WNOHANG | libc::WNOWAIT;
            // SAFETY: as above.
            let unreaped = unsafe { libc::waitid(libc::P_PID, self.0 as libc::id_t, &mut info, flags) } == 0;
            if self.0 > 1 && unreaped {
                // SAFETY: a plain system call, to a child not reaped yet.
                unsafe { libc::kill(self.0, libc::SIGKILL) };
            }
        }
    }

    /// Asserts process `pid` is gone: reaped, within a second (a quit may
    /// still be reaping it as its wait comes back). Signals nothing.
    #[cfg(unix)]
    fn assert_gone(pid: i32) {
        let started = std::time::Instant::now();
        // SAFETY: signal 0 only asks whether the process is there.
        while unsafe { libc::kill(pid, 0) } == 0 {
            assert!(started.elapsed() < Duration::from_secs(1), "the CLI is still there");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// A quit while a CLI is slow to start (a program on a network mount
    /// that doesn't answer, say) doesn't wait for it, and the CLI is killed
    /// as it comes up. [`SPAWN_PAUSE`] holds the start up for 2 s, the CLI
    /// running meanwhile.
    #[cfg(unix)]
    #[test]
    fn a_quit_doesnt_wait_for_a_slow_start() {
        let _alone = GUARDED_CHILDREN.write().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let [pid, late] = ["pid", "late"].map(|name| dir.path().join(name).display().to_string());
        let bin = fake_cli(dir.path(), "slow-start", &format!("echo $$ > '{pid}'\nsleep 6\necho late > '{late}'"));
        let starting = std::thread::spawn(move || {
            SPAWN_PAUSE.set(Duration::from_secs(2));
            let (guard, _pipes) = KillOnDrop::spawn(&mut Command::new(bin), None).unwrap();
            let ended = guard.running().wait();
            (guard, ended)
        });
        let pid = pid_in(&dir.path().join("pid"));
        let _left = Leftover(pid);
        let quit = std::time::Instant::now();
        kill_all();
        let waited = quit.elapsed();
        let (_guard, ended) = starting.join().unwrap();
        assert!(matches!(ended, Ok(Ended::Stopped)), "the CLI ran on after the quit");
        assert_gone(pid);
        assert!(!dir.path().join("late").exists());
        assert!(waited < Duration::from_millis(500), "the quit waited {waited:?} for the start");
    }

    /// Its time limit kills a CLI that closed its output and is stopped:
    /// stopped isn't exited (macOS reports it to `waitid` all the same).
    #[cfg(unix)]
    #[test]
    fn a_limit_kills_a_stopped_cli() {
        let _children = GUARDED_CHILDREN.read().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let limit = Some(Duration::from_secs(1));
        let (guard, _pipes) = KillOnDrop::spawn(&mut Command::new(cli_stopping_itself(dir.path())), limit).unwrap();
        let pid = pid_in(&dir.path().join("pid"));
        let _left = Leftover(pid);
        let running = guard.running();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(running.wait().map(|ended| matches!(ended, Ended::TimedOut))).ok());
        let timed_out = rx.recv_timeout(Duration::from_secs(4)).expect("the limit didn't end a stopped CLI");
        assert!(timed_out.unwrap(), "not ended by its limit");
        assert_gone(pid);
    }

    /// A quit kills a CLI that closed its output and is stopped.
    #[cfg(unix)]
    #[test]
    fn a_quit_kills_a_stopped_cli() {
        let _alone = GUARDED_CHILDREN.write().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let (guard, _pipes) = KillOnDrop::spawn(&mut Command::new(cli_stopping_itself(dir.path())), None).unwrap();
        let pid = pid_in(&dir.path().join("pid"));
        let _left = Leftover(pid);
        let running = guard.running();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(running.wait().map(|ended| matches!(ended, Ended::Stopped))).ok());
        wait_until_stopped(pid);
        // The wait has looked at it since (it looks every 50 ms at most).
        std::thread::sleep(Duration::from_millis(200));
        kill_all();
        let stopped = rx.recv_timeout(Duration::from_secs(2)).expect("the quit didn't end a stopped CLI");
        assert!(stopped.unwrap(), "not ended by the quit");
        assert_gone(pid);
    }

    /// Dropping the answer kills a CLI that closed its output but hasn't
    /// exited: it is guarded until it has.
    #[cfg(unix)]
    #[test]
    fn dropping_the_answer_kills_a_cli_that_closed_its_output() {
        let _children = GUARDED_CHILDREN.read().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let bin = cli_closing_its_output(dir.path());
        let mut answer = Box::pin(stream_lines(
            Command::new(&bin),
            &bin,
            "Closing CLI",
            String::new(),
            Vec::new(),
            |lines: &mut Vec<String>, line| lines.push(line.to_string()),
            |lines, _| Ok(lines),
        ));
        assert!(futures::FutureExt::now_or_never(&mut answer).is_none(), "still running");
        // Its output closed a second ago: the answer waits for it to exit.
        wait_for(&dir.path().join("waiting"));
        drop(answer);
        assert_killed_with_the_cli(pid_in(&dir.path().join("pid")), dir.path());
    }

    #[cfg(unix)]
    #[test]
    fn quitting_kills_the_guarded_children() {
        let _alone = GUARDED_CHILDREN.write().unwrap_or_else(|e| e.into_inner());
        let (guard, _pipes) = KillOnDrop::spawn(Command::new("sleep").arg("10"), None).unwrap();
        let pid = pid_of(&guard);
        kill_all();
        assert!(matches!(guard.running().wait(), Ok(Ended::Stopped)));
        // Gone: `kill -0` finds no such process.
        let alive = Command::new("kill").args(["-0", &pid.to_string()]).stderr(Stdio::null()).status().unwrap();
        assert!(!alive.success());
    }

    /// A quit as a CLI starts kills it: it is guarded from the instant it
    /// exists. [`SPAWN_PAUSE`] holds [`KillOnDrop::spawn`] after the CLI
    /// has started and before its starter holds it, where a quit used to
    /// miss it.
    #[cfg(unix)]
    #[test]
    fn a_quit_as_a_cli_starts_kills_it() {
        let _alone = GUARDED_CHILDREN.write().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let [pid, late] = ["pid", "late"].map(|name| dir.path().join(name).display().to_string());
        let bin = fake_cli(dir.path(), "starting", &format!("echo $$ > '{pid}'\nsleep 6\necho late > '{late}'"));
        let starting = std::thread::spawn(move || {
            SPAWN_PAUSE.set(Duration::from_secs(1));
            let (guard, _pipes) = KillOnDrop::spawn(&mut Command::new(bin), None).unwrap();
            let ended = guard.running().wait();
            (guard, ended)
        });
        // It runs (it wrote its id) while the spawn is still paused.
        let pid = pid_in(&dir.path().join("pid"));
        kill_all();
        let (_guard, ended) = starting.join().unwrap();
        assert!(matches!(ended, Ok(Ended::Stopped)), "the CLI ran on after the quit");
        assert_killed_with_the_cli(pid, dir.path());
    }

    /// A test's app ending kills no CLI. `#[gpui_kit::test]` ends each
    /// test with `App::quit`, which gpui's test platform ignores, so the
    /// quit hooks of an editor a test opened (which kill every guarded CLI
    /// in the test binary) don't run, and a test running a fake CLI
    /// meanwhile keeps it. Only `TestAppContext::quit` runs them, as the
    /// tests of quitting do, which take [`GUARDED_CHILDREN`] for writing.
    #[cfg(unix)]
    #[gpui_kit::test]
    fn a_test_app_ending_kills_no_cli(cx: &mut gpui_kit::TestAppContext) {
        // The end of this test quits its app for real.
        let _quit = QuitGuard::new();
        cx.update(crate::kill_clis_on_quit);
        let quit = std::rc::Rc::new(std::cell::Cell::new(false));
        let hook = quit.clone();
        cx.update(|cx| {
            cx.on_app_quit(move |_| {
                hook.set(true);
                async {}
            })
            .detach();
        });
        let (guard, _pipes) = KillOnDrop::spawn(Command::new("sleep").arg("10"), None).unwrap();
        // What the test macro does as a test ends.
        cx.update(|cx| cx.quit());
        cx.run_until_parked();
        assert!(!quit.get(), "a test's app ending ran its quit hooks");
        assert!(guard.0.0.slot().process.is_some(), "a test's app ending killed a CLI");
        cx.quit();
        assert!(quit.get());
        assert!(guard.0.0.slot().process.is_none(), "quitting for real kills it");
    }

    /// Once the app's quit hook has run, no CLI starts: a request that
    /// would start one (the next of an art batch's, say, its tasks going on
    /// as the app quits) gets "was stopped" and no process exists. As the
    /// test's [`QuitGuard`] goes, CLIs start again.
    #[cfg(unix)]
    #[gpui_kit::test]
    fn no_cli_starts_once_the_app_quits(cx: &mut gpui_kit::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let pid = dir.path().join("pid");
        let bin = fake_cli(dir.path(), "late", &format!("echo $$ > '{}'\necho done", pid.display()));
        let run = |bin: &Path| futures::executor::block_on(crate::art::process::run(Command::new(bin), Vec::new()));
        {
            let _quit = QuitGuard::new();
            cx.update(crate::kill_clis_on_quit);
            cx.quit();
            let err = run(&bin).unwrap_err();
            assert!(err.to_string().contains("was stopped"), "{err}");
            let refused = KillOnDrop::spawn(&mut Command::new(&bin), None).err().expect("a CLI started after the quit");
            assert!(Quitting::is(&refused), "{refused}");
            assert!(guarded().listed.iter().all(|shared| shared.strong_count() == 0), "listed after the quit");
            // Its first line says it ran: it never did.
            std::thread::sleep(Duration::from_millis(300));
            assert!(!pid.exists(), "a CLI ran after the quit");
        }
        let _children = GUARDED_CHILDREN.read().unwrap_or_else(|e| e.into_inner());
        assert_eq!(run(&bin).expect("a CLI starts again after the test that quit"), b"done\n");
    }

    /// A test that quits doesn't quit the tests running meanwhile: on
    /// another thread the app isn't quitting, and a CLI starts.
    #[cfg(unix)]
    #[test]
    fn a_test_that_quits_leaves_the_others_running() {
        let _quit = QuitGuard::new();
        quit();
        assert!(quitting());
        let elsewhere = std::thread::spawn(|| {
            let started = KillOnDrop::spawn(&mut Command::new("true"), None);
            let ran = started.is_ok_and(|(guard, _pipes)| matches!(guard.running().wait(), Ok(Ended::Exited(_))));
            (quitting(), ran)
        });
        assert_eq!(elsewhere.join().unwrap(), (false, true), "another test saw the app quitting");
    }

    /// Never `kill(0)` (the app's own group), `kill(-1)` (every process)
    /// or a positive id (one process, not a group).
    #[cfg(unix)]
    #[test]
    fn never_signals_its_own_group_or_every_process() {
        assert_eq!(group::target(0), None);
        assert_eq!(group::target(1), None);
        assert_eq!(group::target(-7), None);
        assert_eq!(group::target(i32::MIN), None);
        assert_eq!(group::target(4321), Some(-4321));
        // Nor are such ids listed for a signal to kill.
        for id in [0, 1, u32::MAX, 1 << 31] {
            assert!(!group::list(id), "{id}");
        }
    }

    /// A CLI is off the list a signal reads before it is reaped, when its id
    /// may go to another process; however it ends.
    #[cfg(unix)]
    #[test]
    fn a_cli_is_unlisted_before_it_is_reaped() {
        // No other test lists a process meanwhile, which may get the id.
        let _alone = GUARDED_CHILDREN.write().unwrap_or_else(|e| e.into_inner());
        let done = Process::spawn(&mut Command::new("true")).unwrap();
        let pid = done.child.id();
        assert!(group::listed(pid));
        assert!(done.wait().unwrap().success());
        assert!(!group::listed(pid));

        let mut killed = Process::spawn(Command::new("sleep").arg("10")).unwrap();
        let pid = killed.child.id();
        assert!(group::listed(pid));
        killed.kill();
        assert!(group::listed(pid), "listed until reaped");
        killed.wait().unwrap();
        assert!(!group::listed(pid));

        let (guard, _pipes) = KillOnDrop::spawn(Command::new("sleep").arg("10"), None).unwrap();
        let pid = pid_of(&guard);
        drop(guard);
        assert!(!group::listed(pid));

        // Exited but not yet reaped (`Running::wait` hasn't looked): still
        // listed, and its id still its own.
        let (guard, _pipes) = KillOnDrop::spawn(&mut Command::new("true"), None).unwrap();
        let pid = pid_of(&guard);
        while !group::exited(pid) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(group::listed(pid));
        assert!(guard.0.0.slot().process.is_some());
        assert!(matches!(guard.running().wait(), Ok(Ended::Exited(status)) if status.success()));
        assert!(!group::listed(pid));
    }

    #[test]
    fn says_when_the_set_folder_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        assert!(set_folder_there(dir.path()).is_ok());
        let err = set_folder_there(&dir.path().join("gone")).unwrap_err().to_string();
        assert!(err.contains("isn't there") && err.contains("gone"), "{err}");
    }

    #[test]
    fn keeps_the_last_lines() {
        assert_eq!(last_lines("a\nb\nc", 2), "b\nc");
        assert_eq!(last_lines("a", 6), "a");
        assert_eq!(last_lines("", 6), "");
    }

    /// A CLI that fills its stderr pipe before it closes stdout finishes,
    /// rather than waiting forever for stderr to be read.
    #[cfg(unix)]
    #[test]
    fn a_cli_writing_much_to_stderr_still_finishes() {
        let _children = GUARDED_CHILDREN.read().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let bin = fake_cli(
            dir.path(),
            "noisy",
            "cat > /dev/null\necho first\nhead -c 300000 /dev/zero | tr '\\0' x >&2\necho >&2\necho last",
        );
        let run = stream_lines(
            Command::new(&bin),
            &bin,
            "Noisy CLI",
            "x".repeat(300_000),
            Vec::new(),
            |lines: &mut Vec<String>, line| lines.push(line.to_string()),
            |lines, stderr| Ok((lines, stderr.len())),
        );
        let (lines, stderr) = futures::executor::block_on(run).unwrap();
        assert_eq!(lines, ["first", "last"]);
        assert_eq!(stderr, 300_001);
    }
}
