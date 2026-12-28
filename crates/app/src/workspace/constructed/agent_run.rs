//! An answer's changes to the library, made one after another
//! ([`Workspace::apply_play_batch`]): those to decks and collections
//! together, then the library's own steps (a deck moved), each as the
//! sidebar makes it. A move that takes decks from others is never made for
//! the person: the app asks them, as it does when they move one themselves
//! ([`super::transfer`]), and the rest of the answer waits for what they
//! say. The panel is told what came of each change ([`Became`]).

use std::collections::VecDeque;

use anyhow::{Context as _, Result};
use card::attribution::AgentMark;
use card::play::{Done, How, Names, PlayChange, deck_rel};
use futures::channel::oneshot;

use super::agent::Step;
use super::transfer::Leaving;
use super::*;
use crate::agent::Applied;
use crate::agent::play::written::chip;

/// What came of a change that wasn't made as the answer has it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Unmade {
    /// It waits for the person's answer, or for one before it.
    Waits,
    /// The person said no.
    Cancelled,
    /// The person chose a copy instead of a move.
    Copied,
    /// It couldn't be, and why.
    Failed(String),
}

/// What making an answer's changes did, for its message in the chat.
#[derive(Debug, Default)]
pub(crate) struct Became {
    pub(crate) applied: Vec<Applied>,
    /// The changes not made as given, by their place in the batch.
    pub(crate) unmade: Vec<(usize, Unmade)>,
    /// The file each change is about, where it isn't where the list has it.
    pub(crate) files: Vec<(usize, String)>,
    /// What the player should know, a sentence or so each.
    pub(crate) said: Vec<String>,
    /// The rest of it, once the person has answered.
    pub(crate) rest: Option<oneshot::Receiver<Became>>,
}

impl Became {
    /// Whether there is more to tell than what was applied.
    fn matters(&self) -> bool {
        !self.unmade.is_empty() || !self.said.is_empty() || !self.files.is_empty() || self.rest.is_some()
    }
}

/// An answer's changes on their way.
pub(super) struct AgentRun {
    changes: VecDeque<(usize, PlayChange)>,
    names: Names,
    mark: AgentMark,
    told: Became,
    /// The decks the changes are about, as they name them.
    decks: Vec<(usize, String)>,
    /// Whether some were made, so a failure is one partway.
    error: Option<anyhow::Error>,
    reply: Option<oneshot::Sender<Became>>,
}

