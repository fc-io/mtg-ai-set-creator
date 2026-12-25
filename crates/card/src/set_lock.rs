//! Which app has a set open: each running app holds a lock on the sets it
//! has open, so a second one (the dev build beside the installed beta,
//! which share the settings and the recent list) doesn't open the same set
//! without saying so, and the command line can tell that the app has it
//! open (`docs/development.md`, "A set open in two apps").
//!
//! The lock is the system's advisory lock ([`File::try_lock`]: `flock` on
//! macOS and Linux, `LockFileEx` on Windows) on `<set>/.mtg/open.lock`,
//! held while the set is open. Quitting or crashing releases it, so a file
//! left behind never blocks anything. Who holds it is in
//! `<set>/.mtg/open.toml` beside it ([`Holder`]), not in the locked file:
//! on Windows no other process can read that one. Both are in `.mtg/`,
//! which neither the history nor GitHub sync records.
//!
//! The lock is between processes on one computer. On a network drive it
//! may not reach another computer; GitHub sync is how two computers share
//! a set.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::history::APP_DIR;

/// The locked file, in the set's folder.
pub const LOCK_FILE: &str = ".mtg/open.lock";
/// Who holds the lock ([`Holder`]), in the set's folder.
pub const HOLDER_FILE: &str = ".mtg/open.toml";

/// The process holding a set's lock, as `open.toml` says. A field it
/// doesn't have is empty (0 for the pid).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Holder {
    /// The app's name as its build shows it: "Card Set Creator (Dev)",
    /// "Card Set Creator (Beta)" or, for a release, "Card Set Creator".
    pub app: String,
    /// "dev" for a local build, else the release tag (`v0.1.5-beta.10`).
    pub build: String,
    pub pid: u32,
    /// The computer's name ([`this_host`]).
    pub host: String,
    /// When it opened the set: `2026-12-12T08:42:00Z`.
    pub opened_at: String,
}

impl Holder {
    /// This process, as `app` built as `build` (both from the app's
    /// build info), opening a set now.
    pub fn this_process(app: &str, build: &str) -> Self {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        Self {
            app: app.to_string(),
            build: build.to_string(),
            pid: std::process::id(),
            host: this_host().to_string(),
            opened_at: crate::reviews::iso_time(now as i64),
        }
    }

    /// `open.toml`'s text, or a holder with nothing known when it doesn't
    /// parse (a file half written, or from a later version).
    pub fn parse(text: &str) -> Self {
        toml::from_str(text).unwrap_or_default()
    }

    pub fn to_toml(&self) -> String {
        toml::to_string(self).unwrap_or_default()
    }

    /// Who, for a message: the app's name with its kind of build, tag and
    /// pid in one pair of brackets: "Card Set Creator (Dev, pid 123)",
    /// "Card Set Creator (Beta, v0.1.5-beta.10, pid 4567)", "Card Set
    /// Creator (v0.1.5, pid 89)", with ", on studio" when `host` isn't
    /// `this_host`; "another app" when nothing is known. A holder whose
    /// `app` has no "(Dev)" or "(Beta)" (written before builds were named
    /// so) gets it from its build: "dev", or a tag with a "-".
    pub fn describe(&self, this_host: &str) -> String {
        let (app, kind) = match self.app.strip_suffix(')').and_then(|app| app.rsplit_once(" (")) {
            Some((name, kind)) if !name.is_empty() && !kind.is_empty() => (name, Some(kind)),
            _ if self.app.is_empty() => ("another app", None),
            _ => (self.app.as_str(), None),
        };
        let kind = kind.or(match self.build.as_str() {
            "dev" => Some("Dev"),
            tag if tag.contains('-') => Some("Beta"),
            _ => None,
        });
        let mut about: Vec<String> = kind.into_iter().map(str::to_string).collect();
        if !self.build.is_empty() && self.build != "dev" {
            about.push(self.build.clone());
        }
        if self.pid != 0 {
            about.push(format!("pid {}", self.pid));
        }
        if !self.host.is_empty() && self.host != this_host {
            about.push(format!("on {}", self.host));
        }
        if about.is_empty() { app.to_string() } else { format!("{app} ({})", about.join(", ")) }
    }

