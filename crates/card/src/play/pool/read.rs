//! Reading a pool's sets, several at a time, each card file once: first
//! each set's stamp, `set.toml`, receipt and card folder listing, then its
//! card files, each read, hashed for the stamp and parsed in one go, spread
//! over the threads whatever set they are of.

use std::collections::BTreeMap;
use std::hash::{Hash as _, Hasher as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

use super::Piece;
use super::stamp::{Ends, Racy, SetStamp, times_of};
use crate::card_ids::{self, CardId};
use crate::game::setup;
use crate::play::compatibility::{self, Source};
use crate::{Card, folders, links, platform, project};

/// A set's card folder as listed ([`folders::entries_under`]): the folder,
/// `None` when it isn't there, and everything under it in path order.
pub(crate) struct Listing {
    pub(crate) dir: Option<PathBuf>,
    entries: Vec<folders::Entry>,
}

impl Listing {
    pub(crate) fn files(&self) -> impl Iterator<Item = &Path> {
        self.entries.iter().filter(|entry| !entry.is_dir).map(|entry| entry.path.as_path())
    }

    pub(crate) fn folders(&self) -> impl Iterator<Item = &Path> {
        self.entries.iter().filter(|entry| entry.is_dir).map(|entry| entry.path.as_path())
    }

    /// Every name under the folder with its kind and inode, as one
    /// fingerprint: a file added, removed, renamed or written anew and
    /// renamed over the old one changes it.
    pub(crate) fn hash(&self) -> u64 {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.dir.is_some().hash(&mut hasher);
        for entry in &self.entries {
            entry.path.hash(&mut hasher);
            (entry.is_dir, entry.is_link, entry.ino).hash(&mut hasher);
        }
        hasher.finish()
    }

    /// The card files a pool reads, with their ids ([`card_ids::ids_of`]):
    /// none behind a link out of the set nobody allowed
    /// ([`links::may_take`], a folder at a time).
    fn taken(&self) -> Vec<CardId> {
        let Some(dir) = &self.dir else { return Vec::new() };
        let cards: Vec<&folders::Entry> =
            self.entries.iter().filter(|entry| !entry.is_dir && project::is_card_file(&entry.path)).collect();
        let paths: Vec<PathBuf> = cards.iter().map(|entry| entry.path.clone()).collect();
        let mut takes = links::Takes::default();
        card_ids::ids_of(dir, &paths)
            .into_iter()
            .zip(cards)
            .filter(|(id, entry)| takes.may_take(&id.path, entry.is_link))
            .map(|(id, _)| id)
            .collect()
    }
}

/// The card folder of the set at `root`, listed.
pub(crate) fn listing(root: &Path) -> Listing {
    let dir = folders::cards_dir(root);
    if std::fs::metadata(&dir).is_err() {
        return Listing { dir: None, entries: Vec::new() };
    }
    Listing { entries: folders::entries_under(&dir), dir: Some(dir) }
}

/// The hash a stamp keeps of the card files the pool reads: each path and
/// its bytes, read as the pool reads them ([`platform::read_regular`]: a
/// regular file only, so a pipe, a device or a link to one is never
/// opened), or why it couldn't be.
pub(crate) fn contents(listing: &Listing) -> u64 {
    let digests: Vec<u64> =
        listing.taken().iter().map(|id| digest(&id.path, &platform::read_regular(&id.path))).collect();
    set_digest(&digests)
}

fn digest(path: &Path, bytes: &std::io::Result<Vec<u8>>) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut hasher);
    bytes.as_ref().map_err(|err| err.kind()).hash(&mut hasher);
    hasher.finish()
}

fn set_digest(digests: &[u64]) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    digests.hash(&mut hasher);
    hasher.finish()
}

/// `f` of each of `items`, several at a time, in their order. On the
/// calling thread for one.
pub(crate) fn each<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism().map_or(1, usize::from).min(MAX_THREADS).min(items.len());
    if threads <= 1 {
        return items.iter().map(f).collect();
    }
    let next = AtomicUsize::new(0);
    let mut done: Vec<(usize, R)> = std::thread::scope(|scope| {
        let work = || {
            let mut mine = Vec::new();
            loop {
                let at = next.fetch_add(1, Relaxed);
                let Some(item) = items.get(at) else { break };
                mine.push((at, f(item)));
            }
            mine
        };
        let threads: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        let joined = threads.into_iter().map(|thread| thread.join());
        joined.flat_map(|done| done.unwrap_or_else(|panic| std::panic::resume_unwind(panic))).collect()
    });
    done.sort_by_key(|(at, _)| *at);
    done.into_iter().map(|(_, out)| out).collect()
}

