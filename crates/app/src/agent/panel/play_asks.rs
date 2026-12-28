//! What came of an answer's changes to the Play library beside what it
//! wrote (`crate::workspace::constructed`'s `Became`): moves the person was
//! asked about, those that couldn't be made, and what they should know,
//! said under the answer. While a question of the app's waits for the
//! person, the answer isn't done: its list says so, messages sent are
//! queued, and nothing that waits counts as made.

use gpui_kit::*;

use super::AgentPanel;
use crate::agent::review::{FieldChange, ReviewAction, ReviewItem, ReviewStatus, WARNING};
use crate::workspace::{Became, Unmade};

/// Marks `items` (the batch's, by their place in it) of `review` as `told`
/// has them; those that wait.
fn mark(review: &mut [ReviewItem], items: &[usize], told: &Became) -> Vec<usize> {
    for (at, file) in &told.files {
        if let Some(item) = items.get(*at).and_then(|ix| review.get_mut(*ix)) {
            item.file.clone_from(file);
        }
    }
    let mut waits = Vec::new();
    for (at, unmade) in &told.unmade {
        let Some(&ix) = items.get(*at) else { continue };
        let Some(item) = review.get_mut(ix) else { continue };
        let line = |text: String| FieldChange { field: WARNING.into(), before: None, after: Some(text) };
        match unmade {
            Unmade::Waits => {
                item.status = ReviewStatus::Pending;
                waits.push(ix);
            }
            Unmade::Cancelled => item.status = ReviewStatus::Rejected,
            Unmade::Copied => {
                for action in &mut item.actions {
                    if let ReviewAction::Play { change: card::play::PlayChange::Transfer { how, .. }, .. } = action {
                        *how = card::play::How::Copy;
                    }
                }
            }
            Unmade::Failed(why) => {
                item.status = ReviewStatus::Pending;
                if !why.is_empty() {
                    item.changes.push(line(format!("Not made: {why}")));
                }
            }
        }
    }
    waits
}

impl AgentPanel {
    /// Whether a message is being written: its text, with the keys in it.
    pub(crate) fn is_writing(&self, cx: &App) -> bool {
        !self.composer.read(cx).value().trim().is_empty()
    }

    #[cfg(test)]
    pub(crate) fn composer_for_tests(&self) -> Entity<gpui_kit::component::input::TextareaState> {
        self.composer.clone()
    }

    /// Takes in what the batch `items` of message `ix` of chat `id` did
    /// beside what it applied; whether the rest waits for the person.
    pub(super) fn play_told(
        &mut self,
        id: &str,
        ix: usize,
        items: &[usize],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let told = self.workspace.update(cx, |workspace, _| workspace.take_agent_told()).ok().flatten();
        let Some(mut told) = told else { return false };
        let rest = told.rest.take();
        let root = self.root.clone();
        let waits = self.play_says(id, ix, items, &told);
        let Some(rest) = rest else { return false };
        if let Some(chat) = self.chat_mut(id) {
            if let Some(applying) = chat.applying.as_mut() {
                applying.asks = waits;
            }
            // Reopened before it is answered, it says they weren't made.
            super::chats::save(root.as_deref(), chat);
        }
        if self.chat.is(id) {
            self.scroll_to_bottom();
        }
        let (id, items) = (id.to_owned(), items.to_vec());
        cx.spawn_in(window, async move |this, cx| {
            let Ok(told) = rest.await else { return };
            this.update_in(cx, |this, window, cx| this.play_answered(&id, ix, &items, told, window, cx)).ok();
        })
        .detach();
        cx.notify();
        true
    }

    /// Message `ix` of chat `id` with what `told` says; the items that wait.
    fn play_says(&mut self, id: &str, ix: usize, items: &[usize], told: &Became) -> Vec<usize> {
        let Some(message) = self.chat_mut(id).and_then(|chat| chat.messages.get_mut(ix)) else { return Vec::new() };
        let lines = message.note.take().into_iter().chain(told.said.iter().cloned()).collect::<Vec<_>>();
        message.note = (!lines.is_empty()).then(|| lines.join("\n"));
        mark(&mut message.review, items, told)
    }

    /// The person answered: the rest of the answer is made, or not.
    fn play_answered(
        &mut self,
        id: &str,
        ix: usize,
        items: &[usize],
        told: Became,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(chat) = self.chat_mut(id) else { return };
        let waited = chat.applying.as_mut().map(|applying| std::mem::take(&mut applying.asks)).unwrap_or_default();
        if let Some(message) = chat.messages.get_mut(ix) {
            for item in waited {
                if let Some(item) = message.review.get_mut(item) {
                    item.status = ReviewStatus::Accepted;
                }
            }
            message.applied.extend(told.applied.iter().cloned());
        }
        self.play_says(id, ix, items, &told);
        // What is left of the answer's batches, its check, and what waited.
        self.spawn_applying(id, window, cx);
    }
}
