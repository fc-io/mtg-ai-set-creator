//! The set's archive (`card::archive`, `<set>/.mtg/archive/`): every
//! delete in the app moves the file there instead of the macOS Trash,
//! with the card fix-ups it caused, and the Archive tab
//! ([`crate::archive_view`]) restores it, undoing them. Archiving and
//! restoring are commits of their own in the set's history. "Delete for
//! Good" and "Empty Archive…" move entries to the macOS Trash. All of it
//! runs in the background, one job at a time ([`super::archive_job`]).

use std::path::{Path, PathBuf};

use anyhow::Context as _;
use card::archive::{Archive, Fixup, Rename, reverse_fixup};
use card::archive_fixups;
use card::card_parts;
use gpui_kit::*;

use super::archive_job::Commits;
use super::file_tree::move_to_trash;
use super::*;
use crate::archive_view::{ArchiveEvent, ArchiveView};

actions!(workspace, [OpenArchive]);

/// The path relative to the project, with `/`.
pub(super) fn relative(root: &Path, path: &Path) -> Option<String> {
    card::paths::try_rel(root, path)
}

impl Workspace {
    /// A set file's text as it is now: its tab's, else the file's; none
    /// when it isn't there or can't be read (its tab's text then is none
    /// of the file's).
    pub(super) fn current_text(&self, path: &Path, cx: &App) -> Option<String> {
        self.text_to_change(path, cx).ok().flatten()
    }

    /// A set file's text for a change that writes it back: its tab's, else
    /// the file's; `None` when it isn't there, and an error when it is but
    /// couldn't be read (by its tab when it opened, or now), so the change
    /// never writes what it made of nothing over it.
    pub(crate) fn text_to_change(&self, path: &Path, cx: &App) -> anyhow::Result<Option<String>> {
        let name = card::paths::rel(&self.root(cx), path);
        match self.card_tab_for(path, cx) {
            Some(tab) => match tab.read(cx).file_text(cx) {
                Some(text) => Ok(Some(text)),
                None => anyhow::bail!("{name} {}", tab.read(cx).unreadable().unwrap_or_default()),
            },
            None => {
                card::platform::read_text_to_change(path).map_err(|err| anyhow::anyhow!("{name} can't be read ({err})"))
            }
        }
    }

