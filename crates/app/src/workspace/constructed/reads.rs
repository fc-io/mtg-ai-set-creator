//! Reading the library again, off the UI thread, when sets come in (an
//! import) or its files change on the disk, one read at a time and once
//! more after the last change. While only sets change (an import brings
//! them one after another) it reads at once after a quiet while, then at
//! most once per [`GAP`]; any other change, as soon as no read runs. What
//! is taken in is never older than what was: a read begun before a newer
//! one was taken in is dropped.
//!
//! What the person does here reads the library at once instead
//! ([`Workspace::library_edited`]): what follows an action needs what it
//! did, and the read costs little (no set's cards but those decks name).
//!
//! The sets that come are committed together too, once they stop coming
//! ([`card::history::commit_due`]), off the UI thread: "Add 12 sets: …".
//! What waits is committed as the window closes, and a commit of the
//! whole library (Play Mode's, as edits settle) says the same of them.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gpui_kit::*;

use super::super::Workspace;
use super::{ConstructedEvent, read_library};

/// The least time from the end of a read to the start of the next while
/// changes keep coming.
pub(super) const GAP: Duration = Duration::from_secs(2);

/// The library's reads in the background.
#[derive(Default)]
pub(super) struct Reads {
    /// The number of the newest read begun, and of the one taken in last.
    begun: u64,
    taken: u64,
    /// A change since the read that runs began: another read after it.
    wanted: bool,
    /// Whether every change since the last read began was to the sets
    /// alone (`sets.toml`): one that changed no collection or deck.
    sets_only: bool,
    /// Sets came since: the open decks look for their cards once read.
    came: bool,
    /// The read that runs, or waits for its turn (`waiting`).
    task: Option<Task<()>>,
    waiting: bool,
    /// When the last read in the background ended.
    ended: Option<Instant>,
    /// Since when sets came that aren't committed, and their commit, which
    /// waits for them to stop coming.
    uncommitted: Option<Instant>,
    commit: Option<Task<()>>,
    /// Tests only: how many times the library was read, here or at once.
    #[cfg(test)]
    pub(super) done: usize,
}

impl Reads {
    /// A read at once, taken in now: any begun before it is older.
    pub(super) fn read_now(&mut self) {
        self.begun += 1;
        self.taken = self.begun;
        #[cfg(test)]
        {
            self.done += 1;
        }
    }

    /// Whether a read waits or runs.
    #[cfg(test)]
    pub(super) fn busy(&self) -> bool {
        self.task.is_some()
    }
}

/// Whether `paths`, changed in the library at `root`, are `sets.toml` alone
/// (and the temporary file it is written through).
pub(super) fn sets_only(root: &Path, paths: &HashSet<PathBuf>) -> bool {
    let sets = root.join(card::play::SETS_FILE);
    let temporary = |path: &PathBuf| {
        let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
        path.parent() == Some(root)
            && name.starts_with(&format!(".{}.", card::play::SETS_FILE))
            && name.ends_with(".partial")
    };
    !paths.is_empty() && paths.iter().all(|path| *path == sets || temporary(path))
}

impl Workspace {
    /// Reads the library again in the background, soon: its files changed on
    /// the disk, or a deck's preview saved one. `sets_only` when no file but
    /// `sets.toml` changed.
    pub(super) fn read_library_soon(&mut self, sets_only: bool, cx: &mut Context<Self>) {
        let Some(constructed) = self.constructed.as_mut() else { return };
        let reads = &mut constructed.reads;
        reads.sets_only = if reads.wanted { reads.sets_only && sets_only } else { sets_only };
        reads.wanted = true;
        // One waiting its turn for sets goes now for anything else.
        if reads.task.is_none() || (reads.waiting && !sets_only) {
            self.start_read(cx);
        }
    }

    /// A set came and is one of the library's (`sets.toml` says so): the
    /// sidebar, the tabs and the open decks follow once the library is read
    /// again, which the import that brought it doesn't wait for.
    pub(in crate::workspace) fn set_came(&mut self, cx: &mut Context<Self>) {
        self.read_library_soon(true, cx);
        if let Some(constructed) = self.constructed.as_mut() {
            constructed.reads.came = true;
        }
    }

