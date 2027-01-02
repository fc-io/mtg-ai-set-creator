//! Whether a set is still as a saved search found it, without reading its
//! cards when their files say so ([`Source::current`]): Recent AI filters
//! and a shown result's check ask it of every set of a collection, which for
//! a big format (Legacy's 400 sets) would read and hash every card file each
//! time. A set's stamp is kept with what its files' metadata was (each card
//! file's name, size, time and inode) and its rules: while both are as they
//! were, so is the stamp. Only a check whose files were settled (their
//! newest change older than the disk's time grain) and didn't change while
//! they were read is kept, in this run and in the store's folder across
//! restarts.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, SystemTime};

use anyhow::Result;
use card::card_ids::CardId;
use serde::{Deserialize, Serialize};

use super::Source;

/// How long after its newest change a set's files can be taken as they are:
/// more than any disk's time grain (FAT's 2 s).
const SETTLED: Duration = Duration::from_millis(2_500);

/// A set's stamp, with what it was taken of.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Kept {
    rules: String,
    files: String,
    stamp: String,
    count: usize,
}

/// This run's checks, by the set's folder.
static KEPT: LazyLock<Mutex<HashMap<PathBuf, Kept>>> = LazyLock::new(Default::default);

impl Source {
    /// The set's stamp ([`Source::stamp`]) and how many card files it has:
    /// an earlier check's while the set's rules and its card files'
    /// metadata are as they were then (no card read), else read now. `kept`:
    /// the folder that keeps checks across restarts, if any.
    pub(crate) fn current(&self, kept: Option<&Path>) -> Result<(String, usize)> {
        let before = self.heading()?;
        let files = fingerprint(&before.ids);
        if let Some((files, _)) = &files {
            let known = KEPT.lock().ok().and_then(|kept| kept.get(self.root()).cloned()).or_else(|| {
                let bytes = std::fs::read(self.kept_file(kept)?).ok()?;
                serde_json::from_slice::<Kept>(&bytes).ok()
            });
            if let Some(known) = known.filter(|known| known.rules == before.rules && known.files == *files) {
                return Ok((known.stamp, known.count));
            }
        }
        let stamp = self.stamp()?;
        let count = before.ids.len();
        self.keep(kept, before, files, &stamp, count);
        Ok((stamp, count))
    }

    /// [`Source::read`] for a search, keeping its stamp as
    /// [`Self::current`] does: a saved search's sets are then current
    /// without reading their cards again, until they change.
    pub(super) fn read_keeping(&self, kept: Option<&Path>) -> Result<super::Input> {
        let before = self.heading()?;
        let files = fingerprint(&before.ids);
        let data = self.read()?;
        let count = data.ids.len();
        if before.rules == data.rules && count == before.ids.len() {
            self.keep(kept, before, files, &data.stamp, count);
        }
        Ok(data)
    }

    /// The file of the set's kept check in `kept`.
    fn kept_file(&self, kept: Option<&Path>) -> Option<PathBuf> {
        let name = blake3::hash(self.root().as_os_str().as_encoded_bytes()).to_hex();
        kept.map(|dir| dir.join(format!("{name}.json")))
    }

    /// Keeps `stamp` (of `count` card files) for the set whose heading was
    /// `before` and files `files` before it was read: only when the files
    /// are as they were all along, and past the grain.
    fn keep(
        &self,
        kept: Option<&Path>,
        before: super::Heading,
        files: Option<(String, Option<SystemTime>)>,
        stamp: &str,
        count: usize,
    ) {
        let after =
            self.heading().ok().filter(|after| after.rules == before.rules).and_then(|after| fingerprint(&after.ids));
        let settled = |newest: &Option<SystemTime>| {
            newest.is_none_or(|newest| SystemTime::now().duration_since(newest).is_ok_and(|age| age > SETTLED))
        };
        let (Some((files, newest)), Some((again, _))) = (files, after) else { return };
        if files != again || !settled(&newest) {
            return;
        }
        let entry = Kept { rules: before.rules, files, stamp: stamp.to_owned(), count };
        // Kept already, as it is: nothing to write (a search reads every set).
        if KEPT.lock().ok().and_then(|kept| kept.get(self.root()).cloned()).as_ref() == Some(&entry) {
            return;
        }
        let file = self.kept_file(kept);
        let on_disk = file.as_ref().and_then(|file| std::fs::read(file).ok());
        if let Some(file) = file
            .filter(|_| on_disk.and_then(|bytes| serde_json::from_slice::<Kept>(&bytes).ok()) != Some(entry.clone()))
            && let Ok(bytes) = serde_json::to_vec(&entry)
        {
            let _ = file.parent().map(std::fs::create_dir_all);
            let _ = card::project::atomic_write_bytes(&file, &bytes);
        }
        if let Ok(mut kept) = KEPT.lock() {
            kept.insert(self.root().to_path_buf(), entry);
        }
    }
}

