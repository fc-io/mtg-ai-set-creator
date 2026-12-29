//! The Window and Help menus' commands, App ▸ About and GitHub ▸ Sign Out:
//! macOS's standard Minimize, Zoom and Bring All to Front, links to the
//! docs, and what the build is ([`crate::about_dialog`]).

use gpui_kit::*;

use super::{TabItem, Workspace, WorkspaceKind};
use crate::about_dialog::{AboutDialog, AboutEvent};
use crate::shortcuts::{self, Part};

actions!(workspace, [MinimizeWindow, ZoomWindow, BringAllToFront, OpenDocs, OpenShortcuts, SignOutOfGitHub, ShowAbout]);

pub const DOCS_URL: &str = "https://github.com/fc-io/mtg-ai-set-creator/blob/main/docs/README.md";

/// The handlers that need no window, for every window (`main`).
pub fn init(cx: &mut App) {
    cx.on_action(|_: &BringAllToFront, cx| cx.activate(true));
    cx.on_action(|_: &OpenDocs, cx| cx.open_url(DOCS_URL));
    // Where no window says which section is its own.
    cx.on_action(|_: &OpenShortcuts, cx| shortcuts::open(Part::Common, cx));
    cx.on_action(|_: &SignOutOfGitHub, cx| crate::github::account::sign_out(cx));
}

impl Workspace {
    /// Where Help ▸ Keyboard Shortcuts opens: Constructed's games are tabs
    /// of its workspace, so there the active tab decides.
    fn shortcuts_part(&self) -> Part {
        match self.active_item() {
            Some(TabItem::Games(_)) => Part::Gameplay,
            _ => match self.kind() {
                WorkspaceKind::Set => Part::SetCreation,
                WorkspaceKind::Constructed => Part::Constructed,
                WorkspaceKind::Limited => Part::Limited,
            },
        }
    }

    /// Minimize, Zoom, Keyboard Shortcuts and About, on the workspace's root element.
    pub(super) fn window_actions(&self, root: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        root.on_action(cx.listener(|this, _: &OpenShortcuts, _, cx| shortcuts::open(this.shortcuts_part(), cx)))
            .on_action(|_: &MinimizeWindow, window, _| window.minimize_window())
            .on_action(|_: &ZoomWindow, window, _| window.zoom_window())
            .on_action(cx.listener(|this, _: &ShowAbout, window, cx| this.show_about(window, cx)))
    }

    /// Shows About over the window, with what the build is now.
    pub(super) fn show_about(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.switcher = None;
        self.palette = None;
        let updates = crate::updates::describe(cx);
        let dialog = cx.new(|cx| AboutDialog::new(crate::build_info::current(), updates, cx));
        self._subscriptions.push(cx.subscribe_in(
            &dialog,
            window,
            |this, _, event: &AboutEvent, window, cx| match event {
                AboutEvent::Dismiss => this.close_about(window, cx),
                AboutEvent::OpenLicenses => {
                    this.close_about(window, cx);
                    this.open_licenses(window, cx);
                }
            },
        ));
        dialog.update(cx, |dialog, cx| dialog.focus_handle(cx).focus(window, cx));
        self.about = Some(dialog);
        cx.notify();
    }

    fn close_about(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.about = None;
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    /// About centered over a dimmed window; a click outside closes it.
    pub(super) fn render_about(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let dialog = self.about.clone()?;
        Some(
            div()
                .id("about-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(hsla(0., 0., 0., 0.4))
                .occlude()
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| this.close_about(window, cx)))
                .child(div().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(dialog)),
        )
    }
}
