//! Each card tab's History in a headless workspace: the versions of its
//! file, how many there are, whether there are more and whether it changed
//! since the last version, as tabs open, the app commits, commits come from
//! outside, the history moves back and a tab asks for more.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext};

use super::Workspace;
use crate::agent::AgentBackend;

/// The workspace on `root` in a new window, without the file watcher.
fn open_on<'a>(root: &Path, cx: &'a mut TestAppContext) -> (Entity<Workspace>, &'a mut VisualTestContext) {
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

/// Runs git on the set's own history, as someone outside the app would.
fn git(root: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .env("GIT_DIR", root.join(".mtg/history.git"))
        .env("GIT_WORK_TREE", root)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(root)
        .args(["-c", &format!("user.name={}", card::history::DEFAULT_NAME), "-c", "user.email=h@x.invalid"])
        .args(["-c", "commit.gpgSign=false"])
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// Writes `file` and commits it with `message` outside the app.
fn commit(root: &Path, file: &str, text: &str, message: &str) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", message]);
}

/// What `path`'s tab lists: the versions' messages, the count, whether
/// there are more and whether it changed since the last version.
fn shown(
    workspace: &Entity<Workspace>,
    path: &Path,
    cx: &mut VisualTestContext,
) -> (Vec<String>, Option<usize>, bool, bool) {
    let tab = workspace.read_with(cx, |this, cx| this.card_tab_for(path, cx)).expect("the card's tab");
    tab.read_with(cx, |tab, _| {
        let state = tab.history_state();
        let messages = state.entries.iter().map(|entry| entry.message.clone()).collect();
        (messages, state.count, state.more, state.uncommitted)
    })
}

fn open(workspace: &Entity<Workspace>, path: PathBuf, cx: &mut VisualTestContext) {
    workspace.update_in(cx, |this, window, cx| this.open_path(path, window, cx));
    cx.run_until_parked();
}

/// How many times the workspace read a file's versions from git.
fn reads(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> usize {
    workspace.read_with(cx, |this, _| this.history_logs.lock().unwrap().values().map(|logs| logs.reads()).sum())
}

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[gpui_kit::test]
fn each_card_tab_lists_its_files_versions_as_the_history_moves(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("set.toml"), "name = \"Test\"\ncode = \"TST\"\n").unwrap();
    card::history::History::open(root).unwrap();
    commit(root, "card/alpha.toml", "name = \"Alpha\"\n", "Alpha 1");
    commit(root, "card/beta.toml", "name = \"Beta\"\n", "Beta 1");
    commit(root, "card/alpha.toml", "name = \"Alpha\"\ncost = \"{1}\"\n", "Alpha 2");
    commit(root, "card/gamma.toml", "name = \"Gamma\"\n", "Gamma 1");
    commit(root, "card/alpha.toml", "name = \"Alpha\"\ncost = \"{2}\"\n", "Alpha 3");

    let (workspace, cx) = open_on(root, cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let card = |name: &str| root.join(format!("card/{name}.toml"));
    for name in ["alpha", "beta", "gamma"] {
        open(&workspace, card(name), cx);
    }
    // Each new tab read its own file's versions; the others were kept.
    assert_eq!(reads(&workspace, cx), 3);
    assert_eq!(
        shown(&workspace, &card("alpha"), cx),
        (strings(&["Alpha 3", "Alpha 2", "Alpha 1"]), Some(3), false, false)
    );
    assert_eq!(shown(&workspace, &card("beta"), cx), (strings(&["Beta 1"]), Some(1), false, false));
    assert_eq!(shown(&workspace, &card("gamma"), cx), (strings(&["Gamma 1"]), Some(1), false, false));

    // Beta changes on disk; a new tab (for a file never committed) lists
    // every tab's versions again.
    std::fs::write(card("beta"), "name = \"Beta\"\ncost = \"{U}\"\n").unwrap();
    std::fs::write(card("delta"), "name = \"Delta\"\n").unwrap();
    open(&workspace, card("delta"), cx);
    assert_eq!(shown(&workspace, &card("delta"), cx), (vec![], Some(0), false, true));
    assert_eq!(shown(&workspace, &card("beta"), cx), (strings(&["Beta 1"]), Some(1), false, true));
    assert_eq!(shown(&workspace, &card("alpha"), cx).1, Some(3));
    assert_eq!(reads(&workspace, cx), 4);

    // The app commits: beta and delta get a version, the others stay
    // (and aren't read again).
    workspace.update(cx, |this, cx| this.commit_history(Some("Edit beta".into()), cx));
    cx.run_until_parked();
    assert_eq!(reads(&workspace, cx), 6);
    assert_eq!(shown(&workspace, &card("beta"), cx), (strings(&["Edit beta", "Beta 1"]), Some(2), false, false));
    assert_eq!(shown(&workspace, &card("delta"), cx), (strings(&["Edit beta"]), Some(1), false, false));
    assert_eq!(
        shown(&workspace, &card("alpha"), cx),
        (strings(&["Alpha 3", "Alpha 2", "Alpha 1"]), Some(3), false, false)
    );

    // A commit from outside the app touching two of the tabs' files, then
    // one touching none of them.
    std::fs::write(card("gamma"), "name = \"Gamma\"\ncost = \"{G}\"\n").unwrap();
    commit(root.as_path(), "card/alpha.toml", "name = \"Alpha\"\ncost = \"{3}\"\n", "Outside");
    commit(root.as_path(), "lore/world.md", "# World\n", "Lore");
    workspace.update(cx, |this, cx| this.sync_history(cx));
    cx.run_until_parked();
    assert_eq!(
        shown(&workspace, &card("alpha"), cx),
        (strings(&["Outside", "Alpha 3", "Alpha 2", "Alpha 1"]), Some(4), false, false)
    );
    assert_eq!(shown(&workspace, &card("gamma"), cx), (strings(&["Outside", "Gamma 1"]), Some(2), false, false));
    assert_eq!(shown(&workspace, &card("beta"), cx), (strings(&["Edit beta", "Beta 1"]), Some(2), false, false));

    // The history moves back two commits (its files stay as they are).
    git(root.as_path(), &["reset", "-q", "--soft", "HEAD~2"]);
    workspace.update(cx, |this, cx| this.sync_history(cx));
    cx.run_until_parked();
    assert_eq!(
        shown(&workspace, &card("alpha"), cx),
        (strings(&["Alpha 3", "Alpha 2", "Alpha 1"]), Some(3), false, true)
    );
    assert_eq!(shown(&workspace, &card("gamma"), cx), (strings(&["Gamma 1"]), Some(1), false, true));
    assert_eq!(shown(&workspace, &card("delta"), cx), (strings(&["Edit beta"]), Some(1), false, false));

    // And forward again on another line: same files, a new commit.
    git(root.as_path(), &["commit", "-q", "-m", "Again"]);
    workspace.update(cx, |this, cx| this.sync_history(cx));
    cx.run_until_parked();
    assert_eq!(
        shown(&workspace, &card("alpha"), cx),
        (strings(&["Again", "Alpha 3", "Alpha 2", "Alpha 1"]), Some(4), false, false)
    );
    assert_eq!(shown(&workspace, &card("gamma"), cx), (strings(&["Again", "Gamma 1"]), Some(2), false, false));
}

#[gpui_kit::test]
fn a_tab_lists_a_page_of_versions_and_more_when_asked(cx: &mut TestAppContext) {
    // A tab's first page (`card_tab::history_view::PAGE`).
    const PAGE: usize = 50;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("set.toml"), "name = \"Test\"\ncode = \"TST\"\n").unwrap();
    card::history::History::open(root).unwrap();
    let total = PAGE + 3;
    for n in 1..=total {
        commit(root, "card/alpha.toml", &format!("name = \"Alpha\"\nrules_text = \"{n}\"\n"), &format!("v{n}"));
    }
    commit(root, "card/beta.toml", "name = \"Beta\"\n", "Beta 1");

    let (workspace, cx) = open_on(root, cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let alpha = root.join("card/alpha.toml");
    let beta = root.join("card/beta.toml");
    open(&workspace, alpha.clone(), cx);
    open(&workspace, beta.clone(), cx);
    let (messages, count, more, _) = shown(&workspace, &alpha, cx);
    assert_eq!(
        (messages.len(), messages[0].as_str(), count, more),
        (PAGE, format!("v{total}").as_str(), Some(total), true)
    );

    let tab = workspace.read_with(cx, |this, cx| this.card_tab_for(&alpha, cx)).unwrap();
    assert_eq!(tab.read_with(cx, |tab, _| tab.history_limit()), PAGE);
    tab.update(cx, |tab, cx| tab.show_more_history(cx));
    cx.run_until_parked();
    let (messages, count, more, _) = shown(&workspace, &alpha, cx);
    assert_eq!(
        (messages.len(), messages.last().map(String::as_str), count, more),
        (total, Some("v1"), Some(total), false)
    );
    assert_eq!(shown(&workspace, &beta, cx), (strings(&["Beta 1"]), Some(1), false, false));
}
