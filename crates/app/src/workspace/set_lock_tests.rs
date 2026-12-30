//! A set another app has open: the question when switching to it, Cancel
//! and Open Anyway, taking its lock once the other app lets go, and the
//! window at launch waiting with no set open. "Another app" is a second
//! handle on the lock in this process, which the system refuses just as it
//! would another process's.

use std::path::PathBuf;
use std::sync::Arc;

use card::set_lock::{Holder, SetLock};
use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext};

use super::super::tests::workspace;
use crate::workspace::Workspace;

fn other_app() -> Holder {
    Holder {
        app: "Card Set Creator (Beta)".into(),
        build: "v0.1.5-beta.10".into(),
        pid: 4567,
        host: card::set_lock::this_host().into(),
        opened_at: "2026-12-12T08:42:00Z".into(),
    }
}

/// A set in a temporary folder, its lock held as another app would.
fn set_open_elsewhere(name: &str) -> (tempfile::TempDir, PathBuf, SetLock) {
    let temp = card::platform::canonical_or_same(&std::env::temp_dir());
    let dir = tempfile::tempdir_in(temp).unwrap();
    std::fs::write(dir.path().join("set.toml"), format!("name = \"{name}\"\ncode = \"OTH\"\n")).unwrap();
    std::fs::create_dir(dir.path().join("card")).unwrap();
    let root = card::platform::canonical_or_same(dir.path());
    let lock = SetLock::acquire(&root, &other_app()).unwrap();
    (dir, root, lock)
}

/// A window opened on `root`, as at launch (without the file watcher).
fn window_on(root: PathBuf, cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
    });
    let mut workspace = None;
    let window = cx.add_window(|window, cx| {
        let view = cx.new(|cx| {
            let mut this = Workspace::new(root, Arc::new(crate::agent::stub::StubBackend), window, cx);
            this._watcher = None;
            this._watch_task = None;
            this
        });
        workspace = Some(view.clone());
        gpui_kit::base::Root::new(view, window, cx)
    });
    let cx = VisualTestContext::from_window(window.into(), cx).into_mut();
    cx.run_until_parked();
    (workspace.unwrap(), cx)
}

