//! Limited's sets watched and committed from Play Mode's window, several at
//! once, while editors open and close on them.

use super::*;

/// Play Mode on Limited, opened from an editor on a set of its own.
fn limited(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<Workspace>, &mut VisualTestContext, tempfile::TempDir) {
    let editor = set_folder("name = \"Editor\"\n", &[]);
    let (workspace, cx) = open_on(editor.path(), cx);
    let (handle, view) = super::limited(&workspace, cx);
    (handle, view, cx, editor)
}

fn watched(cx: &mut VisualTestContext) -> Vec<PathBuf> {
    let shell = shell(cx);
    shell.read_with(cx, |this, _| this.routes.watches.keys().cloned().collect())
}

/// As Play Mode's watcher of the set does.
fn report(root: &Path, file: &str, cx: &mut VisualTestContext) {
    let paths = [root.join(file)].into();
    shell(cx).update(cx, |this, cx| this.limited_changed(root, paths, cx));
    cx.run_until_parked();
}

/// Whether Limited has the event of `file` in its tree.
fn listed(view: &Entity<Workspace>, root: &Path, file: &str, cx: &mut VisualTestContext) -> bool {
    view.read_with(cx, |this, _| this.limited_row_there(&root.join(file)))
}

fn two_sets() -> ([tempfile::TempDir; 2], [PathBuf; 2]) {
    let sets = [set_folder("name = \"One\"\n", &[]), set_folder("name = \"Two\"\n", &[])];
    let roots = sets.each_ref().map(|set| card::platform::canonical_or_same(set.path()));
    (sets, roots)
}

#[gpui_kit::test]
fn each_added_set_is_watched_once_whoever_else_has_it(cx: &mut TestAppContext) {
    let _library = library();
    let (handle, view, cx, _editor) = limited(cx);
    let (_sets, roots) = two_sets();
    let old = watched(cx);
    for root in &roots {
        add(handle, &view, root, cx);
    }
    let mut all = [old.as_slice(), &roots].concat();
    all.sort();
    assert_eq!(watched(cx), all);
    let removed =
        handle.update(cx, |_, window, cx| view.update(cx, |this, cx| this.remove_limited_set(&roots[0], window, cx)));
    removed.unwrap().unwrap();
    cx.run_until_parked();
    all.retain(|root| *root != roots[0]);
    assert_eq!(watched(cx), all);
}

#[gpui_kit::test]
fn changes_in_two_sets_show_and_are_one_commit_each(cx: &mut TestAppContext) {
    let _library = library();
    let (handle, view, cx, _editor) = limited(cx);
    let (_sets, roots) = two_sets();
    for root in &roots {
        add(handle, &view, root, cx);
    }
    // One written here, one outside; the watcher reports both.
    let file = "drafts/pick.json";
    for root in &roots {
        write_draft(root, file);
    }
    view.update(cx, |_, cx| cx.emit(LimitedEvent::Changed(roots[0].clone(), file.into())));
    for root in &roots {
        report(root, file, cx);
        assert!(listed(&view, root, file, cx));
    }
    settle(cx);
    assert_eq!(roots.each_ref().map(|root| commits(root, file)), [1, 1]);
    // Reported late, after its commit.
    report(&roots[0], file, cx);
    settle(cx);
    assert_eq!(commits(&roots[0], file), 1);
    std::fs::write(roots[1].join(file), "{ }\n").unwrap();
    report(&roots[1], file, cx);
    settle(cx);
    assert_eq!(roots.each_ref().map(|root| commits(root, file)), [1, 2]);
}

/// An editor opens on a set, and closes: the set stays watched from here
/// all the while, what the editor's own watcher says isn't taken in twice,
/// and what neither had told of when it closed isn't lost.
#[gpui_kit::test]
fn an_editor_opens_and_closes_on_an_added_set(cx: &mut TestAppContext) {
    let _library = library();
    let (handle, view, cx, _editor) = limited(cx);
    let (_sets, [root, other]) = two_sets();
    add(handle, &view, &root, cx);
    add(handle, &view, &other, cx);
    let before = watched(cx);
    // Written just before the editor opens, reported once it has.
    let early = "drafts/early.json";
    write_draft(&root, early);
    let mut same_app = TestAppContext::clone(cx);
    let (editor, editor_cx) = open_on(&root, &mut same_app);
    report(&root, early, cx);
    assert!(listed(&view, &root, early, cx));
    assert_eq!(watched(cx), before);
    // Written while it is open: its watcher and ours both tell.
    let during = "drafts/during.json";
    write_draft(&root, during);
    editor.update_in(editor_cx, |this, window, cx| {
        this.files_changed([root.join(during)].into(), window, cx);
    });
    editor_cx.run_until_parked();
    assert!(!listed(&view, &root, during, cx), "ours is enough");
    report(&root, during, cx);
    assert!(listed(&view, &root, during, cx));
    settle(cx);
    assert_eq!([early, during].map(|file| commits(&root, file)), [1, 1]);
    // Written as it closes, after its last commit; told of only afterwards.
    drop(editor);
    editor_cx.update(|window, _| window.remove_window());
    let late = "drafts/late.json";
    write_draft(&root, late);
    cx.run_until_parked();
    report(&root, late, cx);
    assert!(listed(&view, &root, late, cx));
    settle(cx);
    assert_eq!([early, during, late].map(|file| commits(&root, file)), [1, 1, 1]);
    assert_eq!(watched(cx), before);
    assert!(card::set_lock::holder(&root).is_none(), "Play Mode never locks a set");
    assert!(!other.join("drafts").exists());
}
