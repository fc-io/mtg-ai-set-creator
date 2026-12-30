//! A pool of cards: the cards of some of the sets Play Mode knows (a
//! collection's, [`super::Format::sets`]; or those a game's decks name),
//! frozen as a game keeps them, by the key decks name them with
//! (`SWE:shock`). A set whose folder is missing adds nothing. A collection's
//! card overview and its decks' previews list [`Pool::iter`];
//! [`Pool::is_stale`] tells them when to read the pool again.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::Sets;
use crate::game::setup;
use crate::{Card, decks, folders};

/// What a pool was read from: each set's code and folder, the newest
/// change in its card folder (a file added, removed, renamed or written)
/// and how many files it has. Taking one costs a walk of the card folders
/// and a `stat` per card file, no reads: cheap enough every few seconds.
///
/// A disk stamps a change with a time of some grain (Windows with its
/// clock's last tick, FAT to 2 s, HFS+ to 1 s), so a card written, added
/// with another removed, or renamed in the same grain as the newest change
/// before the stamp was taken leaves every time and count as it was. As
/// the folder caches do (`folders::window`): every stamp also keeps a hash
/// of each set's card files' paths and contents (the files the pool reads,
/// read as it reads them), which [`Pool::is_stale`] compares while the
/// times are unchanged (reading those files, no parse),
/// until a check made at least the window after the stamp, by this
/// computer's monotonic clock, finds them as they were: from then on,
/// times as before, whatever the disk's clock or this computer's wall clock
/// say. Every caller of [`Pool::is_stale`] runs off the UI thread (the
/// deck builder's poll, a draft home's read); taking a stamp, in
/// [`Pool::load`], reads each card file once more than the pool needs.
#[derive(Clone, Debug, Default)]
pub struct PoolStamp {
    sets: Vec<Scanned>,
    /// Per set (as in `sets`): its card files when stamped, until settled.
    racy: Vec<std::sync::Arc<RacySet>>,
    /// None was taken ([`Pool::load_unstamped`]): nothing to tell a change
    /// by, so always stale.
    untaken: bool,
}

/// A set's card files when its stamp was taken, while its times can't yet
/// tell a change from none ([`PoolStamp`]).
#[derive(Debug)]
struct RacySet {
    contents: u64,
    until: std::time::Instant,
    /// Set once a check past `until` found the contents as they were.
    settled: std::sync::atomic::AtomicBool,
}

/// Two stamps are the same when their times and counts are, and both were
/// taken or neither: the contents kept while racy are what
/// [`Pool::is_stale`] checks besides.
impl PartialEq for PoolStamp {
    fn eq(&self, other: &PoolStamp) -> bool {
        self.sets == other.sets && self.untaken == other.untaken
    }
}

impl Eq for PoolStamp {}

/// A pool set's code, folder, newest time and file count.
type Scanned =
    (String, PathBuf, Option<SystemTime>, usize, Option<crate::watch::FileStamp>, Option<crate::watch::FileStamp>);

/// Each pool set's code, folder, newest time and file count, and every
/// time read (for their grain).
fn scan(sets: &Sets, codes: &[String]) -> Vec<(Scanned, Vec<SystemTime>)> {
    let one = |(code, root): (String, PathBuf)| {
        let dir = folders::cards_dir(&root);
        let files = folders::files_under(&dir);
        let modified = |path: &PathBuf| path.metadata().and_then(|meta| meta.modified()).ok();
        let times: Vec<SystemTime> =
            std::iter::once(folders::tree_stamp(&dir)).chain(files.iter().map(modified)).flatten().collect();
        let newest = times.iter().max().copied();
        let receipt = crate::watch::FileStamp::of(&crate::magic_set::managed::private_file(&root));
        let meta = crate::watch::FileStamp::of(&root.join(crate::project::SET_FILE));
        ((code, root, newest, files.len(), receipt, meta), times)
    };
    sets.roots_of(codes).into_iter().map(one).collect()
}

/// A hash of the card files of the set at `root` the pool reads, by the
/// rule that picks them (`game::setup::set`: the set's card files, none
/// behind a link nobody allowed): each path, and its bytes read as the
/// pool reads them, a regular file only (`platform::read_regular`), so a
/// pipe, a device or a link to one is never opened, nor a file that isn't
/// a card read. One that can't be read counts by why.
fn contents(root: &Path) -> u64 {
    use std::hash::{Hash as _, Hasher as _};
    #[cfg(test)]
    CONTENT_READS.with(|reads| reads.set(reads.get() + 1));
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for id in crate::card_ids::ids(root) {
        if !crate::links::may_take(&id.path) {
            continue;
        }
        id.path.hash(&mut hasher);
        crate::platform::read_regular(&id.path).map_err(|err| err.kind()).hash(&mut hasher);
    }
    hasher.finish()
}

