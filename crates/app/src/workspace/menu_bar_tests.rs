//! The in-window menu bar (`menu_bar.rs`): its titles open their
//! dropdowns, which list the same items as the macOS menus.

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Focusable as _, TestAppContext};

use super::menu_bar::Open;
use super::tests::workspace;
use crate::commands::MenuBar;

#[gpui_kit::test]
fn the_github_menu_lists_sync_and_the_set_folder(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["Bitterblossom"], cx);
    cx.update(|_, cx| super::bind_keys(cx));
    workspace.update(cx, |this, cx| {
        this.sync.remote = Some("https://github.com/fc-io/my-set.git".into());
        cx.notify();
    });
    cx.run_until_parked();

    cx.update(|window, cx| window.click("menu-bar-GitHub", cx));
    cx.run_until_parked();
    assert_eq!(workspace.read_with(cx, |this, _| this.menu_bar.open), Some(Open::Menu(MenuBar::GitHub)));
    for label in ["Sync Now", super::REVEAL_LABEL, "Copy Set Folder Path"] {
        let id = gpui_kit::SharedString::from(format!("menu-item-{label}"));
        assert!(cx.update(|window, _| window.try_find(id.clone())).is_some(), "{label} in the GitHub menu");
    }

    // An item dispatches its action, as the macOS menu does, and closes
    // the dropdown.
    cx.update(|window, cx| window.click("menu-item-Copy Set Folder Path", cx));
    cx.run_until_parked();
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()));
    assert_eq!(copied.as_deref(), Some(root.to_string_lossy().as_ref()));
    assert_eq!(workspace.read_with(cx, |this, _| this.menu_bar.open), None);

    // A click a moment later, not the press that closed it: a press on a
    // title within 300 ms of its menu closing is ignored (that press
    // closed it), so a fast run would click into that window.
    workspace.update(cx, |this, _| this.menu_bar.closed = None);
    cx.update(|window, cx| window.click("menu-bar-GitHub", cx));
    cx.run_until_parked();
    assert_eq!(workspace.read_with(cx, |this, _| this.menu_bar.open), Some(Open::Menu(MenuBar::GitHub)));
    // Hovering another title while one is open opens it instead (over a
    // drawn frame: the hover hits what was drawn last).
    cx.update(|window, cx| window.render_frame(cx));
    cx.update(|window, cx| window.hover("menu-bar-File", cx));
    cx.run_until_parked();
    assert_eq!(workspace.read_with(cx, |this, _| this.menu_bar.open), Some(Open::Menu(MenuBar::File)));
    assert!(cx.update(|window, _| window.try_find("menu-item-Exit")).is_some());
    assert!(cx.update(|window, _| window.try_find("menu-item-Sync Now")).is_none());

    // Escape closes it.
    cx.update(|window, cx| window.press("escape", cx));
    cx.run_until_parked();
    assert_eq!(workspace.read_with(cx, |this, _| this.menu_bar.open), None);
}

