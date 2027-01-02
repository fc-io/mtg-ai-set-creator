//! The agent in Constructed: what a request is told of the library
//! ([`crate::agent::play::PlayContext`]), and carrying out what an answer
//! does to its decks and collections, one history step an answer, and undoing
//! it ([`Workspace::apply_agent_batch`] and
//! [`Workspace::undo_agent_reply`] come here on the Play library).
//!
//! The writes are `card::play::Library`'s ([`Library::apply`]), which
//! checks an answer whole before it writes any of it and never leaves the
//! library. Here the open tabs are kept in step: an open deck's edits are
//! saved first, by the preview's own rules ([`DeckView::settle`]: edits
//! that met another window's save become a deck of their own, and the
//! answer's changes follow them there), and the previews and tabs then
//! follow what was written.

use anyhow::{Context as _, Result, ensure};
use card::attribution::AgentMark;
use card::decks::{DeckFile, Drawn, Part};
use card::play::{DeckOp, Done, PlayChange, collection_of_rel, folder_rel, is_in, key_of_rel};

use super::*;
use crate::agent::play::written::{self, back_of, done_of, redo_one};
use crate::agent::play::{Listed, OpenDeck, PlayContext};
use crate::agent::{AgentAction, Applied, Redone};

/// What was done of an answer.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Step {
    Did,
    Undone,
    Redone,
}

impl Workspace {
    /// The agent's context: the library as its folder and
    /// [`Self::play_context`], its cards not read yet
    /// ([`PlayContext::load`]) unless a view has them already.
    pub(in crate::workspace) fn constructed_context(&self, cx: &App) -> AgentContext {
        AgentContext { root: self.root(cx), play: Some(Box::new(self.play_context(cx))), ..Default::default() }
    }

    /// The collections and decks, the open deck and the others in tabs, as
    /// their previews have them.
    fn play_context(&self, cx: &App) -> PlayContext {
        let open_deck = |view: &Entity<DeckView>| {
            let open = view.read(cx).open.as_ref()?;
            let across = Part::ALL.map(|part| Some(view.read(cx).drawn(part)?.columns));
            Some(OpenDeck { key: open.stem.clone(), deck: open.deck.clone(), across })
        };
        let open = self.active_deck(cx).as_ref().and_then(open_deck);
        let mut tabs: Vec<OpenDeck> = Vec::new();
        for tab in self.all_items().filter_map(TabItem::as_card) {
            let deck = tab.read(cx).deck().and_then(open_deck);
            let new = |deck: &OpenDeck| open.iter().chain(&tabs).all(|other| other.key != deck.key);
            if let Some(deck) = deck.filter(new) {
                tabs.push(deck);
            }
        }
        let listed = |deck: &DeckSummary| Listed {
            key: deck.stem.clone(),
            name: deck.name.clone(),
            main: deck.main,
            flagged: deck.flagged,
        };
        let collection = self.active_collection(cx);
        let (pool, pool_sets) = self.read_pool(collection.as_deref(), cx).unzip();
        PlayContext {
            root: self.root(cx),
            sets: self.constructed.as_ref().map(|c| c.sets.clone()).unwrap_or_default(),
            collections: self.collections().to_vec(),
            decks: self
                .collections()
                .iter()
                .flat_map(|collection| self.decks_of(&collection.folder))
                .map(listed)
                .collect(),
            dirs: self.library().map(Library::deck_folders).unwrap_or_default(),
            shared: self.library().map(PlayContext::shared_of).unwrap_or_default(),
            no_tools: !crate::agent::tools::enabled(),
            message: String::new(),
            question: None,
            swap: None,
            collection,
            open,
            tabs,
            pool: pool.unwrap_or_default(),
            pool_sets,
        }
    }

    /// The cards of the collection in `folder` a view has read already, with
    /// the sets they were read from, for the agent to take while they are as
    /// read ([`crate::agent::play::pools::current`]): the open deck's, else
    /// another open deck's of it, else the collection's shared pool
    /// (`crate::shared_pool`), once read whole.
    fn read_pool(&self, folder: Option<&str>, cx: &App) -> Option<(Arc<card::play::Pool>, card::play::Sets)> {
        let folder = folder?;
        let of_deck = |view: &Entity<DeckView>| {
            let view = view.read(cx);
            let key = view.key()?;
            let own = split_key(key).is_some_and(|(own, _)| own == folder) && !view.pool.codes().is_empty();
            own.then(|| (view.pool.clone(), view.sets.clone()))
        };
        let views = self.active_deck(cx).into_iter().chain(self.open_deck_views().into_iter().map(|(_, view)| view));
        let overview = || {
            let shared = crate::shared_pool::existing(self.library()?, folder, cx)?;
            let shared = shared.read(cx);
            Some((shared.complete()?.clone(), shared.sets().clone()))
        };
        views.filter_map(|view| of_deck(&view)).next().or_else(overview)
    }