#[cfg(test)]
thread_local! {
    /// Tests only: how many times this thread hashed a set's card files.
    pub(crate) static CONTENT_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl PoolStamp {
    pub fn of(sets: &Sets, codes: &[String]) -> PoolStamp {
        let mut stamp = PoolStamp::default();
        for (set, times) in scan(sets, codes) {
            let contents = contents(&set.1);
            let until = folders::mono_now() + folders::window(&times);
            stamp.racy.push(std::sync::Arc::new(RacySet { contents, until, settled: Default::default() }));
            stamp.sets.push(set);
        }
        stamp
    }

    /// Whether `sets`' cards are no longer what this stamp was taken from:
    /// times or counts changed, or, until a set is settled, its card files'
    /// paths or contents.
    fn stale(&self, sets: &Sets, codes: &[String]) -> bool {
        use std::sync::atomic::Ordering::Relaxed;
        if self.untaken {
            return true;
        }
        let scanned = scan(sets, codes);
        if scanned.len() != self.sets.len() || scanned.iter().zip(&self.sets).any(|((now, _), was)| now != was) {
            return true;
        }
        for (((_, root, ..), _), racy) in scanned.iter().zip(&self.racy) {
            if racy.settled.load(Relaxed) {
                continue;
            }
            // Taken before the read: a change after it can't leave the
            // times as they were once it is past the window.
            let now = folders::mono_now();
            if contents(root) != racy.contents {
                return true;
            }
            if now >= racy.until {
                racy.settled.store(true, Relaxed);
            }
        }
        false
    }
}

/// One card of the pool, borrowed from it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PoolCard<'a> {
    /// What a deck line names: `SWE:shock` ([`decks::Line::key`]).
    pub key: &'a str,
    /// The library's code for its set.
    pub set: &'a str,
    /// Its id in its set ([`crate::card_ids`]).
    pub id: &'a str,
    pub card: &'a Card,
}

impl PoolCard<'_> {
    /// Tokens are in the pool for games to make, not for decks.
    pub fn is_token(&self) -> bool {
        setup::is_token(self.card)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pool {
    /// By key, as [`decks::check`] and [`decks::to_game_deck`] take them.
    pub cards: BTreeMap<String, Card>,
    pub(super) sources: super::compatibility::Sources,
    /// The codes of the sets it was read from, as asked.
    codes: Vec<String>,
    stamp: PoolStamp,
}

impl Pool {
    /// The cards of the sets with `codes` ([`Sets::roots_of`]), read now.
    pub fn load(sets: &Sets, codes: &[String]) -> Pool {
        // Taken first: a change while the cards are read shows as stale.
        let stamp = PoolStamp::of(sets, codes);
        Pool {
            cards: decks::pool(None, &sets.roots_of(codes)),
            sources: super::compatibility::Sources::of(sets, codes),
            codes: codes.to_vec(),
            stamp,
        }
    }

    /// [`Self::load`] without a stamp, for a caller that reads the pool
    /// once and never asks [`Self::is_stale`] (the constructed game view's
    /// saved decks, on the UI thread): each card file read once, no walk,
    /// `stat` or hash for a stamp (about a third of a load). Such a pool
    /// can't tell whether its cards changed, so it is always stale: asked,
    /// it says to read it again.
    pub fn load_unstamped(sets: &Sets, codes: &[String]) -> Pool {
        let stamp = PoolStamp { untaken: true, ..PoolStamp::default() };
        Pool {
            cards: decks::pool(None, &sets.roots_of(codes)),
            sources: super::compatibility::Sources::of(sets, codes),
            codes: codes.to_vec(),
            stamp,
        }
    }

    /// `cards`, by key, as a pool that was read from no files (an example's,
    /// a test's): always stale.
    pub fn of(cards: BTreeMap<String, Card>) -> Pool {
        Pool { cards, stamp: PoolStamp { untaken: true, ..PoolStamp::default() }, ..Pool::default() }
    }

    /// The codes of the sets it was read from.
    pub fn codes(&self) -> &[String] {
        &self.codes
    }

    /// Every card, by key (so by set code, then id); the UI filters and
    /// sorts.
    pub fn iter(&self) -> impl Iterator<Item = PoolCard<'_>> {
        self.cards.iter().filter_map(|(key, card)| {
            let (set, id) = decks::split_key(key)?;
            Some(PoolCard { key, set, id, card })
        })
    }

    pub fn get(&self, key: &str) -> Option<&Card> {
        self.cards.get(key)
    }

    pub fn stamp(&self) -> &PoolStamp {
        &self.stamp
    }

    /// Whether the sets' cards (or which of them are there) changed
    /// since this pool was read: time to [`Self::load`] again. Always, for
    /// a pool read without a stamp ([`Self::load_unstamped`]).
    pub fn is_stale(&self, sets: &Sets) -> bool {
        self.stamp.stale(sets, &self.codes)
    }

    /// The pool's tokens as a game's extra cards, under their game stems
    /// (`~set/SWE/goblin`, [`decks::stem_for`]).
    pub fn tokens(&self) -> BTreeMap<String, Card> {
        self.iter().filter(PoolCard::is_token).map(|card| (decks::stem_for(card.key), card.card.clone())).collect()
    }
}
