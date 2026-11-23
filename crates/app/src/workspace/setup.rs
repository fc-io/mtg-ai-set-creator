//! The setup tab ([`crate::setup`]): Help ▸ Set Up AI… and Set Up
//! GitHub…, the empty centre's welcome cards and the agent panel's "Set up
//! an AI" link open it on their page.

use gpui_kit::*;

use super::*;
use crate::setup::{SetupEvent, SetupPage, SetupView};

actions!(workspace, [SetUpAi, SetUpGitHub]);

impl Workspace {
    /// Shows the setup tab on `page`, opening it if it isn't open.
    pub fn open_setup(&mut self, page: SetupPage, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.all_items().find_map(|tab| match tab {
            TabItem::Setup(view) => Some(view.clone()),
            _ => None,
        });
        if let Some(view) = open {
            view.update(cx, |view, cx| view.set_page(page, cx));
            self.show_existing(|tab, _| matches!(tab, TabItem::Setup(_)), window, cx);
            return;
        }
        let item = self.new_setup(page, window, cx);
        self.add_tab(item, window, cx);
    }

    pub(super) fn new_setup(&mut self, page: SetupPage, window: &mut Window, cx: &mut Context<Self>) -> TabItem {
        let root = self.root(cx);
        let view = cx.new(|cx| SetupView::new(&root, page, cx));
        self._subscriptions.push(cx.subscribe_in(
            &view,
            window,
            |this, _, event: &SetupEvent, window, cx| match event {
                SetupEvent::OpenSettings => this.open_settings(window, cx),
                SetupEvent::GitHub(mode) => this.open_github_dialog(*mode, window, cx),
            },
        ));
        TabItem::Setup(view)
    }
}