/// The press that closes a menu by its title doesn't open it again: a
/// press on that title within 300 ms of it closing is ignored, a later one
/// opens it, and another title opens at once. Timestamps are set, so it
/// doesn't depend on how fast the test runs.
#[gpui_kit::test]
fn a_title_pressed_just_after_its_menu_closed_stays_closed(cx: &mut TestAppContext) {
    use std::time::{Duration, Instant};
    let (workspace, cx, _dir) = workspace(&["Bitterblossom"], cx);
    cx.update(|_, cx| super::bind_keys(cx));
    workspace.update(cx, |this, cx| {
        this.sync.remote = Some("https://github.com/fc-io/my-set.git".into());
        cx.notify();
    });
    cx.run_until_parked();
    let github = Open::Menu(MenuBar::GitHub);
    let open = |cx: &mut gpui_kit::VisualTestContext| workspace.read_with(cx, |this, _| this.menu_bar.open);

    // Closed just now: the press is the one that closed it. (Set a minute
    // ahead: `elapsed` is zero until then, so a slow, busy run still
    // presses within the 300 ms.)
    let just_now = Instant::now() + Duration::from_secs(60);
    workspace.update(cx, |this, _| this.menu_bar.closed = Some((github, just_now)));
    cx.update(|window, cx| window.click("menu-bar-GitHub", cx));
    cx.run_until_parked();
    assert_eq!(open(cx), None);
    // Another title isn't held back.
    cx.update(|window, cx| window.click("menu-bar-File", cx));
    cx.run_until_parked();
    assert_eq!(open(cx), Some(Open::Menu(MenuBar::File)));
    cx.update(|window, cx| window.press("escape", cx));
    cx.run_until_parked();
    // Closed a second ago: a new press opens it.
    let earlier = Instant::now().checked_sub(Duration::from_secs(1)).expect("a second ago");
    workspace.update(cx, |this, _| this.menu_bar.closed = Some((github, earlier)));
    cx.update(|window, cx| window.click("menu-bar-GitHub", cx));
    cx.run_until_parked();
    assert_eq!(open(cx), Some(github));
}

/// Play Mode is a menu of the bar, after GitHub, as on macOS: Play Mode…
/// (its start screen, with its keys), then Limited and Constructed, which
/// skip it. Alt+M opens it (Print has the P), and it folds into ☰ with
/// the others in a narrow window.
#[gpui_kit::test]
fn the_play_mode_menu_opens_play_mode_in_a_mode(cx: &mut TestAppContext) {
    use crate::workspace::drafts::Mode;
    let _library = super::drafts::tests::library();
    let (workspace, cx, _dir) = workspace(&["Bitterblossom"], cx);
    cx.update(|_, cx| super::bind_keys(cx));
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1400.), gpui_kit::px(800.)));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    assert!(cx.update(|window, _| window.try_find("menu-bar-play-mode")).is_none(), "no button any more");

    let play = Open::Menu(MenuBar::Play);
    cx.update(|window, cx| window.click("menu-bar-Play Mode", cx));
    cx.run_until_parked();
    assert_eq!(workspace.read_with(cx, |this, _| this.menu_bar.open), Some(play));
    for label in ["Play Mode…", "Limited", "Constructed"] {
        let id = gpui_kit::SharedString::from(format!("menu-item-{label}"));
        assert!(cx.update(|window, _| window.try_find(id.clone())).is_some(), "{label} in the Play Mode menu");
    }
    cx.update(|window, cx| window.click("menu-item-Constructed", cx));
    cx.run_until_parked();
    assert_eq!(workspace.read_with(cx, |this, _| this.menu_bar.open), None);
    let mode = |cx: &mut gpui_kit::VisualTestContext| {
        cx.update(|_, cx| super::drafts::play_mode(cx).and_then(|(_, view)| view.read(cx).mode()))
    };
    assert_eq!(mode(cx), Some(Mode::Constructed), "Constructed skips the start screen");

    // Alt+M opens it from the keyboard.
    workspace.update_in(cx, |this, window, cx| this.focus_handle(cx).focus(window, cx));
    workspace.update(cx, |this, _| this.menu_bar.closed = None);
    cx.simulate_keystrokes("alt-m");
    cx.run_until_parked();
    assert_eq!(workspace.read_with(cx, |this, _| this.menu_bar.open), Some(play));
    cx.update(|window, cx| window.click("menu-item-Limited", cx));
    cx.run_until_parked();
    assert_eq!(mode(cx), Some(Mode::Limited));

    // Narrow: in ☰ with the rest.
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(520.), gpui_kit::px(800.)));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    assert!(cx.update(|window, _| window.try_find("menu-bar-all")).is_some(), "the titles fold");
    assert!(cx.update(|window, _| window.try_find("menu-bar-Play Mode")).is_none());
}
