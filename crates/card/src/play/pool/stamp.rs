//! What each set of a pool was read from, to tell when to read it again
//! ([`super::Pool::is_stale`]): a stamp per set, checked several sets at a
//! time.
//!
//! **A person's own set** (and on Windows every set) is stamped by the
//! newest change in its card folder (a file added, removed, renamed or
//! written), how many files it has, and the stamps of its `set.toml` and of
//! its receipt as a Magic set ([`crate::magic_set::managed::private_file`]):
//! a walk of the card folder and a `stat` per card file, no reads; cheap
//! enough every few seconds.
//!
//! A disk stamps a change with a time of some grain (Windows with its
//! clock's last tick, FAT to 2 s, HFS+ to 1 s), so a card written, added
//! with another removed, or renamed in the same grain as the newest change
//! before the stamp was taken leaves every time and count as it was. As
//! the folder caches do (`folders::window`): every such stamp also keeps a
//! hash of the set's card files' paths and contents (the files the pool
//! reads, hashed as it reads them), which a check compares while the
//! times are unchanged (reading those files, no parse), until a check made
//! at least the window after the stamp, by this computer's monotonic
//! clock, finds them as they were: from then on, times as before, whatever
//! the disk's clock or this computer's wall clock say. Every caller of
//! [`super::Pool::is_stale`] runs off the UI thread (the deck builder's
//! poll, a draft home's read).
//!
//! **A Magic set from Scryfall** (its `set.toml`'s mark, or registered as
//! one: [`crate::magic_set::managed`]) is read-only: the app writes its
//! cards only as the importer does, never in place. A new set comes whole,
//! its folder renamed into place; an update or a repair writes each card
//! file anew and renames it over the old one (or the whole card folder),
//! and its receipt last. So on Unix it is stamped by its card folder's
//! listing alone, each name with its inode (which a file renamed over
//! another changes), and its `set.toml`'s and receipt's stamps with their
//! inodes: one listing and two `stat`s a set, no `stat` per card, and no
//! window (a listing has no grain). A card of it that another program
//! edits in place is read again once anything else of the set changes.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Instant, SystemTime};

use super::Piece;
use super::read::{self, Listing};
use crate::folders;

/// A file's stamp ([`crate::watch::FileStamp`]) and, on Unix, its inode: a
/// file written anew and renamed over it is another. `None` for no file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Node {
    modified: Option<SystemTime>,
    len: u64,
    ino: u64,
}

impl Node {
    pub(crate) fn of(path: &Path) -> Option<Node> {
        let meta = std::fs::metadata(path).ok()?;
        #[cfg(unix)]
        let ino = std::os::unix::fs::MetadataExt::ino(&meta);
        #[cfg(not(unix))]
        let ino = 0;
        meta.is_file().then(|| Node { modified: meta.modified().ok(), len: meta.len(), ino })
    }
}

/// The stamps of a set's `set.toml` and receipt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Ends {
    meta: Option<Node>,
    receipt: Option<Node>,
}

impl Ends {
    pub(crate) fn of(root: &Path) -> Ends {
        Ends {
            meta: Node::of(&root.join(crate::project::SET_FILE)),
            receipt: Node::of(&crate::magic_set::managed::private_file(root)),
        }
    }
}

/// What a set of a pool was read from ([`self`]).
#[derive(Debug)]
pub(crate) enum SetStamp {
    /// None was taken: always stale.
    Untaken,
    /// A person's own set: its card folder's newest time and file count.
    Times { newest: Option<SystemTime>, count: usize, ends: Ends, racy: Racy },
    /// A Magic set on Unix: its card folder's names and inodes.
    Listed { listing: u64, ends: Ends },
}

/// A set's card files when its stamp was taken, while its times can't yet
/// tell a change from none.
#[derive(Debug)]
pub(crate) struct Racy {
    pub(crate) contents: u64,
    pub(crate) until: Instant,
    /// Set once a check past `until` found the contents as they were.
    pub(crate) settled: AtomicBool,
}

/// Two stamps are the same when their times and counts (or listings) are:
/// the contents kept while racy are what a check compares besides.
impl PartialEq for SetStamp {
    fn eq(&self, other: &SetStamp) -> bool {
        match (self, other) {
            (SetStamp::Untaken, SetStamp::Untaken) => true,
            (SetStamp::Times { newest, count, ends, .. }, SetStamp::Times { newest: n, count: c, ends: e, .. }) => {
                (newest, count, ends) == (n, c, e)
            }
            (SetStamp::Listed { listing, ends }, SetStamp::Listed { listing: l, ends: e }) => (listing, ends) == (l, e),
            _ => false,
        }
    }
}

/// The newest of `listing`'s times, and how many files it has: the card
/// folder and each folder under it, and each file (a `stat` each).
pub(crate) fn times_of(listing: &Listing) -> (Option<SystemTime>, usize, Vec<SystemTime>) {
    let modified = |path: &Path| path.metadata().and_then(|meta| meta.modified()).ok();
    let folders = listing.dir.iter().map(|dir| dir.as_path()).chain(listing.folders());
    let times: Vec<SystemTime> = folders.chain(listing.files()).filter_map(modified).collect();
    (times.iter().max().copied(), listing.files().count(), times)
}

impl SetStamp {
    /// Whether the set at `root` changed since this was taken, and how many
    /// times its card files were read to tell. `now` was read before any
    /// of it: a change after it can't leave the times as they were once it
    /// is past the window.
    pub(super) fn stale(&self, root: &Path, now: Instant) -> (bool, usize) {
        match self {
            SetStamp::Untaken => (true, 0),
            SetStamp::Listed { listing, ends } => {
                let same = Ends::of(root) == *ends && read::listing(root).hash() == *listing;
                (!same, 0)
            }
            SetStamp::Times { newest, count, ends, racy } => {
                let listing = read::listing(root);
                let (newest_now, count_now, _) = times_of(&listing);
                if (newest_now, count_now, Ends::of(root)) != (*newest, *count, *ends) {
                    return (true, 0);
                }
                if racy.settled.load(Relaxed) {
                    return (false, 0);
                }
                if read::contents(&listing) != racy.contents {
                    return (true, 1);
                }
                if now >= racy.until {
                    racy.settled.store(true, Relaxed);
                }
                (false, 1)
            }
        }
    }
}

/// Whether any of `pieces` changed since read ([`SetStamp::stale`]).
pub(super) fn any_stale(pieces: &[Arc<Piece>]) -> bool {
    each_stale(pieces).into_iter().any(|stale| stale)
}

/// Whether each of `pieces` changed since read, in their order.
pub(super) fn each_stale(pieces: &[Arc<Piece>]) -> Vec<bool> {
    let now = folders::mono_now();
    let checked = read::each(pieces, |piece| piece.stamp.stale(&piece.root, now));
    // Read on other threads, counted on this one.
    #[cfg(test)]
    CONTENT_READS.with(|count| count.set(count.get() + checked.iter().map(|(_, reads)| reads).sum::<usize>()));
    checked.into_iter().map(|(stale, _)| stale).collect()
}

#[cfg(test)]
thread_local! {
    /// Tests only: how many times this thread hashed a set's card files.
    pub(crate) static CONTENT_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
