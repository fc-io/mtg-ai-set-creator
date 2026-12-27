//! Which history a file of the window is in: a set's files are all in the
//! set's; in Constructed a collection's are in its own repository
//! (`card::play::Library::collection_history`) and the rest in the Play
//! library's. What reads or restores a file's versions asks here.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use card::history::{FileLogs, Unrecorded};
use card::play::{COLLECTIONS_DIR, Library, place};
use gpui_kit::App;

use super::Workspace;
use super::history::SharedHistory;

/// The tabs' versions as last listed, by the history's folder.
pub(super) type KeptLogs = Arc<Mutex<HashMap<PathBuf, FileLogs>>>;

/// The window's histories. Cheap to clone, for the background: finding a
/// collection's may run git.
#[derive(Clone)]
pub(super) enum Histories {
    Set(SharedHistory, PathBuf),
    Library(SharedHistory, Library),
}

/// A file in its history.
pub(super) struct InHistory {
    pub(super) history: SharedHistory,
    /// The folder the history is of: a set's, a collection's or the library's.
    pub(super) root: PathBuf,
    /// The file's path in it, with `/`.
    pub(super) file: String,
}

impl Histories {
    /// The history the file at `path` is in; `None` for a file elsewhere.
    pub(super) fn of(&self, path: &Path) -> Option<InHistory> {
        let (history, root) = match self {
            Histories::Set(history, root) => (history, root.as_path()),
            Histories::Library(history, library) => {
                let rel = card::paths::try_rel(library.root(), path)?;
                if let Some((folder, file)) = place(&rel) {
                    let history = library
                        .collection_history(folder)
                        .inspect_err(|err| eprintln!("mtg-ai-set-creator: the history of {folder}: {err:#}"))
                        .ok()?;
                    return Some(InHistory { history, root: library.collection_dir(folder), file: file.to_owned() });
                }
                (history, library.root())
            }
        };
        let file = card::paths::try_rel(root, path)?;
        Some(InHistory { history: history.clone(), root: root.to_path_buf(), file })
    }
}

impl Workspace {
    pub(super) fn histories(&self, cx: &App) -> Option<Histories> {
        let history = self.history.clone()?;
        Some(match self.library() {
            Some(library) => Histories::Library(history, library.clone()),
            None => Histories::Set(history, self.root(cx)),
        })
    }
}

/// [`card::history::History::unrecorded`] of the library's `files`, each in
/// its history.
pub(super) fn unrecorded(library: &Library, files: &[String]) -> anyhow::Result<Option<Unrecorded>> {
    let mut by_collection: HashMap<&str, Vec<String>> = HashMap::new();
    for file in files {
        if let Some((folder, rest)) = place(file).filter(|(folder, _)| library.collection_dir(folder).is_dir()) {
            by_collection.entry(folder).or_default().push(rest.to_owned());
        }
    }
    for (folder, files) in by_collection {
        let history = library.collection_history(folder)?;
        let history = history.lock().map_err(|_| anyhow::anyhow!("the history is poisoned"))?;
        // Said with the path the window names it by.
        let named = |file: String| format!("{COLLECTIONS_DIR}/{folder}/{file}");
        return Ok(match history.unrecorded(&files)? {
            None => continue,
            Some(Unrecorded::Held(file)) => Some(Unrecorded::Held(named(file))),
            Some(Unrecorded::Changed(file)) => Some(Unrecorded::Changed(named(file))),
            Some(merging) => Some(merging),
        });
    }
    Ok(None)
}
