//! Folders in the file tree: New Folder… (on any folder of the set, and
//! the card folder's "+" menu), renaming, moving and archiving a folder,
//! and dragging files and folders between folders. A file or folder moves
//! only within its own content folder ([`card::moves::destination`]); the
//! references to what moved follow ([`card::moves::fixups`]), each move is
//! one history commit, so the Timeline undoes it.

use std::path::{Path, PathBuf};
use std::time::Duration;

use card::archive::Archive;
use card::archive_fixups::Change;
use card::play::How;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::archive::relative;
use super::archive_job::Commits;
use super::constructed::copy_held;
use super::render::file_name;
use super::*;
use crate::theme;

/// How long a dragged row waits over a closed folder before it opens.
pub(super) const OPEN_AFTER: Duration = Duration::from_millis(600);

/// A file or folder being dragged in the tree.
#[derive(Clone)]
pub(super) struct DraggedPath {
    pub path: PathBuf,
    /// What its row is called: a file's name, a deck's own.
    pub name: String,
    pub is_dir: bool,
    /// A deck or a folder of them in the Play library, which a held key
    /// copies ([`copy_held`]); a set's files only move.
    pub in_library: bool,
    /// Where the row was grabbed, so the ghost shows beside the pointer.
    pub offset: Point<Pixels>,
}

impl Render for DraggedPath {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let copies = self.in_library && copy_held(window);
        // Drawn at the row's place: moved to just right of the pointer.
        div().pl(self.offset.x + px(14.)).pt(self.offset.y + px(4.)).child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .px_2()
                .py_0p5()
                .rounded(px(4.))
                .bg(colors.tab_active_background)
                .border_1()
                .border_color(colors.border_focused)
                .text_size(theme::TEXT_UI_SIZE)
                .text_color(colors.text)
                .when(copies, |el| {
                    el.child(
                        div()
                            .debug_selector(|| "drag-copies".into())
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(14.))
                            .rounded_full()
                            .bg(colors.text_accent)
                            .text_color(colors.panel_background)
                            .font_weight(FontWeight::BOLD)
                            .child("+"),
                    )
                })
                .child(format!("{}{}", self.name, if self.is_dir { "/" } else { "" })),
        )
    }
}

/// The folder a drop on the row at `path` goes into: the folder itself,
/// or a file's folder.
pub(super) fn drop_folder(path: &Path, is_dir: bool) -> PathBuf {
    if is_dir { path.to_path_buf() } else { path.parent().map(Path::to_path_buf).unwrap_or_default() }
}

/// Esc during a drag lets go without dropping. An interceptor, since the
/// focused element's Esc binding (the tree's: back to the editor) would
/// take the key first.
pub(super) fn esc_cancels_drag(cx: &mut App) -> Subscription {
    cx.intercept_keystrokes(|event, window, cx| {
        if event.keystroke.key == "escape" && cx.stop_active_drag(window) {
            cx.stop_propagation();
        }
    })
}

/// Whether `path` is one of the set's top-level folders (`card/`,
/// `lore/`…), which don't move, rename or go to the archive.
pub(super) fn is_top_folder(root: &Path, path: &Path) -> bool {
    path.parent() == Some(root) || path == root.join(card::card_parts::PARTS_DIR)
}

/// Pressing or letting go of the key that makes a drag copy shows at once,
/// the pointer still.
pub(super) fn drag_follows_keys(root: Stateful<Div>) -> Stateful<Div> {
    root.on_modifiers_changed(|_, window, cx| {
        if cx.has_active_drag() {
            window.refresh();
        }
    })
}

