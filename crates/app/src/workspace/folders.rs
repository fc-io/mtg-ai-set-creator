//! "Set: Rename Folders to card/ and card art/": moves a set made before
//! the rename from `cards/` and `art/` to the new folder names
//! (`card::folders`), its cards' art paths, open tabs and tree with it.

use gpui_kit::*;

use super::Workspace;

actions!(workspace, [RenameLegacyFolders]);

impl Workspace {
    /// Whether the set still has `cards/` or `art/` where the new names are
    /// free, so the command applies.
    pub(super) fn has_legacy_folders(&self, cx: &App) -> bool {
        card::folders::has_legacy_folders(&self.root(cx))
    }

    pub(super) fn rename_legacy_folders(
        &mut self,
        _: &RenameLegacyFolders,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root = self.root(cx);
        if !card::folders::has_legacy_folders(&root) {
            self.notice = Some("This set already uses card/ and card art/".into());
            cx.notify();
            return;
        }
        // Edits are written and the tabs remembered before the files move;
        // the tabs close so nothing writes to the old paths.
        self.write_all(cx);
        self.save_session(cx);
        self.commit_history_now(None);
        self.tabs.clear();
        self.active = 0;
        let notice = match card::folders::rename_legacy_folders(&root) {
            Ok(renames) => {
                super::session::rename_folders(&root, &renames);
                let done: Vec<String> = renames.iter().map(|(from, to)| format!("{from}/ → {to}/")).collect();
                format!("Renamed {}", done.join(", "))
            }
            Err(err) => format!("Couldn't rename the folders: {err}"),
        };
        self.commit_history_now(Some("Rename folders to card/ and card art/"));
        self.open_project(root, window, cx);
        self.notice = Some(notice.into());
        cx.notify();
    }
}