    /// Refuses `actions` that aren't this workspace's: a set's in Play Mode,
    /// which would write a set's files, and Constructed's or Limited's
    /// elsewhere.
    pub(in crate::workspace) fn check_play_actions(&self, actions: &[AgentAction]) -> Result<()> {
        let kind = self.kind();
        let own = |action: &AgentAction| {
            kind == match action {
                AgentAction::Play(_) => WorkspaceKind::Constructed,
                AgentAction::Limited(_) => WorkspaceKind::Limited,
                _ => WorkspaceKind::Set,
            }
        };
        ensure!(
            actions.iter().all(own),
            match kind {
                WorkspaceKind::Constructed => "The agent changes only decks and collections here",
                WorkspaceKind::Limited => "The agent changes only your deck in Limited",
                WorkspaceKind::Set => "The agent can't change Play Mode's decks from a set",
            }
        );
        Ok(())
    }

    /// Carries out an answer's changes to decks and collections, all checked
    /// first ([`Self::run_play_changes`]), committed with `mark`. A deck it makes is shown,
    /// as New Deck shows one; a deck it changes stays where it is.
    pub(in crate::workspace) fn apply_play_batch(
        &mut self,
        actions: Vec<AgentAction>,
        mark: &AgentMark,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Vec<Applied>> {
        let mut changes: Vec<PlayChange> = actions
            .into_iter()
            .filter_map(|action| match action {
                AgentAction::Play(edit) => Some(edit.change),
                _ => None,
            })
            .collect();
        if changes.is_empty() {
            return Ok(Vec::new());
        }
        let library = self.library().cloned().context("There is no Play library.")?;
        self.settle_decks(&mut changes, cx).map_err(|err| err.context("nothing of it was written"))?;
        // A sort of an open deck starts from what its preview shows, and what
        // is added goes where that has room.
        for change in &mut changes {
            let PlayChange::EditDeck { key, ops, .. } = change else { continue };
            let Some(view) = self.open_deck_view(key) else { continue };
            if !ops.is_empty() {
                let drawn = |part| Some((part, view.read(cx).drawn(part)?));
                let drawn = Part::ALL.into_iter().filter_map(drawn);
                let steps =
                    drawn.map(|(part, Drawn { columns, points, card })| DeckOp::Drawn { part, columns, points, card });
                ops.splice(0..0, steps);
            }
        }
        library.check(&changes).map_err(|err| err.context("nothing of it was written"))?;
        self.run_play_changes(changes, mark, window, cx)
    }

    /// Saves what the open decks and collections `changes` touch wait to
    /// write, and records what isn't recorded yet as the person's own step,
    /// so the answer's is the answer's alone. A deck whose edits became a deck of their own
    /// (its file was saved elsewhere meanwhile) is changed there, where its
    /// tab is. An error when one can't be saved, or a tab holds text that
    /// doesn't read: nothing is written over those.
    fn settle_decks(&mut self, changes: &mut [PlayChange], cx: &mut Context<Self>) -> Result<()> {
        let in_folder = |key: &str, folder: &str| split_key(key).is_some_and(|(own, _)| own == folder);
        let touches = |change: &PlayChange, key: &str| match change {
            PlayChange::EditDeck { key: own, .. }
            | PlayChange::Comment { key: own, .. }
            | PlayChange::ArchiveDeck { key: own } => own == key,
            PlayChange::FormatSets { folder, .. } | PlayChange::RenameCollection { folder, .. } => {
                in_folder(key, folder)
            }
            PlayChange::RenameFolder { key: own, .. } => is_in(key, own),
            PlayChange::Transfer { key: own, is_dir: false, .. } => own == key,
            PlayChange::Transfer { key: own, is_dir: true, .. } => is_in(key, own),
            PlayChange::NewDeck { .. }
            | PlayChange::NewCollection { .. }
            | PlayChange::NewFolder { .. }
            | PlayChange::RemoveFolder { .. }
            | PlayChange::RestoreDeck { .. } => false,
        };
        for tab in self.all_items().filter_map(TabItem::as_card).cloned().collect::<Vec<_>>() {
            let path = tab.read(cx).path().to_path_buf();
            let Some(folder) = self.collection_of(&path) else { continue };
            let own = match self.deck_key_of(&path) {
                Some(key) => changes.iter().any(|change| touches(change, &key)),
                None => changes.iter().any(|c| {
                    matches!(c, PlayChange::FormatSets { folder: f, .. } | PlayChange::RenameCollection { folder: f, .. } if *f == folder)
                }),
            };
            if own {
                self.settle_tab(&tab, cx)?;
            }
        }
        for (key, _) in self.open_deck_views() {
            if !changes.iter().any(|change| touches(change, &key)) {
                continue;
            }
            let now = self.settle_deck(&key, cx)?;
            if now == key {
                continue;
            }
            for change in changes.iter_mut() {
                if let PlayChange::EditDeck { key: own, .. }
                | PlayChange::Comment { key: own, .. }
                | PlayChange::ArchiveDeck { key: own }
                | PlayChange::Transfer { key: own, is_dir: false, .. } = change
                    && *own == key
                {
                    own.clone_from(&now);
                }
            }
        }
        if let Some(library) = self.library()
            && let Err(err) = library.commit(None)
        {
            // They stay pending, and go in with the answer's.
            eprintln!("mtg-ai-set-creator: the Play library's history: {err:#}");
        }
        Ok(())
    }

    /// Writes what `tab` waits to write; an error when its text doesn't read.
    fn settle_tab(&self, tab: &Entity<crate::card_tab::CardTab>, cx: &mut Context<Self>) -> Result<()> {
        if let Some(err) = tab.read(cx).parse_error() {
            let name = card::paths::rel(&self.root(cx), tab.read(cx).path());
            anyhow::bail!("the text in {name}'s tab doesn't read ({err}): fix it or undo it first");
        }
        tab.update(cx, |tab, cx| tab.write_now(cx));
        Ok(())
    }

    /// Saves what the deck `key` waits to write in its tabs and preview,
    /// for a change to its file from outside them; its key now (its edits
    /// may have become a deck of their own, which its tabs then show).
    pub(in crate::workspace) fn settle_deck(&mut self, key: &str, cx: &mut Context<Self>) -> Result<String> {
        let Some(view) = self.open_deck_view(key) else { return Ok(key.to_owned()) };
        for tab in self.all_items().filter_map(TabItem::as_card).cloned().collect::<Vec<_>>() {
            if tab.read(cx).deck() == Some(&view) {
                self.settle_tab(&tab, cx)?;
            }
        }
        view.update(cx, |view, cx| view.settle(cx))?;
        let now = view.read(cx).key().unwrap_or(key).to_owned();
        if now != key {
            self.deck_moved(key, &now, cx);
        }
        Ok(now)
    }

    /// A deck an answer only laid out otherwise (its cards the same) has
    /// that as a step of its own undo, as a sort picked in its preview.
    /// Undoing the answer takes that step back while it is the last, and
    /// redoing it makes the step again, as ⌘Z and ⌘⇧Z do. Any other change
    /// of an answer's ends the deck's steps (`card::steps`).
    pub(super) fn step_sorts(&mut self, library: &Library, done: &[Done], how: Step) {
        let Some(constructed) = self.constructed.as_mut() else { return };
        for done in done {
            let Done::Updated { file, before } = done else { continue };
            let Some(key) = key_of_rel(file) else { continue };
            let (Ok(before), Ok(after)) = (DeckFile::parse(before), library.deck(&key)) else { continue };
            let held = |deck: &DeckFile| {
                Part::ALL.map(|part| {
                    let mut lines = deck.list_text(part).to_vec();
                    lines.sort();
                    (lines, deck.basics_of(part))
                })
            };
            let (from, to) = (before.cards(), after.cards());
            if from == to || held(&before) != held(&after) {
                continue;
            }
            let mut steps = constructed.steps.entry(key).or_default().borrow_mut();
            // The deck's own step there and back, if that is the one.
            let mut turned = steps.clone();
            let own = match how {
                Step::Did => None,
                Step::Undone => turned.undo(&from),
                Step::Redone => turned.redo(&from),
            };
            match own == Some(to.clone()) {
                true => *steps = turned,
                false if how == Step::Undone => {}
                false => steps.did(from, to),
            }
        }
    }

    /// The tabs, previews and tree after `done` was written.
    pub(super) fn follow_play(&mut self, done: &[Done], window: &mut Window, cx: &mut Context<Self>) {
        for done in done {
            match done {
                Done::Created { file } => {
                    if let Some(key) = key_of_rel(file) {
                        self.open_folders_of(&key);
                    } else if let Some(folder) = collection_of_rel(file) {
                        self.expanded.extend(self.collection_folders(folder));
                    }
                }
                Done::Updated { file, .. } => match (key_of_rel(file), collection_of_rel(file)) {
                    (Some(key), _) => {
                        if let Some(view) = self.open_deck_view(&key) {
                            view.update(cx, |view, cx| view.reread(cx));
                        }
                    }
                    (None, Some(folder)) => self.collection_written(folder, folder, window, cx),
                    (None, None) => {}
                },
                Done::Renamed { from, to } => match (key_of_rel(from), key_of_rel(to)) {
                    (Some(from), Some(to)) => self.deck_moved(&from, &to, cx),
                    _ => {
                        let folder = |rel: &str| rel.rsplit('/').next().unwrap_or_default().to_owned();
                        self.collection_written(&folder(from), &folder(to), window, cx);
                    }
                },
                Done::Commented { .. } | Done::Uncommented { .. } => {}
                Done::Transferred(done) => self.transferred(done, cx),
                Done::FolderMade { key, .. } => {
                    self.open_folders_of(key);
                    self.expanded.insert(self.root(cx).join(folder_rel(key)));
                }
                Done::Restored { keys, .. } => keys.iter().for_each(|key| self.open_folders_of(key)),
                Done::FolderRenamed { from, to } => {
                    self.folder_moved(&card::play::Moved { from: from.clone(), to: to.clone() }, cx)
                }
                Done::FolderGone { key, .. } => self.folder_closed(key, window, cx),
                Done::Archived { file, .. } => {
                    let Some(path) = self.library().map(|library| library.root().join(file)) else { continue };
                    self.close_path(&path, window, cx);
                    if let (Some(key), Some(constructed)) = (key_of_rel(file), self.constructed.as_mut()) {
                        constructed.views.remove(&key);
                    }
                }
            }
        }
        self.library_edited(cx);
    }

    /// Shows the first deck `done` made, else the first format's cards.
    pub(super) fn show_made(&mut self, done: &[Done], window: &mut Window, cx: &mut Context<Self>) {
        let files = done.iter().filter_map(|done| match done {
            Done::Created { file } => Some(file.as_str()),
            _ => None,
        });
        let files: Vec<&str> = files.collect();
        let back = done.iter().find_map(|done| match done {
            Done::Restored { keys, .. } => keys.first().cloned(),
            _ => None,
        });
        if let Some(key) = files.iter().find_map(|file| key_of_rel(file)).or(back) {
            self.open_deck(&key, window, cx);
        } else if let Some(folder) = files.iter().find_map(|file| collection_of_rel(file)) {
            self.open_format_cards(folder, window, cx);
        }
    }

    /// Undoes an answer's changes, last first; the edits made since are
    /// saved and recorded already. How many it undid; the status bar says
    /// what it left. Each undone keeps how to make it again
    /// ([`Applied::back`]).
    pub(in crate::workspace) fn undo_play_reply(
        &mut self,
        applied: &mut [Applied],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> usize {
        let Some(library) = self.library().cloned() else { return 0 };
        let (mut undone, mut left) = (Vec::new(), Vec::new());
        for chip in applied.iter_mut().rev().filter(|chip| chip.back.is_none()) {
            let Some(done) = done_of(library.root(), chip) else { continue };
            // Its collection may have got sets for it, and with them a name.
            let (done, sets) = self.with_added_sets(done);
            let (did, why) = library.undo(std::slice::from_ref(&done));
            left.extend(why);
            for did in did {
                let did = match (&sets, chip.play.as_deref()) {
                    (Some(sets), Some(first)) => self.sets_back(did, first, sets, window, cx),
                    _ => did,
                };
                chip.back = back_of(library.root(), chip, &did);
                undone.push(did);
            }
        }
        self.follow_play(&undone, window, cx);
        self.step_sorts(&library, &undone, Step::Undone);
        if !left.is_empty() {
            self.notice = Some(left.join(". ").into());
        }
        self.reviews_changed(cx);
        if !undone.is_empty() {
            let message = history::describe_reply(applied, library.root()).map(|message| format!("Undo {message}"));
            self.commit_history(message, cx);
        }
        cx.notify();
        undone.len()
    }

    /// Makes what [`Self::undo_play_reply`] undid again, in the answer's
    /// order: only where a deck or a collection still is as the Undo left it.
    pub(in crate::workspace) fn redo_play_reply(
        &mut self,
        applied: &mut [Applied],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Redone {
        let mut redone = Redone::default();
        let Some(library) = self.library().cloned() else { return redone };
        let (mut did, mut made) = (Vec::new(), Vec::new());
        for chip in applied.iter_mut() {
            let Some(back) = chip.back.clone() else { continue };
            match redo_one(&library, chip, &back) {
                Ok(done) => {
                    // Archived again, it is another entry.
                    if let Some(Done::Archived { .. }) = &done {
                        chip.moved = done.iter().flat_map(|done| written::chip(library.root(), done).moved).collect();
                    }
                    chip.back = None;
                    redone.done += 1;
                    did.extend(done);
                    made.push(chip.clone());
                }
                Err(err) => redone.left.push(format!("{} ({err:#})", card::paths::rel(library.root(), &chip.path))),
            }
        }
        self.follow_play(&did, window, cx);
        self.step_sorts(&library, &did, Step::Redone);
        if !did.is_empty() {
            let message = history::describe_reply(&made, library.root()).map(|message| format!("Redo {message}"));
            self.commit_history(message, cx);
        }
        self.reviews_changed(cx);
        cx.notify();
        redone
    }
}