impl Workspace {
    /// A dragged row is over the row at `path`: that row's folder is the
    /// drop target, highlighted; a closed folder opens after a moment.
    pub(super) fn drag_over_row(&mut self, path: &Path, is_dir: bool, cx: &mut Context<Self>) {
        let target = drop_folder(path, is_dir);
        if self.drop_target.as_deref() == Some(target.as_path()) {
            return;
        }
        self.drop_target = Some(target.clone());
        if is_dir && !self.expanded.contains(&target) {
            self.open_on_hover = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(OPEN_AFTER).await;
                this.update(cx, |this, cx| {
                    if this.drop_target.as_ref() == Some(&target) && cx.has_active_drag() {
                        this.expanded.insert(target);
                        this.refresh_tree_rows(cx);
                        cx.notify();
                    }
                })
                .ok();
            }));
        } else {
            self.open_on_hover = None;
        }
        cx.notify();
    }

    /// The drag ended or left the tree.
    pub(super) fn clear_drop_target(&mut self, cx: &mut Context<Self>) {
        if self.drop_target.take().is_some() {
            self.open_on_hover = None;
            cx.notify();
        }
    }

    /// `dragged` dropped on the row at `path`.
    pub(super) fn drop_on_row(
        &mut self,
        dragged: &DraggedPath,
        path: &Path,
        is_dir: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.clear_drop_target(cx);
        match self.kind() {
            WorkspaceKind::Set => {}
            WorkspaceKind::Constructed => {
                let how = if copy_held(window) { How::Copy } else { How::Move };
                return self.drop_library_row(&dragged.path, path, how, window, cx);
            }
            WorkspaceKind::Limited => return,
        }
        self.move_into(dragged.path.clone(), drop_folder(path, is_dir), window, cx);
    }

    /// Moves `from` (a file or folder) into the folder `into`, if it may go
    /// there; else says why.
    pub(super) fn move_into(&mut self, from: PathBuf, into: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        match card::moves::destination(&root, &from, &into) {
            Ok(to) => self.relocate(from, to, "Move", window, cx),
            Err(message) if message.is_empty() => {}
            Err(message) => {
                self.notice = Some(message.into());
                cx.notify();
            }
        }
    }

    /// Moves or renames `from` to `to` (`verb`: "Move", "Rename"), then
    /// points tabs, the tree and every reference at the new place; one
    /// history commit.
    pub(super) fn relocate(
        &mut self,
        from: PathBuf,
        to: PathBuf,
        verb: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root = self.root(cx);
        self.write_all(cx);
        self.commit_history_now(None);
        let before = card::card_ids::ids(&root);
        if let Err(err) = card::moves::move_path(&from, &to) {
            self.notice = Some(format!("Couldn't {}: {err}", verb.to_lowercase()).into());
            cx.notify();
            return;
        }
        let moves = [(from.clone(), to.clone())];
        // Open tabs, the open folders and the selection follow.
        for tab in self.all_items() {
            if let TabItem::Card(tab) = tab {
                let path = tab.read(cx).path().to_path_buf();
                let moved = card::card_ids::moved_path(&path, &moves);
                if moved != path {
                    tab.update(cx, |tab, _| tab.set_path(moved));
                }
            }
        }
        self.expanded = self.expanded.iter().map(|path| card::card_ids::moved_path(path, &moves)).collect();
        self.expanded.insert(to.parent().map(Path::to_path_buf).unwrap_or_default());
        self.tree_selected = Some(to.clone());
        let fixups = card::moves::fixups(&root, &moves, &before, &|path| self.current_text(path, cx));
        for (path, text) in &fixups.texts {
            self.write_text(path, text, window, cx);
        }
        // Review threads follow the card ids that changed.
        card::reviews::follow_ids(&root, &fixups.card_ids);
        if to.starts_with(root.join(card::card_parts::PARTS_DIR)) {
            card_render::invalidate_template(&root);
        }
        let (from_rel, to_rel) = (relative(&root, &from).unwrap_or_default(), relative(&root, &to).unwrap_or_default());
        let fixed = fixups.texts.len();
        self.notice = Some(match fixed {
            0 => format!("{verb}d {from_rel} to {to_rel}").into(),
            n => format!("{verb}d {from_rel} to {to_rel}, updating {n} file{}", if n == 1 { "" } else { "s" }).into(),
        });
        self.save_session(cx);
        self.commit_history(Some(format!("{verb} {from_rel} to {to_rel}")), cx);
        self.refresh_entries_from(cx);
        cx.notify();
    }

    /// New Folder… in `parent`: makes "New Folder" there and shows its
    /// name to edit.
    pub(super) fn new_folder(&mut self, parent: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        match self.kind() {
            WorkspaceKind::Set => {}
            WorkspaceKind::Constructed => {
                let result = self.new_folder_of_decks(&parent, window, cx);
                return self.say_error(result, cx);
            }
            WorkspaceKind::Limited => return,
        }
        let path = card::moves::free_folder(&parent, "New Folder");
        if let Err(err) = card::links::create_dir_all(&path) {
            self.notice = Some(format!("Couldn't make a folder: {err}").into());
            cx.notify();
            return;
        }
        self.expanded.insert(parent);
        self.save_session(cx);
        self.refresh_entries_from(cx);
        self.start_rename(path, window, cx);
    }

    /// Renames the folder at `path` to `name` (in the same folder), the
    /// references to what's in it following.
    pub(super) fn rename_folder(&mut self, path: &Path, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let name = name.trim();
        if !card::moves::valid_folder_name(name) {
            self.notice = Some(format!("“{name}” isn't a folder name").into());
            return;
        }
        let to = path.with_file_name(name);
        if to == path {
            return;
        }
        if to.exists() {
            self.notice = Some(format!("Couldn't rename: {name} already exists").into());
            return;
        }
        self.relocate(path.to_path_buf(), to, "Rename", window, cx);
    }

    /// Moves a folder to the archive, its files as one entry (restoring
    /// brings them all back); asks first when it holds files. The cards in
    /// it leave the print runs, as an archived card does.
    pub(super) fn archive_folder(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let library = match self.kind() {
            WorkspaceKind::Set => false,
            WorkspaceKind::Constructed => true,
            WorkspaceKind::Limited => return,
        };
        if !library && is_top_folder(&root, &path) {
            return;
        }
        let files = card::folders::files_under(&path);
        if files.is_empty() {
            return match library {
                true => self.archive_folder_of_decks(&path, window, cx),
                false => self.remove_folder(&path, cx),
            };
        }
        let detail = format!(
            "Goes to the archive as one entry: {} file{}.\n\nRestoring it from Set ▸ Archive… brings them all back.",
            files.len(),
            if files.len() == 1 { "" } else { "s" }
        );
        let detail = if library { detail.replace("Set ▸", "Decks ▸") } else { detail };
        let answer = window.prompt(
            PromptLevel::Info,
            &format!("Move {}/ to the archive?", file_name(&path)),
            Some(&detail),
            &["Move to Archive", "Cancel"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if answer.await.ok() == Some(0) {
                this.update_in(cx, |this, window, cx| match library {
                    true => this.archive_folder_of_decks(&path, window, cx),
                    false => this.archive_folder_now(path, files, window, cx),
                })
                .ok();
            }
        })
        .detach();
    }

    fn archive_folder_now(&mut self, path: PathBuf, files: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        self.when_archive_free(move |this, window, cx| this.archive_folder_job(path, files, window, cx), window, cx);
    }

    /// [`Self::archive_folder_now`] in the background ([`Self::run_archive_job`]).
    fn archive_folder_job(&mut self, path: PathBuf, files: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        self.write_all(cx);
        let root = self.root(cx);
        let rels: Vec<String> = files.iter().filter_map(|file| relative(&root, file)).collect();
        let Some((first, rest)) = rels.split_first().map(|(first, rest)| (first.clone(), rest.to_vec())) else {
            return;
        };
        let texts = self.open_texts(cx);
        for file in &files {
            self.close_path(file, window, cx);
        }
        let rel = relative(&root, &path).unwrap_or_default();
        let work = {
            let (root, path, rel) = (root.clone(), path.clone(), rel.clone());
            move || {
                // The runs as they'd be without the folder's cards, so
                // restoring puts them back.
                let ids: Vec<String> = card::card_ids::ids(&root)
                    .into_iter()
                    .filter(|card| card.path.starts_with(&path))
                    .map(|card| card.id)
                    .collect();
                let change = Change::RemoveCards(ids);
                let fixups = change.fixups(&root, &texts);
                Archive::new(&root).archive_with(&first, rest, None, fixups.clone())?;
                let unwritten = card::archive_fixups::write(&root, &fixups).err();
                Ok(((change, fixups, unwritten), format!("Archive {rel}/")))
            }
        };
        self.run_archive_job(
            format!("Moving {rel}/ to the archive…"),
            Commits::Yes,
            work,
            move |this, result, window, cx| {
                let (change, fixups, unwritten) = match result {
                    Ok(done) => done,
                    Err(err) => {
                        this.notice = Some(format!("Couldn't archive: {err:#}").into());
                        return;
                    }
                };
                this.sync_fixed_tabs(&root, &fixups, |fixup, now| change.redo(fixup, now), window, cx);
                if path.starts_with(root.join(card::card_parts::PARTS_DIR)) {
                    card_render::invalidate_template(&root);
                }
                this.remove_folder(&path, cx);
                this.notice = Some(match unwritten {
                    Some(err) => format!("Moved {rel}/ to the archive, but {err:#}").into(),
                    None => format!("Moved {rel}/ to the archive (Set ▸ Archive…)").into(),
                });
            },
            window,
            cx,
        );
    }

    /// Removes a folder with no files left in it (hidden ones such as
    /// `.DS_Store` aside).
    fn remove_folder(&mut self, path: &Path, cx: &mut Context<Self>) {
        if card::folders::files_under(path).is_empty() {
            if let Err(err) = card::links::remove_dir_all(path) {
                self.notice = Some(format!("Couldn't remove {}: {err}", file_name(path)).into());
            }
            self.expanded.remove(path);
        }
        self.refresh_entries_soon(cx);
        cx.notify();
    }
}
