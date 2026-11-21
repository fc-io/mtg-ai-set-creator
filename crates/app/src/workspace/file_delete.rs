//! Deleting and renaming the set's other files: art versions, part
//! overrides, exports and the rest (cards: [`super::file_tree`]). A file
//! goes to the Trash, never for good, and the cards that used it are
//! fixed first (`card::deleted`: `art`, `printed_art`, `[parts]`); the
//! deletion is a commit of its own in the set's history, so it shows in
//! History and the cards can be restored.

use std::path::{Path, PathBuf};

use card::art_match;
use card::card_parts::{self, PartIndex};
use card::deleted;
use gpui_kit::*;

use super::file_tree::move_to_trash;
use super::render::file_name;
use super::*;

/// The path relative to the project, with `/`.
fn relative(root: &Path, path: &Path) -> Option<String> {
    Some(path.strip_prefix(root).ok()?.to_string_lossy().replace('\\', "/"))
}

/// Whether the tree can delete `path`: any file but `set.toml`.
pub(super) fn can_delete(root: &Path, path: &Path) -> bool {
    path.is_file() && path != root.join(files::SET_FILE)
}

/// Whether `path` is an image directly in `art/` or `template/cards/`,
/// which the tree can also rename.
pub(super) fn is_art_or_part(root: &Path, path: &Path) -> bool {
    let in_folder = |folder: &str| path.parent() == Some(root.join(folder).as_path());
    (in_folder(files::ART_DIR) && art_match::has_art_extension(path))
        || (in_folder(card_parts::PARTS_DIR) && card_parts::has_part_extension(path))
}

impl Workspace {
    /// Moves `path` to the Trash: a card through [`Self::delete_card`],
    /// any other file here.
    pub(super) fn delete_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if files::is_card_file(&path) {
            self.delete_card(path, window, cx);
        } else {
            self.delete_project_file(path, window, cx);
        }
    }

    /// The card files' texts as they would be after `rel` goes: each card
    /// that changes, with its new text.
    fn cards_after_delete(&self, root: &Path, rel: &str, cx: &App) -> Vec<(PathBuf, String)> {
        let is_art = rel.starts_with(&format!("{}/", files::ART_DIR));
        let is_part = rel.starts_with(&format!("{}/", card_parts::PARTS_DIR));
        if !is_art && !is_part {
            return Vec::new();
        }
        let parts = is_part.then(|| PartIndex::scan(root));
        files::card_files(root)
            .into_iter()
            .filter_map(|path| {
                let text = match self.card_tab_for(&path, cx) {
                    Some(tab) => tab.read(cx).text(cx).to_string(),
                    None => std::fs::read_to_string(&path).ok()?,
                };
                let after = match &parts {
                    Some(index) => deleted::part_deleted_text(index, &text, rel),
                    None => deleted::art_deleted_text(root, &text, rel),
                };
                Some((path, after.ok()??))
            })
            .collect()
    }

    /// Moves a file that isn't a card to the Trash, fixing the cards that
    /// showed or printed it, and commits that to the history.
    pub(super) fn delete_project_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let Some(rel) = relative(&root, &path).filter(|_| can_delete(&root, &path)) else { return };
        self.write_all(cx);
        self.commit_history_now(None);
        let fixes = self.cards_after_delete(&root, &rel, cx);
        while let Some(ix) = self.tabs.iter().position(|tab| tab.path(cx) == path.as_path()) {
            self.close_tab(ix, window, cx);
        }
        if let Err(err) = move_to_trash(&path) {
            self.notice = Some(format!("Couldn't delete: {err}").into());
            cx.notify();
            return;
        }
        for (card, text) in &fixes {
            self.write_text(card, text, window, cx);
        }
        if rel.starts_with(card_parts::PARTS_DIR) {
            card_render::invalidate_template(&root);
        }
        for tab in &self.tabs {
            if let TabItem::Card(tab) = tab {
                tab.update(cx, |tab, cx| tab.refresh_art_versions(cx));
            }
        }
        let message = match fixes.len() {
            0 => format!("Delete {rel}"),
            1 => format!("Delete {rel}, update {}", relative(&root, &fixes[0].0).unwrap_or_default()),
            n => format!("Delete {rel}, update {n} cards"),
        };
        self.commit_history(Some(message), cx);
        self.notice = Some(match fixes.len() {
            0 => format!("Moved {} to the Trash", file_name(&path)),
            1 => format!("Moved {} to the Trash and updated 1 card", file_name(&path)),
            n => format!("Moved {} to the Trash and updated {n} cards", file_name(&path)),
        }
        .into());
        self.refresh_entries_from(cx);
        cx.notify();
    }

    /// Renames a file that isn't a card to `new_stem` plus its extension,
    /// pointing the cards whose `art` named it at the new name.
    pub(super) fn rename_project_file(&mut self, path: &Path, new_stem: &str, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let ext = path.extension().map(|ext| format!(".{}", ext.to_string_lossy())).unwrap_or_default();
        let stem = new_stem.trim();
        let stem = stem.strip_suffix(ext.as_str()).unwrap_or(stem);
        if stem.is_empty() || stem.contains('/') {
            return;
        }
        let to = path.with_file_name(format!("{stem}{ext}"));
        if to == path {
            return;
        }
        if to.exists() {
            self.notice = Some(format!("Couldn't rename: {} already exists", file_name(&to)).into());
            return;
        }
        self.write_all(cx);
        if let Err(err) = std::fs::rename(path, &to) {
            self.notice = Some(format!("Couldn't rename: {err}").into());
            return;
        }
        let (Some(from_rel), Some(to_rel)) = (relative(&root, path), relative(&root, &to)) else { return };
        let mut updated = 0;
        for card in files::card_files(&root) {
            let text = match self.card_tab_for(&card, cx) {
                Some(tab) => tab.read(cx).text(cx).to_string(),
                None => std::fs::read_to_string(&card).unwrap_or_default(),
            };
            let points_here = card::Card::from_toml(&text)
                .ok()
                .and_then(|card| card.art)
                .is_some_and(|art| art.trim() == from_rel);
            if points_here {
                self.write_text(&card, &files::set_string_field(&text, "art", &to_rel), window, cx);
                updated += 1;
            }
        }
        if to_rel.starts_with(card_parts::PARTS_DIR) {
            card_render::invalidate_template(&root);
        }
        while let Some(ix) = self.tabs.iter().position(|tab| tab.path(cx) == path) {
            self.close_tab(ix, window, cx);
        }
        self.notice = Some(match updated {
            0 => format!("Renamed to {}", file_name(&to)),
            n => format!("Renamed to {} and pointed {n} card(s) at it", file_name(&to)),
        }
        .into());
    }
}
