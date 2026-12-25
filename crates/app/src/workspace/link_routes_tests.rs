//! The tree's and the print runs' own writes in a set whose folders lead
//! out of it through a link nobody allowed: refused, said, nothing
//! written outside.
#![cfg(unix)]

use std::os::unix::fs::symlink;

use gpui_kit::{TestAppContext, VisualTestContext};

use super::tests::workspace;

fn names(dir: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> =
        std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

#[gpui_kit::test]
fn the_trees_and_print_runs_writes_through_a_link_nobody_allowed_are_refused(cx: &mut TestAppContext) {
    let (workspace, cx, dir) = workspace(&["alpha"], cx);
    let elsewhere = tempfile::tempdir().unwrap();
    let (art, runs) = (elsewhere.path().join("art"), elsewhere.path().join("runs"));
    std::fs::create_dir_all(&art).unwrap();
    std::fs::create_dir_all(&runs).unwrap();
    std::fs::write(art.join("old.png"), "png").unwrap();
    symlink(&art, dir.path().join("card art")).unwrap();
    symlink(&runs, dir.path().join(card::print_run::RUNS_DIR)).unwrap();
    let notice =
        |cx: &mut VisualTestContext| workspace.read_with(cx, |this, _| this.notice.clone().unwrap_or_default());

    workspace.update_in(cx, |this, window, cx| this.new_folder(dir.path().join("card art"), window, cx));
    let said = notice(cx);
    assert!(said.contains("Couldn't make a folder") && said.contains("“card art”"), "{said}");

    let old = dir.path().join("card art/old.png");
    workspace.update_in(cx, |this, window, cx| this.rename_project_file(&old, "renamed", window, cx));
    let said = notice(cx);
    assert!(said.contains("Couldn't rename") && said.contains("“card art”"), "{said}");

    let choice = super::print_runs::NewRun::Template(card::print_run::Template::Common);
    workspace.update_in(cx, |this, window, cx| this.create_run(choice, window, cx));
    let said = notice(cx);
    assert!(said.contains("Couldn't make a print run") && said.contains("outside the set"), "{said}");

    cx.run_until_parked();
    assert_eq!(names(&art), ["old.png"], "nothing made, renamed or removed there");
    assert!(names(&runs).is_empty());
}
