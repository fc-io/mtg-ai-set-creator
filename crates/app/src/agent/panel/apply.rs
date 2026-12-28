//! Writing an answer's changes, as soon as it arrives, a batch at a
//! time. An answer may make up to [`actions::MAX_ACTIONS`] changes;
//! writing them all at once would hold the window for a while, so they go
//! to the workspace in batches ([`actions::batch`]), one per turn of the
//! event loop, with "Applying 24 of 120…" over the answer's changes
//! meanwhile. The first batch opens a card as an answer's changes do; the
//! later ones only add their chips. Each batch's items are marked written
//! as it is, so a switch of sets leaves the rest "not written". A chat's
//! answers are written one after another; a job's next round waits until
//! its last round's are ([`super::rounds`]).

use std::collections::{HashSet, VecDeque};
use std::task::Poll;

use gpui_kit::*;

use super::{AgentPanel, Message};
use crate::agent::review::{self, ReviewItem, ReviewKind};
use crate::agent::{AgentAction, Role, actions};

/// What is left to write of an answer.
pub(super) enum Left {
    /// Its list's items to write, a batch at a time.
    Items(VecDeque<Vec<usize>>),
    /// Actions carried out directly (opening cards), by batch.
    Actions(VecDeque<Vec<AgentAction>>),
}

/// A chat's answer being written a batch at a time.
pub(super) struct Applying {
    /// The chat's message whose changes these are.
    pub(super) ix: usize,
    pub(super) left: Left,
    pub(super) done: usize,
    pub(super) total: usize,
    /// The items that wait for the player's answer to a question of the
    /// app's ([`super::play_asks`]).
    pub(super) asks: Vec<usize>,
}

impl Applying {
    /// "Applying 24 of 120…".
    pub(super) fn label(&self) -> String {
        if !self.asks.is_empty() {
            return "Waiting for your answer to the app's question…".into();
        }
        format!("Applying {} of {}…", self.done, self.total)
    }

    /// The items or actions not written yet.
    fn unwritten(&self) -> usize {
        match &self.left {
            Left::Items(batches) => batches.iter().map(Vec::len).sum(),
            Left::Actions(batches) => batches.iter().map(Vec::len).sum(),
        }
    }
}

/// The pending items of `items` in batches of what [`actions::batch`]
/// lets through at once, in order: a batch ends where its actions would
/// go over. Every rename is in the last batch, made together after the
/// list's other changes (one pass over the references, one history
/// commit; `actions::batches`).
pub(super) fn item_batches(items: &[ReviewItem], root: &std::path::Path) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = Vec::new();
    let mut current: Vec<usize> = Vec::new();
    let mut taken: Vec<AgentAction> = Vec::new();
    let pending = items.iter().enumerate().filter(|(_, item)| item.is_pending());
    let (renames, others): (Vec<_>, Vec<_>) = pending.partition(|(_, item)| item.kind == ReviewKind::Rename);
    for (ix, item) in others {
        let mut with = taken.clone();
        with.extend(item.agent_actions(root));
        let (_, later) = actions::batch(with.clone());
        if !later.is_empty() && !current.is_empty() {
            out.push(std::mem::take(&mut current));
            with = item.agent_actions(root);
        }
        current.push(ix);
        taken = with;
    }
    if !current.is_empty() {
        out.push(current);
    }
    let renames: Vec<usize> = renames.into_iter().map(|(ix, _)| ix).collect();
    match out.last_mut() {
        _ if renames.is_empty() => {}
        Some(last) => last.extend(renames),
        None => out.push(renames),
    }
    out
}

/// Returns once, letting the event loop draw and take input first.
async fn yield_now() {
    let mut yielded = false;
    futures::future::poll_fn(|cx| match std::mem::replace(&mut yielded, true) {
        true => Poll::Ready(()),
        false => {
            cx.waker().wake_by_ref();
            Poll::Pending
        }
    })
    .await
}

impl AgentPanel {
    /// Writes what is `left` of message `ix` of chat `id` a batch at a
    /// time, after `done` of `total`.
    pub(super) fn start_applying(
        &mut self,
        id: &str,
        ix: usize,
        left: Left,
        (done, total): (usize, usize),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(chat) = self.chat_mut(id) else { return };
        // Another answer's changes are written first.
        if chat.applying.is_some() {
            chat.apply_queue.push(Applying { ix, left, done, total, asks: Vec::new() });
            return;
        }
        chat.applying = Some(Applying { ix, left, done, total, asks: Vec::new() });
        self.spawn_applying(id, window, cx);
    }

