//! Checking an answer's changes once they are written, and the repair
//! round ([`crate::agent::check`]): the compile-and-test step of a coding
//! harness, so the model sees whether what it wrote is valid.
//!
//! Once an answer's changes are all written ([`super::apply`]; each round
//! of a big job is an answer), the files it created or updated are checked
//! off the main thread. Problems the answer brought (a card that doesn't
//! parse, new lint errors and warnings, text that doesn't fit) send one
//! repair round in the same chat, with no message of the user's: the
//! problems per file, each with its fix ([`check::repair_request`]). Its
//! answer is written as any answer is, with its own list and Undo, and
//! checked again against the files as they were before the first answer.
//! At most [`check::REPAIR_ROUNDS`] repair rounds an answer; what is left
//! then shows under the repair's answer, and in Issues as always.
//!
//! What comes next waits meanwhile: a big job's next round (the repair
//! goes between rounds, and isn't one) and queued messages. Notes under
//! the answers say what happened: "Checked the changes: 2 problems,
//! asking the agent to fix them", then "Fixed 2 problems" or "1 problem
//! left: …"; while the repair runs, its status says "Fixing 2 problems… 0:04".
//! Settings ▸ Agent ▸ Check and fix the agent's changes turns it off.

use gpui_kit::*;

use super::{AgentPanel, Message, run::Request};
use crate::agent::check::{self, FileProblems};
use crate::agent::{Applied, Role};

/// The repair round of an answer's problems, while it goes.
pub(super) struct Repair {
    /// Repair rounds sent for the answer.
    rounds: usize,
    /// What the answer wrote, with each file's text before it: the repair
    /// is checked against that, not against the answer's text.
    applied: Vec<Applied>,
    /// How many problems the last repair round asked to fix.
    asked: usize,
    /// The answer's message.
    ix: usize,
}

impl AgentPanel {
    /// Whether answers' changes are checked: Settings ▸ Agent ▸ Check and
    /// fix the agent's changes (tests set it on the panel).
    fn checks_on(&self) -> bool {
        self.checks.unwrap_or_else(|| crate::settings::get_bool(crate::settings::Key::CheckChanges))
    }

    /// Whether answers are reviewed before they are written: Settings ▸
    /// Agent ▸ Review answers before writing them (tests set it on the
    /// panel; [`crate::agent::self_review`]).
    pub(super) fn review_on(&self) -> bool {
        self.review.unwrap_or_else(|| crate::settings::get_bool(crate::settings::Key::ReviewAnswers))
    }

    /// Tests: answers reviewed or not whatever the setting says.
    #[cfg(test)]
    pub(super) fn set_review(&mut self, on: bool) {
        self.review = Some(on);
    }

    /// Tests: checks on or off whatever the setting says.
    #[cfg(test)]
    pub(super) fn set_checks(&mut self, on: bool) {
        self.checks = Some(on);
    }

    /// Message `ix` of chat `id` is written: checks the files it created
    /// or updated (with the answer being repaired's, for a repair) off the
    /// main thread. Whether a check started: what comes next waits for it
    /// ([`Self::after_check`]).
    pub(super) fn check_written(&mut self, id: &str, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let on = self.checks_on();
        let Some(root) = self.root.clone() else { return false };
        let Some(chat) = self.chat_mut(id) else { return false };
        if !on {
            chat.repair = None;
            return false;
        }
        let Some(message) = chat.messages.get(ix).filter(|message| message.role == Role::Agent) else {
            return false;
        };
        let mut applied = chat.repair.as_ref().map(|repair| repair.applied.clone()).unwrap_or_default();
        if !message.undone {
            applied.extend(message.applied.iter().cloned());
        }
        // An earlier version brought back is what was asked for, faults and all.
        let root_of = root.clone();
        let restored = |applied: &Applied| {
            let file = card::paths::rel(&root_of, &applied.path);
            message.review.iter().any(|item| item.restores() == Some(file.as_str()))
        };
        applied.retain(|applied| !restored(applied));
        // What it asked of decks that wasn't there to write.
        let refused = crate::agent::play::check::refused(&message.review);
        // With the answer being repaired's: its sizes still hold.
        let first = chat.repair.as_ref().map(|repair| repair.ix).filter(|first| *first != ix);
        let lists = first.into_iter().chain([ix]).filter_map(|ix| chat.messages.get(ix));
        let review: Vec<_> = lists.flat_map(|message| message.review.iter().cloned()).collect();
        if check::written(&applied).is_empty() && refused.is_empty() {
            chat.repair = None;
            return false;
        }
        chat.checking = true;
        let task = cx.background_spawn({
            let applied = applied.clone();
            async move {
                let found = crate::agent::play::check::sized(check::check(&root, &applied), &review);
                crate::agent::play::check::merged(found, refused)
            }
        });
        let id = id.to_string();
        cx.spawn_in(window, async move |this, cx| {
            let found = task.await;
            this.update_in(cx, |this, window, cx| this.checked(&id, ix, applied, found, window, cx)).ok();
        })
        .detach();
        true
    }

