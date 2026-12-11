//! News in a headless workspace: its row with the other overviews, and
//! its tab listing a small history's days and groups.

use std::path::Path;
use std::sync::Arc;

use card::news::Group;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext};

use super::{TabItem, Workspace};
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

/// Commits everything in the set's own history as you, `days_ago` days
/// back.
fn commit_back(root: &Path, message: &str, days_ago: i64) {
    let date = format!("@{} +0000", card::archive::now() - days_ago * 86_400);
    let git = |args: &[&str]| {
        let output = std::process::Command::new("git")
            .env("GIT_DIR", root.join(".mtg/history.git"))
            .env("GIT_WORK_TREE", root)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_DATE", &date)
            .env("GIT_COMMITTER_DATE", &date)
            .current_dir(root)
            .args(["-c", &format!("user.name={}", card::history::DEFAULT_NAME), "-c", "user.email=h@x.invalid"])
            .args(["-c", "commit.gpgSign=false"])
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    };
    git(&["add", "-A"]);
    git(&["commit", "-q", "-m", message]);
}

#[gpui_kit::test]
fn news_is_a_row_with_the_overviews_and_lists_the_days(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("set.toml"), "name = \"Test\"\ncode = \"TST\"\n").unwrap();
    std::fs::create_dir(root.join("card")).unwrap();
    std::fs::write(root.join("card/alpha.toml"), "name = \"Alpha\"\nrules_text = \"Flying\"\n").unwrap();
    std::fs::write(root.join("card/beta.toml"), "name = \"Beta\"\n").unwrap();
    card::history::History::open(root).unwrap();
    commit_back(root, "Set up", 2);

    let (workspace, cx) = open_on(root, cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    // Last of the overviews, right after Issues.
    let rows: Vec<_> = workspace.read_with(cx, |this, _| this.entries.iter().map(|e| e.path.clone()).collect());
    let at = rows.iter().position(|path| *path == root.join(".mtg/issues")).expect("Issues' row");
    assert_eq!(rows[at + 1], root.join(".mtg/news"));

    // Today: Alpha edited, Beta archived.
    std::fs::write(root.join("card/alpha.toml"), "name = \"Alpha\"\nrules_text = \"Trample\"\n").unwrap();
    workspace.update(cx, |this, _| this.commit_history_now(Some("Edit card/alpha.toml")));
    std::fs::remove_file(root.join("card/beta.toml")).unwrap();
    workspace.update(cx, |this, _| this.commit_history_now(Some("Archive card/beta.toml")));

    workspace.update_in(cx, |this, window, cx| this.open_path(rows[at + 1].clone(), window, cx));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    let view = workspace
        .read_with(cx, |this, _| {
            this.all_items().find_map(|tab| match tab {
                TabItem::News(view) => Some(view.clone()),
                _ => None,
            })
        })
        .expect("the News tab");
    type Line = (Group, Vec<String>, Vec<String>);
    let days: Vec<(i64, Vec<Line>)> = view.read_with(cx, |view, _| {
        let today = view.days().first().map_or(0, |day| day.day);
        view.days()
            .iter()
            .map(|day| {
                let groups = day
                    .groups
                    .iter()
                    .map(|(group, list)| {
                        let files = list.iter().map(|news| news.file.clone()).collect();
                        let fields = list.iter().flat_map(|news| news.fields.clone()).collect();
                        (*group, files, fields)
                    })
                    .collect();
                (today - day.day, groups)
            })
            .collect()
    });
    let s = |items: &[&str]| items.iter().map(|item| item.to_string()).collect::<Vec<_>>();
    assert_eq!(
        days,
        [
            (
                0,
                vec![
                    (Group::Changed, s(&["card/alpha.toml"]), s(&["rules_text"])),
                    (Group::Archived, s(&["card/beta.toml"]), s(&[])),
                ]
            ),
            (2, vec![(Group::Added, s(&["card/alpha.toml", "card/beta.toml"]), s(&[]))]),
        ]
    );
    assert!(!root.join(".mtg/news").exists(), "no file");

    // A commit reloads it.
    std::fs::write(root.join("card/gamma.toml"), "name = \"Gamma\"\n").unwrap();
    workspace.update(cx, |this, cx| {
        this.commit_history_now(Some("Agent: created card/gamma.toml"));
        this.load_timeline(cx);
    });
    cx.run_until_parked();
    let added = view.read_with(cx, |view, _| view.days()[0].groups[0].clone());
    assert_eq!((added.0, added.1[0].file.as_str()), (Group::Added, "card/gamma.toml"));
}
