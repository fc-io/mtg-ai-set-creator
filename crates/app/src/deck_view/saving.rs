//! Saving the deck preview's edits: half a second after the last one
//! (`schedule_save`), never over another window's or app's save (the edits
//! become a deck of their own, `keep_apart`), committed once they settle
//! (`schedule_commit`); what it says of it (`say`); a close held once for
//! edits that can't be saved (`may_close`), and those edits kept to
//! restore when the view goes (`keep_unsaved`, `closing`); and looking for
//! the deck's file and cards changed elsewhere while it shows (`poll_now`,
//! `deck_on_disk`).
use super::*;

impl DeckView {
    pub(super) fn schedule_save(&mut self, cx: &mut Context<Self>) {
        self.save_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            this.update(cx, |this, cx| this.save_now(cx)).ok();
        }));
    }

    /// Writes the open deck if it has edits; whether it wrote. Never over
    /// a file that isn't the deck as this view last read or wrote it, so
    /// that neither this view's edits nor another window's or app's save
    /// is lost unsaid: when the other one saved the deck meanwhile, or the
    /// file doesn't read any more, it is left as it is and the edits are
    /// written as a new deck, open here from then on; when the deck was
    /// deleted, it is written again. No merge: two decks are kept, and
    /// the person picks.
    pub(super) fn write_pending(&mut self) -> Result<bool> {
        self.save_task = None;
        let Some(open) = self.open.as_mut().filter(|open| open.dirty) else { return Ok(false) };
        let file = deck_path(self.library.root(), &open.stem);
        self.library.pin_sources(&open.stem, &mut open.deck);
        let name = shown_name(&open.deck, &open.stem);
        match self.library.save_deck_checked(&open.stem, &open.deck, open.saved.as_ref())? {
            DeckSave::Saved => {}
            DeckSave::Gone(_) if !file.exists() => {
                self.library.save_deck(&open.stem, &open.deck)?;
                self.say_until_seen(format!("{name} was deleted elsewhere while you edited it: it is saved again."));
            }
            DeckSave::Changed(_) => {
                let why = || format!("{name} was saved elsewhere meanwhile, and a deck of their own couldn't be made");
                let copy = self.keep_apart(&name).with_context(why)?;
                self.say_until_seen(format!(
                    "Another window or app saved {name} while you edited it. It is left as saved there, \
                     and your edits are now the deck \"{copy}\"."
                ));
            }
            // Its error shows in the sidebar.
            DeckSave::Gone(_) => {
                let why = || format!("{name}'s file no longer reads, and a deck of their own couldn't be made");
                let copy = self.keep_apart(&name).with_context(why)?;
                self.say_until_seen(format!(
                    "{name}'s file no longer reads, so it is left as it is, \
                     and your edits are now the deck \"{copy}\"."
                ));
            }
        }
        let open = self.open.as_mut().context("Open a deck first.")?;
        open.dirty = false;
        open.gone = None;
        // What the file holds now, as it reads back: the next save checks
        // the file against this, so its own write is never another's.
        open.saved = Some(open.deck.as_written());
        open.stamp = modified(&deck_path(self.library.root(), &open.stem));
        Ok(true)
    }

    /// The open deck's edits, which can't go to their file, as a new deck
    /// ([`version_name`]: "Burn (your version)", or numbered), committed
    /// and open here in place of the old one; its name. Made whole or not
    /// at all: when it can't be written, nothing changes here.
    pub(super) fn keep_apart(&mut self, name: &str) -> Result<String> {
        let names: Vec<String> = self
            .library
            .all_deck_keys()
            .into_iter()
            .filter_map(|(_, key)| self.library.deck(&key).ok().map(|deck| shown_name(&deck, &key).to_lowercase()))
            .collect();
        let copy = version_name(name, |candidate| names.contains(&candidate.to_lowercase()));
        let open = self.open.as_ref().context("Open a deck first.")?;
        let (folder, dir) = card::play::split_key(&open.stem)
            .map(|(folder, stem)| (folder.to_owned(), card::decks::dir_of(stem).to_owned()))
            .context("Only a collection's deck can be kept as a deck of its own.")?;
        let (stem, written) = self.library.new_deck_from_in(&folder, &dir, &copy, &open.deck)?;
        let open = self.open.as_mut().context("Open a deck first.")?;
        // Named as the file names it (cleaned as a deck's name is).
        open.deck.name = written.name.clone();
        let old = std::mem::replace(&mut open.stem, stem.clone());
        self.rekeyed = Some((old, stem));
        Ok(written.name)
    }

    /// Shows `text` as the notice, after one no page has shown yet.
    pub(crate) fn say(&mut self, text: String) {
        self.settle_told();
        self.notice = Some(match self.notice.take().filter(|_| self.notice_unseen) {
            Some(unseen) => format!("{unseen} {text}"),
            None => text,
        });
    }

    /// [`Self::say`] what became of the person's edits: it stays, through
    /// whatever clears notices, until a page has shown it. Saving may run
    /// while another page of Play Mode shows, or as the builder goes to
    /// another deck.
    pub(super) fn say_until_seen(&mut self, text: String) {
        self.say(text);
        self.notice_unseen = true;
    }

    /// No notice, but for one no page has shown yet.
    pub(crate) fn clear_notice(&mut self) {
        self.settle_told();
        if !self.notice_unseen {
            self.notice = None;
        }
    }

    /// An unseen notice another page has drawn since ([`Told`]) is seen.
    pub(super) fn settle_told(&mut self) {
        if self.told.take_if(|shown| shown.get()).is_some() {
            self.notice_unseen = false;
        }
    }

    /// Writes the open deck now if it has edits, and commits once the
    /// edits settle.
    pub(crate) fn save_now(&mut self, cx: &mut Context<Self>) {
        match self.write_pending() {
            Ok(true) => {
                cx.notify();
                if self.save_error.take().is_some() {
                    self.error = None;
                }
                self.close_refused = false;
                self.schedule_commit(cx);
                if let Some((old, new)) = self.rekeyed.take() {
                    cx.emit(DeckEvent::Rekeyed(old, new));
                }
                cx.emit(DeckEvent::Changed);
            }
            Ok(false) => {}
            // Said once: a later try that fails too (the poll's, say) leaves
            // what is shown, which may say more (no game was started).
            Err(err) => {
                cx.notify();
                let first = self.save_error.is_none() || self.error.is_none();
                self.save_error = Some(format!("{err:#}"));
                if first {
                    // What saving did before is not what it does now.
                    self.clear_notice();
                    self.error = Some(format!(
                        "Your edits couldn't be saved: {err:#}. They are still in this window: saving is tried \
                         again with your next edit and when you go back to the decks."
                    ));
                }
            }
        }
    }

    /// Saves what waits, for a change to the deck's file made from outside
    /// the preview (the agent's): by [`Self::write_pending`]'s rules, so
    /// edits that met another window's save are a deck of their own after
    /// it, and [`Self::key`] is that deck's. An error when they can't be
    /// saved: they stay here, and nothing may be written over them.
    pub(crate) fn settle(&mut self, cx: &mut Context<Self>) -> Result<()> {
        self.save_now(cx);
        let open = self.open.as_ref().context("a deck in a tab doesn't read")?;
        let why = self.save_error.clone().unwrap_or_default();
        anyhow::ensure!(!open.dirty, "the edits to {} couldn't be saved: {why}", shown_name(&open.deck, &open.stem));
        Ok(())
    }

    /// Takes in the deck's file, just changed by this window from outside
    /// the preview; nothing when it isn't there.
    pub(crate) fn reread(&mut self, cx: &mut Context<Self>) {
        let root = self.library.root().to_path_buf();
        let Some(open) = self.open.as_mut().filter(|open| !open.dirty) else { return };
        let Ok(deck) = self.library.deck(&open.stem) else { return };
        open.stamp = modified(&deck_path(&root, &open.stem));
        open.counts = Counts::of(&deck);
        open.saved = Some(deck.clone());
        open.gone = None;
        open.deck = deck;
        self.hand.clear();
        self.selecting.clear();
        // Cards of sets it didn't name before.
        if !self.pool_is_wanted() {
            self.load_pool(cx);
        }
        cx.emit(DeckEvent::Changed);
        cx.notify();
    }

    /// Commits the library's changes once edits settle, as the editor's
    /// history does ([`card::history::commit_due`]): a few seconds of
    /// quiet, at most a minute after the first.
    pub(super) fn schedule_commit(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let first = *self.commit_first.get_or_insert(now);
        let wait = card::history::commit_due(first, now).saturating_duration_since(now);
        self.commit_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let Ok(library) = this.update(cx, |this, _| {
                this.commit_first = None;
                this.library.clone()
            }) else {
                return;
            };
            let result = cx.background_spawn(async move { library.commit(None) }).await;
            this.update(cx, |this, cx| {
                this.commit_task = None;
                if let Err(err) = result {
                    this.error = Some(format!("Can't record the deck in the Play library's history: {err:#}"));
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    /// Whether the window (or the deck's tab) may close now: when nothing
    /// is left unsaved, after saving what waits. Edits that can't be saved
    /// hold the close once, saying why and what closing again does, in its
    /// tab ([`DeckEvent::Show`]); the next close (or Close Anyway) keeps them
    /// in the Archive ([`Self::keep_unsaved`]) and closes.
    pub(crate) fn may_close(&mut self, cx: &mut Context<Self>) -> bool {
        self.save_now(cx);
        let Some(open) = self.open.as_ref().filter(|open| open.dirty) else { return true };
        if self.close_refused {
            self.keep_unsaved();
            return true;
        }
        self.close_refused = true;
        let kept = DeckFile::unsaved_name(&shown_name(&open.deck, &open.stem));
        let why = self.save_error.clone().unwrap_or_default();
        self.error = Some(format!(
            "Your edits couldn't be saved: {why}. The window stays open with them. Close the window again, or Close Anyway, to close it: they \
             are then kept in the Archive as \"{kept}\", to restore."
        ));
        cx.emit(DeckEvent::Show);
        cx.notify();
        false
    }

    /// Close Anyway: keeps the edits that can't be saved in Recently
    /// Deleted and closes the window.
    pub(crate) fn close_anyway(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_now(cx);
        self.keep_unsaved();
        window.remove_window();
    }

    /// The open deck's edits that couldn't be saved, as the window or the
    /// app goes: kept in the Play library's archive, to restore, and said
    /// when Play Mode next opens (`Library::keep_unsaved_deck`). If even
    /// that can't be written, in a folder of the system's temporary folder
    /// ([`keep_outside`]), also said when Play Mode next opens.
    pub(super) fn keep_unsaved(&mut self) {
        let Some(open) = self.open.as_mut().filter(|open| open.dirty) else { return };
        match self.library.keep_unsaved_deck(&open.stem, &open.deck) {
            Ok(name) => {
                eprintln!("deck builder: edits that couldn't be saved are in the Archive as \"{name}\"");
                open.dirty = false;
            }
            Err(err) => match keep_outside(self.library.root(), &open.stem, &open.deck) {
                Ok(at) => {
                    // slash-ok: a real file, said on stderr
                    eprintln!("deck builder: edits that couldn't be saved ({err:#}) are in {}", at.display());
                    open.dirty = false;
                }
                Err(also) => eprintln!(
                    "deck builder: edits that couldn't be saved ({err:#}; {also:#}):\n{}",
                    open.deck.to_toml()
                ),
            },
        }
    }

    /// The view goes (its window closes, the app quits): write and commit
    /// what waits. Edits that can't be written now are kept to restore
    /// ([`Self::keep_unsaved`]): a quit can't be held, and a window that
    /// closes past the builder (⌘W on another page) isn't asked.
    pub(super) fn closing(&mut self) {
        if let Err(err) = self.write_pending() {
            eprintln!("deck builder: {err:#}");
            self.keep_unsaved();
        }
        if self.commit_task.take().is_some() {
            self.commit_first = None;
            if let Err(err) = self.library.commit(None) {
                eprintln!("deck builder: {err:#}");
            }
        }
    }

    /// Polls while the builder shows ([`POLL`]).
    pub(super) fn start_polling(&mut self, cx: &mut Context<Self>) {
        if self.polling.is_some() {
            return;
        }
        self.polling = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL).await;
                let Ok(()) = this.update(cx, |this, cx| {
                    let now = cx.background_executor().now();
                    let showing = this.drawn.is_some_and(|drawn| now.saturating_duration_since(drawn) < POLL * 2);
                    if showing {
                        this.poll_now(cx);
                    }
                }) else {
                    break;
                };
            }
        }));
    }

    /// Looks, off the main thread, for changed cards of the other sets the
    /// deck names, or other sets named (the pool is read again; the format's
    /// are the shared pool's to look at), and for the open deck's file
    /// changed on disk.
    pub(crate) fn poll_now(&mut self, cx: &mut Context<Self>) {
        if self.checking {
            return;
        }
        self.checking = true;
        let (library, pool) = (self.library.clone(), self.extras.clone());
        // The format's sets as the collection's pool has them.
        let read: Option<Vec<String>> = self.base.as_ref().map(|base| base.codes().to_vec());
        let file = self.open.as_ref().map(|open| (open.stem.clone(), open.stamp));
        let named = self.open.as_ref().map(|open| deck_codes(&open.deck)).unwrap_or_default();
        let task = cx.background_spawn(async move {
            let (sets, _) = library.sets();
            // Its collection as it is now: another window may have changed its sets.
            let folder = file.as_ref().and_then(|(stem, _)| card::play::split_key(stem).map(|(f, _)| f.to_owned()));
            let collection = folder.and_then(|folder| library.collection(&folder).ok());
            let sets = sets.for_format(collection.as_ref().map(|c| &c.format));
            let format = collection.as_ref().map(|c| c.format.sets.as_slice()).unwrap_or_default();
            let mut wanted: Vec<String> = named.into_iter().filter(|code| !format.contains(code)).collect();
            wanted.sort();
            wanted.dedup();
            let moved = read.is_some_and(|read| read != format);
            let stale = moved || pool.codes() != wanted || (!wanted.is_empty() && pool.is_stale(&sets));
            let disk = file.and_then(|(stem, stamp)| {
                let now = modified(&deck_path(library.root(), &stem));
                (now != stamp).then(|| (stem.clone(), now, library.deck(&stem).ok()))
            });
            (sets, collection, stale, disk)
        });
        cx.spawn(async move |this, cx| {
            let (sets, collection, stale, disk) = task.await;
            this.update(cx, |this, cx| {
                this.checking = false;
                this.sets = sets;
                this.collection = collection;
                if stale {
                    this.load_pool(cx);
                }
                if let Some((stem, stamp, deck)) = disk {
                    this.deck_on_disk(&stem, stamp, deck, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The open deck's file as it is on disk now (`None`: gone or not
    /// readable): taken in, or, when edits wait, they are saved at once,
    /// which keeps both (`write_pending`). A file deleted or broken
    /// elsewhere is left so, and nothing is written, until an edit here.
    pub(super) fn deck_on_disk(
        &mut self,
        stem: &str,
        stamp: Option<SystemTime>,
        disk: Option<DeckFile>,
        cx: &mut Context<Self>,
    ) {
        let file = deck_path(self.library.root(), stem);
        let Some(open) = self.open.as_mut().filter(|open| open.stem == stem) else { return };
        open.stamp = stamp;
        let name = shown_name(&open.deck, stem);
        if same_file(&disk, &open.saved) {
            if open.gone.take().is_some() {
                self.say(format!("{name} is back on disk, as you have it here."));
            }
            return;
        }
        if open.dirty {
            self.save_now(cx);
            return;
        }
        match disk {
            Some(deck) => {
                open.counts = Counts::of(&deck);
                open.deck = deck.clone();
                open.saved = Some(deck);
                open.gone = None;
                self.hand.clear();
                self.selecting.clear();
                self.say("This deck changed on disk and was read again.".into());
            }
            None if !file.exists() => {
                open.gone = Some(Gone::Deleted);
                self.eyes.collapse();
                self.say(format!(
                    "{name} was deleted in another window or app. It stays deleted: Restore brings it back, \
                     and an edit here saves it again."
                ));
            }
            None => {
                open.gone = Some(Gone::Unreadable);
                self.say(format!(
                    "{name}'s file no longer reads (being edited by hand?), so this window leaves it alone \
                     until it does; an edit here is saved as a deck of its own."
                ));
            }
        }
        cx.emit(DeckEvent::Changed);
    }

    /// Restore, for the open deck deleted elsewhere: puts back its latest
    /// deleted file, as the Archive does, and opens
    /// it in its place.
    pub(crate) fn restore_open(&mut self, cx: &mut Context<Self>) -> Result<()> {
        let open = self.open.as_ref().context("Open a deck first.")?;
        if open.dirty {
            // An edit here saves it again anyway.
            self.save_now(cx);
            return Ok(());
        }
        let file = card::play::deck_rel(&open.stem);
        // Alone, or with the folder it was in.
        let entry =
            self.library.deleted_decks().into_iter().find(|entry| entry.original == file || entry.with.contains(&file));
        let entry = entry.context("This deck isn't among the deleted ones any more.")?;
        let keys = self.library.restore(&entry.id)?.keys;
        let own = keys.iter().find(|key| **key == open.stem).or(keys.first());
        let stem = own.cloned().context("The restored deck went missing.")?;
        cx.emit(DeckEvent::Changed);
        let old = self.open.as_ref().map(|open| open.stem.clone()).unwrap_or_default();
        self.open = None;
        self.open_deck(&stem, cx)?;
        if old != stem {
            cx.emit(DeckEvent::Rekeyed(old, stem.clone()));
        }
        let name = self.open.as_ref().map(|open| shown_name(&open.deck, &open.stem)).unwrap_or(stem);
        self.say(format!("Restored {name}."));
        Ok(())
    }
}
