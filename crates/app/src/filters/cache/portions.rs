//! Each set's part of the last searches, kept in this run while the set is
//! as it was ([`Source::current`]: its files' stamps, no card read) and so
//! is the file of its answers: the same search again, or picked from Recent
//! AI filters, takes an unchanged set's part as it was instead of reading and
//! parsing every card of it. Another question, a refinement or Refresh
//! reads the sets as before.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};
use std::time::SystemTime;

use super::{Portion, Source, Store, key};
use crate::agent::card_filter::{Request, reuse::Query};
use crate::agent::models::{Choice, Engine};

/// At most this many parts are kept; past it, the oldest go.
const MOST: usize = 1_000;

/// A set's part of a search: the set's folder, whether it was searched in a
/// collection (no tokens) or in the editor, and the search.
type Key = (PathBuf, Option<String>, String);

/// A file's size, time and inode: none for no file.
type FileStamp = Option<(u64, Option<SystemTime>, u64)>;

/// The kept parts with their answers' stamps, and their keys oldest first.
type Kept = (HashMap<Key, (Portion, FileStamp)>, Vec<Key>);

static KEPT: LazyLock<Mutex<Kept>> = LazyLock::new(Default::default);

/// A search as its parts are kept: its whole question (refinements too) and
/// how it is answered (locally, offline or by the AI), where its answers
/// are kept ([`Store::prepare`]), and whether it asks again (Refresh).
pub(super) struct Search<'a> {
    key: String,
    version: &'static str,
    base: &'a str,
    offline: bool,
    refresh: bool,
}

impl<'a> Search<'a> {
    pub(super) fn of(request: &Request, query: &'a Query, choice: &Choice) -> Search<'a> {
        let local = query.plan.local();
        let offline = !local && choice.engine == Engine::Stub;
        let version = if local { "local-v3" } else { "v3" };
        let canonical = crate::agent::card_filter::reuse::canonical(&request.query);
        let key = key(&format!("{version}:{offline}:{canonical}"));
        Search { key, version, base: &query.base, offline, refresh: request.refresh }
    }

    fn key_of(&self, source: &Source) -> Key {
        (source.root().to_path_buf(), source.code.clone(), self.key.clone())
    }

    /// The stamp of `source`'s file of answers to it.
    fn answers(&self, store: &Store, source: &Source) -> FileStamp {
        let meta = std::fs::metadata(store.path(source, self.version, self.base, self.offline)?).ok()?;
        #[cfg(unix)]
        let inode = std::os::unix::fs::MetadataExt::ino(&meta);
        #[cfg(not(unix))]
        let inode = 0;
        Some((meta.len(), meta.modified().ok(), inode))
    }
}

/// `source`'s part of `search`, when one is kept and the set and its
/// answers are still as they were then; none for a Refresh, which asks
/// again.
pub(super) fn cached(store: &Store, source: &Source, search: &Search) -> Option<Portion> {
    if search.refresh {
        return None;
    }
    let (portion, answers) = KEPT.lock().ok()?.0.get(&search.key_of(source))?.clone();
    if answers.is_none() || answers != search.answers(store, source) {
        return None;
    }
    let (stamp, _) = source.current(store.stamps().as_deref()).ok()?;
    (stamp == portion.stamp).then(|| Portion { source: source.clone(), ..portion })
}

/// Keeps `portions`, the parts of `search` (a Refresh's in place of the
/// earlier ones).
pub(super) fn keep(store: &Store, search: &Search, portions: &[Portion]) {
    let answers: Vec<FileStamp> = portions.iter().map(|portion| search.answers(store, &portion.source)).collect();
    let Ok(mut kept) = KEPT.lock() else { return };
    let (map, order) = &mut *kept;
    for (portion, answers) in portions.iter().zip(answers) {
        let key = search.key_of(&portion.source);
        if map.insert(key.clone(), (portion.clone(), answers)).is_none() {
            order.push(key);
        }
    }
    while order.len() > MOST {
        let oldest = order.remove(0);
        map.remove(&oldest);
    }
}
