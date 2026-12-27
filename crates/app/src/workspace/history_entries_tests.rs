//! Restore and Undo in a set whose history its author wrote by hand (a
//! set from a ZIP brings its own): a version whose file is a link
//! pointing out of the set, a folder or a submodule. Each is written as a
//! plain file holding text, or not at all: never a link, never through
//! one, never outside the set.

use std::path::{Path, PathBuf};

use gpui_kit::TestAppContext;

use super::lock_tests::{new_set, open_on};

/// `git <args>` on the set's history at `root`, as its author would by
/// hand: its output.
fn git(root: &Path, args: &[&str]) -> String {
    let output = card::git::command()
        .env("GIT_DIR", root.join(".mtg/history.git"))
        .env("GIT_WORK_TREE", root)
        .current_dir(root)
        .args(["-c", "user.name=Author", "-c", "user.email=author@example.com"])
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap().trim().to_string()
}

/// Records `entries` (`(mode, object, path)`; a mode of `0` takes the path
/// out) in a commit of their own: its id.
fn commit_by_hand(root: &Path, entries: &[(&str, &str, &str)]) -> String {
    for (mode, oid, path) in entries {
        if *mode == "0" {
            git(root, &["update-index", "--force-remove", path]);
        } else {
            git(root, &["update-index", "--add", "--cacheinfo", &format!("{mode},{oid},{path}")]);
        }
    }
    git(root, &["commit", "-q", "--no-verify", "-m", "By hand"]);
    git(root, &["rev-parse", "HEAD"])
}

/// Every link under `dir`, never following one.
fn links_under(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(at) = stack.pop() {
        for entry in std::fs::read_dir(&at).into_iter().flatten().flatten() {
            let meta = entry.path().symlink_metadata().unwrap();
            if meta.is_symlink() {
                found.push(entry.path());
            } else if meta.is_dir() {
                stack.push(entry.path());
            }
        }
    }
    found
}

fn is_plain_file(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|meta| meta.is_file())
}

#[gpui_kit::test]
fn restoring_or_undoing_with_a_version_that_holds_links_writes_plain_files(cx: &mut TestAppContext) {
    let dir = new_set();
    let away = tempfile::tempdir().unwrap();
    let target = away.path().join("target.toml");
    std::fs::write(&target, "name = \"Outside the set\"\n").unwrap();
    let (workspace, cx) = open_on(dir.path(), cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    // A file holding the link's text, as git keeps a link: its object.
    let text = away.path().join("link.txt");
    std::fs::write(&text, target.to_string_lossy().as_bytes()).unwrap();
    let link = git(&root, &["hash-object", "-w", &text.to_string_lossy()]);
    let id = commit_by_hand(&root, &[("120000", &link, "card/bear.toml"), ("120000", &link, "set.toml")]);
    workspace.update(cx, |this, _| this.commit_history_now(Some("As the folder is")));
    for file in ["card/bear.toml", "set.toml"] {
        let path = root.join(file);
        workspace.update_in(cx, |this, window, cx| this.restore_version(&path, &id, window, cx));
        assert!(is_plain_file(&path), "{file} is a file of its own");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), target.to_string_lossy(), "{file} holds the link's text");
    }
    // Undo writes what the reply replaced, never a version.
    let bear = root.join("card/bear.toml");
    let reply = crate::agent::Applied {
        before: Some("name = \"Bear\"\n".into()),
        ..crate::agent::Applied::new("Updated", bear.clone())
    };
    let undone = workspace.update_in(cx, |this, window, cx| this.undo_agent_reply(&mut [reply], window, cx));
    assert_eq!(undone, 1);
    assert!(is_plain_file(&bear));
    assert_eq!(links_under(&root), Vec::<PathBuf>::new());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "name = \"Outside the set\"\n");
}

#[gpui_kit::test]
fn restoring_a_version_that_holds_a_folder_or_a_submodule_makes_no_folder(cx: &mut TestAppContext) {
    let dir = new_set();
    let (workspace, cx) = open_on(dir.path(), cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    std::fs::write(root.join("card/wolf.toml"), "name = \"Wolf\"\n").unwrap();
    workspace.update(cx, |this, _| this.commit_history_now(Some("Wolf")));
    let away = tempfile::tempdir().unwrap();
    let inner = away.path().join("x.toml");
    std::fs::write(&inner, "name = \"Inside the folder\"\n").unwrap();
    let inner = git(&root, &["hash-object", "-w", &inner.to_string_lossy()]);
    let id = commit_by_hand(
        &root,
        &[
            ("0", "", "card/bear.toml"),
            ("100644", &inner, "card/bear.toml/x.toml"),
            ("0", "", "card/wolf.toml"),
            ("160000", "1111111111111111111111111111111111111111", "card/wolf.toml"),
        ],
    );
    workspace.update(cx, |this, _| this.commit_history_now(Some("As the folder is")));
    // A folder where the file was: git's listing of it, as text.
    let bear = root.join("card/bear.toml");
    workspace.update_in(cx, |this, window, cx| this.restore_version(&bear, &id, window, cx));
    assert!(is_plain_file(&bear));
    assert!(!std::fs::read_to_string(&bear).unwrap().contains("Inside the folder"));
    // A submodule's commit isn't here: nothing restored.
    let wolf = root.join("card/wolf.toml");
    workspace.update_in(cx, |this, window, cx| this.restore_version(&wolf, &id, window, cx));
    assert_eq!(std::fs::read_to_string(&wolf).unwrap(), "name = \"Wolf\"\n");
    let shown = workspace.read_with(cx, |this, _| this.notice.as_ref().map(|notice| notice.to_string()));
    assert_eq!(shown.as_deref(), Some("card/wolf.toml isn't in that version"));
    assert_eq!(links_under(&root), Vec::<PathBuf>::new());
}
