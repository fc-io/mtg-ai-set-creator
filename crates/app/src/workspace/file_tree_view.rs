//! The file tree as a view of its own, which the workspace draws from
//! GPUI's view cache ([`Workspace::render_file_tree`] draws it). A frame
//! that isn't about the tree, such as a key in the agent's composer,
//! reuses the tree's last frame instead of building and laying out its
//! rows again (a third of such a frame in a 400-card set).
//!
//! A cached view is drawn again only when it's notified, on a refresh of
//! the window (a focus change, a global the app refreshes for), or when
//! its bounds or text style change. Everything the tree draws is the
//! workspace's, or read through it: the workspace notifies for its own
//! changes and for those of the tabs, the card filter and the set's cards
//! (which it observes), so the tree follows every workspace notify and the
//! set's [`Project`] (its name and cards' names, which the workspace
//! doesn't observe). The rows' scrolling and hovering notify the tree
//! itself, as its elements' view. What changes while the workspace draws
//! ([`Workspace::reveal_active_tab`]) asks for the tree to be drawn again
//! once the frame is done ([`Workspace::redraw_tree`]).

use gpui_kit::*;

use super::Workspace;
use crate::project::Project;

pub(super) struct FileTreeView {
    workspace: WeakEntity<Workspace>,
    /// The set it last drew, observed: a set switched to is a new one.
    project: Option<(EntityId, Subscription)>,
    _workspace: Subscription,
}

impl FileTreeView {
    pub(super) fn new(workspace: &Entity<Workspace>, cx: &mut Context<Self>) -> Self {
        Self {
            workspace: workspace.downgrade(),
            project: None,
            _workspace: cx.observe(workspace, |_, _, cx| cx.notify()),
        }
    }

    fn observe_project(&mut self, project: &Entity<Project>, cx: &mut Context<Self>) {
        if self.project.as_ref().is_some_and(|(id, _)| *id == project.entity_id()) {
            return;
        }
        self.project = Some((project.entity_id(), cx.observe(project, |_, _, cx| cx.notify())));
    }
}

impl Render for FileTreeView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(workspace) = self.workspace.upgrade() else {
            return div().into_any_element();
        };
        let (tree, project) =
            workspace.update(cx, |this, cx| (this.render_tree_panel(cx).into_any_element(), this.project.clone()));
        self.observe_project(&project, cx);
        tree
    }
}