impl Workspace {
    /// Makes `changes`, all checked, as `mark`'s; what was applied, the rest
    /// in [`Self::take_agent_told`].
    pub(super) fn run_play_changes(
        &mut self,
        changes: Vec<PlayChange>,
        mark: &AgentMark,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Vec<Applied>> {
        let mut changes: Vec<(usize, PlayChange)> = changes.into_iter().enumerate().collect();
        changes.sort_by_key(|(_, change)| change.order());
        let decks = changes.iter().filter_map(|(ix, change)| match change {
            PlayChange::Transfer { key, is_dir: false, how: How::Move, .. }
            | PlayChange::EditDeck { key, .. }
            | PlayChange::Comment { key, .. } => Some((*ix, key.clone())),
            _ => None,
        });
        let mut run = AgentRun {
            decks: decks.collect(),
            changes: changes.into(),
            names: Names::default(),
            mark: mark.clone(),
            told: Became::default(),
            error: None,
            reply: None,
        };
        let finished = self.go_on(&mut run, window, cx);
        let mut told = std::mem::take(&mut run.told);
        let applied = std::mem::take(&mut told.applied);
        let error = run.error.take();
        if !finished {
            let (reply, rest) = oneshot::channel();
            run.reply = Some(reply);
            told.rest = Some(rest);
            told.unmade.extend(run.changes.iter().map(|(ix, _)| (*ix, Unmade::Waits)));
            if let Some(constructed) = self.constructed.as_mut() {
                constructed.agent_runs.push_back(run);
            }
            self.ask_for_agent(window, cx);
        }
        if let Some(constructed) = self.constructed.as_mut() {
            constructed.agent_told = Some(told).filter(Became::matters);
        }
        cx.notify();
        match error {
            None => Ok(applied),
            Some(error) if applied.is_empty() => Err(error.context("nothing of it was written")),
            Some(error) => Err(anyhow::Error::new(crate::agent::Stopped { applied, error })),
        }
    }

    /// What the last batch did beside what it applied.
    pub(crate) fn take_agent_told(&mut self) -> Option<Became> {
        self.constructed.as_mut()?.agent_told.take()
    }

    /// Makes the changes of `run` that are left, up to one the person is to
    /// be asked about; whether it got to the end.
    fn go_on(&mut self, run: &mut AgentRun, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(library) = self.library().cloned() else { return true };
        let library = library.marked(&run.mark);
        let mut written: Vec<Done> = Vec::new();
        while let Some((ix, change)) = run.changes.pop_front() {
            if !change.is_step() {
                match library.apply_checked(std::slice::from_ref(&change), &mut run.names) {
                    Ok(done) => written.extend(done),
                    // It stops there, as any answer's write that fails.
                    Err(halted) => {
                        written.extend(halted.done);
                        run.error = Some(halted.error);
                        let left = std::mem::take(&mut run.changes);
                        let left = std::iter::once(ix).chain(left.into_iter().map(|(ix, _)| ix));
                        run.told.unmade.extend(left.map(|ix| (ix, Unmade::Failed(String::new()))));
                        break;
                    }
                }
                continue;
            }
            self.take_in(run, std::mem::take(&mut written), true, window, cx);
            let asks = match &change {
                PlayChange::Transfer { key, is_dir, into, how } => {
                    let key = if *is_dir { run.names.folder(key) } else { run.names.deck(key) };
                    library.leaves_shared(&key, *is_dir, &run.names.folder(into), *how)
                }
                _ => false,
            };
            if asks {
                run.changes.push_front((ix, change));
                return false;
            }
            self.make_step(run, ix, &change, None, window, cx);
        }
        self.take_in(run, written, false, window, cx);
        let moved = |(ix, key): &(usize, String)| {
            let now = run.names.deck(key);
            (now != *key).then(|| (*ix, deck_rel(&now)))
        };
        for done in run.told.applied.iter().filter_map(|chip| chip.play.as_deref()) {
            if let Done::Commented { key, .. } = done {
                let folder = card::play::folder_of(key);
                let shared = library.is_shared(split_key(key).map_or("", |(own, _)| own));
                let who = if shared { ": the others who share it see it once it syncs" } else { "" };
                let (name, place) = (self.row_name(key, false), self.folder_name(&folder));
                run.told.said.push(format!("Posted in the review of {name} in {place}{who}. Its flag is as it was."));
            }
        }
        run.told.files = run.decks.iter().filter_map(moved).collect();
        true
    }

    /// The window and the history after `done` was written; at once when
    /// steps of their own follow (`before_step`).
    fn take_in(
        &mut self,
        run: &mut AgentRun,
        done: Vec<Done>,
        before_step: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if done.is_empty() && (before_step || !run.told.applied.is_empty()) {
            return;
        }
        let Some(library) = self.library().cloned() else { return };
        self.follow_play(&done, window, cx);
        self.step_sorts(&library, &done, Step::Did);
        let applied: Vec<Applied> = done.iter().map(|done| chip(library.root(), done)).collect();
        self.show_made(&done, window, cx);
        // None for a note alone, which changes only a deck's thread: the
        // library then says so itself.
        let message = history::describe_reply(&applied, library.root());
        match before_step {
            true => {
                if let Err(err) = library.commit_as(message.as_deref(), Some(&run.mark)) {
                    // They stay pending, and go in with the next.
                    eprintln!("mtg-ai-set-creator: the Play library's history: {err:#}");
                }
            }
            false => self.commit_history_as(message, Some(run.mark.clone()), cx),
        }
        self.reviews_changed(cx);
        run.told.applied.extend(applied);
    }

    /// Makes the step `change`, a transfer as `how` when the person said so.
    fn make_step(
        &mut self,
        run: &mut AgentRun,
        ix: usize,
        change: &PlayChange,
        how: Option<How>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let result = (|| {
            let library = self.library().context("There is no Play library.")?.marked(&run.mark);
            match change {
                PlayChange::Transfer { key, is_dir, into, how: asked } => {
                    let key = if *is_dir { run.names.folder(key) } else { run.names.deck(key) };
                    let into = run.names.folder(into);
                    let done = self.transfer_with(&library, &key, *is_dir, &into, how.unwrap_or(*asked), cx)?;
                    let (done, said) = done.context("it is there already")?;
                    run.told.said.push(said);
                    Ok(vec![Done::Transferred(done)])
                }
                change => {
                    let done = library
                        .apply_checked(std::slice::from_ref(change), &mut run.names)
                        .map_err(|halted| halted.error)?;
                    self.follow_play(&done, window, cx);
                    self.sync_history(cx);
                    self.show_made(&done, window, cx);
                    if let [Done::Restored { keys, folder }] = done.as_slice() {
                        let key = folder.as_ref().unwrap_or(&keys[0]);
                        let (name, place) = (self.row_name(key, folder.is_some()), card::play::folder_of(key));
                        run.told.said.push(format!("Restored {name} to {}.", self.folder_name(&place)));
                    }
                    Ok(done)
                }
            }
        })();
        let result: Result<Vec<Done>> = result;
        match result {
            Ok(done) => {
                let root = self.root(cx);
                if matches!(change, PlayChange::Transfer { .. }) {
                    done.iter().for_each(|done| run.names.follow(done));
                }
                run.told.applied.extend(done.iter().map(|done| chip(&root, done)));
            }
            Err(err) => run.told.unmade.push((ix, Unmade::Failed(format!("{err:#}")))),
        }
    }

    /// Asks the person about the first move that waits for them, unless a
    /// question is there.
    pub(super) fn ask_for_agent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(library) = self.library().cloned() else { return };
        let Some(constructed) = self.constructed.as_mut().filter(|c| c.leaving.is_none()) else { return };
        let Some(run) = constructed.agent_runs.front() else { return };
        let Some((_, PlayChange::Transfer { key, is_dir, into, .. })) = run.changes.front() else { return };
        let key = if *is_dir { run.names.folder(key) } else { run.names.deck(key) };
        let into = run.names.folder(into);
        let decks = library.decks_in(&key, *is_dir).len();
        let focus = cx.focus_handle();
        constructed.leaving =
            Some(Leaving { is_dir: *is_dir, key, into, decks, focus: focus.clone(), for_agent: true });
        // The keys stay where the person is writing: an Enter or a letter
        // meant for a message must not answer it.
        cx.defer_in(window, move |this, window, cx| {
            if !this.agent.read(cx).is_writing(cx) {
                focus.focus(window, cx);
            }
        });
        cx.notify();
    }

