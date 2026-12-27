//! A GitHub copy's offer to turn on syncing: the status bar, the banner
//! and its Not Now, the GitHub menu.

use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;

use super::super::tests::workspace;
use super::{banner_text, copy_label};

#[test]
fn the_words_name_the_repository() {
    let (label, tip) = copy_label("fc-io", "draft-night");
    assert_eq!(label, "☁ GitHub copy · turn on syncing");
    assert!(tip.contains("fc-io/draft-night"), "{tip}");
    assert_eq!(
        banner_text("fc-io", "draft-night"),
        "This folder is a GitHub copy of fc-io/draft-night. Turn on syncing to keep it up to date with the others?"
    );
}

#[gpui_kit::test]
fn a_copy_offers_syncing_until_not_now(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["Bitterblossom"], cx);
    cx.update(|_, cx| super::super::bind_keys(cx));
    cx.run_until_parked();
    workspace.update(cx, |this, cx| {
        this.sync.copy = Some(("fc-io".into(), "draft-night".into()));
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    assert!(cx.update(|window, _| window.try_find("copy-banner-turn-on")).is_some());
    let status = workspace.read_with(cx, |this, cx| this.copy_status(&this.root(cx)));
    assert_eq!(status.map(|(label, _)| label).as_deref(), Some("☁ GitHub copy · turn on syncing"));
    assert!(workspace.read_with(cx, |this, cx| this.menu_state(cx).github_copy));

    cx.update(|window, cx| window.click("menu-bar-GitHub", cx));
    cx.run_until_parked();
    assert!(cx.update(|window, _| window.try_find("menu-item-Turn On Syncing…")).is_some());
    assert!(cx.update(|window, _| window.try_find("menu-item-Share on GitHub…")).is_none());
    cx.update(|window, cx| window.press("escape", cx));
    cx.run_until_parked();

    cx.update(|window, cx| window.click("copy-banner-not-now", cx));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    assert!(cx.update(|window, _| window.try_find("copy-banner-turn-on")).is_none());
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    assert!(super::super::session::load_sync_not_now(&root), "kept in the session");
    // The status bar still offers it.
    assert!(workspace.read_with(cx, |this, cx| this.copy_status(&this.root(cx))).is_some());
}
