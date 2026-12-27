//! A set of real Magic cards in the set editor: opened, not shared.
use std::sync::Arc;

use gpui_kit::{TestAppContext, VisualTestContext};

use super::tests::workspace;
use super::{AddMagicSet, Workspace};
use crate::github::dialog::Mode;
use crate::magic_set::jobs::set_source;
use crate::magic_set::tests::Fake;

fn mark(root: &std::path::Path) {
    let text = std::fs::read_to_string(root.join("set.toml")).unwrap_or_default();
    std::fs::write(root.join("set.toml"), format!("{text}\n[scryfall]\nset = \"ice\"\n")).unwrap();
}

/// What the cloud in the status bar says, and whether Share asks.
fn share(
    view: &gpui_kit::Entity<Workspace>,
    root: &std::path::Path,
    cx: &mut VisualTestContext,
) -> (String, String, bool) {
    view.update_in(cx, |this, window, cx| {
        this.refresh_menu_facts(cx);
        let (label, _, tip) = this.sync_status_words(root, cx);
        this.open_github_dialog(Mode::Share, window, cx);
        (label, tip, this.menu_state(cx).magic_set)
    })
}

#[gpui_kit::test]
fn share_is_gray_with_its_reason_on_a_magic_set_and_as_ever_on_others(cx: &mut TestAppContext) {
    let (view, cx, dir) = workspace(&["Bolt"], cx);
    let root = view.read_with(cx, |this, cx| this.root(cx));
    let (label, tip, magic) = share(&view, &root, cx);
    assert!(!magic && label == "☁ Share" && !tip.contains("Magic"), "{tip}");
    assert!(view.read_with(cx, |this, _| this.sync.dialog.is_some()), "the dialog, as before");
    view.update_in(cx, |this, _, _| this.sync.dialog = None);

    mark(&root);
    let (_, tip, magic) = share(&view, &root, cx);
    assert!(magic && tip == card::magic_set::NOT_SHAREABLE);
    // An explanation in place of the dialog.
    assert!(view.read_with(cx, |this, _| this.sync.dialog.is_none()));
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("OK");
    drop(dir);
}

#[gpui_kit::test]
fn a_set_added_in_the_editor_is_whole_and_opens_as_any(cx: &mut TestAppContext) {
    let (view, cx, dir) = workspace(&["Bolt"], cx);
    let fake = Arc::new(Fake::new(&[("ice", "Ice Age", "expansion", "1995-06-03", &["Brainstorm", "Opt", "Bog"])]));
    let sets = dir.path().join("sets");
    let jobs = cx.update(|_, cx| set_source(fake, sets.clone(), cx));
    cx.dispatch_action(AddMagicSet);
    cx.run_until_parked();
    let dialog = view.read_with(cx, |this, _| this.magic_dialog().expect("the dialog is open"));
    dialog.update_in(cx, |dialog, window, cx| {
        dialog.toggle("ice", window, cx);
        dialog.add(cx);
    });
    cx.run_until_parked();
    assert_eq!(jobs.read_with(cx, |jobs, _| jobs.list[0].say()), "Ice Age: added");
    let root = sets.join("Ice Age");
    view.update_in(cx, |this, window, cx| {
        this.close_magic_sets(window, cx);
        this.switch_to(root.clone(), window, cx);
        // Its thread would wake the test's scheduler.
        this._watcher = None;
        this._watch_task = None;
    });
    cx.run_until_parked();
    let opened = view.read_with(cx, |this, cx| (this.root(cx), this.project.read(cx).display_name()));
    assert_eq!(opened, (card::platform::canonical_or_same(&root), "Ice Age".to_owned()));
    let agent = view.read_with(cx, |this, cx| this.agent_context(cx));
    assert_eq!(agent.root, opened.0, "the agent, overviews and history work on it as on any set");
}
