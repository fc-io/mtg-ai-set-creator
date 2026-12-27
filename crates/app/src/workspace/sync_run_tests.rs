//! A set syncing in its window, through a local bare repository standing
//! in for GitHub: what the status bar says, what comes in, a conflict and
//! its Resolve page, the last sync as the window closes.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use card::history::History;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use sync::engine::{self, Outcome};
use sync::git::Repo;
use sync::setup::{self, Identity};

use super::super::tests::workspace;
use super::super::{TabItem, Workspace};

pub(in crate::workspace) fn id(name: &str) -> Identity {
    Identity { name: name.into(), email: format!("{name}@example.com") }
}

/// Runs plain git in `dir`.
pub(in crate::workspace) fn git(dir: &Path, args: &[&str]) -> String {
    let output = sync::git::command(None).args(args).current_dir(dir).output().unwrap();
    assert!(output.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// An empty bare repository in `dir`; its address.
pub(in crate::workspace) fn bare(dir: &Path) -> String {
    let remote = dir.join("remote.git");
    git(dir, &["init", "-q", "--bare", "--initial-branch=main", &remote.to_string_lossy()]);
    remote.to_string_lossy().into_owned()
}

/// Someone else's copy of the repository at `url`.
pub(in crate::workspace) struct Other {
    pub root: PathBuf,
    history: Mutex<History>,
}

impl Other {
    pub fn new(url: &str, root: PathBuf) -> Other {
        setup::clone(url, &root, None, &id("Anna")).unwrap();
        let history = Mutex::new(History::open(&root).unwrap());
        Other { root, history }
    }

    pub fn write(&self, file: &str, text: &str) {
        let path = self.root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    pub fn sync(&self) -> Outcome {
        engine::sync(&Repo::new(&self.root), &self.history, None)
    }
}

/// The open set shared, and Anna's copy.
fn shared(view: &Entity<Workspace>, dir: &Path, cx: &mut VisualTestContext) -> (PathBuf, Other) {
    let url = bare(dir);
    let (root, history) = view.read_with(cx, |this, cx| (this.root(cx), this.history.clone().unwrap()));
    let old = setup::share(&root, &history, &url, &id("Fredrik")).unwrap().unwrap();
    std::fs::remove_dir_all(old).unwrap();
    view.update(cx, |this, cx| this.sync_now(&this.root(cx), cx));
    cx.run_until_parked();
    let anna = Other::new(&url, dir.join("anna"));
    (root, anna)
}

fn words(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> (String, String) {
    view.read_with(cx, |this, cx| {
        let (label, _, tip) = this.sync_status_words(&this.root(cx), cx);
        (label, tip)
    })
}

fn notice(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> String {
    view.read_with(cx, |this, _| this.notice.clone().map(|notice| notice.to_string()).unwrap_or_default())
}

#[gpui_kit::test]
fn a_set_syncs_in_its_window(cx: &mut TestAppContext) {
    let (view, cx, _dir) = workspace(&["Bear"], cx);
    let there = tempfile::tempdir().unwrap();
    assert_eq!(words(&view, cx), ("☁ Share".into(), "Share this set on GitHub to work on it with others".into()));
    let (root, anna) = shared(&view, there.path(), cx);
    assert_eq!(words(&view, cx), ("✓ Synced just now".into(), "Up to date with GitHub: click to sync now".into()));
    assert_eq!(notice(&view, cx), "Synced with GitHub");
    assert!(anna.root.join("card/Bear.toml").is_file());

    // An edit waits, then goes up.
    let bear = root.join("card/Bear.toml");
    std::fs::write(&bear, "name = \"Bear\"\ncollector_number = \"1\"\npower = \"2\"\n").unwrap();
    view.update(cx, |this, cx| this.schedule_history_commit(std::slice::from_ref(&bear), &root, cx));
    cx.executor().advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
    assert_eq!(words(&view, cx), ("↑ 1 change".into(), "Not yet synced: click to sync now".into()));
    // By itself, a couple of minutes after the last one.
    cx.executor().advance_clock(std::time::Duration::from_secs(120));
    cx.run_until_parked();
    assert_eq!(words(&view, cx).0, "✓ Synced just now");
    assert!(git(&root, &["log", "--format=%an %s"]).contains("Fredrik Edit card/Bear.toml"));

    // Hers comes in.
    anna.sync();
    anna.write("card/Owl.toml", "name = \"Owl\"\ncollector_number = \"2\"\n");
    anna.sync();
    view.update(cx, |this, cx| this.sync_now(&this.root(cx), cx));
    cx.run_until_parked();
    assert_eq!(notice(&view, cx), "Synced: card/Owl.toml came in from GitHub");

    // Both changed the same: the page opens.
    anna.write("card/Bear.toml", "name = \"Bear\"\ncollector_number = \"1\"\npower = \"3\"\n");
    anna.sync();
    std::fs::write(&bear, "name = \"Bear\"\ncollector_number = \"1\"\npower = \"4\"\n").unwrap();
    view.update(cx, |this, cx| this.sync_now(&this.root(cx), cx));
    cx.run_until_parked();
    let (label, tip) = words(&view, cx);
    assert!(label.starts_with("⚠ 1 conflict waiting"), "{label}");
    assert!(tip.starts_with("1 file(s) changed on both sides: yours stay here"), "{tip}");
    assert!(notice(&view, cx).starts_with("1 file changed on both sides: kept as yours here"), "{}", notice(&view, cx));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let open = |view: &Entity<Workspace>, cx: &mut VisualTestContext| {
        view.read_with(cx, |this, _| matches!(this.active_item(), Some(TabItem::Resolve(_))))
    };
    assert!(open(&view, cx), "Resolve changes opened by itself");
    assert_eq!(std::fs::read_to_string(&bear).unwrap(), "name = \"Bear\"\ncollector_number = \"1\"\npower = \"4\"\n");
    assert!(view.read_with(cx, |this, cx| this.menu_state(cx).conflicts));

    // Opened again with it waiting: the banner.
    view.update(cx, |this, cx| this.github_project_opened(cx));
    cx.run_until_parked();
    assert!(view.update(cx, |this, cx| this.render_conflict_banner(cx).is_some()));
}

#[gpui_kit::test]
fn a_shared_set_syncs_once_more_as_it_closes_and_a_refused_one_says_why(cx: &mut TestAppContext) {
    let (view, cx, _dir) = workspace(&["Bear"], cx);
    let there = tempfile::tempdir().unwrap();
    let (root, anna) = shared(&view, there.path(), cx);
    std::fs::write(root.join("card/New.toml"), "name = \"New\"\n").unwrap();
    view.update(cx, |this, cx| this.github_project_closing(cx));
    cx.run_until_parked();
    anna.sync();
    assert!(anna.root.join("card/New.toml").is_file());
    std::fs::write(root.join("card/Newer.toml"), "name = \"Newer\"\n").unwrap();
    view.update(cx, |this, cx| this.github_quit(cx));
    anna.sync();
    assert!(anna.root.join("card/Newer.toml").is_file());

    // The repository gone.
    std::fs::rename(there.path().join("remote.git"), there.path().join("gone.git")).unwrap();
    view.update(cx, |this, cx| this.sync_now(&this.root(cx), cx));
    cx.run_until_parked();
    assert_eq!(words(&view, cx).0, "⚠ Sync failed");
}
