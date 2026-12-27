//! Big jobs ([`crate::agent::job`]). An answer that says how much of its
//! request is left (its `"remaining"`) starts a job, and the panel asks
//! the model for the rest by itself, round after round, in the same chat
//! and without a message of the user's ([`prompt::follow_up_request`]):
//! the request in full, what is left, and a compact record of what the
//! run has done. While a round runs, the run's strip above the composer
//! says "Round 7 · 68 done · about 312 left · 14:32"; Stop ends the run.
//!
//! Each round is an answer of its own, its changes written at once
//! ([`super::apply`]), so it has its own Undo and the run builds no list
//! of hundreds; the next round waits until they are written, so the model
//! sees them.
//!
//! There is no limit on the rounds. The run stops by itself when nothing
//! is left, and with a note and **Continue ▸** when a safeguard trips
//! ([`job::Job::answered`]): three rounds that changed nothing and whose
//! remaining count didn't go down, a round that fails twice (it is tried
//! again once, after [`job::RETRY_WAIT`]), answers cut off three times
//! in a row (each tried again first, asking for half the batch), or three
//! answers in a row whose actions weren't valid JSON (each tried again
//! first, saying where the JSON broke; what came whole before the break
//! is made, and the next round asks for the rest). A run
//! stopped by Stop, or interrupted by quitting, keeps its job too, saved
//! with the chat: Continue goes on from what is left and what was done.

use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{AgentPanel, Message, run::Request};
use crate::agent::job::{self, Job, Next, Stop};
use crate::agent::review::{ReviewAction, ReviewItem, ReviewKind, ReviewStatus};
use crate::agent::{AgentReply, Role, prompt};
use crate::art::gate::Hold;
use crate::theme;

/// The next round of a job, waiting for its last round's changes to be
/// written ([`super::apply`]); it keeps the art gate held meanwhile.
pub(super) struct Deferred {
    pub(super) _hold: Option<Hold>,
    /// How long it waits once it may go (a failed round tried again).
    pub(super) delay: Option<Duration>,
}

/// What an answer's item's status says in a round's list of what was done.
fn status_label(item: &ReviewItem, undone: bool) -> &'static str {
    match item.status {
        ReviewStatus::Pending => "not written",
        ReviewStatus::Accepted if undone => "applied, then undone by the user",
        ReviewStatus::Accepted => "applied",
        ReviewStatus::Rejected => "undone by the user",
    }
}

/// A review item's file, relative to the set; for a new card, the one it
/// gets after its name, in its folder.
pub(super) fn item_file(item: &ReviewItem, root: &Path) -> String {
    if !item.file.is_empty() || item.kind != ReviewKind::Create {
        return item.file.clone();
    }
    let created = item.actions.iter().find_map(|action| match action {
        ReviewAction::Create { toml, folder, .. } => Some((card::Card::from_toml(toml).ok()?.name, folder.clone())),
        _ => None,
    });
    let (name, folder) = created.unwrap_or_else(|| (item.title.clone(), String::new()));
    let dir = card::folders::cards_dir_name(root);
    match folder.is_empty() {
        true => format!("{dir}/{}.toml", card::project::slug(&name)),
        false => format!("{dir}/{folder}/{}.toml", card::project::slug(&name)),
    }
}

impl AgentPanel {
    /// A job for the request just answered in chat `id`: the user's last
    /// message and its files.
    fn new_job(&mut self, id: &str, folder: &str, started: Option<Instant>) {
        let Some(chat) = self.chat_mut(id) else { return };
        let user = chat.messages.iter().rposition(|message| message.role == Role::User).map(|ix| &chat.messages[ix]);
        let request = user.map(|user| user.sent.clone().unwrap_or_else(|| user.text.to_string())).unwrap_or_default();
        let references = user.map(|user| user.references.clone()).unwrap_or_default();
        let mut job = Job::new(request, references, folder.to_string());
        job.started = started.or(job.started);
        chat.job = Some(job);
    }

    /// After an answer of chat `id` that made something (or said nothing
    /// is left): records what it did in its job (a
    /// round's, or a new one when something is left) and says what
    /// comes next; `None`: no job.
    pub(super) fn job_after(
        &mut self,
        id: &str,
        reply: &AgentReply,
        items: Vec<job::Done>,
        (round, folder): (bool, &str),
        started: Option<Instant>,
    ) -> Option<Next> {
        if !round {
            if !job::has_more(reply) && reply.cut_off.is_none() && reply.bad_json.is_none() {
                return None;
            }
            self.new_job(id, folder, started);
        }
        let job = self.chat_mut(id)?.job.as_mut()?;
        let new = job.record(items);
        let next = job.answered(new, reply, reply.cut_off);
        if next == Next::Done {
            self.chat_mut(id)?.job = None;
        }
        Some(next)
    }

