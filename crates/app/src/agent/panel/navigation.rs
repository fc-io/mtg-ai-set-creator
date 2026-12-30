//! The selected agent reviews the suggestion during the ordinary chat turn.
//! Only the built-in helper and a fresh, explicitly selected history entry
//! can run without that round trip.
use crate::agent::{AgentContext, AgentReply, card_filter::shortcut::View, models::Choice, navigation::Navigation};
use crate::filters::cache::{Event, Matches, Store};
use futures::channel::mpsc::UnboundedSender;

pub(super) struct Outcome {
    pub view: View,
    pub found: Option<Matches>,
    pub clear: bool,
}

/// Keep a lightweight snapshot from *before* loading cards or other chat
/// context. The same collection and event listener cover both routes.
pub(super) struct Target {
    pub store: Store,
    pub context: AgentContext,
    pub choice: Choice,
    pub events: UnboundedSender<Event>,
}

impl Target {
    /// A miss falls through to the normal chat, never straight to card
    /// classification. The normal landing checks still guard a hit.
    pub fn replay(&self, message: &str) -> Option<(AgentReply, Option<Outcome>)> {
        if !message.trim().starts_with("/recent-filter ") {
            return None;
        }
        let request = crate::agent::card_filter::Request::parse(message, None)?;
        let (found, text) = self.store.replay(&self.context, &request, &self.choice)?;
        Some((AgentReply::text(text), Some(Outcome { view: View::Cards, found: Some(found), clear: false })))
    }

    pub async fn execute(
        self,
        mut reply: AgentReply,
        nav: Navigation,
    ) -> anyhow::Result<(AgentReply, Option<Outcome>)> {
        let Navigation { view, search, clear } = nav;
        let title = match view {
            View::Cards => "Cards overview",
            View::Creatures => "Creature overview",
            View::ManaCosts => "Mana cost overview",
            View::Filters => "Filters",
            View::Issues => "Issues",
            View::Set => "Set overview",
            View::Collection => "Collection overview",
        };
        if self.context.play.as_ref().is_some_and(|p| p.collection.is_none()) {
            reply.text = "Open a collection first so I know which one to show.".into();
            return Ok((reply, None));
        }
        let found = if let Some(search) = search {
            let Some((found, text)) = self.store.search(&self.context, search, &self.choice, self.events).await? else {
                reply.text = "Search canceled.".into();
                return Ok((reply, None));
            };
            reply.text = if view == View::Cards { text } else { format!("{title} · {text}") };
            Some(found)
        } else {
            reply.text = if clear { format!("Cleared filters in {title}.") } else { format!("Opened {title}.") };
            None
        };
        Ok((reply, Some(Outcome { view, found, clear })))
    }
}
