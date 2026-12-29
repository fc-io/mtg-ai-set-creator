//! The open draft's cards drawn as of the set's version it was dealt from
//! (`card::frozen`): from the live set while nothing they are drawn from
//! changed, else from the snapshot of that commit. Nothing here runs git
//! on the UI thread:
//!
//! - a new draft is pinned ([`card::frozen::pin_within`]) in the
//!   background, and saved and opened only then ([`DraftView::deal`]),
//!   "Dealing…" meanwhile; past [`card::frozen::PIN_WAIT`] it is dealt
//!   unpinned;
//! - a draft opened is drawn from the live set until its [`Frozen`] is
//!   read in the background ([`DraftView::load_frozen`], from the next
//!   frame or bot turn), then from wherever that says;
//! - the watcher's changes are looked at again in the background.
//!
//! A result for a draft that is no longer open is dropped. An unpinned
//! draft (dealt before drafts were pinned, or in a set without a usable
//! history) is drawn from the live set as before, with a note saying so.
use super::save_problem;
use super::{DraftView, Page};
use anyhow::Result;
use card::draft::{Draft, store};
use card::frozen::Frozen;
use gpui_kit::*;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Where the open draft's cards are drawn from.
pub(super) struct Pinned {
    /// The open draft's id, and its [`Frozen`] once read.
    of: Option<(String, Option<Frozen>)>,
    /// The open draft's version and cards, which its [`Frozen`] is read
    /// from.
    source: Option<(Option<String>, Vec<String>, Vec<card::Card>)>,
    /// The next [`DraftView::load_frozen`] reads it.
    wanted: bool,
    /// Bumped by each read, so one finishing late is dropped.
    generation: u64,
    /// A new draft is being pinned ([`DraftView::deal`]).
    dealing: bool,
    /// What the watcher saw change while the open draft's version was
    /// being read: looked at once it is read, rather than read again.
    pending: HashSet<PathBuf>,
    /// Asks the open draft's reads to stop downloading old versions
    /// (`card::history::cancellable`): set when another draft opens, or
    /// Play Mode closes.
    stop: Arc<AtomicBool>,
    /// Tests only: deal in the background, as the app always does;
    /// otherwise a test deals at once and reads the table right after.
    #[cfg(test)]
    pub(super) background: bool,
}

impl Default for Pinned {
    fn default() -> Self {
        Self {
            of: None,
            source: None,
            wanted: false,
            generation: 0,
            dealing: false,
            pending: HashSet::new(),
            stop: Arc::new(AtomicBool::new(false)),
            #[cfg(test)]
            background: false,
        }
    }
}

impl Drop for Pinned {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Pinned {
    /// `d` is the open draft now: drawn from the live set until its
    /// [`Frozen`] is read.
    pub(super) fn want(&mut self, d: &Draft) {
        // The last draft's reads stop downloading.
        self.stop.store(true, Ordering::Relaxed);
        self.stop = Arc::new(AtomicBool::new(false));
        self.pending.clear();
        self.generation += 1;
        self.of = Some((d.id.clone(), None));
        self.source = Some((
            d.deal.commit.clone(),
            d.deal.live.clone(),
            d.deal.cards.values().chain(d.deal.basics.values()).cloned().collect(),
        ));
        self.wanted = true;
    }

    /// What a pane draws the desk's draft from ([`super::pane`]): the desk
    /// reads it.
    pub(super) fn mirror(&self) -> Self {
        let mut mirror = Self::default();
        mirror.of = self.of.clone();
        mirror
    }