    /// Writes chat `id`'s `applying` a batch per turn of the event loop.
    pub(super) fn spawn_applying(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let id = id.to_string();
        cx.spawn_in(window, async move |this, cx| {
            loop {
                yield_now().await;
                let more = this.update_in(cx, |this, window, cx| this.apply_next(&id, window, cx));
                if !more.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    /// Writes the next batch of chat `id`'s answer; whether more is left.
    fn apply_next(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let root = self.root.clone().unwrap_or_default();
        let Some(chat) = self.chat_mut(id) else { return false };
        let Some(applying) = chat.applying.as_mut() else { return false };
        let ix = applying.ix;
        let mut items = Vec::new();
        let (actions, count) = match &mut applying.left {
            Left::Items(batches) => {
                let Some(batch) = batches.pop_front() else { return self.done_applying(id, window, cx) };
                let chosen: HashSet<usize> = batch.iter().copied().collect();
                let Some(message) = chat.messages.get_mut(ix) else { return self.done_applying(id, window, cx) };
                let actions = review::decide(&mut message.review, &root, |i| chosen.contains(&i), false);
                items = batch.clone();
                items.sort();
                (actions, batch.len())
            }
            Left::Actions(batches) => {
                let Some(batch) = batches.pop_front() else { return self.done_applying(id, window, cx) };
                let count = batch.len();
                (batch, count)
            }
        };
        let mark = self.chat_ref(id).and_then(|chat| chat.mark.clone()).unwrap_or_default();
        let result =
            self.workspace.update(cx, |workspace, cx| workspace.apply_agent_batch(actions, false, &mark, window, cx));
        let Some(chat) = self.chat_mut(id) else { return false };
        match result {
            Ok(Ok(applied)) => {
                if let Some(message) = chat.messages.get_mut(ix) {
                    message.applied.extend(applied);
                    message.undone = false;
                }
            }
            Ok(Err(err)) => {
                // Stopped partway: what it changed before is the message's,
                // for Undo.
                let err = match err.downcast::<crate::agent::Stopped>() {
                    Ok(stopped) => {
                        if let Some(message) = chat.messages.get_mut(ix) {
                            message.applied.extend(stopped.applied);
                            message.undone = false;
                        }
                        stopped.error.context("stopped partway (what it changed before is listed, to undo)")
                    }
                    Err(err) => err,
                };
                chat.messages.push(Message::new(Role::Error, format!("Couldn't apply that: {err:#}")));
            }
            Err(_) => {}
        }
        if let Some(applying) = chat.applying.as_mut() {
            applying.done += count;
        }
        // Part of it may wait for the player, or not have been possible.
        if self.play_told(id, ix, &items, window, cx) {
            return false;
        }
        let Some(chat) = self.chat_mut(id) else { return false };
        let left = chat.applying.as_ref().is_some_and(|applying| match &applying.left {
            Left::Items(batches) => !batches.is_empty(),
            Left::Actions(batches) => !batches.is_empty(),
        });
        if !left {
            return self.done_applying(id, window, cx);
        }
        cx.notify();
        true
    }

    /// Chat `id`'s answer is written: saves the chat; writes the next
    /// answer's changes, or checks the files it wrote ([`super::repair`]),
    /// then [`Self::after_check`].
    pub(super) fn done_applying(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let root = self.root.clone();
        let mut written = None;
        // Its list, notes and Undo came after the text it scrolled to.
        if self.chat.is(id) {
            self.scroll_to_bottom();
        }
        if let Some(chat) = self.chat_mut(id) {
            written = chat.applying.take().map(|applying| applying.ix);
            super::chats::save(root.as_deref(), chat);
            if !chat.apply_queue.is_empty() {
                chat.applying = Some(chat.apply_queue.remove(0));
                self.spawn_applying(id, window, cx);
                return false;
            }
        }
        // What comes next waits for the check, and a repair round.
        if written.is_some_and(|ix| self.check_written(id, ix, window, cx)) {
            cx.notify();
            return false;
        }
        self.after_check(id, window, cx);
        false
    }

    /// Chat `id`'s answer is written and checked: starts the job's next
    /// round that waited for it, or the next queued message, or puts the
    /// chat back to its file if it isn't shown and waits for nothing else.
    pub(super) fn after_check(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let next_round = self.chat_ref(id).and_then(|chat| chat.deferred.as_ref().map(|deferred| deferred.delay));
        if let Some(delay) = next_round {
            self.start_round(id, delay, window, cx);
        }
        self.queue_next(id, window, cx);
        self.background.retain(|chat| !chat.is(id) || chat.busy());
        cx.notify();
    }

    /// Writes every item of message `ix` of chat `id` not written yet,
    /// shown or not, a batch per turn.
    pub(super) fn apply_items(&mut self, id: &str, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root.clone().unwrap_or_default();
        let Some(message) = self.chat_ref(id).and_then(|chat| chat.messages.get(ix)) else { return };
        let batches = item_batches(&message.review, &root);
        let total = batches.iter().map(Vec::len).sum();
        if total > 0 {
            self.start_applying(id, ix, Left::Items(batches.into()), (0, total), window, cx);
        }
    }

    /// The batches still to write of every chat's answers are dropped (the
    /// set is switched): the items stay "not written"; actions to carry
    /// out directly say how many weren't written.
    pub(super) fn drop_applying(&mut self) {
        let root = self.root.clone();
        for chat in std::iter::once(&mut self.chat).chain(&mut self.background) {
            let queued = std::mem::take(&mut chat.apply_queue);
            let Some(applying) = chat.applying.take() else { continue };
            let unwritten = applying.unwritten() + queued.iter().map(Applying::unwritten).sum::<usize>();
            if unwritten > 0 {
                let note = format!("{unwritten} of the answer's changes weren't written: the set was switched.");
                chat.messages.push(Message::new(Role::Error, note));
                super::chats::save(root.as_deref(), chat);
            }
        }
    }

    /// What the changes of message `ix` of the shown chat say while they
    /// are written.
    pub(super) fn applying_label(&self, ix: usize) -> Option<String> {
        self.chat.applying.as_ref().filter(|applying| applying.ix == ix).map(Applying::label)
    }
}

#[cfg(test)]
mod tests {
    use super::item_batches;
    use crate::agent::actions::BATCH_WRITES;
    use crate::agent::review::{ReviewAction, ReviewItem, ReviewKind, ReviewStatus};

    fn item(name: &str, status: ReviewStatus) -> ReviewItem {
        ReviewItem {
            kind: ReviewKind::Create,
            title: name.into(),
            file: String::new(),
            changes: Vec::new(),
            art: 0,
            actions: vec![ReviewAction::Create {
                toml: format!("name = \"{name}\"\n"),
                folder: String::new(),
                from: None,
            }],
            status,
        }
    }

    #[test]
    fn pending_items_go_in_batches_of_what_one_batch_writes() {
        let dir = tempfile::tempdir().unwrap();
        let mut items: Vec<ReviewItem> =
            (0..BATCH_WRITES * 2 + 3).map(|i| item(&format!("Card {i}"), ReviewStatus::Pending)).collect();
        items[0].status = ReviewStatus::Rejected;
        items[5].status = ReviewStatus::Accepted;
        let batches = item_batches(&items, dir.path());
        assert_eq!(batches.iter().map(Vec::len).collect::<Vec<_>>(), [BATCH_WRITES, BATCH_WRITES, 1]);
        assert_eq!(batches[0][0], 1, "decided items are left out");
        assert!(!batches.concat().contains(&5));
        assert!(item_batches(&items[..1], dir.path()).is_empty());
    }

    fn rename(n: usize) -> ReviewItem {
        let action = ReviewAction::Rename { from: format!("card/c{n}.toml"), to: format!("card/k{n}.toml") };
        ReviewItem { kind: ReviewKind::Rename, actions: vec![action], ..item(&format!("C{n}"), ReviewStatus::Pending) }
    }

    #[test]
    fn renames_go_in_the_last_batch_together() {
        let dir = tempfile::tempdir().unwrap();
        // Renames among new cards, at the start, the middle and the end.
        let mut items: Vec<ReviewItem> =
            (0..BATCH_WRITES * 2).map(|i| item(&format!("Card {i}"), ReviewStatus::Pending)).collect();
        for at in [0, BATCH_WRITES, items.len()] {
            items.insert(at, rename(at));
        }
        let renames: Vec<usize> =
            items.iter().enumerate().filter(|(_, i)| i.kind == ReviewKind::Rename).map(|(ix, _)| ix).collect();
        let batches = item_batches(&items, dir.path());
        let (last, earlier) = batches.split_last().unwrap();
        assert!(renames.iter().all(|ix| last.contains(ix)), "{batches:?}");
        assert!(earlier.iter().flatten().all(|ix| !renames.contains(ix)), "{batches:?}");
        // Only renames: one batch.
        assert_eq!(item_batches(&[rename(1), rename(2)], dir.path()), [vec![0, 1]]);
    }
}
