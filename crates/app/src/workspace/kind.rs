//! What a workspace is on: a set, Play Mode's Constructed or its Limited.
//! The shell (title bar, sidebar, tabs, agent, status bar) is one; where
//! they differ it asks for the kind here, never for the data one of them
//! keeps. What only a set does is behind [`Workspace::is_set_editor`], so
//! a kind that says nothing of its own never touches a set's files.

use super::Workspace;

/// The three workspaces.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WorkspaceKind {
    /// A set's editor.
    #[default]
    Set,
    /// Play Mode's Constructed, on the Play library (`constructed/`).
    Constructed,
    /// Play Mode's Limited. Nothing opens it yet: Limited is still its
    /// old view (`draft_view/`).
    Limited,
}

impl WorkspaceKind {
    #[cfg(test)]
    pub const ALL: [WorkspaceKind; 3] = [WorkspaceKind::Set, WorkspaceKind::Constructed, WorkspaceKind::Limited];

    /// Its name, above the sidebar's search and in Play Mode's title bar.
    pub fn title(self) -> &'static str {
        match self {
            WorkspaceKind::Set => "Set Creator",
            WorkspaceKind::Constructed => "Constructed",
            WorkspaceKind::Limited => "Limited",
        }
    }

    /// The key context of its root element.
    pub(super) fn key_context(self) -> &'static str {
        match self {
            WorkspaceKind::Set => "Workspace",
            WorkspaceKind::Constructed => "Workspace Constructed",
            WorkspaceKind::Limited => "Workspace Limited",
        }
    }
}

impl Workspace {
    pub(super) fn kind(&self) -> WorkspaceKind {
        self.kind
    }

    /// Whether this is a set's editor, not one of Play Mode's workspaces.
    pub(super) fn is_set_editor(&self) -> bool {
        self.kind == WorkspaceKind::Set
    }

    /// Whether this is Play Mode's Constructed.
    pub(super) fn is_constructed(&self) -> bool {
        self.kind == WorkspaceKind::Constructed
    }
}

#[cfg(test)]
#[path = "kind_tests.rs"]
mod tests;