    /// An answer of chat `id` that made no change because its actions
    /// block broke: cut off, having begun `reply.cut_off` actions, or not
    /// valid JSON (`reply.bad_json`). The round again (a new job's first,
    /// for a new request), with half the batch or saying where the JSON
    /// broke, or the run stops. A cut-off is tried again quietly; invalid
    /// JSON shows its error, which says the agent is asked again.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn retry_answer(
        &mut self,
        id: &str,
        reply: &AgentReply,
        (round, folder): (bool, &str),
        started: Option<Instant>,
        hold: Option<Hold>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !round || self.chat_ref(id).is_none_or(|chat| chat.job.is_none()) {
            self.new_job(id, folder, started);
        }
        let Some(job) = self.chat_mut(id).and_then(|chat| chat.job.as_mut()) else { return };
        let next = match &reply.bad_json {
            Some(bad) => job.bad_answer(bad),
            None => job.cut_off(reply.cut_off.unwrap_or(0)),
        };
        let mut new: Vec<Message> = reply.errors.iter().map(|error| Message::new(Role::Error, error.clone())).collect();
        match next {
            Next::Stop(note) => {
                new.push(Message::new(Role::Agent, note));
                self.land(id, new, window, cx);
            }
            _ => {
                if reply.bad_json.is_some() {
                    if let Some(first) = new.first_mut() {
                        first.text = format!("{}. Asking the agent again.", first.text.trim_end_matches('.')).into();
                    }
                    let root = self.root.clone();
                    if let Some(chat) = self.chat_mut(id) {
                        chat.messages.extend(new);
                        super::chats::save(root.as_deref(), chat);
                    }
                }
                self.next_round(id, hold, None, window, cx);
            }
        }
    }

    /// A job round of chat `id` failed with `err`: tried again once,
    /// after a short wait, else the run stops with the error and Continue.
    /// Whether it was a job's round.
    pub(super) fn round_failed(
        &mut self,
        id: &str,
        err: &anyhow::Error,
        hold: Option<Hold>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(job) = self.chat_mut(id).and_then(|chat| chat.job.as_mut()) else { return false };
        match job.failed() {
            Next::Stop(note) => {
                let error = Message::new(Role::Error, format!("The agent failed: {err:#}"));
                self.land(id, vec![error, Message::new(Role::Agent, note)], window, cx);
            }
            _ => self.next_round(id, hold, Some(job::RETRY_WAIT), window, cx),
        }
        true
    }

    /// Starts chat `id`'s next round, or, while its last round's changes
    /// are still written, once they are ([`super::apply`]).
    pub(super) fn next_round(
        &mut self,
        id: &str,
        hold: Option<Hold>,
        delay: Option<Duration>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root = self.root.clone();
        let Some(chat) = self.chat_mut(id) else { return };
        if chat.applying.is_some() {
            chat.deferred = Some(Deferred { _hold: hold, delay });
            super::chats::save(root.as_deref(), chat);
            cx.notify();
            return;
        }
        self.start_round(id, delay, window, cx);
        drop(hold);
    }

    /// Sends chat `id`'s job's next round (after `delay`): the request in
    /// full, what is left and what was done. When the chat is busy with
    /// another answer, the run stops instead, for Continue.
    pub(super) fn start_round(
        &mut self,
        id: &str,
        delay: Option<Duration>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root = self.root.clone();
        let Some(chat) = self.chat_mut(id) else { return };
        chat.deferred = None;
        let Some(job) = chat.job.as_mut() else { return };
        if chat.run.is_some() {
            job.stopped = Some(Stop::Interrupted);
            super::chats::save(root.as_deref(), chat);
            return;
        }
        let message = self.round_message(id);
        let Some(job) = self.chat_ref(id).and_then(|chat| chat.job.as_ref()) else { return };
        let request = Request { message, references: job.references.clone(), round: true, delay, ..Default::default() };
        self.start(Some(id.to_string()), request, window, cx);
    }

    /// The message chat `id`'s next round sends.
    fn round_message(&self, id: &str) -> String {
        let root = self.root.clone().unwrap_or_default();
        let Some(chat) = self.chat_ref(id) else { return String::new() };
        let Some(job) = chat.job.as_ref() else { return String::new() };
        // Each file's review status, the latest.
        let mut statuses: HashMap<String, &'static str> = HashMap::new();
        for message in &chat.messages {
            for item in &message.review {
                statuses.insert(item_file(item, &root), status_label(item, message.undone));
            }
        }
        let done = job.done_note(|done| statuses.get(&done.file).copied());
        // AI prompt: agent-follow-up
        // A fix-lints or review job: the cards still to do, with their texts now.
        let request = crate::agent::lint_texts::fix_lints_follow_up(&job.request, &root)
            .or_else(|| crate::agent::lint_texts::review_flagged_follow_up(&job.request, &root))
            .or_else(|| crate::agent::play::flagged::follow_up(&job.request, &root));
        prompt::follow_up_request(
            request.as_deref().unwrap_or(&job.request),
            &prompt::FollowUp {
                remaining: job.remaining,
                more: job.more.as_deref().unwrap_or(""),
                done: &done,
                batch: job.batch,
                cut_off: job.was_cut,
                bad_json: job.bad_json.as_ref(),
            },
        )
    }

    /// Continue ▸: goes on with the shown chat's stopped run.
    pub(super) fn continue_job(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.chat.id.clone() else { return };
        if self.chat.busy() {
            return;
        }
        let Some(job) = self.chat.job.as_mut() else { return };
        job.resume();
        self.start_round(&id, None, window, cx);
        cx.notify();
    }

    /// Between the shown chat and the composer, so it shows however long
    /// the chat is: while the run goes, its round's status (as the pending
    /// answer has it, which may be scrolled away); when it stopped, where
    /// it got to and Continue ▸.
    /// Nothing while another request of the chat runs.
    pub(super) fn render_job(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let job = self.chat.job.as_ref()?;
        let colors = theme::colors(cx);
        let idle = !self.chat.busy();
        let round = self.chat.run.as_ref().and_then(|run| Some(self.pending_status(run, run.round.as_deref()?)));
        if !idle && round.is_none() && self.chat.deferred.is_none() {
            return None;
        }
        let status = match job.stopped {
            None | Some(Stop::Interrupted) => {
                format!("Interrupted (the app quit or the set was switched) · {}", job.status(true))
            }
            Some(_) => job.status(true),
        };
        let resume = idle.then(|| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(div().min_w_0().text_color(colors.text_muted).child(status))
                .child(
                    div()
                        .id("agent-job-continue")
                        .flex_none()
                        .px_2()
                        .py_0p5()
                        .rounded(px(4.))
                        .border_1()
                        .border_color(colors.border_focused)
                        .text_color(colors.text)
                        .cursor_pointer()
                        .hover(|el| el.bg(colors.ghost_element_hover))
                        .child("Continue ▸")
                        .test_support()
                        .on_click(cx.listener(|this, _, window, cx| this.continue_job(window, cx))),
                )
        });
        Some(
            div()
                .id("agent-job")
                .flex()
                .flex_col()
                .gap_1()
                .px_3()
                .py_1p5()
                .border_t_1()
                .border_color(colors.border_variant)
                .text_size(theme::TEXT_UI_SM_SIZE)
                .children(resume)
                .children(round.map(|round| div().text_color(colors.text_placeholder).child(round)))
                .when(self.chat.deferred.is_some(), |el| {
                    let repairing =
                        self.chat.checking || self.chat.run.as_ref().is_some_and(|run| run.repair.is_some());
                    let what = match repairing {
                        true => "checking the last round's changes",
                        false => "writing the last round's changes",
                    };
                    let status = format!("{} · {what}", job.status(false));
                    el.child(div().text_color(colors.text_placeholder).child(status))
                })
                .test_support()
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: gpui_kit's `test` would shadow `#[test]`.
    use super::{ReviewAction, ReviewItem, ReviewKind, ReviewStatus, item_file};
    use crate::agent::review::FieldChange;

    fn new_card(name: &str, folder: &str, status: ReviewStatus) -> ReviewItem {
        ReviewItem {
            kind: ReviewKind::Create,
            title: name.into(),
            file: String::new(),
            changes: vec![FieldChange { field: "name".into(), before: None, after: Some(name.into()) }],
            art: 0,
            actions: vec![ReviewAction::Create {
                toml: format!("name = \"{name}\"\n"),
                folder: folder.into(),
                from: None,
            }],
            status,
        }
    }

    #[test]
    fn a_new_cards_file_is_the_one_it_gets_in_its_folder() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        assert_eq!(
            item_file(&new_card("A Sip of Lampblack", "", ReviewStatus::Pending), root),
            "card/a_sip_of_lampblack.toml"
        );
        assert_eq!(item_file(&new_card("Wick Moth", "red", ReviewStatus::Accepted), root), "card/red/wick_moth.toml");
        assert_eq!(
            super::status_label(&new_card("x", "", ReviewStatus::Accepted), true),
            "applied, then undone by the user"
        );
    }
}