    /// The check of message `ix` of chat `id` found `found`: a repair
    /// round for them, or a note saying what came of the last one; then
    /// what waited goes on.
    fn checked(
        &mut self,
        id: &str,
        ix: usize,
        applied: Vec<Applied>,
        found: Vec<FileProblems>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root = self.root.clone();
        // Stopped meanwhile (Stop, or the set switched).
        let Some(chat) = self.chat_mut(id).filter(|chat| chat.checking) else { return };
        chat.checking = false;
        let n = check::count(&found);
        let (note, again) = match chat.repair.take() {
            None if n == 0 => (None, false),
            None => {
                chat.repair = Some(Repair { rounds: 1, applied, asked: n, ix });
                (Some(format!("Checked the changes: {}, asking the agent to fix them.", check::problems(n))), true)
            }
            Some(repair) if n == 0 => (Some(format!("Fixed {}.", check::problems(repair.asked))), false),
            Some(repair) if repair.rounds < check::REPAIR_ROUNDS => {
                chat.repair = Some(Repair { rounds: repair.rounds + 1, asked: n, ..repair });
                (Some(format!("Checked again: {}, asking the agent to fix them.", check::problems(n))), true)
            }
            Some(repair) if n < repair.asked => {
                let fixed = repair.asked - n;
                (
                    Some(format!("Fixed {fixed} of {}. {}", check::problems(repair.asked), check::left_note(&found))),
                    false,
                )
            }
            Some(_) => (Some(check::left_note(&found)), false),
        };
        if let Some(note) = note {
            match chat.messages.get_mut(ix) {
                Some(message) => {
                    message.note = Some(match message.note.take() {
                        Some(before) => format!("{before}\n{note}"),
                        None => note,
                    });
                }
                None => chat.messages.push(Message::new(Role::Agent, note)),
            }
        }
        super::chats::save(root.as_deref(), chat);
        match again {
            true => {
                let request = Request {
                    message: check::repair_request(&found),
                    repair: Some(format!("Fixing {}", check::problems(n))),
                    ..Default::default()
                };
                self.start(Some(id.to_string()), request, window, cx);
            }
            false => self.after_check(id, window, cx),
        }
        cx.notify();
    }

    /// A repair round's answer is in, its message at `at` (none when it
    /// showed nothing) and `extra` (its errors) after it: checked once its
    /// changes are written, else now.
    pub(super) fn repair_answered(
        &mut self,
        id: &str,
        at: Option<usize>,
        extra: Vec<Message>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root = self.root.clone();
        let Some(chat) = self.chat_mut(id) else { return };
        chat.messages.extend(extra);
        super::chats::save(root.as_deref(), chat);
        let writing = chat.applying.is_some() || !chat.apply_queue.is_empty();
        let ix = at.or(chat.repair.as_ref().map(|repair| repair.ix));
        self.repair_ran(id, window, cx);
        if writing {
            return;
        }
        if !ix.is_some_and(|ix| self.check_written(id, ix, window, cx)) {
            self.after_check(id, window, cx);
        }
    }

    /// A repair round failed with `error`: what is left stays as it is,
    /// and what waited goes on.
    pub(super) fn repair_failed(&mut self, id: &str, error: Message, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root.clone();
        if let Some(chat) = self.chat_mut(id) {
            chat.repair = None;
            chat.messages.push(error);
            super::chats::save(root.as_deref(), chat);
        }
        self.repair_ran(id, window, cx);
        self.after_check(id, window, cx);
    }

    /// After a repair round's answer: the chat in view, and the dots
    /// stopped when no chat waits any more.
    fn repair_ran(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.chat.is(id) {
            self.focus(window, cx);
            self.scroll_to_bottom();
        }
        if !self.is_busy() {
            self._dots_task = None;
        }
        cx.notify();
    }
}
