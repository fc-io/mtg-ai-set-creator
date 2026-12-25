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

/// A set shared on GitHub (its history in `.git`, marked for sync), with
/// one card, its history recorded.
fn shared_set() -> tempfile::TempDir {
    let dir = new_set();
    let root = dir.path();
    std::fs::remove_dir_all(root.join(".mtg")).unwrap();
    let git = |args: &[&str]| {
        let output = card::git::command().current_dir(root).args(args).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    };
    git(&["init", "-q", "--initial-branch=main"]);
    git(&["config", "mtg.sync", "true"]);
    let history = card::history::History::open(root).unwrap();
    assert!(history.is_shared());
    history.commit("Set up").unwrap().unwrap();
    dir
}

#[gpui_kit::test]
fn restoring_never_writes_over_an_edit_a_merge_or_rebase_in_progress_keeps_from_the_history(cx: &mut TestAppContext) {
    let dir = shared_set();
    let (workspace, cx, path, first) = edited(dir.path(), cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let head = card::history::History::open(&root).unwrap().log(0, 1).unwrap()[0].entry.id.clone();
    // Someone merges or rebases by hand: their half-done files aren't
    // a version to record, so the newest edit (Vigilance) can't be.
    for (marker, folder) in [("MERGE_HEAD", false), ("rebase-merge", true), ("rebase-apply", true)] {
        let marker = root.join(".git").join(marker);
        if folder {
            std::fs::create_dir(&marker).unwrap()
        } else {
            std::fs::write(&marker, format!("{head}\n")).unwrap()
        }
        workspace.update_in(cx, |this, window, cx| this.restore_version(&path, &first, window, cx));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), bear("Vigilance"), "the newest edit is kept");
        let shown = notice(&workspace, cx);
        assert!(
            shown.starts_with("Couldn't restore card/bear.toml") && shown.contains("a merge or rebase is in progress"),
            "{shown}"
        );
        if folder { std::fs::remove_dir(&marker).unwrap() } else { std::fs::remove_file(&marker).unwrap() }
    }
    // Nothing of the file's unrecorded: Restore goes ahead, merge or not.
    workspace.update(cx, |this, _| this.commit_history_now(None));
    assert!(recorded(&root, &bear("Vigilance")));
    std::fs::write(root.join(".git/MERGE_HEAD"), format!("{head}\n")).unwrap();
    workspace.update_in(cx, |this, window, cx| this.restore_version(&path, &first, window, cx));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), bear("Trample"));
}

#[gpui_kit::test]
fn restoring_and_undoing_never_write_over_a_file_a_sync_conflict_holds_back(cx: &mut TestAppContext) {
    let dir = shared_set();
    let (workspace, cx, path, first) = edited(dir.path(), cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    // A sync conflict holds Bear back: the newest edit (Vigilance) is the
    // person's side of it, left out of every commit until it is settled.
    std::fs::create_dir_all(root.join(".mtg/sync")).unwrap();
    std::fs::write(root.join(card::history::HELD), "card/bear.toml\n").unwrap();
    workspace.update_in(cx, |this, window, cx| this.restore_version(&path, &first, window, cx));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), bear("Vigilance"), "restoring keeps it");
    let shown = notice(&workspace, cx);
    assert!(
        shown.starts_with("Couldn't restore card/bear.toml") && shown.contains("a sync conflict holds card/bear.toml"),
        "{shown}"
    );
    let reply =
        crate::agent::Applied { before: Some(bear("Trample")), ..crate::agent::Applied::new("Updated", path.clone()) };
    let undone =
        workspace.update_in(cx, |this, window, cx| this.undo_agent_reply(std::slice::from_ref(&reply), window, cx));
    assert_eq!(undone, 0);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), bear("Vigilance"), "undoing keeps it");
    assert!(notice(&workspace, cx).contains("a sync conflict holds card/bear.toml"), "{}", notice(&workspace, cx));
    // Held but as last recorded: nothing to lose, so Restore goes ahead.
    std::fs::write(&path, bear("Haste")).unwrap();
    workspace.update_in(cx, |this, window, cx| this.restore_version(&path, &first, window, cx));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), bear("Trample"));
}

