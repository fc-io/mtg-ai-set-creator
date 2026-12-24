//! Carrying out a card's right-click menu in Cards
//! ([`crate::cards_view::CardAction`]), with the same code as the file
//! tree's menu and the card tab's commands.

use std::path::{Path, PathBuf};

use gpui_kit::*;

use super::Workspace;
use super::pane_group::SplitDirection;
use crate::cards_view::CardAction;

impl Workspace {
    pub(super) fn overview_card_action(
        &mut self,
        action: CardAction,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            CardAction::Open => self.open_path(path, window, cx),
            CardAction::OpenInNewTab => self.open_in_new_tab(path, window, cx),
            CardAction::Duplicate => self.duplicate_card(path, window, cx),
            CardAction::Rename => self.reveal_and_rename(path, window, cx),
            CardAction::Flag => self.flag_for_review(vec![path], window, cx),
            CardAction::ClearFlag => self.set_flags(&[path], None, window, cx),
            CardAction::ExportImage => self.export_card_image(path, window, cx),
            CardAction::Archive => self.delete_card(path, window, cx),
        }
    }

    /// A new tab on `path` in the background, as a browser's: the active
    /// tab (the overview) stays active and keeps the keys and its scroll.
    /// It goes in the active pane, even when another pane shows the card,
    /// after the tabs opened this way before it
    /// ([`Self::add_background_tab`]). The active pane showing it already
    /// gets a split to its right with the new tab, as one pane holds one
    /// tab per file; the active pane stays active.
    pub(super) fn open_in_new_tab(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let in_active = self.pane().position(|tab| tab.path(cx) == path).is_some();
        let Some(item) = self.new_file_item(path.clone(), window, cx) else {
            // A single-instance tab (Drafts) can only be shown where it is.
            if self.show_existing(|tab, cx| tab.path(cx) == path, window, cx) {
                return;
            }
            self.notice = Some(format!("Can't open {} here", path.display()).into());
            cx.notify();
            return;
        };
        let pane = if in_active {
            let new = self.new_pane();
            self.center.split(self.active_pane, new, SplitDirection::Right);
            new
        } else {
            self.active_pane
        };
        self.add_background_tab(pane, item, cx);
    }

    /// Opens the file tree on the card's row (its folders expanded) and
    /// starts renaming it there, as the card tab's Rename does.
    fn reveal_and_rename(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let mut dir: Option<&Path> = path.parent();
        while let Some(folder) = dir.filter(|folder| folder.starts_with(&root) && *folder != root) {
            self.expanded.insert(folder.to_path_buf());
            dir = folder.parent();
        }
        self.left_open = true;
        self.refresh_entries_from(cx);
        self.start_rename(path, window, cx);
    }
}
