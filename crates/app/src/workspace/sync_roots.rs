//! The folders a window syncs, each a repository of its own: a set's
//! editor has one, the set; Constructed has one for each format
//! (`card::play::Library::format_history`). Everything about syncing
//! ([`super::sync_run`], the dialog, conflicts, Force Sync) works on one of
//! them, given by its folder: its history ([`Workspace::history_of`]) and
//! its [`SyncState`]. What the menus and the status bar act on is
//! [`Workspace::sync_root`]: the set, or the format of the active tab.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use card::play::Library;
use gpui_kit::*;
use sync::kind::Kind;

use super::Workspace;
use super::history::SharedHistory;
use super::sync_run::SyncState;

/// Each format's [`SyncState`], by its folder.
pub(super) type FormatSyncs = HashMap<PathBuf, SyncState>;

impl Workspace {
    /// The folder the menus' GitHub commands act on: the set's, or that of
    /// the active tab's format (none: no format's tab is active).
    pub(super) fn sync_root(&self, cx: &App) -> Option<PathBuf> {
        match self.library() {
            Some(library) => Some(library.format_dir(&self.active_format(cx)?)),
            None => Some(self.root(cx)),
        }
    }

    /// Every folder the window syncs, shared or not; the one the menus act
    /// on first.
    pub(super) fn sync_roots(&self, cx: &App) -> Vec<PathBuf> {
        let Some(library) = self.library() else { return vec![self.root(cx)] };
        let mut roots: Vec<PathBuf> = self.formats().iter().map(|format| library.format_dir(&format.folder)).collect();
        let active = self.sync_root(cx);
        roots.sort_by_key(|root| Some(root) != active.as_ref());
        roots
    }

    /// The history of the folder at `root`.
    pub(super) fn history_of(&self, root: &Path) -> Option<SharedHistory> {
        match self.library() {
            Some(library) => library
                .format_history(&self.format_of(root)?)
                .inspect_err(|err| eprintln!("mtg-ai-set-creator: {err:#}"))
                .ok(),
            None => self.history.clone(),
        }
    }

    /// Where the folder at `root` stands with GitHub.
    pub(super) fn sync_of(&self, root: &Path) -> &SyncState {
        self.constructed.as_ref().and_then(|constructed| constructed.syncs.get(root)).unwrap_or(&self.sync)
    }

    pub(super) fn sync_of_mut(&mut self, root: &Path) -> &mut SyncState {
        match self.constructed.as_mut() {
            Some(constructed) => constructed.syncs.entry(root.to_path_buf()).or_default(),
            None => &mut self.sync,
        }
    }

    /// Whether the window's folders are sets or formats: how they are
    /// called.
    pub(super) fn sync_kind(&self) -> Kind {
        if self.is_constructed() { Kind::Format } else { Kind::Set }
    }

    /// The name of the format in the folder at `root`; none for a set.
    pub(super) fn sync_name(&self, root: &Path) -> Option<String> {
        let folder = self.format_of(root)?;
        Some(self.format(&folder).map_or(folder, |format| format.name.clone()))
    }

    /// The set or format at `root`, as a notice says it: "this set", or
    /// "Nordic".
    pub(super) fn sync_called(&self, root: &Path) -> String {
        self.sync_name(root).unwrap_or_else(|| "this set".into())
    }

    /// Before the folder at `root` syncs: a format's changes recorded as
    /// the library says them ("Save deck Burn"), not as a set's edits.
    pub(super) fn record_before_sync(&self, root: &Path) -> impl FnOnce() + Send + 'static + use<> {
        let format = self.library().cloned().zip(self.format_of(root));
        move || {
            if let Some((library, folder)) = format {
                record_format(&library, &folder);
            }
        }
    }

    /// The format's folder `old` is `new` now: where it stands goes along.
    pub(super) fn sync_moved(&mut self, old: &Path, new: &Path) {
        if let Some(constructed) = self.constructed.as_mut()
            && let Some(state) = constructed.syncs.remove(old)
        {
            constructed.syncs.insert(new.to_path_buf(), state);
        }
    }

    /// After a sync of the format at `root`: its folder follows its name,
    /// which this or the other side may have changed meanwhile. Its folder
    /// now.
    pub(super) fn follow_format_name(&mut self, root: &Path, cx: &mut Context<Self>) -> PathBuf {
        let Some((library, folder)) = self.library().cloned().zip(self.format_of(root)) else {
            return root.to_path_buf();
        };
        match library.follow_name(&folder) {
            Ok(now) if now != folder => {
                self.format_moved(&folder, &now, cx);
                library.format_dir(&now)
            }
            Ok(_) => root.to_path_buf(),
            Err(err) => {
                eprintln!("mtg-ai-set-creator: the folder of {folder}: {err:#}");
                root.to_path_buf()
            }
        }
    }
}

fn record_format(library: &Library, folder: &str) {
    if let Err(err) = library.commit_format(folder, None, None, None) {
        eprintln!("mtg-ai-set-creator: the history of {folder}: {err:#}");
    }
}