/// The most threads a pool is read with: enough to read a Legacy format's
/// cards several times as fast, leaving the rest of the computer be.
const MAX_THREADS: usize = 8;

/// What was found of a set before its cards are read.
struct Plan {
    code: String,
    root: PathBuf,
    source: Option<Source>,
    /// Its stamp, less what its card files' contents add.
    stamp: Option<Stamped>,
    files: Vec<CardId>,
    /// The language its cards are drawn in, when not English: the only one
    /// whose translations are kept ([`setup::keep_language`]).
    language: Option<String>,
}

enum Stamped {
    /// `taken` is when its times were read, before any of them.
    Times {
        newest: Option<std::time::SystemTime>,
        count: usize,
        ends: Ends,
        window: std::time::Duration,
        taken: Instant,
    },
    Listed {
        listing: u64,
        ends: Ends,
    },
}

fn plan(code: &str, root: &Path, stamped: bool, clock: &folders::Clock) -> Plan {
    let taken = clock.now();
    // Taken first: a change while the set is read shows as stale.
    let ends = stamped.then(|| Ends::of(root));
    let meta = platform::read_text(&root.join(project::SET_FILE)).ok().map(|text| crate::SetMeta::from_toml(&text));
    let meta = meta.map(Result::unwrap_or_default);
    let registered = crate::magic_set::managed::registered(root);
    let source = compatibility::source_of(root, meta.as_ref(), registered);
    let listing = listing(root);
    let magic = registered || meta.as_ref().is_some_and(|meta| meta.extra.contains_key(crate::magic_set::MARK));
    let stamp = ends.map(|ends| match cfg!(unix) && magic {
        true => Stamped::Listed { listing: listing.hash(), ends },
        false => {
            let (newest, count, times) = times_of(&listing);
            Stamped::Times { newest, count, ends, window: folders::window(&times), taken }
        }
    });
    let language =
        meta.as_ref().map(|meta| crate::lang::code(&meta.language)).filter(|code| !crate::lang::is_english(code));
    Plan { code: code.to_owned(), root: root.to_path_buf(), source, stamp, files: listing.taken(), language }
}

/// A card file read, hashed (when `hash`) and parsed.
struct Read {
    /// What the stamp keeps of it.
    digest: u64,
    /// The card frozen, if it reads.
    card: Option<Card>,
    /// When it was read, by the clock the set's times were read by.
    at: Instant,
}

fn read_card(path: &Path, hash: bool, language: Option<&str>, clock: &folders::Clock) -> Read {
    let at = clock.now();
    #[cfg(test)]
    let at = at + clock.late;
    let bytes = platform::read_regular(path);
    let digest = if hash { digest(path, &bytes) } else { 0 };
    let text = bytes.ok().and_then(|bytes| String::from_utf8(bytes).ok());
    let card = text.and_then(|text| Card::from_toml(&text).ok()).map(|card| setup::keep_language(card, language));
    Read { digest, card: card.map(setup::freeze), at }
}

/// The sets of `roots` (as [`crate::play::Sets::roots_of`] gives them), in
/// their order: each of `kept` as it is when its set is there and
/// unchanged, the rest read now, stamped or not.
pub(super) fn sets(roots: &[(String, PathBuf)], stamped: bool, kept: &[Arc<Piece>]) -> Vec<Arc<Piece>> {
    sets_by_parts(roots, stamped, kept, usize::MAX, &mut |_, _| {})
}