/// A hash of each card file's name, size, time and inode, and the newest
/// time; none when one can't be looked at.
fn fingerprint(ids: &[CardId]) -> Option<(String, Option<SystemTime>)> {
    let mut hash = blake3::Hasher::new();
    let mut newest: Option<SystemTime> = None;
    for id in ids {
        let meta = std::fs::metadata(&id.path).ok()?;
        let modified = meta.modified().ok()?;
        let since = modified.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
        hash.update(id.rel.as_bytes()).update(&[0]);
        hash.update(&meta.len().to_le_bytes())
            .update(&since.as_nanos().to_le_bytes())
            .update(&inode(&meta).to_le_bytes());
        newest = newest.max(Some(modified));
    }
    Some((hash.finalize().to_hex().to_string(), newest))
}

/// The file's inode: a file written anew (through a temporary file) is
/// another file.
#[cfg(unix)]
fn inode(meta: &std::fs::Metadata) -> u64 {
    std::os::unix::fs::MetadataExt::ino(meta)
}

/// Windows has none to compare: its size and time have to do.
#[cfg(not(unix))]
fn inode(_meta: &std::fs::Metadata) -> u64 {
    0
}

/// Tests only: forgets this run's checks, as a restart does.
#[cfg(test)]
pub(super) fn forget() {
    KEPT.lock().unwrap().clear();
}

#[cfg(test)]
mod tests {
    use super::super::SNAPSHOTS;
    use super::*;
    use std::fs;

    fn reads() -> usize {
        SNAPSHOTS.with(|reads| reads.get())
    }

    /// Sets every card file of `root` to have changed an hour ago.
    fn settle(root: &Path) {
        let then = SystemTime::now() - Duration::from_secs(3_600);
        for path in card::project::card_files(root) {
            fs::File::options().write(true).open(&path).unwrap().set_modified(then).unwrap();
        }
    }

    #[test]
    fn a_set_is_read_again_only_when_its_files_or_rules_change() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("set");
        fs::create_dir_all(root.join("card")).unwrap();
        fs::write(root.join("set.toml"), "name='One'\ncode='ONE'").unwrap();
        for name in ["a", "b"] {
            fs::write(root.join(format!("card/{name}.toml")), format!("name='{name}'")).unwrap();
        }
        let kept = dir.path().join("kept");
        let source = Source::new(&root, None);
        let current = || source.current(Some(&kept)).unwrap();
        // Just written: within the grain, so read each time.
        let first = current();
        assert_eq!(first, (source.stamp().unwrap(), 2));
        let was = reads();
        assert_eq!(current(), first);
        assert_eq!(reads(), was + 1, "not kept while the files may still change unseen");
        settle(&root);
        let was = reads();
        assert_eq!(current(), first);
        assert_eq!((current(), reads()), (first.clone(), was + 1), "then kept");
        // Across a restart, from the store's folder.
        forget();
        assert_eq!((current(), reads()), (first.clone(), was + 1));
        // A card written anew: read again, the same stamp for the same text.
        fs::write(root.join("card/a.toml"), "name='a'").unwrap();
        settle(&root);
        assert_eq!((current(), reads()), (first.clone(), was + 2));
        fs::write(root.join("card/b.toml"), "name='B'").unwrap();
        settle(&root);
        let changed = current();
        assert_ne!(changed, first);
        assert_eq!(changed, (source.stamp().unwrap(), 2));
        // Other rules: read again, whatever the files say.
        let was = reads();
        fs::write(root.join("set.toml"), "name='One'\ncode='ONE'\n[[keywords]]\nname='Study'\nreminder='Draw.'")
            .unwrap();
        assert_ne!(current(), changed);
        assert_eq!(reads(), was + 1);
    }

    /// A search keeps its sets' stamps: Recent AI filters then finds its
    /// entry current without reading a card, after a restart too.
    #[test]
    fn a_saved_search_is_current_without_reading_its_cards_again() {
        use crate::agent::card_filter::Request;
        use crate::agent::models::{Choice, Engine};
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("set");
        fs::create_dir_all(root.join("card")).unwrap();
        fs::write(root.join("set.toml"), "name='One'\ncode='ONE'").unwrap();
        fs::write(root.join("card/scout.toml"), "name='Scout'\ntype_line='Creature — Elf'").unwrap();
        settle(&root);
        let store = super::super::Store(Some(dir.path().join("filters")));
        let context = crate::agent::AgentContext { root: root.clone(), ..Default::default() };
        let request = Request::parse("Show all creatures", None).unwrap();
        let stub = Choice::new(Engine::Stub, "");
        let search = store.search(&context, request, &stub, futures::channel::mpsc::unbounded().0);
        futures::executor::block_on(search).unwrap().unwrap();
        forget();
        let was = reads();
        let rows = store.history(&[Source::new(&root, None)]);
        assert_eq!(rows[0].status, super::super::Status::Ready(1));
        assert_eq!(reads(), was, "no card read");
    }
}