/// The question showing, if any: its set's name and the other app's pid.
fn asked(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<(String, u32)> {
    workspace.read_with(cx, |this, _| this.lock.prompt.as_ref().map(|prompt| (prompt.name.clone(), prompt.holder.pid)))
}

/// Open Anyway, without the file watcher it starts (its thread would wake
/// the test's scheduler).
fn open_anyway(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    workspace.update_in(cx, |this, window, cx| {
        this.open_anyway(window, cx);
        this._watcher = None;
        this._watch_task = None;
    });
}

fn root(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> PathBuf {
    workspace.read_with(cx, |this, cx| this.root(cx))
}

fn holder_pid(root: &std::path::Path) -> Option<u32> {
    card::set_lock::holder(root).map(|holder| holder.pid)
}

#[gpui_kit::test]
fn switching_to_a_set_another_app_has_open_asks_first(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["Bear"], cx);
    let here = root(&workspace, cx);
    assert_eq!(holder_pid(&here), Some(std::process::id()), "the window holds its set's lock");
    let (_other, there, theirs) = set_open_elsewhere("Elsewhere");

    workspace.update_in(cx, |this, window, cx| this.switch_to(there.clone(), window, cx));
    cx.run_until_parked();
    assert_eq!(asked(&workspace, cx), Some(("Elsewhere".into(), 4567)));
    assert_eq!(root(&workspace, cx), here, "nothing opens before the answer");

    // Cancel: the window stays on its set.
    workspace.update_in(cx, |this, window, cx| this.cancel_lock_prompt(window, cx));
    assert_eq!(asked(&workspace, cx), None);
    assert_eq!(root(&workspace, cx), here);
    assert!(workspace.read_with(cx, |this, _| this.switcher.is_none()), "a window with a set shows no list");

    // Open Anyway: the set opens without its lock, marked, and the last
    // set's lock goes.
    workspace.update_in(cx, |this, window, cx| this.switch_to(there.clone(), window, cx));
    open_anyway(&workspace, cx);
    cx.run_until_parked();
    assert_eq!(root(&workspace, cx), there);
    let (held, also) =
        workspace.read_with(cx, |this, _| (this.lock.held.is_some(), this.lock.also_open_in.as_ref().map(|h| h.pid)));
    assert_eq!((held, also), (false, Some(4567)));
    assert_eq!(holder_pid(&here), None);
    assert_eq!(holder_pid(&there), Some(4567), "the other app keeps its lock");

    // Still open there: the mark stays.
    workspace.update(cx, |this, cx| this.retake_lock(cx));
    assert!(workspace.read_with(cx, |this, _| this.lock.also_open_in.is_some()));

    // The other app closes it: the window takes the lock (when next active).
    drop(theirs);
    workspace.update(cx, |this, cx| this.retake_lock(cx));
    let (held, also) = workspace.read_with(cx, |this, _| (this.lock.held.is_some(), this.lock.also_open_in.is_some()));
    assert_eq!((held, also), (true, false));
    assert_eq!(holder_pid(&there), Some(std::process::id()));
}

#[gpui_kit::test]
fn a_set_another_app_has_open_at_launch_waits_on_the_question(cx: &mut TestAppContext) {
    let (_dir, there, _theirs) = set_open_elsewhere("Elsewhere");
    let (workspace, cx) = window_on(there.clone(), cx);
    assert!(!workspace.read_with(cx, |this, _| this.has_set_open()), "nothing opens before the answer");
    assert_eq!(asked(&workspace, cx), Some(("Elsewhere".into(), 4567)));
    // Nothing is written into the other app's set meanwhile.
    workspace.read_with(cx, |this, cx| this.save_session(cx));
    assert!(!there.join(".mtg/session.toml").exists());

    // Cancel: still no set, and the recent sets show.
    workspace.update_in(cx, |this, window, cx| this.cancel_lock_prompt(window, cx));
    cx.run_until_parked();
    let (open, list) = workspace.read_with(cx, |this, _| (this.has_set_open(), this.switcher.is_some()));
    assert_eq!((open, list), (false, true));

    // The same set picked again asks again; Open Anyway opens it.
    workspace.update_in(cx, |this, window, cx| this.switch_to(there.clone(), window, cx));
    assert_eq!(asked(&workspace, cx), Some(("Elsewhere".into(), 4567)));
    open_anyway(&workspace, cx);
    cx.run_until_parked();
    assert!(workspace.read_with(cx, |this, _| this.has_set_open()));
    assert_eq!(root(&workspace, cx), there);
    assert!(workspace.read_with(cx, |this, _| this.lock.also_open_in.is_some()));
}

#[gpui_kit::test]
fn escape_cancels_the_question(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["Bear"], cx);
    let (_other, there, _theirs) = set_open_elsewhere("Elsewhere");
    workspace.update_in(cx, |this, window, cx| this.switch_to(there, window, cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    assert_eq!(asked(&workspace, cx), None);
    assert!(workspace.read_with(cx, |this, _| this.has_set_open()));
}

/// A set whose `.mtg` is a link (an unzipped folder, a clone from before
/// shared sets left `.mtg/` out): opening it keeps the lock, session and
/// history in a folder of the app's own, nothing where the link points
/// (`card::app_dir`).
#[cfg(unix)]
#[gpui_kit::test]
fn a_set_whose_mtg_is_a_link_opens_in_a_folder_of_its_own(cx: &mut TestAppContext) {
    let temp = card::platform::canonical_or_same(&std::env::temp_dir());
    let dir = tempfile::tempdir_in(temp).unwrap();
    let (root, outside) = (dir.path().join("linked"), dir.path().join("outside"));
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::write(root.join("set.toml"), "name = \"Linked\"\ncode = \"LNK\"\n").unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, root.join(".mtg")).unwrap();
    let (workspace, cx) = window_on(root.clone(), cx);
    assert!(workspace.read_with(cx, |this, _| this.has_set_open()));
    let meta = root.join(".mtg").symlink_metadata().unwrap();
    assert!(meta.is_dir() && !meta.is_symlink());
    assert!(root.join(".mtg/open.lock").is_file());
    workspace.read_with(cx, |this, cx| this.save_session(cx));
    assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0, "nothing written through the link");
}

/// A checkout's `examples/sample-set` (asked for at launch, from Open Set
/// Folder… or the recent sets) opens as the app's copy in the sets folder,
/// which the status bar names; nothing is written in the checkout's
/// (`crate::repo_sample`).
#[gpui_kit::test]
fn a_checkouts_sample_opens_as_the_apps_copy(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let sample = crate::repo_sample::tests::fake_checkout(dir.path());
    let (workspace, cx) = window_on(sample.clone(), cx);
    let copy = card::platform::canonical_or_same(&crate::project::sample_copy().unwrap());
    assert_eq!(root(&workspace, cx), copy);
    assert!(workspace.read_with(cx, |this, _| this.has_set_open()));
    let notice = workspace.read_with(cx, |this, _| this.notice.clone().unwrap_or_default().to_string());
    assert!(notice.contains(&crate::set_dialog::tilde(&copy)) && notice.contains("examples/sample-set"), "{notice}");
    assert!(copy.join(".mtg/open.lock").is_file(), "the copy is the set open");

    // Asked for again, as it is or by the checkout around it: the copy
    // stays open, not opened again.
    for asked in [sample.clone(), sample.parent().unwrap().parent().unwrap().to_path_buf()] {
        workspace.update_in(cx, |this, window, cx| {
            this.notice = None;
            this.switch_to(asked, window, cx);
        });
        cx.run_until_parked();
        assert_eq!(root(&workspace, cx), copy);
        assert!(workspace.read_with(cx, |this, _| this.notice.is_some()));
    }
    workspace.read_with(cx, |this, cx| this.save_session(cx));
    assert!(!sample.join(".mtg").exists(), "no lock, session or history in the checkout's sample");
}
