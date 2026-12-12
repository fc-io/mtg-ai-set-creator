//! This app's side of a set's lock ([`card::set_lock`]): which sets it
//! holds, shared by its windows on the same set ([`claim`]); who it is in
//! the lock's `open.toml` ([`this_process`]); bringing the app that has a
//! set open to the front ([`activate`]). The window's
//! question and its marks: `workspace/set_lock.rs`. Docs:
//! `docs/set-format.md`, "Open in one app at a time".

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};

use card::set_lock::{Holder, LockError, SetLock};

/// A set's lock, shared by this app's windows on the set; the last one
/// to close it lets go.
pub type Shared = Arc<SetLock>;

/// What claiming a set's lock found.
#[derive(Debug)]
pub enum Claim {
    /// This app holds it now (or already did, for another window).
    Held(Shared),
    /// Another app has the set open.
    Elsewhere(Holder),
    /// The folder can't have a lock (read-only, a file system without
    /// locks): the set opens without one.
    Unlocked,
}

/// The sets this app holds the lock of, by root.
static HELD: Mutex<Vec<(PathBuf, Weak<SetLock>)>> = Mutex::new(Vec::new());

/// The lock on the set at `root` (canonical) for a window about to open
/// it: this app's if a window of it has the set, else taken now.
pub fn claim(root: &Path) -> Claim {
    let mut held = HELD.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    held.retain(|(_, lock)| lock.strong_count() > 0);
    if let Some(lock) = held.iter().find(|(path, _)| path == root).and_then(|(_, lock)| lock.upgrade()) {
        return Claim::Held(lock);
    }
    match SetLock::acquire(root, &this_process()) {
        Ok(lock) => {
            let lock = Arc::new(lock);
            held.push((root.to_path_buf(), Arc::downgrade(&lock)));
            Claim::Held(lock)
        }
        Err(LockError::Held(holder)) => Claim::Elsewhere(holder),
        Err(LockError::Io(err)) => {
            eprintln!("mtg-ai-set-creator: no lock on {}: {err}", root.display());
            Claim::Unlocked
        }
    }
}

/// The app's name without "(with AI integration)".
fn app_name() -> &'static str {
    crate::APP_NAME.split(" (").next().unwrap_or(crate::APP_NAME)
}

/// This process as the holder of a set's lock: the app, its build
/// ("dev" or the release tag), pid, computer and the time.
pub fn this_process() -> Holder {
    Holder::this_process(app_name(), crate::build_info::current().tag_or_dev())
}

/// Who `holder` is, for a message: "Card Set Creator (dev build, pid 123)".
pub fn describe(holder: &Holder) -> String {
    holder.describe(card::set_lock::this_host())
}

/// Whether [`activate`] can bring `holder` to the front: an app on this
/// computer, on macOS.
pub fn can_activate(holder: &Holder) -> bool {
    cfg!(target_os = "macos") && holder.pid != 0 && holder.is_here(card::set_lock::this_host())
}

/// Brings the app with process id `pid` to the front, all its windows;
/// whether it could (it has quit, or isn't an app). macOS only.
#[cfg(target_os = "macos")]
pub fn activate(pid: u32) -> bool {
    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject};

    /// `NSApplicationActivateAllWindows`.
    const ALL_WINDOWS: usize = 1;
    let Ok(pid) = i32::try_from(pid) else { return false };
    let Some(class) = AnyClass::get(c"NSRunningApplication") else { return false };
    let app: Option<Retained<AnyObject>> = unsafe { msg_send![class, runningApplicationWithProcessIdentifier: pid] };
    let Some(app) = app else { return false };
    unsafe { msg_send![&app, activateWithOptions: ALL_WINDOWS] }
}

#[cfg(not(target_os = "macos"))]
pub fn activate(_pid: u32) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(name: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("set.toml"), format!("name = \"{name}\"\ncode = \"T\"\n")).unwrap();
        dir
    }

    #[test]
    fn windows_on_one_set_share_its_lock_and_the_last_lets_go() {
        let dir = set("Shared");
        let root = card::platform::canonical_or_same(dir.path());
        let (Claim::Held(first), Claim::Held(second)) = (claim(&root), claim(&root)) else {
            panic!("this app should hold the lock")
        };
        assert!(Arc::ptr_eq(&first, &second));
        let holder = card::set_lock::holder(&root).unwrap();
        assert_eq!(holder.pid, std::process::id());
        assert_eq!(holder.app, "Card Set Creator");
        assert_eq!(holder.build, crate::build_info::current().tag_or_dev());
        drop(first);
        assert!(card::set_lock::holder(&root).is_some(), "the second window still has it");
        drop(second);
        assert_eq!(card::set_lock::holder(&root), None);
    }

    #[test]
    fn a_set_another_app_holds_is_claimed_by_nobody_here() {
        let dir = set("Elsewhere");
        let root = card::platform::canonical_or_same(dir.path());
        let other =
            Holder { app: "Card Set Creator".into(), build: "v0.1.5-beta.10".into(), pid: 4567, ..Holder::default() };
        let _theirs = SetLock::acquire(&root, &other).unwrap();
        match claim(&root) {
            Claim::Elsewhere(holder) => assert_eq!(holder, other),
            claim => panic!("expected another app to have it, got {claim:?}"),
        }
    }
}
