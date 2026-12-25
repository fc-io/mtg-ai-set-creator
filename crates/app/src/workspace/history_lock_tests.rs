//! The editor's history with a lock in its way, in a headless workspace:
//! named in the status bar once commits keep failing on it.

use std::path::Path;
use std::sync::Arc;

use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext};

use super::super::Workspace;
use crate::agent::AgentBackend;

/// The workspace on `root` in a new window, without the file watcher.
pub(super) fn open_on<'a>(root: &Path, cx: &'a mut TestAppContext) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
    });
    let root = root.to_path_buf();
    let mut workspace = None;
    let window = cx.add_window(|window, cx| {
        let backend: Arc<dyn AgentBackend> = Arc::new(crate::agent::stub::StubBackend);
        let view = cx.new(|cx| {
            let mut this = Workspace::new(root, backend, window, cx);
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

/// A set with one card, its history recorded.
pub(super) fn new_set() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("set.toml"), "name = \"Test\"\ncode = \"TST\"\n").unwrap();
    std::fs::create_dir(root.join("card")).unwrap();
    std::fs::write(root.join("card/bear.toml"), "name = \"Bear\"\n").unwrap();
    card::history::History::open(root).unwrap().commit("Set up").unwrap();
    dir
}

fn notice(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> String {
    workspace.read_with(cx, |this, _| this.notice.as_ref().map(|notice| notice.to_string()).unwrap_or_default())
}

#[gpui_kit::test]
fn a_lock_in_the_historys_way_is_named_in_the_status_bar(cx: &mut TestAppContext) {
    let dir = new_set();
    let (workspace, cx) = open_on(dir.path(), cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let lock = root.join(".mtg/history.git/index.lock");
    std::fs::write(&lock, "").unwrap();
    for rules in ["Trample", "Haste"] {
        std::fs::write(root.join("card/bear.toml"), format!("name = \"Bear\"\nrules_text = \"{rules}\"\n")).unwrap();
        workspace.update(cx, |this, _| this.commit_history_now(None));
    }
    let shown = notice(&workspace, cx);
    assert!(shown.starts_with(card::history::BLOCKED), "{shown}");
    assert!(shown.contains("index.lock") && shown.contains("delete that file"), "{shown}");
    // Deleted: the next commit goes in, and the note goes.
    std::fs::remove_file(&lock).unwrap();
    workspace.update(cx, |this, _| this.commit_history_now(None));
    assert_eq!(notice(&workspace, cx), "");
}

/// The bear's text with `rules`.
fn bear(rules: &str) -> String {
    format!("name = \"Bear\"\nrules_text = \"{rules}\"\n")
}

/// The set with Bear's first version (Trample) and second (Haste)
/// recorded, and the person's newest edit (Vigilance) not yet: the
/// workspace, Bear's file and the first version's id.
fn edited<'a>(
    dir: &Path,
    cx: &'a mut TestAppContext,
) -> (Entity<Workspace>, &'a mut VisualTestContext, std::path::PathBuf, String) {
    let (workspace, cx) = open_on(dir, cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let path = root.join("card/bear.toml");
    std::fs::write(&path, bear("Trample")).unwrap();
    workspace.update(cx, |this, _| this.commit_history_now(Some("Trample")));
    std::fs::write(&path, bear("Haste")).unwrap();
    workspace.update(cx, |this, _| this.commit_history_now(Some("Haste")));
    let log = card::history::History::open(&root).unwrap().log(0, 10).unwrap();
    let first = log.iter().find(|commit| commit.entry.message == "Trample").unwrap().entry.id.clone();
    std::fs::write(&path, bear("Vigilance")).unwrap();
    (workspace, cx, path, first)
}

/// Whether the history recorded `text` for Bear in some version.
fn recorded(root: &Path, text: &str) -> bool {
    let history = card::history::History::open(root).unwrap();
    history.log(0, 20).unwrap().iter().any(|commit| {
        history.file_at(&commit.entry.id, "card/bear.toml").unwrap().is_some_and(|bytes| bytes == text.as_bytes())
    })
}

#[gpui_kit::test]
fn restoring_never_writes_over_an_edit_the_history_couldnt_record_first(cx: &mut TestAppContext) {
    let dir = new_set();
    let (workspace, cx, path, first) = edited(dir.path(), cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    // Another git holds the index for longer than a click waits.
    let lock = root.join(".mtg/history.git/index.lock");
    std::fs::write(&lock, "").unwrap();
    workspace.update_in(cx, |this, window, cx| this.restore_version(&path, &first, window, cx));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), bear("Vigilance"), "the newest edit is kept");
    let shown = notice(&workspace, cx);
    assert!(shown.starts_with("Couldn't restore card/bear.toml"), "{shown}");
    // Once it is free, Restore records the edit first, then restores.
    std::fs::remove_file(&lock).unwrap();
    workspace.update_in(cx, |this, window, cx| this.restore_version(&path, &first, window, cx));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), bear("Trample"));
    assert!(recorded(&root, &bear("Vigilance")), "the edit is in the history");
}

#[gpui_kit::test]
fn restoring_waits_a_moment_for_another_git_to_finish(cx: &mut TestAppContext) {
    let dir = new_set();
    let (workspace, cx, path, first) = edited(dir.path(), cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let lock = root.join(".mtg/history.git/index.lock");
    std::fs::write(&lock, "").unwrap();
    let other = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        std::fs::remove_file(lock).unwrap();
    });
    workspace.update_in(cx, |this, window, cx| this.restore_version(&path, &first, window, cx));
    other.join().unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), bear("Trample"));
    assert!(recorded(&root, &bear("Vigilance")));
}

#[gpui_kit::test]
fn undoing_a_reply_never_writes_over_an_edit_the_history_couldnt_record_first(cx: &mut TestAppContext) {
    let dir = new_set();
    let (workspace, cx, path, _) = edited(dir.path(), cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let lock = root.join(".mtg/history.git/index.lock");
    std::fs::write(&lock, "").unwrap();
    let reply =
        crate::agent::Applied { before: Some(bear("Trample")), ..crate::agent::Applied::new("Updated", path.clone()) };
    let undone =
        workspace.update_in(cx, |this, window, cx| this.undo_agent_reply(std::slice::from_ref(&reply), window, cx));
    assert_eq!(undone, 0);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), bear("Vigilance"), "the newest edit is kept");
    assert!(notice(&workspace, cx).starts_with("Couldn't undo"), "{}", notice(&workspace, cx));
    std::fs::remove_file(&lock).unwrap();
    let undone = workspace.update_in(cx, |this, window, cx| this.undo_agent_reply(&[reply], window, cx));
    assert_eq!(undone, 1);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), bear("Trample"));
    assert!(recorded(&root, &bear("Vigilance")));
}

#[gpui_kit::test]
fn recording_on_a_click_never_waits_for_another_git(cx: &mut TestAppContext) {
    let dir = new_set();
    let (workspace, cx) = open_on(dir.path(), cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let lock = root.join(".mtg/history.git/index.lock");
    std::fs::write(&lock, "").unwrap();
    std::fs::write(root.join("card/bear.toml"), bear("Trample")).unwrap();
    // On the UI thread, which must never stall: the edit stays on disk, for
    // the next commit to record.
    let start = std::time::Instant::now();
    workspace.update(cx, |this, _| this.commit_history_now(None));
    assert!(start.elapsed() < card::history::LOCK_WAIT, "waited {:?}", start.elapsed());
    std::fs::remove_file(&lock).unwrap();
    workspace.update(cx, |this, _| this.commit_history_now(None));
    assert!(recorded(&root, &bear("Trample")), "recorded by the next commit");
}
