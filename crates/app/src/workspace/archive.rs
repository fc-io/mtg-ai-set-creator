//! The set's archive (`card::archive`, `<set>/.mtg/archive/`): every
//! delete in the app moves the file there instead of the macOS Trash,
//! with the card fix-ups it caused, and the Archive tab
//! ([`crate::archive_view`]) restores it, undoing them. Archiving and
//! restoring are commits of their own in the set's history. "Delete for
//! Good" and "Empty Archive…" move entries to the macOS Trash.

use std::path::{Path, PathBuf};

use card::archive::{Archive, Fixup};
use card::card_parts;
use gpui_kit::*;

use super::file_tree::move_to_trash;
use super::*;
use crate::archive_view::{ArchiveEvent, ArchiveView};

actions!(workspace, [OpenArchive]);

/// The path relative to the project, with `/`.
pub(super) fn relative(root: &Path, path: &Path) -> Option<String> {
    Some(path.strip_prefix(root).ok()?.to_string_lossy().replace('\\', "/"))
}

impl Workspace {
    /// A set file's text as it is now: its tab's, else the file's.
    pub(super) fn current_text(&self, path: &Path, cx: &App) -> Option<String> {
        match self.card_tab_for(path, cx) {
            Some(tab) => Some(tab.read(cx).text(cx)),
            None => std::fs::read_to_string(path).ok(),
        }
    }

    /// Moves `path` into the archive with the fix-ups the deletion makes
    /// (written by the caller, after). Closes its tabs.
    pub(super) fn archive_path(
        &mut self,
        path: &Path,
        card: Option<String>,
        fixups: Vec<Fixup>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<card::archive::Entry> {
        self.archive_path_with(path, Vec::new(), card, fixups, window, cx)
    }

    /// [`Self::archive_path`] with more files in the same entry (a card's
    /// art and part files, relative to the set).
    pub(super) fn archive_path_with(
        &mut self,
        path: &Path,
        with: Vec<String>,
        card: Option<String>,
        fixups: Vec<Fixup>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<card::archive::Entry> {
        let root = self.root(cx);
        let rel = relative(&root, path).ok_or_else(|| anyhow::anyhow!("{} isn't in the set", path.display()))?;
        self.close_path(path, window, cx);
        let entry = Archive::new(&root).archive_with(&rel, with, card, fixups)?;
        self.reload_archive_view(cx);
        Ok(entry)
    }

    pub(super) fn reload_archive_view(&mut self, cx: &mut Context<Self>) {
        self.archive_count = Archive::new(&self.root(cx)).list().len();
        for tab in self.all_items() {
            if let TabItem::Archive(view) = tab {
                view.update(cx, |view, cx| view.reload(cx));
            }
        }
    }

    /// Shows the Archive tab, opening it if it isn't open.
    pub(super) fn open_archive(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.show_existing(|tab, _| matches!(tab, TabItem::Archive(_)), window, cx) {
            self.reload_archive_view(cx);
            return;
        }
        let item = self.new_archive(window, cx);
        self.add_tab(item, window, cx);
    }

    pub(super) fn new_archive(&mut self, window: &mut Window, cx: &mut Context<Self>) -> TabItem {
        let view = cx.new(|cx| ArchiveView::new(self.project.clone(), cx));
        self._subscriptions.push(cx.subscribe_in(
            &view,
            window,
            |this, _, event: &ArchiveEvent, window, cx| match event {
                ArchiveEvent::Restore { id, open } => this.restore_archived(id, *open, window, cx),
                ArchiveEvent::DeleteForGood(id) => this.delete_archived(id, cx),
                ArchiveEvent::Empty => this.empty_archive(window, cx),
            },
        ));
        TabItem::Archive(view)
    }

    /// Puts entry `id` back at its path (or the next free `name-N`), undoes
    /// its card fix-ups where they still apply, and commits that.
    pub(super) fn restore_archived(&mut self, id: &str, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let archive = Archive::new(&root);
        let Some(entry) = archive.entry(id) else {
            self.notice = Some("That item isn't in the archive any more".into());
            self.reload_archive_view(cx);
            cx.notify();
            return;
        };
        self.write_all(cx);
        self.commit_history_now(None);
        let plan = archive.plan_restore(&entry, |file| self.current_text(&root.join(file), cx));
        let path = match archive.finish_restore(&plan) {
            Ok(path) => path,
            Err(err) => {
                self.notice = Some(format!("Couldn't restore {}: {err:#}", entry.original).into());
                cx.notify();
                return;
            }
        };
        for (file, text) in &plan.fixes {
            self.write_text(&root.join(file), text, window, cx);
        }
        if plan.target.starts_with(card_parts::PARTS_DIR)
            || plan.with.iter().any(|(_, target)| target.starts_with(card_parts::PARTS_DIR))
        {
            card_render::invalidate_template(&root);
        }
        for tab in self.all_items() {
            if let TabItem::Card(tab) = tab {
                tab.update(cx, |tab, cx| tab.refresh_art_versions(cx));
            }
        }
        let mut renamed = plan.renamed(&entry).then(|| format!(" as {}", plan.target)).unwrap_or_default();
        if !plan.with.is_empty() {
            let with: Vec<String> = plan.with.iter().map(|(_, target)| target.clone()).collect();
            renamed = format!("{renamed} with {}", card::card_bundle::describe_files(&with));
        }
        self.commit_history(Some(format!("Restore {}{renamed} from the archive", entry.original)), cx);
        self.notice = Some(
            match plan.fixes.len() {
                0 => format!("Restored {}{renamed}", entry.original),
                n => format!("Restored {}{renamed} and updated {n} file(s)", entry.original),
            }
            .into(),
        );
        self.refresh_entries_from(cx);
        self.reload_archive_view(cx);
        if open {
            self.open_path(path, window, cx);
        }
        cx.notify();
    }

    /// Moves entry `id` to the macOS Trash.
    fn delete_archived(&mut self, id: &str, cx: &mut Context<Self>) {
        let archive = Archive::new(&self.root(cx));
        let name = archive.entry(id).map(|entry| entry.original).unwrap_or_default();
        self.notice = Some(match move_to_trash(&archive.entry_dir(id)) {
            Ok(()) => format!("Moved {name} to the Trash").into(),
            Err(err) => format!("Couldn't delete {name}: {err}").into(),
        });
        self.reload_archive_view(cx);
        cx.notify();
    }

    /// Asks, then moves the whole archive to the macOS Trash.
    fn empty_archive(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let archive = Archive::new(&self.root(cx));
        let count = archive.list().len();
        if count == 0 {
            return;
        }
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("Empty the archive ({count} item{})?", if count == 1 { "" } else { "s" }),
            Some("Everything in it goes to the macOS Trash and can't be restored from the app."),
            &["Empty Archive", "Cancel"],
            cx,
        );
        let dir: PathBuf = archive.dir();
        cx.spawn_in(window, async move |this, cx| {
            if answer.await.ok() != Some(0) {
                return;
            }
            this.update(cx, |this, cx| {
                this.notice = Some(match move_to_trash(&dir) {
                    Ok(()) => "Emptied the archive into the Trash".into(),
                    Err(err) => format!("Couldn't empty the archive: {err}").into(),
                });
                this.reload_archive_view(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