    fn start_read(&mut self, cx: &mut Context<Self>) {
        let Some(constructed) = self.constructed.as_mut() else { return };
        let (now, reads) = (cx.background_executor().now(), &mut constructed.reads);
        let wait = match (reads.sets_only, reads.ended) {
            (true, Some(ended)) => (ended + GAP).saturating_duration_since(now),
            _ => Duration::ZERO,
        };
        reads.waiting = true;
        let library = constructed.library.clone();
        constructed.reads.task = Some(cx.spawn(async move |this, cx| {
            if !wait.is_zero() {
                cx.background_executor().timer(wait).await;
            }
            let Ok(Some(begun)) = this.update(cx, |this, _| this.begin_read()) else { return };
            let read = cx.background_spawn(async move { read_library(&library) }).await;
            this.update(cx, |this, cx| this.end_read(begun, read, cx)).ok();
        }));
    }

    /// What the read about to begin is for: its number, whether only the
    /// sets changed, whether sets came.
    fn begin_read(&mut self) -> Option<(u64, bool, bool)> {
        let reads = &mut self.constructed.as_mut()?.reads;
        (reads.wanted, reads.waiting) = (false, false);
        reads.begun += 1;
        #[cfg(test)]
        {
            reads.done += 1;
        }
        Some((reads.begun, std::mem::take(&mut reads.sets_only), std::mem::take(&mut reads.came)))
    }

    fn end_read(
        &mut self,
        (number, sets_only, came): (u64, bool, bool),
        read: super::LibraryRead,
        cx: &mut Context<Self>,
    ) {
        let Some(constructed) = self.constructed.as_mut() else { return };
        let reads = &mut constructed.reads;
        (reads.task, reads.ended) = (None, Some(cx.background_executor().now()));
        let wanted = reads.wanted;
        // A read at once since this one began has what it has, and more.
        if number > reads.taken {
            reads.taken = number;
            self.take_library(read, sets_only, cx);
            cx.emit(ConstructedEvent::Library);
        }
        if came {
            self.sets_came(cx);
        }
        if wanted {
            self.start_read(cx);
        }
    }

    /// A set came and is in `sets.toml`, not committed: committed with the
    /// others that come, once they stop.
    pub(in crate::workspace) fn commit_sets_soon(&mut self, cx: &mut Context<Self>) {
        let Some(constructed) = self.constructed.as_mut() else { return };
        let now = cx.background_executor().now();
        let first = *constructed.reads.uncommitted.get_or_insert(now);
        let wait = card::history::commit_due(first, now).saturating_duration_since(now);
        let library = constructed.library.clone();
        constructed.reads.commit = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let took = this.update(cx, |this, _| this.constructed.as_mut().and_then(|c| c.reads.uncommitted.take()));
            if took.ok().flatten().is_some() {
                let done = cx.background_spawn(async move { library.commit_sets() }).await;
                if let Err(err) = done {
                    eprintln!("mtg-ai-set-creator: the Play library's sets: {err:#}");
                }
            }
        }));
    }

    /// Commits the sets that came, now: the window closes. Also when their
    /// commit had begun, which letting go of it may cancel; committing
    /// again finds nothing left if it was done.
    pub(super) fn commit_sets_now(&mut self) {
        let Some(constructed) = self.constructed.as_mut() else { return };
        let reads = &mut constructed.reads;
        let waited = reads.uncommitted.take().is_some() | reads.commit.take().is_some();
        if waited && let Err(err) = constructed.library.commit_sets() {
            eprintln!("mtg-ai-set-creator: the Play library's sets: {err:#}");
        }
    }

    /// After sets came and the library was read: the open decks have them
    /// now, not at their next look around, and the picker lists them.
    fn sets_came(&mut self, cx: &mut Context<Self>) {
        for (_, view) in self.open_deck_views() {
            view.update(cx, |view, cx| view.poll_now(cx));
        }
        self.refresh_magic_dialog(cx);
    }
}
