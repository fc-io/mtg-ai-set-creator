//! The request the set page follows: "✦ Fill skeleton gaps" asks through
//! [`AgentPanel::ask_tracked`], and the workspace reads how far it is
//! ([`AgentPanel::tracked`]) to move its [`crate::set_progress::FillGaps`]
//! on. The chat shows the request as any other, thinking dots and all.

use gpui_kit::*;

use super::{AgentPanel, Message, run};
use crate::agent::Role;
use crate::agent::review::{ReviewItem, ReviewKind, ReviewStatus};
use crate::set_progress::AgentOutcome;

/// The followed request: its chat (once sent), the answer's length so
/// far and how it ended.
#[derive(Default)]
pub(super) struct Tracked {
    id: Option<String>,
    streamed: usize,
    outcome: Option<AgentOutcome>,
}

/// What an answer's messages did: errors, else the new cards it made
/// (those still being written count: they will be in a moment).
pub(super) fn outcome(messages: &[Message]) -> AgentOutcome {
    if let Some(error) = messages.iter().find(|message| message.role == Role::Error) {
        return AgentOutcome::Error(error.text.to_string());
    }
    let created = messages
        .iter()
        .map(|message| match message.review.is_empty() {
            true => message.applied.iter().filter(|applied| applied.verb == "Created").count(),
            false => {
                let new = |item: &&ReviewItem| item.kind == ReviewKind::Create && item.status != ReviewStatus::Rejected;
                message.review.iter().filter(new).count()
            }
        })
        .sum();
    AgentOutcome::Cards { created }
}

impl AgentPanel {
    /// Sends `prompt` in the shown chat, as [`AgentPanel::ask`], and
    /// follows it. False (and nothing sent) while that chat is busy.
    pub fn ask_tracked(&mut self, prompt: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.chat.run.is_some() {
            return false;
        }
        self.tracked = Some(Tracked::default());
        let request = run::Request { track: true, ..run::Request::new(prompt) };
        cx.defer_in(window, move |this, window, cx| this.start(None, request, window, cx));
        true
    }

    /// The followed request: the answer's length so far, and how it ended.
    pub fn tracked(&self) -> Option<(usize, Option<&AgentOutcome>)> {
        self.tracked.as_ref().map(|tracked| (tracked.streamed, tracked.outcome.as_ref()))
    }

    /// Stops the followed request's answer, wherever its chat is.
    pub fn stop_tracked(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.tracked.as_ref().and_then(|tracked| tracked.id.clone()) else {
            // Not sent yet: it never will be followed.
            self.tracked = None;
            return;
        };
        if self.chat.is(&id) {
            self.stop(cx);
        } else if let Some(chat) = self.background.iter_mut().find(|chat| chat.is(&id)) {
            super::run::stop_chat(self.root.as_deref(), chat, crate::agent::job::Stop::Stopped);
            self.background.retain(|chat| !chat.is(&id));
            self.track_end(&id, AgentOutcome::Stopped);
            cx.notify();
        }
    }

    /// Shows the followed request's chat, with its changes.
    pub fn show_tracked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.tracked.as_ref().and_then(|tracked| tracked.id.clone()) {
            self.open_chat(&id, cx);
        }
        self.scroll.scroll_to_bottom();
        self.focus(window, cx);
    }

    pub(super) fn track_started(&mut self, id: &str) {
        if let Some(tracked) = self.tracked.as_mut().filter(|tracked| tracked.id.is_none()) {
            tracked.id = Some(id.to_string());
        }
    }

    fn tracking(&mut self, id: &str) -> Option<&mut Tracked> {
        self.tracked.as_mut().filter(|tracked| tracked.id.as_deref() == Some(id) && tracked.outcome.is_none())
    }

    pub(super) fn track_stream(&mut self, id: &str, streamed: usize) {
        if let Some(tracked) = self.tracking(id) {
            tracked.streamed = streamed;
        }
    }

    pub(super) fn track_end(&mut self, id: &str, outcome: AgentOutcome) {
        if let Some(tracked) = self.tracking(id) {
            tracked.outcome = Some(outcome);
        }
    }
}