/// [`sets`], reading those it doesn't keep `part` sets at a time, in
/// `roots`' order. After each part but the last, `partly` is given the
/// sets as they stand, in `roots`' order: each kept or read so far, and
/// in the place of one not yet read again its piece of `kept`, if any;
/// and how many of the sets to read were read, of how many.
pub(super) fn sets_by_parts(
    roots: &[(String, PathBuf)],
    stamped: bool,
    kept: &[Arc<Piece>],
    part: usize,
    partly: &mut dyn FnMut(Vec<Arc<Piece>>, (usize, usize)),
) -> Vec<Arc<Piece>> {
    let now = folders::mono_now();
    let old = |(code, root): &(String, PathBuf)| kept.iter().find(|piece| piece.code == *code && piece.root == *root);
    let checked = each(roots, |(code, root)| {
        let piece = kept.iter().find(|piece| piece.code == *code && piece.root == *root)?;
        let (stale, reads) = piece.stamp.stale(root, now);
        (!stale).then(|| (piece.clone(), reads))
    });
    #[cfg(test)]
    super::stamp::CONTENT_READS
        .with(|count| count.set(count.get() + checked.iter().flatten().map(|(_, reads)| reads).sum::<usize>()));
    let mut kept: Vec<Option<Arc<Piece>>> = checked.into_iter().map(|kept| kept.map(|(piece, _)| piece)).collect();
    let wanted: Vec<usize> = (0..roots.len()).filter(|&at| kept[at].is_none()).collect();
    let clock = folders::Clock::here();
    #[cfg(test)]
    let clock = clock.late(READ_LATE.with(std::cell::Cell::get));
    let mut read = 0;
    for chunk in wanted.chunks(part.max(1)) {
        let sets: Vec<&(String, PathBuf)> = chunk.iter().map(|&at| &roots[at]).collect();
        for (&at, piece) in chunk.iter().zip(read_sets(&sets, stamped, &clock)) {
            kept[at] = Some(piece);
        }
        read += chunk.len();
        if read < wanted.len() {
            let so_far = kept.iter().zip(roots).filter_map(|(piece, set)| piece.as_ref().or_else(|| old(set)).cloned());
            partly(so_far.collect(), (read, wanted.len()));
        }
    }
    kept.into_iter().flatten().collect()
}

/// The sets `wanted`, read now: their pieces, in their order.
fn read_sets(wanted: &[&(String, PathBuf)], stamped: bool, clock: &folders::Clock) -> Vec<Arc<Piece>> {
    let plans = each(wanted, |(code, root)| plan(code, root, stamped, clock));
    let files: Vec<(&Path, bool, Option<&str>)> = plans
        .iter()
        .flat_map(|plan| {
            let hash = matches!(plan.stamp, Some(Stamped::Times { .. }));
            let language = plan.language.as_deref();
            plan.files.iter().map(move |id| (id.path.as_path(), hash, language))
        })
        .collect();
    #[cfg(test)]
    CARD_READS.with(|count| count.set(count.get() + files.len()));
    let mut read = each(&files, |&(path, hash, language)| read_card(path, hash, language, clock)).into_iter();
    // After every time was read: the window runs from here at the earliest.
    let now = folders::mono_now();
    let made = plans.into_iter().map(|plan| {
        let cards: Vec<Read> = read.by_ref().take(plan.files.len()).collect();
        Arc::new(piece(plan, cards, now))
    });
    made.collect()
}

/// The piece of `plan`'s set with its card files read.
fn piece(plan: Plan, read: Vec<Read>, now: Instant) -> Piece {
    let prefix = format!("{}:", plan.code);
    let contents = set_digest(&read.iter().map(|read| read.digest).collect::<Vec<_>>());
    let first = read.iter().map(|read| read.at).min();
    // A code no deck line can carry names no card ([`crate::decks::is_code`]).
    let cards: BTreeMap<String, Card> = match crate::decks::is_code(&plan.code) {
        true => {
            let cards = plan.files.into_iter().zip(read);
            cards.filter_map(|(id, read)| Some((format!("{prefix}{}", id.id), read.card?))).collect()
        }
        false => BTreeMap::new(),
    };
    let stamp = match plan.stamp {
        None => SetStamp::Untaken,
        Some(Stamped::Listed { listing, ends }) => SetStamp::Listed { listing, ends },
        Some(Stamped::Times { newest, count, ends, window, taken }) => {
            // Every card read the window after the times were: a change
            // in the same grain as the newest before was made before the
            // reads, so it is in what was read (and a later one shows by
            // its time), as a check past the window finding the contents
            // as they were would tell. Nothing to read again for that.
            let settled = first.is_none_or(|first| first >= taken + window);
            let racy = Racy { contents, until: now + window, settled: AtomicBool::new(settled) };
            SetStamp::Times { newest, count, ends, racy }
        }
    };
    Piece { code: plan.code, root: plan.root, prefix, cards, source: plan.source, stamp }
}

#[cfg(test)]
thread_local! {
    /// Tests only: how many card files this thread's pool reads read.
    pub(crate) static CARD_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Tests only: how much later than the set's times its card files are
    /// read, by the clock (a big pool's last sets).
    pub(crate) static READ_LATE: std::cell::Cell<std::time::Duration> = const { std::cell::Cell::new(std::time::Duration::ZERO) };
}
