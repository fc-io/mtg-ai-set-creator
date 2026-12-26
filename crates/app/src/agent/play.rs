//! The agent in Play Mode's Constructed (`workspace/constructed/agent.rs`):
//! it is told the format and the open deck as text
//! ([`super::AgentContext::play`]) in place of a set, has its own
//! instructions, no tools, and answers in text. It has no actions: nothing
//! in its answer is carried out.
//!
//! The seam for deck edits: actions of a deck's own would be described in
//! [`SYSTEM_PROMPT`] and read from the answer in [`reply`].

use super::AgentReply;
use super::prompt_parts::Section;

/// AI prompt: constructed-system
pub const SYSTEM_PROMPT: &str = "\
You are the agent in the Constructed view of Card Set Creator, where a player builds constructed decks from the cards \
of custom Magic: The Gathering sets. Each request shows the format (the sets a deck's cards may come from), the open \
deck's list with each card's text, what the app notes about it, and the format's other cards. Answer the player's \
question about their decks in plain text or Markdown: what a deck does, what it lacks, its mana and curve, which cards \
of the format would fit and what to cut, how it plays and what to put in the sideboard. Name only cards shown in the \
request, by their exact names, with counts when you suggest changes. The app counts for you: use its numbers.

You cannot change decks, files or cards, and you have no actions: say what you would change, and the player does it. \
Never say you made a change. Be concise.";

/// The request's one part: the format and the open deck.
/// AI prompt: constructed-request
pub fn sections(play: &str) -> Vec<Section> {
    vec![Section::new("constructed", "Format and open deck", play.trim_end().to_owned()).always()]
}

/// The answer, as text only.
pub fn reply(answer: &str) -> AgentReply {
    AgentReply::text(answer.trim())
}
