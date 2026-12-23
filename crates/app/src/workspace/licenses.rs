//! The Open Source Licences tab ([`crate::licenses_view`]): Help ▸ Open
//! Source Licenses, the palette and About's Licenses link open it.

use gpui_kit::*;

use super::*;
use crate::licenses_view::LicensesView;

actions!(workspace, [OpenLicenses]);

impl Workspace {
    /// Shows the Open Source Licences tab, opening it if it isn't open.
    pub(super) fn open_licenses(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.all_items().any(|tab| matches!(tab, TabItem::Licenses(_))) {
            self.show_existing(|tab, _| matches!(tab, TabItem::Licenses(_)), window, cx);
            return;
        }
        let item = self.new_licenses(cx);
        self.add_tab(item, window, cx);
    }

    pub(super) fn new_licenses(&mut self, cx: &mut Context<Self>) -> TabItem {
        let root = self.root(cx);
        TabItem::Licenses(cx.new(|_| LicensesView::new(&root)))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use gpui_kit::{AppContext as _, TestAppContext, VisualTestContext};

    use super::{OpenLicenses, TabItem, Workspace};
    use crate::agent::AgentBackend;

    #[gpui_kit::test]
    fn help_open_source_licenses_opens_one_tab_with_the_credits(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        std::fs::write(root.join("set.toml"), "name = \"Test\"\ncode = \"TST\"\n").unwrap();
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::init(cx);
        });
        let mut workspace = None;
        let window = cx.add_window(|window, cx| {
            let backend: Arc<dyn AgentBackend> = Arc::new(crate::agent::stub::StubBackend);
            let view = cx.new(|cx| {
                let mut this = Workspace::new(root.clone(), backend, window, cx);
                this._watcher = None;
                this._watch_task = None;
                this
            });
            workspace = Some(view.clone());
            gpui_kit::base::Root::new(view, window, cx)
        });
        let workspace = workspace.unwrap();
        let cx = VisualTestContext::from_window(window.into(), cx).into_mut();
        cx.run_until_parked();

        let licenses = |workspace: &Workspace| {
            workspace.all_items().filter(|tab| matches!(tab, TabItem::Licenses(_))).cloned().collect::<Vec<_>>()
        };
        for _ in 0..2 {
            cx.dispatch_action(OpenLicenses);
            cx.run_until_parked();
        }
        let tabs = workspace.read_with(cx, |this, _| licenses(this));
        assert_eq!(tabs.len(), 1, "a second Open Source Licences shows the open tab");
        let TabItem::Licenses(view) = &tabs[0] else { unreachable!() };
        let (path, blocks) = view.read_with(cx, |view, _| (view.path().to_path_buf(), view.blocks().len()));
        assert!(path.ends_with(crate::licenses_view::TAB_FILE));
        assert!(blocks > 500, "{blocks} blocks");
    }
}
