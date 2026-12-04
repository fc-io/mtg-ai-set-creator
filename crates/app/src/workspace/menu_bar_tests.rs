//! The in-window menu bar (`menu_bar.rs`): its titles open their
//! dropdowns, which list the same items as the macOS menus.

use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;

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

    cx.update(|window, cx| window.click("menu-bar-GitHub", cx));
    cx.run_until_parked();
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