#[test]
fn a_commit_on_the_ui_thread_never_waits_behind_a_background_one_waiting_for_a_lock() {
    let dir = new_set();
    let root = dir.path();
    let history: super::SharedHistory = Arc::new(std::sync::Mutex::new(card::history::History::open(root).unwrap()));
    // Left by a git that crashed: every try fails on it.
    let lock = root.join(".mtg/history.git/index.lock");
    std::fs::write(&lock, "").unwrap();
    std::fs::write(root.join("card/bear.toml"), bear("Trample")).unwrap();
    let background = {
        let history = history.clone();
        std::thread::spawn(move || super::commit_waiting(&history, None, None))
    };
    // Well into the background commit's wait (LOCK_WAIT, three seconds).
    std::thread::sleep(std::time::Duration::from_millis(300));
    let start = std::time::Instant::now();
    let now = super::commit(&history, None, None);
    let took = start.elapsed();
    let waited = background.join().unwrap();
    std::fs::remove_file(&lock).unwrap();
    assert!(now.is_err() && waited.is_err(), "both fail on the lock");
    // Behind the background one's tries, it would wait out the rest of
    // them (2.7 s); between them, one try at most.
    assert!(took < std::time::Duration::from_millis(1500), "the UI thread waited {took:?}");
}

#[gpui_kit::test]
fn the_lock_notice_stays_while_the_history_is_busy(cx: &mut TestAppContext) {
    let dir = new_set();
    let (workspace, cx) = open_on(dir.path(), cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let lock = root.join(".mtg/history.git/index.lock");
    std::fs::write(&lock, "").unwrap();
    for rules in ["Trample", "Haste"] {
        std::fs::write(root.join("card/bear.toml"), bear(rules)).unwrap();
        workspace.update(cx, |this, _| this.commit_history_now(None));
    }
    assert!(notice(&workspace, cx).starts_with(card::history::BLOCKED));
    // A sync's merge, a version list or a background commit has the
    // history a moment: the lock is still in the way.
    let history = workspace.read_with(cx, |this, _| this.history.clone().unwrap());
    let busy = history.lock().unwrap();
    workspace.update(cx, |this, _| this.show_history_blocked());
    drop(busy);
    assert!(notice(&workspace, cx).starts_with(card::history::BLOCKED), "{}", notice(&workspace, cx));
    std::fs::remove_file(&lock).unwrap();
}

#[gpui_kit::test]
fn an_agents_change_the_history_couldnt_record_is_recorded_as_the_agents_next(cx: &mut TestAppContext) {
    let dir = new_set();
    let (workspace, cx) = open_on(dir.path(), cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    // Another git holds the index for longer than a commit waits.
    let lock = root.join(".mtg/history.git/index.lock");
    std::fs::write(&lock, "").unwrap();
    std::fs::write(root.join("card/bear.toml"), bear("Trample")).unwrap();
    let mark = card::attribution::AgentMark { agent: "stub".into(), ..Default::default() };
    let message = "Agent: updated card/bear.toml".to_string();
    workspace.update(cx, |this, cx| this.commit_history_as(Some(message.clone()), Some(mark), cx));
    cx.run_until_parked();
    std::fs::remove_file(&lock).unwrap();
    // The next commit, as one five seconds after the person's next edit.
    workspace.update(cx, |this, cx| this.commit_history(None, cx));
    cx.run_until_parked();
    let newest = card::history::History::open(&root).unwrap().log(0, 1).unwrap().remove(0);
    assert_eq!((newest.entry.message.as_str(), newest.entry.author), (message.as_str(), card::history::Author::Agent));
    // And it is recorded once: the person's next commit is theirs.
    std::fs::write(root.join("card/bear.toml"), bear("Haste")).unwrap();
    workspace.update(cx, |this, _| this.commit_history_now(None));
    let newest = card::history::History::open(&root).unwrap().log(0, 1).unwrap().remove(0);
    assert_eq!(newest.entry.author, card::history::Author::You, "{}", newest.entry.message);
}
