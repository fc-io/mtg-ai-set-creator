//! Deleting and renaming the set's other files: art versions, part
//! overrides, exports and the rest (cards: [`super::file_tree`]). A file
//! goes to the set's archive ([`super::archive`]), never for good, and
//! the cards that used it are fixed (`card::deleted`: `art`,
//! `printed_art`, `[parts]`), recorded with it so restoring undoes them;
//! the deletion is a commit of its own in the set's history, made in the
//! background ([`super::archive_job`]).

use std::path::{Path, PathBuf};

use card::archive::Archive;
use card::archive_fixups::{self, Change};
use card::art_match;
use card::card_parts;
use gpui_kit::*;

use super::archive::relative;
use super::archive_job::Commits;
use super::render::file_name;
use super::*;

/// Whether the tree can delete `path`: any file but `set.toml`.
pub(super) fn can_delete(root: &Path, path: &Path) -> bool {
    path.is_file() && path != root.join(files::SET_FILE)
}

/// Whether `path` is an image in the art folder or `template/cards/` (or
/// a subfolder of either), which the tree can also rename.
pub(super) fn is_art_or_part(root: &Path, path: &Path) -> bool {
    let in_folder = |folder: &Path| path.starts_with(folder);
    (in_folder(&card::folders::art_dir(root)) && art_match::has_art_extension(path))
        || (in_folder(&root.join(card_parts::PARTS_DIR)) && card_parts::has_part_extension(path))
}

impl Workspace {
    /// Moves `path` to the archive: a card through [`Self::delete_card`],
    /// any other file here.
    pub(super) fn delete_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if files::is_card_file(&path) {
            self.delete_card(path, window, cx);
        } else {
            self.delete_project_file(path, window, cx);
        }
    }

    /// Moves a file that isn't a card to the archive, fixing the cards
    /// that showed or printed it, and commits that to the history; in the
    /// background, after the archive job running ([`Self::run_archive_job`]).
    pub(super) fn delete_project_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.when_archive_free(move |this, window, cx| this.delete_project_file_now(path, window, cx), window, cx);
    }

    fn delete_project_file_now(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let Some(rel) = relative(&root, &path).filter(|_| can_delete(&root, &path)) else { return };
        self.write_all(cx);
        let texts = self.open_texts(cx);
        self.close_path(&path, window, cx);
        let work = {
            let (root, rel) = (root.clone(), rel.clone());
            move || {
                let change = Change::deleted_file(&root, &rel);
                let fixups = change.as_ref().map(|change| change.fixups(&root, &texts)).unwrap_or_default();
                // An art file's card, by the first card it changes.
                let card_name =
                    fixups.first().and_then(|fixup| card::Card::from_toml(&fixup.before).ok()).map(|card| card.name);
                Archive::new(&root).archive(&rel, card_name, fixups.clone())?;
                let unwritten = archive_fixups::write(&root, &fixups).err();
                let message = match fixups.len() {
                    0 => format!("Archive {rel}"),
                    1 => format!("Archive {rel}, update {}", fixups[0].file),
                    n => format!("Archive {rel}, update {n} cards"),
                };
                Ok(((change, fixups, unwritten), message))
            }
        };
        self.run_archive_job(
            format!("Moving {} to the archive…", file_name(&path)),
            Commits::Yes,
            work,
            move |this, result, window, cx| {
                let (change, fixups, unwritten) = match result {
                    Ok(done) => done,
                    Err(err) => {
                        this.notice = Some(format!("Couldn't delete: {err:#}").into());
                        return;
                    }
                };
                // The cards open in tabs (one edited meanwhile keeps the edit).
                this.sync_fixed_tabs(
                    &root,
                    &fixups,
                    |fixup, now| change.as_ref().and_then(|change| change.redo(fixup, now)),
                    window,
                    cx,
                );
                if rel.starts_with(card_parts::PARTS_DIR) {
                    card_render::invalidate_template(&root);
                }
                let name = file_name(&path);
                this.notice = Some(
                    match (unwritten, fixups.len()) {
                        (Some(err), _) => format!("Moved {name} to the archive, but {err:#}"),
                        (None, 0) => format!("Moved {name} to the archive"),
                        (None, 1) => format!("Moved {name} to the archive and updated 1 card"),
                        (None, n) => format!("Moved {name} to the archive and updated {n} cards"),
                    }
                    .into(),
                );
            },
            window,
            cx,
        );
    }

    /// Renames a file that isn't a card to `new_stem` plus its extension,
    /// pointing the cards whose `art` named it at the new name.
    pub(super) fn rename_project_file(
        &mut self,
        path: &Path,
        new_stem: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
        if let Err(err) = card::links::rename(path, &to) {
            self.notice = Some(format!("Couldn't rename: {err}").into());
            return;
        }
        let (Some(from_rel), Some(to_rel)) = (relative(&root, path), relative(&root, &to)) else { return };
        let mut updated = 0;
        for card in files::card_files(&root) {
            let text = match self.card_tab_for(&card, cx) {
                // Never a tab's text that isn't the file's: the file's.
                Some(tab) => match tab.read(cx).file_text(cx) {
                    Some(text) => text,
                    None => continue,
                },
                None => std::fs::read_to_string(&card).unwrap_or_default(),
            };
            let points_here =
                card::Card::from_toml(&text).ok().and_then(|card| card.art).is_some_and(|art| art.trim() == from_rel);
            if points_here {
                self.write_text(&card, &files::set_string_field(&text, "art", &to_rel), window, cx);
                updated += 1;
            }
        }
        if to_rel.starts_with(card_parts::PARTS_DIR) {
            card_render::invalidate_template(&root);
        }
        // A lore page's tab follows it to its new name.
        let reopen = card::lore::is_page(&root, &to) && self.card_tab_for(path, cx).is_some();
        self.close_path(path, window, cx);
        if reopen {
            self.open_path(to.clone(), window, cx);
        }
        self.notice = Some(
            match updated {
                0 => format!("Renamed to {}", file_name(&to)),
                n => format!("Renamed to {} and pointed {n} card(s) at it", file_name(&to)),
            }
            .into(),
        );
    }
}
