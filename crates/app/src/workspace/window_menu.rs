//! The Window and Help menus' commands, and GitHub ▸ Sign Out: macOS's
//! standard Minimize, Zoom and Bring All to Front, and links to the docs.

use gpui_kit::*;

use super::Workspace;

actions!(workspace, [MinimizeWindow, ZoomWindow, BringAllToFront, OpenDocs, OpenShortcutsDoc, SignOutOfGitHub]);

const DOCS: &str = "https://github.com/fc-io/mtg-ai-set-creator/blob/main/docs/README.md";
const SHORTCUTS: &str = "https://github.com/fc-io/mtg-ai-set-creator/blob/main/docs/shortcuts.md";

/// The handlers that need no window, for every window (`main`).
pub fn init(cx: &mut App) {
    cx.on_action(|_: &BringAllToFront, cx| cx.activate(true));
    cx.on_action(|_: &OpenDocs, cx| cx.open_url(DOCS));
    cx.on_action(|_: &OpenShortcutsDoc, cx| cx.open_url(SHORTCUTS));
    cx.on_action(|_: &SignOutOfGitHub, cx| crate::github::account::sign_out(cx));
}

impl Workspace {
    /// Minimize and Zoom, on the workspace's root element.
    pub(super) fn window_actions(&self, root: Stateful<Div>, _: &mut Context<Self>) -> Stateful<Div> {
        root.on_action(|_: &MinimizeWindow, window, _| window.minimize_window())
            .on_action(|_: &ZoomWindow, window, _| window.zoom_window())
    }
}