    /// The person answered the question of the first run that waits: moved,
    /// copied, or left as it was. The rest of its answer follows.
    pub(super) fn answered_for_agent(&mut self, how: Option<How>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut run) = self.constructed.as_mut().and_then(|c| c.agent_runs.pop_front()) else { return };
        if let Some((ix, change)) = run.changes.pop_front() {
            match how {
                Some(how) => {
                    self.make_step(&mut run, ix, &change, Some(how), window, cx);
                    let made = !run.told.unmade.iter().any(|(at, _)| *at == ix);
                    if made && how == How::Copy {
                        run.told.unmade.push((ix, Unmade::Copied));
                    }
                }
                None => {
                    if let PlayChange::Transfer { key, is_dir, .. } = &change {
                        let key = if *is_dir { run.names.folder(key) } else { run.names.deck(key) };
                        let (name, home) =
                            (self.row_name(&key, *is_dir), self.folder_name(&card::play::folder_of(&key)));
                        run.told.said.push(format!("You cancelled the move: {name} stays in {home}."));
                    }
                    run.told.unmade.push((ix, Unmade::Cancelled));
                }
            }
        }
        match self.go_on(&mut run, window, cx) {
            true => {
                if let Some(error) = run.error.take() {
                    run.told.said.push(format!("It stopped partway: {error:#}"));
                }
                // The chat may be deleted by now: then the status bar alone
                // has said it.
                if let Some(reply) = run.reply.take() {
                    reply.send(std::mem::take(&mut run.told)).ok();
                }
            }
            // The next of its questions.
            false => {
                if let Some(constructed) = self.constructed.as_mut() {
                    constructed.agent_runs.push_front(run);
                }
            }
        }
        self.ask_for_agent(window, cx);
    }

    /// A transfer an answer made, as it is by now: when the status bar's
    /// offer gave the format it came to its sets, that may have renamed its
    /// collection; with the sets from before, to put back.
    pub(super) fn with_added_sets(&mut self, done: Done) -> (Done, Option<Vec<String>>) {
        let Some(constructed) = self.constructed.as_mut() else { return (done, None) };
        let own = constructed
            .transferred
            .as_ref()
            .is_some_and(|last| matches!(&done, Done::Transferred(own) if *own == last.first));
        match constructed.transferred.take_if(|_| own) {
            Some(last) => (Done::Transferred(last.done), last.sets_before),
            None => (done, None),
        }
    }

    /// After `did` took the transfer `first` back: the format it was in has the
    /// sets it had `before`, and its collection its name; `did` as that is.
    pub(super) fn sets_back(
        &mut self,
        did: Done,
        first: &Done,
        before: &[String],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Done {
        let (Done::Transferred(mut back), Done::Transferred(first)) = (did.clone(), first) else { return did };
        self.library_edited(cx);
        let there = split_key(&back.from).map_or("", |(folder, _)| folder).to_owned();
        let result = self.drop_unused_sets(&there, before, window, cx);
        let named = split_key(&first.to).is_some_and(|(folder, _)| self.collection(folder).is_some());
        if result.is_ok() && named {
            back.from.clone_from(&first.to);
        }
        self.say_error(result, cx);
        Done::Transferred(back)
    }
}