    /// Whether the holder runs on this computer (or nobody knows where),
    /// so it can be brought to the front.
    pub fn is_here(&self, this_host: &str) -> bool {
        self.host.is_empty() || self.host == this_host
    }
}

/// The lock on a set, held while the set is open; dropping it releases it
/// (and removes `open.toml`).
#[derive(Debug)]
pub struct SetLock {
    file: File,
    holder_file: PathBuf,
}

/// Why a set's lock wasn't taken.
#[derive(Debug)]
pub enum LockError {
    /// Another process holds it (or another handle in this one): who, as
    /// `open.toml` says.
    Held(Holder),
    /// The lock couldn't be made or taken: a read-only folder, a file
    /// system without locks. Opening the set goes on without one.
    Io(std::io::Error),
}

impl SetLock {
    /// Takes the lock on the set at `root` for `holder`, making `.mtg/`
    /// if needed (a folder of its own where it was a link), and writes
    /// `open.toml`. A second handle on the same set fails, in this process
    /// too: keep one per set.
    pub fn acquire(root: &Path, holder: &Holder) -> Result<SetLock, LockError> {
        // The first thing opening a set does: never in a `.mtg` that is a
        // link, nor through a link in it (`crate::app_dir`).
        crate::app_dir::unlink(root).map_err(LockError::Io)?;
        crate::app_dir::clear_links(root).map_err(LockError::Io)?;
        std::fs::create_dir_all(root.join(APP_DIR)).map_err(LockError::Io)?;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(root.join(LOCK_FILE))
            .map_err(LockError::Io)?;
        match file.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Err(LockError::Held(read_holder(root))),
            Err(TryLockError::Error(err)) => return Err(LockError::Io(err)),
        }
        let holder_file = root.join(HOLDER_FILE);
        if let Err(err) = crate::project::atomic_write(&holder_file, &holder.to_toml()) {
            eprintln!("can't write {}: {err}", holder_file.display());
        }
        Ok(SetLock { file, holder_file })
    }
}

impl Drop for SetLock {
    fn drop(&mut self) {
        // While still locked: whoever takes the lock next writes its own.
        std::fs::remove_file(&self.holder_file).ok();
        self.file.unlock().ok();
    }
}

/// Who holds the lock on the set at `root`, if anyone does (another
/// process, or another handle in this one). Makes no file: a folder
/// never opened in the app has no lock to hold.
pub fn holder(root: &Path) -> Option<Holder> {
    let file = File::open(root.join(LOCK_FILE)).ok()?;
    match file.try_lock() {
        Ok(()) => None,
        Err(TryLockError::WouldBlock) => Some(read_holder(root)),
        Err(TryLockError::Error(_)) => None,
    }
}

fn read_holder(root: &Path) -> Holder {
    std::fs::read_to_string(root.join(HOLDER_FILE)).map(|text| Holder::parse(&text)).unwrap_or_default()
}

/// This computer's name, as `hostname` prints it (`COMPUTERNAME` on
/// Windows), or "" if it can't be found. Asked once.
pub fn this_host() -> &'static str {
    static HOST: OnceLock<String> = OnceLock::new();
    HOST.get_or_init(|| {
        let from_env = |name: &str| std::env::var(name).ok().filter(|host| !host.trim().is_empty());
        if cfg!(windows) {
            return from_env("COMPUTERNAME").unwrap_or_default();
        }
        let from_file =
            || std::fs::read_to_string("/proc/sys/kernel/hostname").ok().map(|host| host.trim().to_string());
        let from_command = || {
            let output = std::process::Command::new("hostname").stdin(std::process::Stdio::null()).output().ok()?;
            let host = String::from_utf8_lossy(&output.stdout).trim().to_string();
            (output.status.success() && !host.is_empty()).then_some(host)
        };
        from_file()
            .filter(|host| !host.is_empty())
            .or_else(from_command)
            .or_else(|| from_env("HOSTNAME"))
            .unwrap_or_default()
    })
}

#[cfg(test)]
#[path = "set_lock_tests.rs"]
mod tests;
