//! The folders a window syncs, each a repository of its own: a set's
//! editor has one, the set; Constructed has one for each collection
//! (`card::play::Library::collection_history`). Everything about syncing
//! ([`super::sync_run`], the dialog, conflicts, Force Sync) works on one of
//! them, given by its folder: its history ([`Workspace::history_of`]) and
//! its [`SyncState`]. What the menus and the status bar act on is
//! [`Workspace::sync_root`]: the set, or the collection of the active tab.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use card::play::Library;
use gpui_kit::*;
use sync::kind::Kind;

use super::Workspace;
use super::history::SharedHistory;
use super::sync_run::SyncState;

/// Each collection's [`SyncState`], by its folder.
pub(super) type CollectionSyncs = HashMap<PathBuf, SyncState>;

impl Workspace {
    /// The folder the menus' GitHub commands act on: the set's, or that of
    /// the active tab's collection (none: no collection's tab is active).
    pub(super) fn sync_root(&self, cx: &App) -> Option<PathBuf> {
        match self.library() {
            Some(library) => Some(library.collection_dir(&self.active_collection(cx)?)),
            None => self.is_set_editor().then(|| self.root(cx)),
        }
    }

    /// Every folder the window syncs, shared or not; the one the menus act
    /// on first.
    pub(super) fn sync_roots(&self, cx: &App) -> Vec<PathBuf> {
        let Some(library) = self.library() else { return self.sync_root(cx).into_iter().collect() };
        let mut roots: Vec<PathBuf> =
            self.collections().iter().map(|collection| library.collection_dir(&collection.folder)).collect();
        let active = self.sync_root(cx);
        roots.sort_by_key(|root| Some(root) != active.as_ref());
        roots
    }

    /// The history of the folder at `root`.
    pub(super) fn history_of(&self, root: &Path) -> Option<SharedHistory> {
        match self.library() {
            Some(library) => library
                .collection_history(&self.collection_of(root)?)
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

    /// Whether the window's folders are sets or collections: how they are
    /// called.
    pub(super) fn sync_kind(&self) -> Kind {
        if self.is_constructed() { Kind::Collection } else { Kind::Set }
    }

    /// The name of the collection in the folder at `root`; none for a set.
    pub(super) fn sync_name(&self, root: &Path) -> Option<String> {
        let folder = self.collection_of(root)?;
        Some(self.collection(&folder).map_or(folder, |collection| collection.name.clone()))
    }

    /// The set or collection at `root`, as a notice says it: "this set", or
    /// "Nordic".
    pub(super) fn sync_called(&self, root: &Path) -> String {
        self.sync_name(root).unwrap_or_else(|| "this set".into())
    }

    /// Before the folder at `root` syncs: a collection's changes recorded as
    /// the library says them ("Save deck Burn"), not as a set's edits.
    pub(super) fn record_before_sync(&self, root: &Path) -> impl FnOnce() + Send + 'static + use<> {
        let collection = self.library().cloned().zip(self.collection_of(root));
        move || {
            if let Some((library, folder)) = collection {
                record_collection(&library, &folder);
            }
        }
    }

    /// The collection's folder `old` is `new` now: where it stands goes along.
    pub(super) fn sync_moved(&mut self, old: &Path, new: &Path) {
        if let Some(constructed) = self.constructed.as_mut()
            && let Some(state) = constructed.syncs.remove(old)
        {
            constructed.syncs.insert(new.to_path_buf(), state);
        }
    }

    /// After a sync of the collection at `root`: its folder follows its name,
    /// which this or the other side may have changed meanwhile. Its folder
    /// now.
    pub(super) fn follow_collection_name(&mut self, root: &Path, cx: &mut Context<Self>) -> PathBuf {
        let Some((library, folder)) = self.library().cloned().zip(self.collection_of(root)) else {
            return root.to_path_buf();
        };
        match library.follow_name(&folder) {
            Ok(now) if now != folder => {
                self.collection_moved(&folder, &now, cx);
                library.collection_dir(&now)
            }
            Ok(_) => root.to_path_buf(),
            Err(err) => {
                eprintln!("mtg-ai-set-creator: the folder of {folder}: {err:#}");
                root.to_path_buf()
            }
        }
    }
}

fn record_collection(library: &Library, folder: &str) {
    if let Err(err) = library.commit_collection(folder, None, None, None) {
        eprintln!("mtg-ai-set-creator: the history of {folder}: {err:#}");
    }
}