    /// `d`'s, when it is the open draft, it is read and pinned.
    fn get(&self, d: &Draft) -> Option<&Frozen> {
        match &self.of {
            Some((id, Some(frozen))) if *id == d.id && frozen.commit().is_some() => Some(frozen),
            _ => None,
        }
    }
}

impl DraftView {
    /// Pins `d`, a new draft, to the set's version its cards are dealt
    /// from, then saves and opens it ([`Self::dealt`]). In the background
    /// with "Dealing…" meanwhile; dropped if the lobby was left or another
    /// draft opened before it finished.
    pub(super) fn deal(&mut self, mut d: Draft, cx: &mut Context<Self>) -> Result<()> {
        if self.frozen.dealing {
            return Ok(());
        }
        let (root, cards) =
            (self.root.clone(), d.deal.cards.clone().into_iter().chain(d.deal.basics.clone()).collect());
        #[cfg(test)]
        if !self.frozen.background {
            let pin = card::frozen::pin_within(&root, &cards, card::frozen::PIN_WAIT);
            (d.deal.commit, d.deal.live) = (pin.commit(), pin.live());
            return self.dealt(d, cx).map_err(|e| anyhow::anyhow!(save_problem(&e, &self.root, "drafts")));
        }
        self.frozen.dealing = true;
        self.notice = "Dealing…".into();
        let epoch = self.epoch;
        let task = cx.background_spawn(async move { card::frozen::pin_within(&root, &cards, card::frozen::PIN_WAIT) });
        cx.spawn(async move |this, cx| {
            let pin = task.await;
            this.update(cx, |v, cx| {
                v.frozen.dealing = false;
                // Its own word only: never another notice, an Undo's.
                if v.notice == "Dealing…" {
                    v.notice.clear();
                }
                if v.epoch == epoch && v.page == Page::Lobby && v.current.is_none() {
                    (d.deal.commit, d.deal.live) = (pin.commit(), pin.live());
                    if let Err(e) = v.dealt(d, cx) {
                        v.error = Some(save_problem(&e, &v.root, "drafts"));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        Ok(())
    }

    /// Whether a new draft is being dealt: the Start button waits.
    pub(super) fn dealing(&self) -> bool {
        self.frozen.dealing
    }

    /// `d`, dealt and pinned (or not): saved, opened and played.
    fn dealt(&mut self, d: Draft, cx: &mut Context<Self>) -> Result<()> {
        store::save(&self.root, &d)?;
        self.open_started(d, cx);
        Ok(())
    }

    /// Reads the open draft's [`Frozen`] in the background, if
    /// [`Pinned::want`] asked for it: from the next frame, and the next
    /// bot turn, after a draft is opened.
    pub(super) fn load_frozen(&mut self, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.frozen.wanted) {
            return;
        }
        let (Some((id, _)), Some((commit, live, cards))) = (&self.frozen.of, self.frozen.source.clone()) else {
            return;
        };
        self.frozen.generation += 1;
        let (id, root, generation) = (id.clone(), self.root.clone(), self.frozen.generation);
        let stop = self.frozen.stop.clone();
        let task = cx.background_spawn(async move {
            card::history::cancellable(stop, || Frozen::for_cards_live(&root, commit.as_deref(), &live, cards.iter()))
        });
        self.put_frozen(id, generation, task, cx);
    }

    /// Takes `task`'s [`Frozen`] for draft `id` when it finishes, unless
    /// another draft opened or another read started meanwhile.
    fn put_frozen(&mut self, id: String, generation: u64, task: Task<Frozen>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let frozen = task.await;
            this.update(cx, |v, cx| {
                if v.frozen.generation == generation && v.frozen.of.as_ref().is_some_and(|(of, _)| *of == id) {
                    v.frozen.of = Some((id, Some(frozen)));
                    // What changed while it was read.
                    let pending = std::mem::take(&mut v.frozen.pending);
                    if !pending.is_empty() {
                        v.refresh_frozen(&pending, cx);
                    }
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// The folder `d`'s cards are drawn from: the snapshot of its commit
    /// when the set changed since, else the set.
    pub(super) fn frozen_root(&self, d: &Draft) -> &Path {
        self.frozen.get(d).map_or(&self.root, Frozen::root)
    }

    /// The set settings `d`'s cards are drawn with, as of its commit.
    pub(super) fn frozen_set(&self, d: &Draft) -> &card::SetMeta {
        self.frozen.get(d).map_or(&self.set, Frozen::set)
    }

    /// Why `d`'s cards follow the set as it is now, as one line: it isn't
    /// pinned, or some old files couldn't be read. Nothing until known.
    pub(super) fn frozen_note(&self, d: &Draft) -> Option<&str> {
        match &self.frozen.of {
            Some((id, Some(frozen))) if *id == d.id => frozen.unpinned_reason(),
            _ => None,
        }
    }

    /// The watcher saw `paths` change: look again, in the background, if
    /// that may change what the open draft's cards are drawn from.
    pub(super) fn refresh_frozen(&mut self, paths: &HashSet<PathBuf>, cx: &mut Context<Self>) {
        // Still being read: looked at once read, never read twice at once
        // (each read may download the same old versions).
        if matches!(&self.frozen.of, Some((_, None))) {
            self.frozen.pending.extend(paths.iter().cloned());
            return;
        }
        self.load_frozen(cx);
        let Some((id, Some(frozen))) = &self.frozen.of else { return };
        if frozen.commit().is_none() || !frozen.affected_by(paths.iter().map(PathBuf::as_path)) {
            return;
        }
        let (id, mut frozen) = (id.clone(), frozen.clone());
        let paths: Vec<PathBuf> = paths.iter().cloned().collect();
        self.frozen.generation += 1;
        let generation = self.frozen.generation;
        let stop = self.frozen.stop.clone();
        let task = cx.background_spawn(async move {
            card::history::cancellable(stop, || frozen.refresh(paths.iter().map(PathBuf::as_path)));
            frozen
        });
        self.put_frozen(id, generation, task, cx);
    }
}

#[cfg(test)]
mod tests;
