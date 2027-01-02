//! Each set's part of the last searches, kept in this run while the set is
//! as it was ([`Source::current`]: its files' stamps, no card read) and so
//! is the file of its answers: the same search again, or picked from Recent
//! AI filters, takes an unchanged set's part as it was instead of reading and
//! parsing every card of it. Another question, a refinement or Refresh
//! reads the sets as before. At most [`MOST`] parts and about [`BUDGET`]
//! bytes of them are kept, the least recently used going first.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};
use std::time::SystemTime;

use super::{Portion, Source, Store, key};
use crate::agent::card_filter::{Request, reuse::Query};
use crate::agent::models::{Choice, Engine};

/// At most this many parts are kept, and about this many bytes of them;
/// past either, the least recently used go.
const MOST: usize = 1_000;
const BUDGET: usize = 64 * 1024 * 1024;

/// A set's part of a search: the set's folder, whether it was searched in a
/// collection (no tokens) or in the editor, and the search.
type Key = (PathBuf, Option<String>, String);

/// A file's size, time and inode: none for no file.
type FileStamp = Option<(u64, Option<SystemTime>, u64)>;

/// The kept parts, each with its answers' stamp and about how many bytes it
/// takes, their keys least recently used first, and the bytes in all.
#[derive(Default)]
struct Parts {
    parts: HashMap<Key, (Portion, FileStamp, usize)>,
    order: Vec<Key>,
    bytes: usize,
}

/// About how many bytes a part takes: each match's key, name and reason,
/// and a fixed overhead for each match and for the part.
fn size_of(portion: &Portion) -> usize {
    let hits = portion.hits.iter().map(|(path, hit)| path.as_os_str().len() + hit.name.len() + hit.why.len() + 96);
    256 + portion.stamp.len() + hits.sum::<usize>()
}

impl Parts {
    /// The part of `key` with its answers' stamp, now the most recently used.
    fn get(&mut self, key: &Key) -> Option<(Portion, FileStamp)> {
        let (portion, answers, _) = self.parts.get(key)?.clone();
        self.used(key);
        Some((portion, answers))
    }

    /// Keeps `portion` as the part of `key`, the most recently used, then
    /// lets the least recently used go while more than `most` parts or
    /// `budget` bytes are kept.
    fn put(&mut self, key: Key, portion: Portion, answers: FileStamp, most: usize, budget: usize) {
        let size = size_of(&portion);
        match self.parts.insert(key.clone(), (portion, answers, size)) {
            Some((_, _, was)) => {
                self.bytes = self.bytes - was + size;
                self.used(&key);
            }
            None => {
                self.bytes += size;
                self.order.push(key);
            }
        }
        while self.order.len() > most || self.bytes > budget {
            let oldest = self.order.remove(0);
            if let Some((_, _, size)) = self.parts.remove(&oldest) {
                self.bytes -= size;
            }
        }
    }

    /// Moves `key` to the back: the most recently used.
    fn used(&mut self, key: &Key) {
        if let Some(at) = self.order.iter().position(|own| own == key) {
            let key = self.order.remove(at);
            self.order.push(key);
        }
    }
}

static KEPT: LazyLock<Mutex<Parts>> = LazyLock::new(Default::default);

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
    let (portion, answers) = KEPT.lock().ok()?.get(&search.key_of(source))?;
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
    for (portion, answers) in portions.iter().zip(answers) {
        kept.put(search.key_of(&portion.source), portion.clone(), answers, MOST, BUDGET);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(set: &str, hits: usize) -> (Key, Portion) {
        let source = Source::new(std::path::Path::new(set), Some("SET".into()));
        let hit = |n: usize| super::super::Hit { name: format!("Card {n}"), why: "x".repeat(100), creature: false };
        let hits = (0..hits).map(|n| (PathBuf::from(format!("SET:card_{n}")), hit(n))).collect();
        let portion = Portion { source: source.clone(), stamp: "stamp".into(), hits };
        ((source.root().to_path_buf(), source.code.clone(), "search".into()), portion)
    }

    /// Past the budget the least recently used parts go first, a part used
    /// again counting as new; and never more than the most.
    #[test]
    fn the_least_recently_used_parts_go_first() {
        let mut parts = Parts::default();
        let (a, b, c) = (part("/a", 100), part("/b", 100), part("/c", 100));
        let one = size_of(&a.1);
        for (key, portion) in [a.clone(), b.clone()] {
            parts.put(key, portion, None, 10, one * 2);
        }
        assert!(parts.get(&a.0).is_some(), "a used again");
        parts.put(c.0.clone(), c.1.clone(), None, 10, one * 2);
        assert!(parts.get(&b.0).is_none(), "b, the least recently used, went");
        assert!(parts.get(&a.0).is_some() && parts.get(&c.0).is_some());
        assert_eq!(parts.bytes, one * 2);
        // Kept again in place of itself, it is counted once.
        parts.put(c.0.clone(), c.1, None, 10, one * 2);
        assert_eq!((parts.bytes, parts.order.len()), (one * 2, 2));
        // And never more parts than the most.
        parts.put(b.0.clone(), b.1, None, 1, usize::MAX);
        assert_eq!(parts.order, std::slice::from_ref(&b.0));
        // A part bigger than the budget isn't kept.
        let big = part("/big", 1_000);
        parts.put(big.0.clone(), big.1, None, 10, one * 2);
        assert!(parts.get(&big.0).is_none() && parts.bytes <= one * 2);
    }
}