    /// Moves `path` into the archive with the fix-ups the deletion makes
    /// (written by the caller, after), here and now: for an agent's
    /// changes, which commit once for them all. Closes its tabs.
    pub(super) fn archive_path(
        &mut self,
        path: &Path,
        card: Option<String>,
        fixups: Vec<Fixup>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<card::archive::Entry> {
        let root = self.root(cx);
        let rel = relative(&root, path).ok_or_else(|| anyhow::anyhow!("{} isn't in the set", path.display()))?;
        self.close_path(path, window, cx);
        // A card's review thread goes with it (`card::reviews`).
        let with = if card::project::is_card_file(path) { card::reviews::files(&root, path) } else { Vec::new() };
        let entry = Archive::new(&root).archive_with(&rel, with, card, fixups)?;
        self.reload_archive_view(cx);
        Ok(entry)
    }

    /// Opens the set's file `rel` (relative to the set) as a click in the
    /// tree does; one since archived opens the Archive tab, where it is.
    /// For the agent's links and lists ([`crate::agent::card_links`]).
    pub fn open_set_file(&mut self, rel: &str, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let path = root.join(rel);
        if path.exists() {
            self.open_path(path, window, cx);
        } else if Archive::new(&root).list().iter().any(|entry| entry.original == rel) {
            self.open_archive(window, cx);
        } else {
            self.notice = Some(format!("{rel} isn't in the set any more").into());
            cx.notify();
        }
    }

    /// The names the agent's answers link, as of the last read of the set.
    pub fn link_names(&self) -> std::sync::Arc<crate::agent::card_links::LinkNames> {
        self.search.link_names().clone()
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
        if self.is_constructed() {
            let decks = crate::archive_view::Listing::read_decks(&self.root(cx));
            view.update(cx, |view, cx| view.set_listing(decks, cx));
        }
        self._subscriptions.push(cx.subscribe_in(
            &view,
            window,
            |this, _, event: &ArchiveEvent, window, cx| match event {
                ArchiveEvent::Restore { id, open } => this.restore_archived(id, *open, window, cx),
                ArchiveEvent::DeleteForGood(id) => this.delete_archived(id, window, cx),
                ArchiveEvent::Empty => this.empty_archive(window, cx),
            },
        ));
        TabItem::Archive(view)
    }

    /// Puts entry `id` back at its path (or the next free `name-N`), undoes
    /// its card fix-ups where they still apply, and commits that, in the
    /// background ([`Self::run_archive_job`]).
    pub(super) fn restore_archived(&mut self, id: &str, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        match self.kind() {
            WorkspaceKind::Set => {}
            WorkspaceKind::Constructed => {
                let result = self.restore_deck(id, open, window, cx);
                return self.say_error(result, cx);
            }
            WorkspaceKind::Limited => return,
        }
        let id = id.to_string();
        self.when_archive_free(move |this, window, cx| this.restore_archived_now(&id, open, window, cx), window, cx);
    }

    fn restore_archived_now(&mut self, id: &str, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let archive = Archive::new(&root);
        let Some(entry) = archive.entry(id) else {
            self.notice = Some("That item isn't in the archive any more".into());
            self.reload_archive_view(cx);
            cx.notify();
            return;
        };
        self.write_all(cx);
        let texts = self.open_texts(cx);
        let notice = format!("Restoring {}…", entry.original);
        let work = {
            let (root, entry) = (root.clone(), entry.clone());
            move || {
                let plan = archive.plan_restore(&entry, |file| texts.get(&root.join(file)));
                let path =
                    archive.finish_restore(&plan).with_context(|| format!("Couldn't restore {}", entry.original))?;
                // The fixes as fix-ups: each file's text before, for its tab.
                let fixed: Vec<Fixup> = plan
                    .fixes
                    .iter()
                    .map(|(file, after)| Fixup {
                        file: file.clone(),
                        before: texts.get(&root.join(file)).unwrap_or_default(),
                        after: after.clone(),
                    })
                    .collect();
                let unwritten = archive_fixups::write(&root, &fixed).err();
                let message = format!("Restore {}{} from the archive", entry.original, restored_as(&plan, &entry));
                Ok(((plan, path, fixed, unwritten), message))
            }
        };
        self.run_archive_job(
            notice,
            Commits::Yes,
            work,
            move |this, result, window, cx| {
                let (plan, path, fixed, unwritten) = match result {
                    Ok(done) => done,
                    Err(err) => {
                        this.notice = Some(format!("{err:#}").into());
                        return;
                    }
                };
                // A tab edited meanwhile: the fix-up undone on its text.
                let rename = plan.renamed(&entry).then(|| Rename::new(&entry.original, &plan.target));
                this.sync_fixed_tabs(
                    &root,
                    &fixed,
                    |fix, now| {
                        let fixup = entry.fixups.iter().find(|fixup| fixup.file == fix.file)?;
                        reverse_fixup(now, fixup, rename.as_ref())
                    },
                    window,
                    cx,
                );
                if plan.target.starts_with(card_parts::PARTS_DIR)
                    || plan.with.iter().any(|(_, target)| target.starts_with(card_parts::PARTS_DIR))
                {
                    card_render::invalidate_template(&root);
                }
                let renamed = restored_as(&plan, &entry);
                this.notice = Some(match (unwritten, fixed.len()) {
                    (Some(err), _) => format!("Restored {}{renamed}, but {err:#}", entry.original).into(),
                    (None, 0) => format!("Restored {}{renamed}", entry.original).into(),
                    (None, n) => format!("Restored {}{renamed} and updated {n} file(s)", entry.original).into(),
                });
                if open {
                    this.open_path(path, window, cx);
                }
            },
            window,
            cx,
        );
    }

    /// Moves entry `id` to the macOS Trash, in the background.
    fn delete_archived(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let id = id.to_string();
        self.when_archive_free(
            move |this, window, cx| {
                let archive = Archive::new(&this.root(cx));
                let name = archive.entry(&id).map(|entry| entry.original).unwrap_or_default();
                let dir = archive.entry_dir(&id);
                this.run_archive_job(
                    format!("Moving {name} to the Trash…"),
                    Commits::No,
                    move || Ok((move_to_trash(&dir).map_err(|err| err.to_string()), String::new())),
                    move |this, result, _, _| {
                        this.notice = Some(match result {
                            Ok(Ok(())) => format!("Moved {name} to the Trash").into(),
                            Ok(Err(err)) => format!("Couldn't delete {name}: {err}").into(),
                            Err(err) => format!("Couldn't delete {name}: {err:#}").into(),
                        });
                    },
                    window,
                    cx,
                );
            },
            window,
            cx,
        );
    }

    /// Asks, then moves the whole archive to the macOS Trash, in the
    /// background.
    fn empty_archive(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.kind() == WorkspaceKind::Limited {
            return;
        }
        let archive = Archive::new(&self.root(cx));
        // Constructed's holds deleted games too, which stay.
        let decks = self.is_constructed().then(|| crate::archive_view::Listing::read_decks(&self.root(cx)).entries);
        let count = decks.as_ref().map_or_else(|| archive.list().len(), Vec::len);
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
        let dirs: Vec<PathBuf> = match decks {
            Some(decks) => decks.iter().map(|entry| archive.entry_dir(&entry.id)).collect(),
            None => vec![archive.dir()],
        };
        cx.spawn_in(window, async move |this, cx| {
            if answer.await.ok() != Some(0) {
                return;
            }
            this.update_in(cx, |this, window, cx| {
                this.when_archive_free(
                    move |this, window, cx| {
                        this.run_archive_job(
                            "Emptying the archive…".into(),
                            Commits::No,
                            move || {
                                let moved = dirs.iter().try_for_each(|dir| move_to_trash(dir));
                                Ok((moved.map_err(|err| err.to_string()), String::new()))
                            },
                            |this, result, _, _| {
                                this.notice = Some(match result {
                                    Ok(Ok(())) => "Emptied the archive into the Trash".into(),
                                    Ok(Err(err)) => format!("Couldn't empty the archive: {err}").into(),
                                    Err(err) => format!("Couldn't empty the archive: {err:#}").into(),
                                });
                            },
                            window,
                            cx,
                        );
                    },
                    window,
                    cx,
                );
            })
            .ok();
        })
        .detach();
    }
}

/// " as card/x-2.toml with 2 art versions": where a restored entry went
/// when not back at its path, and the files that came with it.
fn restored_as(plan: &card::archive::RestorePlan, entry: &card::archive::Entry) -> String {
    let mut renamed = if plan.renamed(entry) { format!(" as {}", plan.target) } else { String::new() };
    if !plan.with.is_empty() {
        let with: Vec<String> = plan.with.iter().map(|(_, target)| target.clone()).collect();
        renamed = format!("{renamed} with {}", card::card_bundle::describe_files(&with));
    }
    renamed
}
